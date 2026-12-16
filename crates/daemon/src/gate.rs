//! The policy gate: a value leaves the daemon only for a (client, record, scope) the policy admits, and only after
//! the user said yes when the policy asks. The same rules as the engine's `authorize`, applied before the value
//! is handed over.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use engine::{
    ACTION_HTTP, ACTION_MCP, Candidate, Decision, DecisionStore, ErrorKind, ItemMeta, LookupDetail,
    always_allowed, uri_binding_matches, uri_binding_mismatch, uri_hosts, uri_origins,
};
use serde_json::json;
use vwclient::Secret;

use crate::allow_all::AllowAll;
use crate::approvals::{Answer, Approvals, AskRequest};
use crate::audit::AuditLog;
use crate::clock::Clock;
use crate::proto::WireDetails;
use crate::settings::{DecisionsFileStore, SettingsStore};
use crate::vault::{LookupFail, Vault, VaultError};
use crate::window::Window;

/// How long the permission of "allow once" stays valid for the remaining fields of the same call.
const GRANT_TTL: Duration = Duration::from_secs(600);

/// The scope of a decision, the same string the engine builds: `http:host`, `mcp:name`, or the action.
#[must_use]
pub fn scope_of(action: &str, host: &str, scope_name: &str) -> String {
    match action {
        ACTION_HTTP => format!("http:{}", host.to_lowercase()),
        ACTION_MCP => format!("mcp:{scope_name}"),
        other => other.to_string(),
    }
}

/// The connection a request comes from.
#[derive(Clone, Debug)]
pub struct ConnCtx {
    /// Connection id.
    pub id: u64,
    /// Agent found from the process tree (`None` when it is not a known one).
    pub agent: Option<String>,
    /// Process id of the client (`None` when the system does not tell).
    pub pid: Option<u32>,
}

/// A request for a value.
#[derive(Clone, Debug, Default)]
pub struct ResolveReq {
    /// Agent name the client reports (may be empty).
    pub client: String,
    /// Record name.
    pub item: String,
    /// Field.
    pub field: String,
    /// Call id of the engine.
    pub call_id: u64,
    /// Action.
    pub action: String,
    /// Request host.
    pub host: String,
    /// Wrapped MCP server name.
    pub scope_name: String,
    /// What the call does (shown in the approval card; the scheme goes into the host binding).
    pub details: WireDetails,
}

/// A request for the URIs of a record (`http_request` with `destination_item`): no value is asked for.
#[derive(Clone, Debug, Default)]
pub struct DestinationReq {
    /// Agent name the client reports (may be empty).
    pub client: String,
    /// Record name.
    pub item: String,
    /// Call id of the engine.
    pub call_id: u64,
    /// Request host.
    pub host: String,
    /// What the call does (the scheme goes into the host binding).
    pub details: WireDetails,
}

/// The URIs of a record that admit the address of a call.
pub struct DestinationOk {
    /// URIs of the record.
    pub uris: Vec<String>,
    /// What admitted the address: `uri_match`, `allow_always_stored`, `allow_once`, `allow_always`.
    pub note: &'static str,
}

/// A released value.
pub struct ResolveOk {
    /// The value.
    pub secret: Secret,
    /// URIs of the record.
    pub uris: Vec<String>,
    /// What admitted the release: `uri_match`, `ask_off`, `allowed_auto`, `allow_always_stored`, `allow_once`,
    /// `allow_always`.
    pub note: &'static str,
}

/// A direct approval question (the engine asks although the value was handed over earlier).
#[derive(Clone, Debug, Default)]
pub struct ApproveReq {
    /// Agent name.
    pub client: String,
    /// Record.
    pub item: String,
    /// Fields.
    pub fields: Vec<String>,
    /// Host.
    pub host: String,
    /// Action.
    pub action: String,
    /// Scope.
    pub scope: String,
    /// What the call does.
    pub details: WireDetails,
    /// `http_request`: the record has URIs and none admits the origin.
    pub host_mismatch: bool,
    /// Host names of the record's URIs (up to three).
    pub record_hosts: Vec<String>,
}

/// Why the gate refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateError {
    /// The vault is locked.
    Locked,
    /// No such record or field.
    NotFound,
    /// Ambiguous record or field.
    Ambiguous,
    /// The server cannot be reached.
    Unavailable,
    /// A value could not be decrypted.
    BadResponse,
    /// The user refused.
    Denied,
    /// The host is not one of the record's hosts.
    HostDenied,
    /// Nobody answered.
    ApprovalTimeout,
    /// The vault is locked on a machine without a screen: the user has to run `vaultwarden-mcp-broker unlock`.
    LockedHeadless,
    /// A machine without a screen and nobody watches the queue: the user has to run `vaultwarden-mcp-broker watch`.
    NoViewer,
    /// Local failure.
    Internal,
}

