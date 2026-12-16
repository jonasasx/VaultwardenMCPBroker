//! The engine: per-session state, leases of resolved values, policy (host binding and approvals), tool dispatch.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::Duration;

use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

use crate::encode::{is_unreserved_component, pct_encode};
use crate::json::{Json, map_strings, visit_strings};
use crate::netguard::{
    uri_binding_matches, uri_binding_mismatch, uri_hosts, uri_names_endpoint, uri_origins,
};
use crate::placeholder::{has_placeholder, parse_placeholders};
use crate::scrub::Scrubber;
use crate::types::{
    ACTION_HTTP, ACTION_MCP, ApprovalRequest, Approver, Auditor, CallContext, CallDetails,
    Candidate, DEFAULT_APPROVAL_TIMEOUT, Decision, DecisionStore, ErrorKind, Event, LookupDetail,
    NopAuditor, Ref, Resolver, Secret, SecretError, Settings, SettingsSource, StaticSettings,
    now_string,
};

/// Dependencies and options of an [`Engine`].
#[derive(Clone, Default)]
pub struct Config {
    /// Where values come from. Without it every placeholder fails as `unavailable`.
    pub resolver: Option<Arc<dyn Resolver>>,
    /// The approval window. Without it every question is refused.
    pub approver: Option<Arc<dyn Approver>>,
    /// Audit sink (default: none).
    pub auditor: Option<Arc<dyn Auditor>>,
    /// "Always" decisions (default: in memory for the process).
    pub decisions: Option<Arc<dyn DecisionStore>>,
    /// Settings source (default: [`Settings::default`]).
    pub settings: Option<Arc<dyn SettingsSource>>,
    /// Agent name for approvals and audit. Empty: taken from MCP `clientInfo`.
    pub client: String,
    /// Fields that are substituted but not hidden in output (default: `username`, `login`).
    pub plain_fields: Option<Vec<String>>,
    /// Path to bash (empty: search).
    pub bash: String,
    /// Path to PowerShell (empty: search).
    pub powershell: String,
    /// How long to wait for the user (default two minutes).
    pub approval_timeout: Option<Duration>,
    /// Files and directories of the broker itself: `write_file` refuses them.
    pub own_paths: Vec<PathBuf>,
    /// Endpoints (`host:port`) that `http_request` may reach although they are loopback or private. Empty in
    /// production: such a destination is allowed only when the record's own URI names it. Tests of the engine
    /// use it for their local servers.
    pub allow_private_hosts: Vec<String>,
}

/// State of one broker session.
pub struct Engine {
    pub(crate) resolver: Option<Arc<dyn Resolver>>,
    approver: RwLock<Option<Arc<dyn Approver>>>,
    auditor: Arc<dyn Auditor>,
    decisions: Arc<dyn DecisionStore>,
    settings: Arc<dyn SettingsSource>,
    client: RwLock<String>,
    client_fixed: bool,
    plain_fields: Vec<String>,
    pub(crate) bash: String,
    pub(crate) powershell: String,
    approval_timeout: RwLock<Duration>,
    own_paths: RwLock<Vec<PathBuf>>,
    pub(crate) scrub: Arc<Scrubber>,
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    allow_private_hosts: Vec<String>,
    calls: AtomicU64,
}

fn rd<T>(l: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    l.read().unwrap_or_else(PoisonError::into_inner)
}

fn wr<T>(l: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    l.write().unwrap_or_else(PoisonError::into_inner)
}

impl Engine {
    /// Creates an engine.
    #[must_use]
    pub fn new(cfg: Config) -> Arc<Engine> {
        let client_fixed = !cfg.client.is_empty();
        Arc::new(Engine {
            resolver: cfg.resolver,
            approver: RwLock::new(cfg.approver),
            auditor: cfg.auditor.unwrap_or_else(|| Arc::new(NopAuditor)),
            decisions: cfg
                .decisions
                .unwrap_or_else(|| Arc::new(crate::support::MemDecisions::new())),
            settings: cfg
                .settings
                .unwrap_or_else(|| Arc::new(StaticSettings(Settings::default()))),
            client: RwLock::new(cfg.client),
            client_fixed,
            plain_fields: cfg
                .plain_fields
                .unwrap_or_else(|| vec!["username".into(), "login".into()]),
            bash: cfg.bash,
            powershell: cfg.powershell,
            approval_timeout: RwLock::new(cfg.approval_timeout.unwrap_or(DEFAULT_APPROVAL_TIMEOUT)),
            own_paths: RwLock::new(cfg.own_paths),
            scrub: Arc::new(Scrubber::new()),
            locks: Mutex::new(HashMap::new()),
            allow_private_hosts: cfg
                .allow_private_hosts
                .iter()
                .map(|h| h.to_lowercase())
                .collect(),
            calls: AtomicU64::new(0),
        })
    }

    /// Wipes the values held in memory.
    pub fn close(&self) {
        self.scrub.wipe();
    }

    /// The session scrubber (for the wrap shell and tests).
    #[must_use]
    pub fn scrubber(&self) -> &Arc<Scrubber> {
        &self.scrub
    }

    /// Sets the agent name unless it was fixed by configuration.
    pub fn set_client(&self, name: &str) {
        if !self.client_fixed {
            *wr(&self.client) = name.to_string();
        }
    }

    /// The agent name.
    #[must_use]
    pub fn client(&self) -> String {
        rd(&self.client).clone()
    }

    /// Replaces the approval window (`None`: every question is refused).
    pub fn set_approver(&self, a: Option<Arc<dyn Approver>>) {
        *wr(&self.approver) = a;
    }

    /// Changes the approval timeout.
    pub fn set_approval_timeout(&self, d: Duration) {
        *wr(&self.approval_timeout) = d;
    }