impl From<&VaultError> for GateError {
    fn from(e: &VaultError) -> Self {
        match e {
            VaultError::Locked | VaultError::AuthFailed => GateError::Locked,
            VaultError::NotFound => GateError::NotFound,
            VaultError::Ambiguous => GateError::Ambiguous,
            VaultError::Unavailable => GateError::Unavailable,
            VaultError::BadResponse => GateError::BadResponse,
            _ => GateError::Internal,
        }
    }
}

/// A refusal of the gate with what helps the agent to do better: the exact reason where the class is not enough,
/// and the names the lookup found (the closest items, the items that share a name, the fields, the addresses).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateFail {
    /// The class (the code of the IPC answer).
    pub error: GateError,
    /// The exact reason (`item_not_found`, `field_not_found`, `field_empty`, `item_ambiguous`,
    /// `field_ambiguous`, `host_not_allowed`, `vault_locked`); `None` for the classes that need none.
    pub reason: Option<&'static str>,
    /// Names and ids that explain the refusal (never a value).
    pub detail: Option<Box<LookupDetail>>,
}

impl From<GateError> for GateFail {
    fn from(error: GateError) -> Self {
        let reason = match error {
            GateError::NotFound => Some(ErrorKind::ItemNotFound.as_str()),
            GateError::Ambiguous => Some(ErrorKind::ItemAmbiguous.as_str()),
            GateError::HostDenied => Some(ErrorKind::HostDenied.as_str()),
            GateError::Locked => Some(ErrorKind::Locked.as_str()),
            _ => None,
        };
        GateFail {
            error,
            reason,
            detail: None,
        }
    }
}

impl From<LookupFail> for GateFail {
    fn from(f: LookupFail) -> Self {
        let mut g = GateFail::from(GateError::from(&f.error));
        if let Some(k) = f.reason {
            g.reason = Some(k.as_str());
        }
        g.detail = f.detail.filter(|d| !d.is_empty());
        g
    }
}

impl GateFail {
    /// The address of the call is not one of the item's URIs; the answer names the item and the addresses it
    /// allows.
    fn host_denied(item: &vwclient::ItemRef) -> Self {
        let mut g = GateFail::from(GateError::HostDenied);
        g.detail = Some(Box::new(LookupDetail {
            item: Some(Candidate {
                id: item.id.clone(),
                name: item.name.clone(),
                folder: None,
                org: None,
            }),
            hosts: uri_origins(&item.uris),
            ..LookupDetail::default()
        }));
        g
    }
}

/// A request for the items that match a query (`find_items`).
#[derive(Clone, Debug, Default)]
pub struct FindReq {
    /// Agent name the client reports (may be empty).
    pub client: String,
    /// Words to look for; empty lists the items.
    pub query: String,
    /// The most items to return.
    pub limit: usize,
}

/// What the gate asks the policy about.
fn details_scheme(d: &WireDetails) -> &str {
    if d.scheme.is_empty() {
        "https"
    } else {
        d.scheme.as_str()
    }
}

struct Question<'a> {
    client: &'a str,
    call: Option<u64>,
    item: &'a str,
    fields: &'a [String],
    host: &'a str,
    action: &'a str,
    scope: &'a str,
    details: &'a WireDetails,
    host_mismatch: bool,
    record_hosts: &'a [String],
    /// What the card calls the record: its name in the vault (the agent may have written an id or an inexact
    /// name). Empty: the reference as written. The decisions are kept under the reference.
    label: &'a str,
    /// The reference names the record exactly (its exact name or `id:<uuid>`): only then is an "always" decision
    /// kept or read; for a folded name the same text may mean another record later, so the answer counts as once.
    exact: bool,
}