    /// Replaces the list of paths `write_file` refuses.
    pub fn set_own_paths(&self, p: Vec<PathBuf>) {
        *wr(&self.own_paths) = p;
    }

    pub(crate) fn own_paths(&self) -> Vec<PathBuf> {
        rd(&self.own_paths).clone()
    }

    pub(crate) fn audit(&self, mut ev: Event) {
        ev.time = now_string();
        if ev.client.is_empty() {
            ev.client = self.client();
        }
        // a value must not reach the journal through any free-text field, whoever wrote it there
        for f in [
            &mut ev.path,
            &mut ev.error,
            &mut ev.note,
            &mut ev.host,
            &mut ev.at,
            &mut ev.reference,
            &mut ev.hint,
            &mut ev.query,
        ] {
            if !f.is_empty() {
                *f = self.scrub.scrub_string(f);
            }
        }
        for o in &mut ev.options {
            *o = self.scrub.scrub_string(o);
        }
        self.auditor.audit(ev);
    }

    /// The endpoint is on the explicit allow-list of the configuration (`host:port`).
    pub(crate) fn private_host_allowed(&self, host_port: &str) -> bool {
        let h = host_port.to_lowercase();
        self.allow_private_hosts.contains(&h)
    }

    fn lock_for(&self, key: String) -> Arc<tokio::sync::Mutex<()>> {
        let mut m = self.locks.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(m.entry(key).or_default())
    }

    pub(crate) fn lease(&self) -> Lease<'_> {
        Lease {
            e: self,
            cache: HashMap::new(),
            order: Vec::new(),
            uris: HashMap::new(),
            dest: Vec::new(),
            ctx: CallContext {
                call_id: self.calls.fetch_add(1, Ordering::Relaxed) + 1,
                client: self.client(),
                ..CallContext::default()
            },
        }
    }

    /// Runs a tool and returns the text for the agent and the error flag. Tool arguments are a JSON object.
    pub async fn call_tool(&self, name: &str, args: &[u8]) -> (String, bool) {
        let r = self.dispatch(name, args).await;
        let reply = self.finish(name, r);
        (reply.text, reply.is_error)
    }

    /// Like [`Engine::call_tool`], but ends early with a "call canceled" text when `cancel` fires. Dropping the work
    /// kills child processes and wipes the values.
    pub async fn call_tool_cancel(
        &self,
        name: &str,
        args: &[u8],
        cancel: &CancellationToken,
    ) -> (String, bool) {
        let reply = self.call_tool_reply(name, args, cancel).await;
        (reply.text, reply.is_error)
    }

    /// [`Engine::call_tool_cancel`] with the structured form of an error too (the MCP server puts it into
    /// `structuredContent`).
    pub async fn call_tool_reply(
        &self,
        name: &str,
        args: &[u8],
        cancel: &CancellationToken,
    ) -> ToolReply {
        let r = tokio::select! {
            r = self.dispatch(name, args) => r,
            () = cancel.cancelled() => Err(ToolErr::Canceled),
        };
        self.finish(name, r)
    }

    async fn dispatch(&self, name: &str, args: &[u8]) -> Result<String, ToolErr> {
        match name {
            "http_request" => self.http_request(args).await,
            "exec" => self.exec_tool(args).await,
            "write_file" => self.write_file(args).await,
            "find_items" => self.find_items(args).await,
            _ => Err(ToolErr::Unknown),
        }
    }

    fn finish(&self, name: &str, r: Result<String, ToolErr>) -> ToolReply {
        match r {
            Ok(text) => ToolReply {
                text,
                is_error: false,
                structured: None,
            },
            Err(ToolErr::Unknown) => ToolReply {
                text: i18n::t!("engine.err.unknownTool"),
                is_error: true,
                structured: None,
            },
            Err(err) => {
                let a = agent_error(&err);
                let mut ev = a.event.clone();
                ev.tool = name.to_string();
                if ev.status.is_empty() {
                    ev.status = "error".into();
                }
                self.audit(ev);
                if a.code.is_empty() {
                    return ToolReply {
                        text: self.scrub.scrub_string(&a.message),
                        is_error: true,
                        structured: None,
                    };
                }
                // a failure that has a code is answered as a structure; the strings in it are scrubbed like
                // any other text for the agent
                let mut v = a.to_json();
                scrub_value(&self.scrub, &mut v);
                ToolReply {
                    text: v.to_string(),
                    is_error: true,
                    structured: Some(v),
                }
            }
        }
    }
}

/// Scrubs every string value of a JSON tree (the keys stay: a short value must not rewrite a key).
fn scrub_value(scrub: &Scrubber, v: &mut serde_json::Value) {
    match v {
        serde_json::Value::String(s) => *s = scrub.scrub_string(s),
        serde_json::Value::Array(a) => a.iter_mut().for_each(|x| scrub_value(scrub, x)),
        serde_json::Value::Object(o) => o.values_mut().for_each(|x| scrub_value(scrub, x)),
        _ => {}
    }
}

/// The answer of a tool call.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolReply {
    /// The text for the agent.
    pub text: String,
    /// The call failed.
    pub is_error: bool,
    /// The failure as a structure (`{"error": {"code", "message", "hint", ...}}`), when it has a code.
    pub structured: Option<serde_json::Value>,
}

// ---------- errors ----------

/// A failed tool call. The text for the agent is built by [`agent_error`] from the class, the place in the
/// arguments and, for a lookup failure, the names the source gave: never a value.
#[derive(Debug)]
pub enum ToolErr {
    /// A placeholder could not be resolved.
    Placeholder {
        /// Class of the failure.
        kind: ErrorKind,
        /// Place in the arguments (`headers.Authorization`).
        where_: String,
        /// The reference as the agent wrote it.
        reference: Ref,
        /// What the source knows that helps the agent (names, ids, field names, addresses).
        detail: Option<Box<LookupDetail>>,
    },
    /// The address of the call is not one of the item's URIs.
    HostNotAllowed {
        /// The item as the agent wrote it.
        item: String,
        /// The address that was refused, `scheme://host[:port]`.
        host: String,
        /// The origins of the item's URIs (empty: the item has none).
        hosts: Vec<String>,
        /// The item as the vault names it, when the source said.
        found: Option<Box<Candidate>>,
    },
    /// Policy or the user refused: `user`, `unavailable`, `headless` or `no_answer`.
    Denied(&'static str),
    /// A ready message for the agent.
    Msg {
        /// The text for the agent, in the language of the broker.
        text: String,
        /// The English text for the audit record.
        audit: String,
    },
    /// The call was cancelled.
    Canceled,
    /// No such tool.
    Unknown,
}

impl ToolErr {
    /// For a refusal by policy or by the user: the reason that the audit record of the call names (`host`,
    /// `user`, ...).
    #[must_use]
    pub fn denied_reason(&self) -> Option<&'static str> {
        match self {
            ToolErr::Denied(r) => Some(r),
            ToolErr::HostNotAllowed { .. } => Some("host"),
            _ => None,
        }
    }

    /// The stable code of the failure, as the agent gets it; empty for a failure that has none.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            ToolErr::Placeholder { kind, .. } => match kind {
                ErrorKind::Denied => "denied",
                ErrorKind::ApprovalTimeout => "approval_timeout",
                other => other.as_str(),
            },
            ToolErr::HostNotAllowed { .. } => ErrorKind::HostDenied.as_str(),
            ToolErr::Denied(reason) => match *reason {
                "host" => ErrorKind::HostDenied.as_str(),
                "unavailable" => "approval_unavailable",
                "headless" => ErrorKind::ApprovalHeadless.as_str(),
                "no_answer" => ErrorKind::ApprovalTimeout.as_str(),
                _ => "denied",
            },
            ToolErr::Msg { .. } | ToolErr::Canceled | ToolErr::Unknown => "",
        }
    }
}

/// An agent-facing failure with a translated text. The audit record gets the English text, so the audit trail does
/// not depend on the language of the broker.
macro_rules! fail {
    ($key:expr $(, $name:ident = $val:expr)* $(,)?) => {
        $crate::engine::ToolErr::Msg {
            text: i18n::t!($key $(, $name = $val)*),
            audit: i18n::tl!(i18n::Lang::En, $key $(, $name = $val)*),
        }
    };
}
pub(crate) use fail;

/// What the agent is told about a failure: a stable code, what happened, and what to do about it.
#[derive(Debug)]
pub struct AgentError {
    /// Stable code (`item_not_found`, `field_not_found`, `item_ambiguous`, `host_not_allowed`, `vault_locked`,
    /// ...); empty for a failure that has none.
    pub code: &'static str,
    /// What happened, in the language of the broker.
    pub message: String,
    /// What to do about it (names, ids, the form to write), in the language of the broker; may be empty.
    pub hint: String,
    /// Where in the arguments the placeholder is (`headers.Authorization`).
    pub at: String,
    /// The reference as the agent wrote it.
    pub reference: String,
    /// The explanation the source gave (candidates, fields, addresses).
    pub detail: LookupDetail,
    /// The audit record of the failure (the hint in it is English).
    pub event: Event,
}

impl AgentError {
    /// The message and the hint as one text.
    #[must_use]
    pub fn text(&self) -> String {
        if self.hint.is_empty() {
            self.message.clone()
        } else {
            format!("{} {}", self.message, self.hint)
        }
    }

    /// The structured form of the error: `{"error": {"code", "message", "hint", ...}}`. It is the text of the
    /// tool result and the `structuredContent` of the MCP answer, so that an agent can act on the code and the
    /// lists instead of parsing a sentence.
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        let mut e = serde_json::Map::new();
        e.insert("code".into(), self.code.into());
        e.insert("message".into(), self.message.clone().into());
        if !self.hint.is_empty() {
            e.insert("hint".into(), self.hint.clone().into());
        }
        if !self.at.is_empty() {
            e.insert("at".into(), self.at.clone().into());
        }
        if !self.reference.is_empty() {
            e.insert("reference".into(), self.reference.clone().into());
        }
        let d = &self.detail;
        if let Some(item) = &d.item {
            e.insert("item".into(), serde_json::json!(item));
        }
        if !d.candidates.is_empty() {
            let key = if self.code == ErrorKind::ItemAmbiguous.as_str() {
                "candidates"
            } else {
                "closest"
            };
            e.insert(key.into(), serde_json::json!(d.candidates));
        }
        if !d.fields.is_empty() {
            e.insert("available_fields".into(), serde_json::json!(d.fields));
        }
        if !d.hosts.is_empty() {
            e.insert("allowed_addresses".into(), serde_json::json!(d.hosts));
        }
        serde_json::json!({ "error": e })
    }
}

/// A name as the hint shows it: control characters as spaces, at most 80 characters (the text of the hint is read
/// like an instruction by the agent; the full name is in the structured `closest` / `candidates`).
fn shown_name(name: &str) -> String {
    let flat: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if flat.chars().count() > 80 {
        let head: String = flat.chars().take(80).collect();
        format!("{head}\u{2026}")
    } else {
        flat
    }
}