/// The gate.
pub struct Gate {
    vault: Arc<Vault>,
    settings: Arc<SettingsStore>,
    decisions: Arc<DecisionsFileStore>,
    approvals: Arc<Approvals>,
    audit: Arc<AuditLog>,
    window: Arc<Window>,
    clock: Arc<dyn Clock>,
    allow_all: Arc<AllowAll>,
    grants: Mutex<HashMap<(u64, u64, String), SystemTime>>,
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl Gate {
    /// Builds the gate over the daemon's parts.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        vault: Arc<Vault>,
        settings: Arc<SettingsStore>,
        decisions: Arc<DecisionsFileStore>,
        approvals: Arc<Approvals>,
        audit: Arc<AuditLog>,
        window: Arc<Window>,
        clock: Arc<dyn Clock>,
        allow_all: Arc<AllowAll>,
    ) -> Self {
        Gate {
            vault,
            settings,
            decisions,
            approvals,
            audit,
            window,
            clock,
            allow_all,
            grants: Mutex::new(HashMap::new()),
            locks: Mutex::new(HashMap::new()),
        }
    }

    /// Forgets the grants of a closed connection.
    pub fn forget_connection(&self, conn: u64) {
        self.grants
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(c, _, _), _| *c != conn);
    }

    fn lock_for(&self, key: String) -> Arc<tokio::sync::Mutex<()>> {
        let mut m = self.locks.lock().unwrap_or_else(PoisonError::into_inner);
        if m.len() > 1024 {
            m.retain(|_, v| Arc::strong_count(v) > 1);
        }
        Arc::clone(m.entry(key).or_default())
    }

    async fn require_unlocked(&self) -> Result<(), GateError> {
        // a restore after a start is on its way: wait for it (bounded) instead of refusing a vault about to open
        self.vault.wait_for_call().await;
        if self.vault.is_unlocked() {
            Ok(())
        } else if self.window.unattended() && !self.window.is_open() {
            // the daemon shows nothing itself here (no screen, or another session than the user's) and no window
            // is open: the agent is told to ask the user to open it or to work in a terminal
            Err(GateError::LockedHeadless)
        } else {
            self.window.request_open("unlock");
            Err(GateError::Locked)
        }
    }

    /// The journal entry of a call that the unattended mode decided: who claimed it (the name the client gave, the
    /// agent found among its processes, its process id) and what it wanted. No values.
    #[allow(clippy::too_many_arguments)]
    fn audit_event(
        &self,
        conn: &ConnCtx,
        client: &str,
        action: &str,
        host: &str,
        item: &str,
        fields: &[String],
        decision: &str,
        status: &str,
    ) {
        let placeholders: Vec<String> = fields.iter().map(|f| format!("{item}:{f}")).collect();
        let mut ev = vec![
            ("client", json!(client)),
            ("agent", json!(conn.agent)),
            ("pid", json!(conn.pid)),
            ("action", json!(action)),
            ("host", json!(host)),
            ("placeholders", json!(placeholders)),
            ("decision", json!(decision)),
            ("status", json!(status)),
            ("auto", json!(true)),
        ];
        if status == "denied" {
            ev.push(("error", json!("denied host")));
        }
        self.audit.daemon_event("approval", &ev);
    }

    /// Asks the user unless the policy already decided. Returns the note for the audit.
    async fn admit(&self, conn: &ConnCtx, q: Question<'_>) -> Result<&'static str, GateError> {
        let Question {
            client,
            call,
            item,
            fields,
            host,
            action,
            scope,
            details,
            host_mismatch,
            record_hosts,
            label,
            exact,
        } = q;
        // unattended mode: nobody is asked. The host binding stays: a record that has URIs is not released to a host
        // that none of them admits (the same refusal as with the binding on, whatever its setting)
        if self.allow_all.is_on() {
            if host_mismatch {
                self.audit_event(conn, client, action, host, item, fields, "deny", "denied");
                return Err(GateError::HostDenied);
            }
            // the journal entry follows when the value is found (`resolve`) or the question is answered (`approve`)
            return Ok("allowed_auto");
        }
        if !self.settings.get().ask_on_first_use {
            return Ok("ask_off");
        }
        // "always" exists for an HTTP request to a host only; a stored decision for exec, write_file or a
        // wrapped MCP tool (left by an older version) is not honoured
        // a question with no field is a `destination_item` call (an address, no value): it is never remembered, so
        // an "always" answered for it cannot release a value of the same item to the same host
        let may_remember = always_allowed(action) && !fields.is_empty() && exact;
        let stored = || {
            may_remember && self.decisions.get(client, item, scope) == Some(Decision::AllowAlways)
        };
        if stored() {
            return Ok("allow_always_stored");
        }
        if let Some(call) = call
            && self
                .grants
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains_key(&(conn.id, call, item.to_string()))
        {
            return Ok("allow_once");
        }
        let mu = self.lock_for(format!("{client}\0{item}\0{scope}"));
        let _g = mu.lock().await;
        if stored() {
            return Ok("allow_always_stored");
        }
        let answer = self
            .approvals
            .ask(AskRequest {
                client: client.to_string(),
                agent: conn.agent.clone(),
                item: if label.is_empty() { item } else { label }.to_string(),
                fields: fields.to_vec(),
                host: host.to_string(),
                action: action.to_string(),
                scope: scope.to_string(),
                details: details.clone().bounded(),
                host_mismatch,
                record_hosts: record_hosts.to_vec(),
            })
            .await;
        match answer {
            Answer::Allow(Decision::AllowAlways) if may_remember => {
                self.decisions
                    .put(client, item, scope, Decision::AllowAlways);
                Ok("allow_always")
            }
            Answer::Allow(_) => {
                // also "always" answered for an action that has none: it counts as "once"
                if let Some(call) = call {
                    let now = self.clock.now();
                    let mut g = self.grants.lock().unwrap_or_else(PoisonError::into_inner);
                    g.retain(|_, t| now.duration_since(*t).unwrap_or_default() < GRANT_TTL);
                    g.insert((conn.id, call, item.to_string()), now);
                }
                Ok("allow_once")
            }
            Answer::Deny => Err(GateError::Denied),
            Answer::Timeout => Err(GateError::ApprovalTimeout),
            Answer::NoViewer => Err(GateError::NoViewer),
        }
    }

    /// Releases a value for a call, or refuses.
    ///
    /// # Errors
    /// See [`GateError`].
    pub async fn resolve(&self, conn: &ConnCtx, r: &ResolveReq) -> Result<ResolveOk, GateFail> {
        self.require_unlocked().await?;
        self.vault.touch();
        let (item, exact) = self.vault.lookup_how(&r.item).await?;
        // a field that the item does not have is refused before the user is asked about it
        self.vault.check_field(&item, &r.field)?;
        let client = if r.client.is_empty() {
            conn.agent.as_deref().unwrap_or("unknown")
        } else {
            r.client.as_str()
        };
        let st = self.settings.get();
        let scope = scope_of(&r.action, &r.host, &r.scope_name);
        // unattended mode keeps the binding for a record that has URIs even when the person turned it off
        let bound = st.bind_host || self.allow_all.is_on();
        let note = if r.action == ACTION_HTTP && bound && !item.uris.is_empty() {
            let scheme = if r.details.scheme.is_empty() {
                "https"
            } else {
                r.details.scheme.as_str()
            };
            if uri_binding_matches(&item.uris, scheme, &r.host) {
                "uri_match"
            } else {
                self.audit.daemon_event(
                    "approval",
                    &[
                        ("client", json!(client)),
                        ("agent", json!(conn.agent)),
                        ("action", json!(r.action)),
                        ("host", json!(r.host)),
                        ("placeholders", json!([format!("{}:{}", r.item, r.field)])),
                        ("decision", json!("deny")),
                        ("status", json!("denied")),
                        ("error", json!("denied host")),
                    ],
                );
                return Err(GateFail::host_denied(&item));
            }
        } else {
            self.admit(
                conn,
                Question {
                    client,
                    call: Some(r.call_id),
                    item: &r.item,
                    fields: std::slice::from_ref(&r.field),
                    host: &r.host,
                    action: &r.action,
                    scope: &scope,
                    details: &r.details,
                    host_mismatch: r.action == ACTION_HTTP
                        && uri_binding_mismatch(&item.uris, details_scheme(&r.details), &r.host),
                    record_hosts: &uri_hosts(&item.uris),
                    label: &item.name,
                    exact,
                },
            )
            .await?
        };
        let secret = self.vault.field_checked(&item, &r.field)?;
        if note == "allowed_auto" {
            // only a call that gets a value is journalled as allowed
            self.audit_event(
                conn,
                client,
                &r.action,
                &r.host,
                &r.item,
                std::slice::from_ref(&r.field),
                "allowed_auto",
                "ok",
            );
        }
        Ok(ResolveOk {
            secret,
            uris: item.uris,
            note,
        })
    }

    /// The URIs of a record for a call that names it by `destination_item`, or refuses. The policy is that of a
    /// placeholder of the record at the same address: the record must have URIs and one must admit the address
    /// (a refusal without a question, whatever the binding setting: the URIs are all this call takes from the
    /// record); then, with the binding on or in unattended mode, nothing more is asked; with the binding off the
    /// user is asked on the first use, as for a value. No value of the record is read.
    ///
    /// # Errors
    /// See [`GateError`].
    pub async fn destination(
        &self,
        conn: &ConnCtx,
        r: &DestinationReq,
    ) -> Result<DestinationOk, GateFail> {
        self.require_unlocked().await?;
        self.vault.touch();
        let (item, exact) = self.vault.lookup_how(&r.item).await?;
        // a record without URIs has nothing to bind the address to: the engine refuses with its own text
        if item.uris.iter().all(|u| u.trim().is_empty()) {
            return Ok(DestinationOk {
                uris: item.uris,
                note: "no_uri",
            });
        }
        let client = if r.client.is_empty() {
            conn.agent.as_deref().unwrap_or("unknown")
        } else {
            r.client.as_str()
        };
        let scheme = details_scheme(&r.details);
        if !uri_binding_matches(&item.uris, scheme, &r.host) {
            self.audit.daemon_event(
                "approval",
                &[
                    ("client", json!(client)),
                    ("agent", json!(conn.agent)),
                    ("action", json!(ACTION_HTTP)),
                    ("host", json!(r.host)),
                    ("placeholders", json!([])),
                    ("destination_item", json!(r.item)),
                    ("decision", json!("deny")),
                    ("status", json!("denied")),
                    ("error", json!("denied host")),
                ],
            );
            return Err(GateFail::host_denied(&item));
        }
        let note = if self.settings.get().bind_host || self.allow_all.is_on() {
            "uri_match"
        } else {
            let scope = scope_of(ACTION_HTTP, &r.host, "");
            self.admit(
                conn,
                Question {
                    client,
                    call: Some(r.call_id),
                    item: &r.item,
                    fields: &[],
                    host: &r.host,
                    action: ACTION_HTTP,
                    scope: &scope,
                    details: &r.details,
                    host_mismatch: false,
                    record_hosts: &uri_hosts(&item.uris),
                    label: &item.name,
                    exact,
                },
            )
            .await?
        };
        Ok(DestinationOk {
            uris: item.uris,
            note,
        })
    }

    /// The items that match a query: names, ids, folders, field names and addresses, never a value. It is not
    /// asked about: in the trusted same-user model (`docs/trusted-user.md`) the metadata of the vault is not a
    /// secret, and an agent that cannot see it guesses names. It still needs the unlocked vault.
    ///
    /// # Errors
    /// See [`GateError`]: locked, unreachable.
    pub async fn find_items(
        &self,
        _conn: &ConnCtx,
        r: &FindReq,
    ) -> Result<(Vec<ItemMeta>, usize), GateFail> {
        self.require_unlocked().await?;
        self.vault.touch();
        let found = self
            .vault
            .search_items(&r.query, r.limit)
            .await
            .map_err(|e| GateFail::from(GateError::from(&e)))?;
        Ok(found)
    }

    /// The engine's own question. Answers from the stored decisions or asks the user.
    ///
    /// # Errors
    /// See [`GateError`].
    pub async fn approve(&self, conn: &ConnCtx, r: &ApproveReq) -> Result<Decision, GateFail> {
        self.require_unlocked().await?;
        let client = if r.client.is_empty() {
            conn.agent.as_deref().unwrap_or("unknown")
        } else {
            r.client.as_str()
        };
        // unattended mode refuses on the daemon's own reading of the item, not on the client's flag
        let mut host_mismatch = r.host_mismatch;
        if r.action == ACTION_HTTP
            && !host_mismatch
            && self.allow_all.is_on()
            && let Ok(item) = self.vault.find_item(&r.item).await
        {
            host_mismatch = uri_binding_mismatch(&item.uris, details_scheme(&r.details), &r.host);
        }
        let (label, exact) = self
            .vault
            .lookup_how(&r.item)
            .await
            .map_or((String::new(), true), |(i, exact)| (i.name, exact));
        let note = self
            .admit(
                conn,
                Question {
                    client,
                    call: None,
                    item: &r.item,
                    fields: &r.fields,
                    host: &r.host,
                    action: &r.action,
                    scope: &r.scope,
                    details: &r.details,
                    host_mismatch,
                    record_hosts: &r.record_hosts,
                    label: &label,
                    exact,
                },
            )
            .await?;
        match note {
            "allow_always" | "allow_always_stored" => Ok(Decision::AllowAlways),
            "allowed_auto" => {
                self.audit_event(
                    conn,
                    client,
                    &r.action,
                    &r.host,
                    &r.item,
                    &r.fields,
                    "allowed_auto",
                    "ok",
                );
                Ok(Decision::AllowOnce)
            }
            _ => Ok(Decision::AllowOnce),
        }
    }
}