/// `“name” (id, folder)` for each candidate.
fn candidate_list(c: &[Candidate]) -> String {
    c.iter()
        .map(|c| {
            let place: Vec<&str> = [c.org.as_deref(), c.folder.as_deref()]
                .into_iter()
                .flatten()
                .collect();
            let name = shown_name(&c.name);
            if place.is_empty() {
                format!("\u{201C}{name}\u{201D} ({})", c.id)
            } else {
                format!("\u{201C}{name}\u{201D} ({}, {})", c.id, place.join(" / "))
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// What the placeholder of the first candidate looks like, as an example of the id form.
fn id_form_of(c: &[Candidate]) -> String {
    c.first().map_or_else(
        || crate::lookup::id_placeholder("<id>"),
        |c| crate::lookup::id_placeholder(&c.id),
    )
}

/// The message and the hint of a lookup failure in a language.
fn lookup_texts(
    lang: i18n::Lang,
    kind: ErrorKind,
    item: &str,
    field: &str,
    d: &LookupDetail,
) -> (String, String) {
    let nothing = i18n::tl!(lang, "engine.nothingSent");
    let shown = d.item.as_ref().map_or(item, |c| c.name.as_str());
    match kind {
        ErrorKind::ItemNotFound => {
            let message = if d.unknown_id {
                i18n::tl!(
                    lang,
                    "engine.lookup.idNotFound",
                    item = item,
                    nothing = nothing
                )
            } else if d.shortened_id {
                i18n::tl!(
                    lang,
                    "engine.lookup.itemNotFoundShortId",
                    item = item,
                    nothing = nothing
                )
            } else {
                i18n::tl!(
                    lang,
                    "engine.lookup.itemNotFound",
                    item = item,
                    nothing = nothing
                )
            };
            let hint = match (d.shortened_id, d.unknown_id, d.candidates.len()) {
                (true, _, 0) => i18n::tl!(lang, "engine.hint.shortIdNone"),
                (true, _, 1) => i18n::tl!(
                    lang,
                    "engine.hint.shortIdOne",
                    list = candidate_list(&d.candidates),
                    form = id_form_of(&d.candidates)
                ),
                (true, _, _) => i18n::tl!(
                    lang,
                    "engine.hint.shortIdMany",
                    list = candidate_list(&d.candidates),
                    form = id_form_of(&d.candidates)
                ),
                (false, true, _) => i18n::tl!(lang, "engine.hint.idUnknown"),
                (false, false, 0) => i18n::tl!(lang, "engine.hint.itemNotFoundNone"),
                (false, false, _) => i18n::tl!(
                    lang,
                    "engine.hint.itemNotFoundNear",
                    list = candidate_list(&d.candidates),
                    form = id_form_of(&d.candidates)
                ),
            };
            (message, hint)
        }
        ErrorKind::FieldNotFound => (
            i18n::tl!(
                lang,
                "engine.lookup.fieldNotFound",
                item = shown,
                field = field,
                nothing = nothing
            ),
            if d.fields.is_empty() {
                i18n::tl!(lang, "engine.hint.fieldNotFoundNone")
            } else {
                i18n::tl!(
                    lang,
                    "engine.hint.fieldNotFound",
                    fields = d.fields.join(", ")
                )
            },
        ),
        ErrorKind::FieldEmpty => (
            i18n::tl!(
                lang,
                "engine.lookup.fieldEmpty",
                item = shown,
                field = field,
                nothing = nothing
            ),
            if d.fields.is_empty() {
                i18n::tl!(lang, "engine.hint.fieldEmpty")
            } else {
                i18n::tl!(
                    lang,
                    "engine.hint.fieldEmptyOthers",
                    fields = d.fields.join(", ")
                )
            },
        ),
        ErrorKind::ItemAmbiguous => (
            i18n::tl!(
                lang,
                "engine.lookup.itemAmbiguous",
                item = item,
                count = d.candidates.len(),
                nothing = nothing
            ),
            i18n::tl!(
                lang,
                "engine.hint.itemAmbiguous",
                list = candidate_list(&d.candidates),
                form = id_form_of(&d.candidates)
            ),
        ),
        ErrorKind::FieldAmbiguous => (
            i18n::tl!(
                lang,
                "engine.lookup.fieldAmbiguous",
                item = shown,
                field = field,
                nothing = nothing
            ),
            i18n::tl!(lang, "engine.hint.fieldAmbiguous"),
        ),
        ErrorKind::Locked => (
            i18n::tl!(lang, "engine.lookup.vaultLocked", nothing = nothing),
            i18n::tl!(lang, "engine.hint.vaultLocked"),
        ),
        ErrorKind::LockedHeadless => (
            i18n::tl!(lang, "engine.secret.lockedHeadless", nothing = nothing),
            String::new(),
        ),
        ErrorKind::NotLoggedIn => (
            i18n::tl!(lang, "engine.secret.notLoggedIn", nothing = nothing),
            String::new(),
        ),
        ErrorKind::Unavailable => (
            i18n::tl!(lang, "engine.secret.sourceDown", nothing = nothing),
            String::new(),
        ),
        ErrorKind::BadResponse => (
            i18n::tl!(lang, "engine.secret.badResponse", nothing = nothing),
            String::new(),
        ),
        // the refusals that come from a question to the user are texts of their own (`denied_texts`)
        ErrorKind::Denied
        | ErrorKind::ApprovalTimeout
        | ErrorKind::ApprovalHeadless
        | ErrorKind::HostDenied => (String::new(), String::new()),
    }
}

fn host_texts(lang: i18n::Lang, item: &str, host: &str, hosts: &[String]) -> (String, String) {
    let nothing = i18n::tl!(lang, "engine.nothingSent");
    let message = i18n::tl!(
        lang,
        "engine.lookup.hostNotAllowed",
        item = item,
        host = host,
        nothing = nothing
    );
    let hint = if hosts.is_empty() {
        i18n::tl!(lang, "engine.hint.hostNotAllowedNoUri", host = host)
    } else {
        i18n::tl!(lang, "engine.hint.hostNotAllowed", hosts = hosts.join(", "))
    };
    (message, hint)
}

fn denied_text(lang: i18n::Lang, reason: &str) -> String {
    let nothing = i18n::tl!(lang, "engine.nothingSent");
    match reason {
        "unavailable" => i18n::tl!(lang, "engine.denied.unavailable", nothing = nothing),
        "headless" => i18n::tl!(lang, "engine.denied.headless", nothing = nothing),
        "no_answer" => i18n::tl!(lang, "engine.denied.noAnswer", nothing = nothing),
        _ => i18n::tl!(lang, "engine.denied.user", nothing = nothing),
    }
}

/// The names that go into the audit record next to the code.
fn options_of(d: &LookupDetail) -> Vec<String> {
    if !d.candidates.is_empty() {
        d.candidates.iter().map(|c| c.name.clone()).collect()
    } else if !d.fields.is_empty() {
        d.fields.clone()
    } else {
        d.hosts.clone()
    }
}

/// What the agent is told about a failure, and the audit record of it.
#[must_use]
pub fn agent_error(err: &ToolErr) -> AgentError {
    let lang = i18n::language();
    let code = err.code();
    match err {
        ToolErr::Placeholder {
            kind: ErrorKind::HostDenied,
            reference,
            detail,
            ..
        } => {
            // the call builds `HostNotAllowed` with the address (`Lease::source_err`); this is a direct construction
            let d = detail.as_deref().cloned().unwrap_or_default();
            agent_error(&ToolErr::HostNotAllowed {
                item: reference.item.clone(),
                host: String::new(),
                hosts: d.hosts.clone(),
                found: d.item.map(Box::new),
            })
        }
        ToolErr::Placeholder {
            kind:
                kind @ (ErrorKind::Denied | ErrorKind::ApprovalTimeout | ErrorKind::ApprovalHeadless),
            ..
        } => {
            let reason = match kind {
                ErrorKind::Denied => "user",
                ErrorKind::ApprovalTimeout => "no_answer",
                _ => "headless",
            };
            agent_error(&ToolErr::Denied(reason))
        }
        ToolErr::Placeholder {
            kind,
            where_,
            reference,
            detail,
        } => {
            let d = detail.as_deref().cloned().unwrap_or_default();
            let item = reference.item.as_str();
            let (message, hint) = lookup_texts(lang, *kind, item, &reference.field, &d);
            let (_, hint_en) = lookup_texts(i18n::Lang::En, *kind, item, &reference.field, &d);
            let label = if item.is_empty() {
                String::new()
            } else {
                reference.to_string()
            };
            let ev = Event {
                status: "error".into(),
                error: format!("secret {}", kind.as_str()),
                code: code.into(),
                hint: hint_en,
                options: options_of(&d),
                at: where_.clone(),
                reference: label.clone(),
                ..Event::default()
            };
            AgentError {
                code,
                message,
                hint,
                at: where_.clone(),
                reference: label,
                detail: d,
                event: ev,
            }
        }
        ToolErr::HostNotAllowed {
            item,
            host,
            hosts,
            found,
        } => {
            let shown = found.as_deref().map_or(item.as_str(), |c| c.name.as_str());
            let (message, hint) = host_texts(lang, shown, host, hosts);
            let (_, hint_en) = host_texts(i18n::Lang::En, shown, host, hosts);
            let d = LookupDetail {
                item: found.as_deref().cloned(),
                hosts: hosts.clone(),
                ..LookupDetail::default()
            };
            let ev = Event {
                status: "denied".into(),
                decision: "deny".into(),
                error: "denied host".into(),
                code: code.into(),
                hint: hint_en,
                options: hosts.clone(),
                reference: item.clone(),
                ..Event::default()
            };
            AgentError {
                code,
                message,
                hint,
                at: String::new(),
                reference: item.clone(),
                detail: d,
                event: ev,
            }
        }
        ToolErr::Denied(reason) => {
            let reason = *reason;
            let ev = Event {
                status: "denied".into(),
                decision: "deny".into(),
                error: format!("denied {reason}"),
                code: code.into(),
                ..Event::default()
            };
            AgentError {
                code,
                message: denied_text(lang, reason),
                hint: String::new(),
                at: String::new(),
                reference: String::new(),
                detail: LookupDetail::default(),
                event: ev,
            }
        }
        ToolErr::Msg { text, audit } => AgentError {
            code: "",
            message: text.clone(),
            hint: String::new(),
            at: String::new(),
            reference: String::new(),
            detail: LookupDetail::default(),
            event: Event {
                status: "error".into(),
                error: audit.clone(),
                ..Event::default()
            },
        },
        ToolErr::Canceled => AgentError {
            code: "",
            message: i18n::t!("engine.err.canceled"),
            hint: String::new(),
            at: String::new(),
            reference: String::new(),
            detail: LookupDetail::default(),
            event: Event {
                status: "error".into(),
                error: "canceled".into(),
                ..Event::default()
            },
        },
        ToolErr::Unknown => AgentError {
            code: "",
            message: i18n::t!("engine.err.unknownTool"),
            hint: String::new(),
            at: String::new(),
            reference: String::new(),
            detail: LookupDetail::default(),
            event: Event {
                status: "error".into(),
                error: "unknown tool".into(),
                ..Event::default()
            },
        },
    }
}

/// Text for the agent and the audit record of a failure, as one plain sentence (the wrap shell puts it into
/// its own reply).
#[must_use]
pub fn agent_message(err: &ToolErr) -> (String, Event) {
    let a = agent_error(err);
    (a.text(), a.event)
}

// ---------- lease: values resolved for one call ----------

/// How a placeholder is rendered into text.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RenderMode {
    /// As is.
    Raw,
    /// Encoded as a URL component.
    Url,
}

/// Values resolved for one call. They are wiped when the lease is dropped, also when the call is cancelled.
pub(crate) struct Lease<'a> {
    e: &'a Engine,
    cache: HashMap<Ref, Secret>,
    order: Vec<Ref>,
    uris: HashMap<String, Vec<String>>,
    /// Records named by `destination_item`: their URIs admit the address of the call, no value was taken.
    dest: Vec<String>,
    ctx: CallContext,
}

impl Lease<'_> {
    /// What the resolver is told about this call.
    pub(crate) fn context(&self) -> &CallContext {
        &self.ctx
    }

    /// Tells the resolver what the values of this call are for (call before the first resolve).
    pub(crate) fn set_context(&mut self, action: &str, host: &str, scope_name: &str) {
        self.ctx.action = action.to_string();
        self.ctx.host = host.to_string();
        self.ctx.scope_name = scope_name.to_string();
    }

    /// Sets the scheme of the request address (the host binding compares it).
    pub(crate) fn set_scheme(&mut self, scheme: &str) {
        self.ctx.details.scheme = scheme.to_string();
    }

    /// Tells the resolver and the approval card what the call does (call before the first resolve).
    pub(crate) fn set_details(&mut self, d: CallDetails) {
        self.ctx.details = d;
    }

    /// A URI of a record used in this call names exactly this endpoint: a loopback or private destination is
    /// allowed then.
    pub(crate) fn endpoint_named_by_record(&self, scheme: &str, host: &str) -> bool {
        self.uris
            .values()
            .any(|u| uri_names_endpoint(u, scheme, host))
    }

    /// The record named by `destination_item` (empty when none).
    pub(crate) fn destination_item(&self) -> String {
        self.dest.first().cloned().unwrap_or_default()
    }

    /// The call names a record by `destination_item`.
    pub(crate) fn has_destination(&self) -> bool {
        !self.dest.is_empty()
    }

    /// Whether the URIs of the `destination_item` record admit this origin (`false` without such a record).
    pub(crate) fn destination_admits(&self, scheme: &str, host: &str) -> bool {
        self.dest.iter().any(|d| {
            self.uris
                .get(d)
                .is_some_and(|u| uri_binding_matches(u, scheme, host))
        })
    }

    /// Fills the fields of an audit record that tell how the address of the call was admitted.
    pub(crate) fn tag(&self, ev: &mut Event) {
        ev.placeholders = self.used();
        if self.has_destination() {
            ev.destination_item = self.destination_item();
            if self.order.is_empty() {
                ev.note = "destination_item, no secret substituted".to_string();
            } else {
                ev.note = "destination_item".to_string();
            }
        }
    }

    /// Asks the source for the URIs of `item` (no value): they become the authority for the address of this
    /// call. Call after `set_context`.
    pub(crate) async fn resolve_destination(&mut self, item: &str) -> Result<(), ToolErr> {
        let r = Ref::new(item, "uri");
        let Some(res) = &self.e.resolver else {
            return Err(self.source_err(
                SecretError::new(ErrorKind::Unavailable),
                &r,
                "destination_item",
            ));
        };
        let uris = res
            .destination_uris(item, &self.ctx)
            .await
            .map_err(|e| self.source_err(e, &r, "destination_item"))?;
        if uris.iter().all(|u| u.trim().is_empty()) {
            return Err(fail!("engine.http.destinationNoUri"));
        }
        self.uris.entry(item.to_string()).or_default().extend(uris);
        if !self.dest.iter().any(|d| d == item) {
            self.dest.push(item.to_string());
        }
        Ok(())
    }

    /// `record:field` of every value used, in order of first use.
    pub(crate) fn used(&self) -> Vec<String> {
        self.order.iter().map(ToString::to_string).collect()
    }

    fn items(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for r in &self.order {
            if !out.contains(&r.item) {
                out.push(r.item.clone());
            }
        }
        for d in &self.dest {
            if !out.contains(d) {
                out.push(d.clone());
            }
        }
        out
    }

    fn fields_of(&self, item: &str) -> Vec<String> {
        self.order
            .iter()
            .filter(|r| r.item == item)
            .map(|r| r.field.clone())
            .collect()
    }

    /// The label of the value resolved last (for derived header values).
    pub(crate) fn last_label(&self) -> String {
        self.order
            .last()
            .map_or_else(|| "header".to_string(), ToString::to_string)
    }

    /// The failure of the source for a reference, as the error of the call. A refusal of the address carries the
    /// address of this call.
    fn source_err(&self, e: SecretError, r: &Ref, where_: &str) -> ToolErr {
        let detail = e.detail.map(|d| *d);
        if e.kind == ErrorKind::HostDenied {
            let scheme = if self.ctx.details.scheme.is_empty() {
                "https"
            } else {
                self.ctx.details.scheme.as_str()
            };
            let d = detail.unwrap_or_default();
            return ToolErr::HostNotAllowed {
                item: r.item.clone(),
                host: format!("{scheme}://{}", self.ctx.host),
                hosts: d.hosts,
                found: d.item.map(Box::new),
            };
        }
        ToolErr::Placeholder {
            kind: e.kind,
            where_: where_.to_string(),
            reference: r.clone(),
            detail: detail.map(Box::new),
        }
    }

    pub(crate) async fn resolve(&mut self, r: &Ref, where_: &str) -> Result<(), ToolErr> {
        if self.cache.contains_key(r) {
            return Ok(());
        }
        let Some(res) = &self.e.resolver else {
            return Err(self.source_err(SecretError::new(ErrorKind::Unavailable), r, where_));
        };
        let s = res
            .resolve_in(r, &self.ctx)
            .await
            .map_err(|e| self.source_err(e, r, where_))?;
        if s.value.is_empty() {
            return Err(self.source_err(SecretError::new(ErrorKind::FieldEmpty), r, where_));
        }
        let field_lc = r.field.trim().to_lowercase();
        let plain = self
            .e
            .plain_fields
            .iter()
            .any(|p| p.trim().to_lowercase() == field_lc);
        if !plain {
            self.e.scrub.add(s.value.expose(), &r.to_string());
        }
        self.uris
            .entry(r.item.clone())
            .or_default()
            .extend(s.uris.iter().cloned());
        self.order.push(r.clone());
        self.cache.insert(r.clone(), s);
        Ok(())
    }

    /// A value resolved earlier in this lease.
    pub(crate) fn value(&self, r: &Ref) -> Option<&Secret> {
        self.cache.get(r)
    }

    /// Resolves every placeholder of `t`, in order.
    pub(crate) async fn prefetch(&mut self, t: &str, where_: &str) -> Result<(), ToolErr> {
        for p in parse_placeholders(t) {
            self.resolve(&p.reference, where_).await?;
        }
        Ok(())
    }

    /// Substitutes placeholders (already resolved by `prefetch`).
    fn render_sync(&self, t: &str, mode: RenderMode) -> Zeroizing<Vec<u8>> {
        let phs = parse_placeholders(t);
        let mut out = Zeroizing::new(Vec::with_capacity(t.len() + 32));
        let mut last = 0;
        for p in phs {
            out.extend_from_slice(&t.as_bytes()[last..p.start]);
            if let Some(s) = self.cache.get(&p.reference) {
                match mode {
                    RenderMode::Url => {
                        let text = String::from_utf8_lossy(s.value.expose());
                        let enc = Zeroizing::new(pct_encode(&text, is_unreserved_component, true));
                        out.extend_from_slice(enc.as_bytes());
                    }
                    RenderMode::Raw => out.extend_from_slice(s.value.expose()),
                }
            }
            last = p.end;
        }
        out.extend_from_slice(&t.as_bytes()[last..]);
        out
    }

    /// Resolves and substitutes; the result is a buffer that is wiped on drop.
    pub(crate) async fn render_bytes(
        &mut self,
        t: &str,
        mode: RenderMode,
        where_: &str,
    ) -> Result<Zeroizing<Vec<u8>>, ToolErr> {
        self.prefetch(t, where_).await?;
        Ok(self.render_sync(t, mode))
    }

    /// String form of [`Lease::render_bytes`].
    pub(crate) async fn render(
        &mut self,
        t: &str,
        mode: RenderMode,
        where_: &str,
    ) -> Result<Zeroizing<String>, ToolErr> {
        if !has_placeholder(t) {
            return Ok(Zeroizing::new(t.to_string()));
        }
        let b = self.render_bytes(t, mode, where_).await?;
        Ok(Zeroizing::new(String::from_utf8_lossy(&b).into_owned()))
    }

    /// Substitutes into every string of a JSON tree (keys stay). The caller wipes the result.
    pub(crate) async fn render_json(&mut self, v: &Json, where_: &str) -> Result<Json, ToolErr> {
        let mut texts: Vec<(String, String)> = Vec::new();
        visit_strings(v, where_, &mut |s, w| {
            if has_placeholder(s) {
                texts.push((s.to_string(), w.to_string()));
            }
        });
        for (s, w) in &texts {
            self.prefetch(s, w).await?;
        }
        let mut out = v.clone();
        let _ = map_strings::<()>(&mut out, where_, &mut |s, _| {
            Ok(if has_placeholder(s) {
                String::from_utf8_lossy(&self.render_sync(s, RenderMode::Raw)).into_owned()
            } else {
                s.to_string()
            })
        });
        Ok(out)
    }

    /// Adds a derived value (a whole header, the base64 of a pair) to the scrubber.
    pub(crate) fn track(&self, derived: &str, label: &str) {
        self.e.scrub.add(derived.as_bytes(), label);
    }

    // ---------- policy: host binding and approvals ----------

    /// Checks that the values used may be applied in this action; called before any side effect. `host` is
    /// set for `http_request`, `scope_name` for the wrap shell. Returns the audit note.
    pub(crate) async fn authorize(
        &self,
        action: &str,
        host: &str,
        scope_name: &str,
    ) -> Result<String, ToolErr> {
        let e = self.e;
        let st = e.settings.settings();
        let scheme = if self.ctx.details.scheme.is_empty() {
            "https"
        } else {
            self.ctx.details.scheme.as_str()
        };
        let always_ok = crate::types::always_allowed(action);
        let mut note = String::new();
        let mut set_note = |n: &str| {
            if note.is_empty() {
                note = n.to_string();
            }
        };
        for item in self.items() {
            let scope = match action {
                ACTION_HTTP => format!("http:{}", host.to_lowercase()),
                ACTION_MCP => format!("mcp:{scope_name}"),
                _ => action.to_string(),
            };
            let uris = self.uris.get(&item).map_or(&[][..], Vec::as_slice);
            // a record named by `destination_item` is the authority for the address and nothing else: the URIs
            // must admit it whatever the binding setting says (there is no value to hold back and ask about, the
            // address is all it gives); then the rules are those of a placeholder of the record
            if action == ACTION_HTTP && self.dest.contains(&item) {
                if !uri_binding_matches(uris, scheme, host) {
                    return Err(host_refused(&item, scheme, host, uris));
                }
                if st.bind_host || st.allow_all {
                    set_note("uri_match");
                    continue;
                }
            }
            // unattended mode keeps the binding a hard check even when the person turned it off: nobody is there to
            // look at a host that the record does not list
            if action == ACTION_HTTP && (st.bind_host || st.allow_all) && !uris.is_empty() {
                if uri_binding_matches(uris, scheme, host) {
                    set_note("uri_match");
                    continue;
                }
                return Err(host_refused(&item, scheme, host, uris));
            }
            if st.allow_all {
                set_note("allowed_auto");
                continue;
            }
            if !st.ask_on_first_use {
                set_note("ask_off");
                continue;
            }
            let client = e.client();
            // an item named only by `destination_item` is never remembered (see the gate)
            let may_remember = always_ok && !self.fields_of(&item).is_empty();
            let stored = || {
                may_remember
                    && e.decisions.get(&client, &item, &scope) == Some(Decision::AllowAlways)
            };
            if stored() {
                set_note("allow_always_stored");
                continue;
            }
            let mu = e.lock_for(format!("{client}\0{item}\0{scope}"));
            let guard = mu.lock().await;
            if stored() {
                drop(guard);
                set_note("allow_always_stored");
                continue;
            }
            let req = ApprovalRequest {
                client: client.clone(),
                item: item.clone(),
                fields: self.fields_of(&item),
                host: host.to_string(),
                action: action.to_string(),
                scope: scope.clone(),
                details: self.ctx.details.clone(),
                host_mismatch: action == ACTION_HTTP && uri_binding_mismatch(uris, scheme, host),
                record_hosts: uri_hosts(uris),
            };
            let (mut answer, no_answer) = e.ask(&req).await;
            if answer == Some(Decision::AllowAlways) {
                if may_remember {
                    e.decisions
                        .put(&client, &item, &scope, Decision::AllowAlways);
                } else {
                    // "always" is not offered for exec, write_file and wrapped MCP tools
                    answer = Some(Decision::AllowOnce);
                }
            }
            drop(guard);
            match answer {
                None => {
                    return Err(ToolErr::Denied(if no_answer {
                        "no_answer"
                    } else {
                        "unavailable"
                    }));
                }
                Some(Decision::Deny) => return Err(ToolErr::Denied("user")),
                Some(d) => set_note(d.as_str()),
            }
        }
        Ok(if note.is_empty() {
            "no_secrets".to_string()
        } else {
            note
        })
    }
}

/// The address of the call is not one of the URIs of the item.
fn host_refused(item: &str, scheme: &str, host: &str, uris: &[String]) -> ToolErr {
    ToolErr::HostNotAllowed {
        item: item.to_string(),
        host: format!("{scheme}://{host}"),
        hosts: uri_origins(uris),
        found: None,
    }
}

impl Engine {
    /// Asks the user; `None` for an error or timeout (both count as a refusal). The flag tells that the user
    /// was asked and did not answer in time.
    async fn ask(&self, req: &ApprovalRequest) -> (Option<Decision>, bool) {
        let Some(approver) = rd(&self.approver).clone() else {
            return (None, false);
        };
        let timeout = *rd(&self.approval_timeout);
        match tokio::time::timeout(timeout, approver.approve(req)).await {
            Ok(Ok(d)) => (Some(d), false),
            Ok(Err(e)) => (None, e.no_answer),
            Err(_) => (None, false),
        }
    }
}

// ---------- helpers for the tools ----------

/// Decodes tool arguments: a JSON object (`null` and empty input count as `{}`).
pub(crate) fn decode_args(raw: &[u8]) -> Result<Json, ToolErr> {
    if raw.iter().all(u8::is_ascii_whitespace) {
        return Ok(Json::Obj(Vec::new()));
    }
    match Json::parse(raw) {
        Some(Json::Null) => Ok(Json::Obj(Vec::new())),
        Some(v @ Json::Obj(_)) => Ok(v),
        _ => Err(fail!("engine.err.argsNotObject")),
    }
}

/// Clamps a numeric argument: absent, non-integer or non-positive gives `def`; above `max` gives `max`.
pub(crate) fn clamp_int(v: Option<&Json>, def: u64, max: u64) -> u64 {
    let n: i64 = match v {
        Some(Json::Num(s)) => match s.parse() {
            Ok(n) => n,
            Err(_) => return def,
        },
        _ => return def,
    };
    match u64::try_from(n) {
        Ok(0) | Err(_) => def,
        Ok(n) => n.min(max),
    }
}

/// The text form of a loosely typed argument: strings as is, numbers by literal, booleans, `null` as empty.
pub(crate) fn str_of(v: &Json) -> String {
    match v {
        Json::Null => String::new(),
        Json::Str(s) | Json::Num(s) => s.clone(),
        Json::Bool(b) => b.to_string(),
        other => String::from_utf8_lossy(&other.to_vec()).into_owned(),
    }
}

/// Cuts a string to at most `n` bytes at a character boundary.
pub(crate) fn cut_utf8(s: &str, n: usize) -> (String, bool) {
    if s.len() <= n {
        return (s.to_string(), false);
    }
    let mut n = n;
    while n > 0 && !s.is_char_boundary(n) {
        n -= 1;
    }
    (s[..n].to_string(), true)
}

/// Pretty JSON with one-space indent, like Go's `SetIndent("", " ")`.
pub(crate) fn marshal_indent<T: serde::Serialize>(v: &T) -> String {
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    if v.serialize(&mut ser).is_err() {
        return "{}".to_string();
    }
    String::from_utf8_lossy(&buf).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp() {
        let n = |s: &str| Json::Num(s.into());
        assert_eq!(clamp_int(Some(&n("700")), 30000, 120_000), 700);
        assert_eq!(clamp_int(Some(&n("999999")), 30000, 120_000), 120_000);
        assert_eq!(clamp_int(Some(&n("-1")), 30000, 120_000), 30000);
        assert_eq!(clamp_int(Some(&n("1.5")), 30000, 120_000), 30000);
        assert_eq!(clamp_int(None, 5, 10), 5);
    }

    #[test]
    fn cut() {
        assert_eq!(cut_utf8("aяb", 2), ("a".to_string(), true));
        assert_eq!(cut_utf8("aяb", 3), ("aя".to_string(), true));
        assert_eq!(cut_utf8("ab", 5), ("ab".to_string(), false));
    }

    #[test]
    fn the_audit_record_names_the_attempt_not_a_value() {
        let e = ToolErr::Placeholder {
            kind: ErrorKind::ItemNotFound,
            where_: "headers.Authorization".into(),
            reference: Ref::new("секретная-запись", "password"),
            detail: None,
        };
        let (_, ev) = agent_message(&e);
        assert_eq!(ev.reference, "секретная-запись:password");
        assert_eq!(ev.code, "item_not_found");
    }
}
