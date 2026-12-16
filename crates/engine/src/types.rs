//! Contracts between the engine and the outside world: secret source, approval window, audit, decision store,
//! settings.

use std::fmt;
use std::time::Duration;

use async_trait::async_trait;
use serde::Serialize;
use zeroize::Zeroizing;

pub use crate::lookup::{Candidate, ItemMeta, LookupDetail};

/// The field taken when a placeholder names none.
pub const DEFAULT_FIELD: &str = "password";

/// Approval timeout used when none is configured.
pub const DEFAULT_APPROVAL_TIMEOUT: Duration = Duration::from_secs(300);

/// Reference to a value: record and field. `field:name` is a custom field of the record; the other names
/// (`password`, `username`, `login`, `notes`, `uri`, `totp`) are interpreted by the resolver.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ref {
    /// Record name.
    pub item: String,
    /// Field name.
    pub field: String,
}

impl Ref {
    /// Builds a reference.
    #[must_use]
    pub fn new(item: impl Into<String>, field: impl Into<String>) -> Self {
        Ref {
            item: item.into(),
            field: field.into(),
        }
    }
}

impl fmt::Display for Ref {
    /// The label used in audit and in `[REDACTED:record:field]` masks.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.item, self.field)
    }
}

/// A secret value that is wiped when dropped. `Debug` and `Display` print `[REDACTED]`.
pub struct SecretBytes(Zeroizing<Vec<u8>>);

impl SecretBytes {
    /// Takes ownership of `bytes` without copying.
    #[must_use]
    pub fn new(bytes: Vec<u8>) -> Self {
        SecretBytes(Zeroizing::new(bytes))
    }

    /// Copies `bytes`.
    #[must_use]
    pub fn from_slice(bytes: &[u8]) -> Self {
        SecretBytes(Zeroizing::new(bytes.to_vec()))
    }

    /// The value. Callers must not copy it into buffers that are not wiped.
    #[must_use]
    pub fn expose(&self) -> &[u8] {
        &self.0
    }

    /// Length in bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// True for an empty value.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl fmt::Display for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// A value and the metadata of its record.
#[derive(Debug)]
pub struct Secret {
    /// The value.
    pub value: SecretBytes,
    /// URIs of the record (Vaultwarden `login.uris`); the value is bound to their hosts.
    pub uris: Vec<String>,
}

impl Secret {
    /// A secret with no URIs.
    #[must_use]
    pub fn new(value: impl Into<Vec<u8>>) -> Self {
        Secret {
            value: SecretBytes::new(value.into()),
            uris: Vec::new(),
        }
    }
}

/// Class of a secret-source failure. The agent is told the class and what to do about it: the names that help it
/// to find the item it meant (see [`LookupDetail`]), never a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// No item has this name or id.
    ItemNotFound,
    /// The item has no such field.
    FieldNotFound,
    /// The field exists and holds no value.
    FieldEmpty,
    /// Several items match the name.
    ItemAmbiguous,
    /// Several custom fields of the item have the name.
    FieldAmbiguous,
    /// The vault is locked.
    Locked,
    /// Not logged in.
    NotLoggedIn,
    /// The source cannot be reached.
    Unavailable,
    /// The source answered something that cannot be understood.
    BadResponse,
    /// The source refused to release the value: the user said no, or a policy of the source forbids it.
    Denied,
    /// The source refused because the request host does not match the URIs of the record.
    HostDenied,
    /// The source asked the user and got no answer in time.
    ApprovalTimeout,
    /// The vault is locked and the machine has no screen: the user unlocks it in a terminal.
    LockedHeadless,
    /// The source has a request for the user, the machine has no screen and nobody watches the queue.
    ApprovalHeadless,
}

impl ErrorKind {
    /// Stable name: the `code` of an error shown to the agent and the reason in the audit trail. Never changes
    /// with the language.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorKind::ItemNotFound => "item_not_found",
            ErrorKind::FieldNotFound => "field_not_found",
            ErrorKind::FieldEmpty => "field_empty",
            ErrorKind::ItemAmbiguous => "item_ambiguous",
            ErrorKind::FieldAmbiguous => "field_ambiguous",
            ErrorKind::Locked => "vault_locked",
            ErrorKind::NotLoggedIn => "not_logged_in",
            ErrorKind::Unavailable => "unavailable",
            ErrorKind::BadResponse => "bad_response",
            ErrorKind::Denied => "denied",
            ErrorKind::HostDenied => "host_not_allowed",
            ErrorKind::ApprovalTimeout => "approval_timeout",
            ErrorKind::LockedHeadless => "locked_headless",
            ErrorKind::ApprovalHeadless => "approval_headless",
        }
    }

    /// The kind with this code (`None` for a code that is not a source failure).
    #[must_use]
    pub fn from_code(code: &str) -> Option<ErrorKind> {
        // no wildcard: a new kind does not compile until it is in `ALL` below and in `as_str`
        let _exhaustive = |k: ErrorKind| match k {
            ErrorKind::ItemNotFound
            | ErrorKind::FieldNotFound
            | ErrorKind::FieldEmpty
            | ErrorKind::ItemAmbiguous
            | ErrorKind::FieldAmbiguous
            | ErrorKind::Locked
            | ErrorKind::NotLoggedIn
            | ErrorKind::Unavailable
            | ErrorKind::BadResponse
            | ErrorKind::Denied
            | ErrorKind::HostDenied
            | ErrorKind::ApprovalTimeout
            | ErrorKind::LockedHeadless
            | ErrorKind::ApprovalHeadless => (),
        };
        const ALL: [ErrorKind; 14] = [
            ErrorKind::ItemNotFound,
            ErrorKind::FieldNotFound,
            ErrorKind::FieldEmpty,
            ErrorKind::ItemAmbiguous,
            ErrorKind::FieldAmbiguous,
            ErrorKind::Locked,
            ErrorKind::NotLoggedIn,
            ErrorKind::Unavailable,
            ErrorKind::BadResponse,
            ErrorKind::Denied,
            ErrorKind::HostDenied,
            ErrorKind::ApprovalTimeout,
            ErrorKind::LockedHeadless,
            ErrorKind::ApprovalHeadless,
        ];
        ALL.into_iter().find(|k| k.as_str() == code)
    }
}

/// Error of a [`Resolver`]: the class, and for a lookup failure the names that explain it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretError {
    /// The class.
    pub kind: ErrorKind,
    /// What the source knows that helps the agent (names and ids, never a value).
    pub detail: Option<Box<LookupDetail>>,
}

impl SecretError {
    /// An error with no detail.
    #[must_use]
    pub fn new(kind: ErrorKind) -> Self {
        SecretError { kind, detail: None }
    }

    /// An error with the explanation of the lookup.
    #[must_use]
    pub fn with_detail(kind: ErrorKind, detail: LookupDetail) -> Self {
        SecretError {
            kind,
            detail: (!detail.is_empty()).then(|| Box::new(detail)),
        }
    }
}

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind.as_str())
    }
}

impl std::error::Error for SecretError {}

impl From<ErrorKind> for SecretError {
    fn from(k: ErrorKind) -> Self {
        SecretError::new(k)
    }
}

/// What the engine is about to do with the values of one tool call. A source that enforces policy itself (the
/// daemon) uses it to decide whether to release a value before the engine has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallContext {
    /// Unique per tool call (per lease) within the engine; all values of one call share it.
    pub call_id: u64,
    /// The agent name at the time of the call.
    pub client: String,
    /// One of the `ACTION_*` constants; empty when unknown.
    pub action: String,
    /// Request host (`host[:port]`) for `http_request`, empty otherwise.
    pub host: String,
    /// Name of the wrapped MCP server for `mcp_tool`, empty otherwise.
    pub scope_name: String,
    /// What the call does, as typed (placeholders unexpanded): shown to the user in the approval card.
    pub details: CallDetails,
}

/// Longest text of a preview (`command_preview`, `template_preview`), in characters.
pub const PREVIEW_LIMIT: usize = 300;

/// What the user is shown about an action. Everything is taken from the agent's arguments before substitution:
/// placeholders stay as `{{vw:...}}`, no value is ever in here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallDetails {
    /// `http_request`: scheme of the request (`https`), used by the host binding.
    pub scheme: String,
    /// `http_request`: the HTTP method.
    pub method: String,
    /// `http_request`: the path as typed, without the query.
    pub path: String,
    /// `exec`: the command (first [`PREVIEW_LIMIT`] characters); wrapped MCP: tool name and arguments.
    pub command_preview: String,
    /// `write_file`: the target file.
    pub file_path: String,
    /// `write_file`: the first [`PREVIEW_LIMIT`] characters of the template.
    pub template_preview: String,
}

/// The first [`PREVIEW_LIMIT`] characters of `s`, with `…` when cut.
#[must_use]
pub fn preview_text(s: &str) -> String {
    let mut it = s.chars();
    let head: String = it.by_ref().take(PREVIEW_LIMIT).collect();
    if it.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// Whether the user may answer "always" for this action. Only an HTTP request to a host qualifies: for `exec`,
/// `write_file` and wrapped MCP tools "always" would hand over every future command, file or tool call with the
/// secret, so the answer is "once" or "deny".
#[must_use]
pub fn always_allowed(action: &str) -> bool {
    action == ACTION_HTTP
}

/// [`always_allowed`] for the scope of a decision (`http:host`, `exec`, `write_file`, `mcp:name`).
#[must_use]
pub fn always_allowed_scope(scope: &str) -> bool {
    scope.starts_with("http:")
}

/// Returns a value by reference. The engine asks for a value only for what the agent named. A value is handed
/// over to the caller, which drops (wipes) it. The metadata of the items (names, ids, field names, addresses) can
/// be listed with [`Resolver::find_items`]: it is not a secret in the trusted same-user model
/// (`docs/trusted-user.md`), and an agent that cannot see it guesses names.
#[async_trait]
pub trait Resolver: Send + Sync {
    /// Resolves one reference.
    async fn resolve(&self, r: &Ref) -> Result<Secret, SecretError>;

    /// Resolves one reference for a known call. The engine always calls this one; the default ignores the
    /// context.
    async fn resolve_in(&self, r: &Ref, _ctx: &CallContext) -> Result<Secret, SecretError> {
        self.resolve(r).await
    }

    /// The URIs of a record, for `http_request` with `destination_item`: no value of the record leaves the
    /// source, only the addresses that name where the call may go. A source that enforces policy itself (the
    /// daemon) applies to this request the rules of a placeholder of that record at the same address: the
    /// address must be one the URIs admit, and the question, if the policy asks one, is the same. The default
    /// refuses, so a source that does not know the call never opens a destination.
    ///
    /// # Errors
    /// Every [`ErrorKind`] a placeholder of the record can give; [`ErrorKind::HostDenied`] when no URI admits the
    /// request address.
    async fn destination_uris(
        &self,
        _item: &str,
        _ctx: &CallContext,
    ) -> Result<Vec<String>, SecretError> {
        Err(SecretError::new(ErrorKind::Unavailable))
    }

    /// The metadata of the items that match a query (`find_items`): names, ids, folders, field names and
    /// addresses, never a value. The first answer is the items to show (best first, at most `limit`), the
    /// second how many matched in all. The default refuses, so a source that cannot list its items says so.
    ///
    /// # Errors
    /// [`ErrorKind::Locked`] and the other states of the source.
    async fn find_items(
        &self,
        _query: &str,
        _limit: usize,
        _ctx: &CallContext,
    ) -> Result<(Vec<ItemMeta>, usize), SecretError> {
        Err(SecretError::new(ErrorKind::Unavailable))
    }
}

/// The user's answer to an approval request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Refused.
    Deny,
    /// Allowed for this call.
    AllowOnce,
    /// Allowed for this (client, record, scope) from now on.
    AllowAlways,
}

impl Decision {
    /// Stable name for audit.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Decision::Deny => "deny",
            Decision::AllowOnce => "allow_once",
            Decision::AllowAlways => "allow_always",
        }
    }
}

/// `ApprovalRequest::action` of an `http_request` call.
pub const ACTION_HTTP: &str = "http_request";
/// `ApprovalRequest::action` of an `exec` call.
pub const ACTION_EXEC: &str = "exec";
/// `ApprovalRequest::action` of a `write_file` call.
pub const ACTION_WRITE: &str = "write_file";
/// `ApprovalRequest::action` of a substitution made by the wrap shell.
pub const ACTION_MCP: &str = "mcp_tool";

/// What to show the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovalRequest {
    /// The agent (MCP client name or `--client`).
    pub client: String,
    /// The record.
    pub item: String,
    /// Fields of the record used in the call.
    pub fields: Vec<String>,
    /// Request host for `http_request`, empty otherwise.
    pub host: String,
    /// One of the `ACTION_*` constants.
    pub action: String,
    /// Scope of the decision: `http:host`, `exec`, `write_file`, `mcp:name`.
    pub scope: String,
    /// What the call does (method, path, command, file), placeholders unexpanded.
    pub details: CallDetails,
    /// `http_request`: the record has URIs and none admits this origin.
    pub host_mismatch: bool,
    /// Host names of the record's URIs (up to three), for the card.
    pub record_hosts: Vec<String>,
}

/// Asks the user. Blocks until the answer; the engine applies a timeout. An error counts as a refusal.
#[async_trait]
pub trait Approver: Send + Sync {
    /// Asks about one record in one action.
    async fn approve(&self, req: &ApprovalRequest) -> Result<Decision, ApproveError>;
}

/// The approval window could not give an answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ApproveError {
    /// The user did not answer in time (the agent is told so, not that the window is unavailable).
    pub no_answer: bool,
}

impl fmt::Display for ApproveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("approval unavailable")
    }
}

impl std::error::Error for ApproveError {}

/// Policy settings, changed in the daemon's window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Ask on the first use of a (client, record) pair for exec, write_file, wrap and for http_request to a host
    /// that does not match the record's URI.
    pub ask_on_first_use: bool,
    /// A value goes out in `http_request` only to a host from the record's URIs.
    pub bind_host: bool,
    /// Unattended mode: the daemon allows every call without asking a person. Only the daemon sets it, from
    /// its `approval_mode` setting that a person switches on; the host binding of a record that has URIs stays
    /// a hard check.
    pub allow_all: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            ask_on_first_use: true,
            bind_host: true,
            allow_all: false,
        }
    }
}

/// Supplies the current settings on every call (the daemon may change them on the fly).
pub trait SettingsSource: Send + Sync {
    /// The settings now.
    fn settings(&self) -> Settings;
}

/// Unchangeable settings.
#[derive(Clone, Copy, Debug, Default)]
pub struct StaticSettings(pub Settings);

impl SettingsSource for StaticSettings {
    fn settings(&self) -> Settings {
        self.0
    }
}

/// Stores "always" decisions. Memory in tests, a file in the daemon.
pub trait DecisionStore: Send + Sync {
    /// The stored decision, if any.
    fn get(&self, client: &str, item: &str, scope: &str) -> Option<Decision>;
    /// Stores a decision.
    fn put(&self, client: &str, item: &str, scope: &str, d: Decision);
}

/// One audit record. It never holds values or bodies.
#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
pub struct Event {
    /// Time, RFC 3339 UTC.
    #[serde(rename = "t")]
    pub time: String,
    /// Agent name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub client: String,
    /// Tool name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tool: String,
    /// HTTP method.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub method: String,
    /// Request host.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub host: String,
    /// `http_request`: path without query; `write_file`: the file.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// `record:field` names as the agent wrote them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub placeholders: Vec<String>,
    /// `http_request`: the record named by `destination_item`, whose URIs admitted the address of the call (no
    /// value of it was substituted).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub destination_item: String,
    /// `uri_match`, `allow_once`, `allow_always_stored`, `ask_off`, `deny`, `no_secrets`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub decision: String,
    /// `ok`, `error`, `denied`, `timeout`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status: String,
    /// HTTP status.
    #[serde(skip_serializing_if = "is_zero_u16")]
    pub http_status: u16,
    /// Short error class.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
    /// Place of the placeholder in the arguments.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub at: String,
    /// `record:field` of the failed placeholder.
    #[serde(rename = "ref", skip_serializing_if = "String::is_empty")]
    pub reference: String,
    /// Shell of an `exec` call.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub shell: String,
    /// SHA-256 of the command.
    #[serde(rename = "command_sha256", skip_serializing_if = "String::is_empty")]
    pub command_sha: String,
    /// Length of the command.
    #[serde(rename = "command_len", skip_serializing_if = "is_zero_usize")]
    pub command_len: usize,
    /// Exit code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<i32>,
    /// The call hit its timeout.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub timed_out: bool,
    /// Bytes written by `write_file`.
    #[serde(skip_serializing_if = "is_zero_usize")]
    pub bytes: usize,
    /// SHA-256 of the written file.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sha256: String,
    /// `write_file` replaced an existing file.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub overwritten: bool,
    /// Duration, milliseconds.
    #[serde(skip_serializing_if = "is_zero_u64")]
    pub ms: u64,
    /// Free-form note without values.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// A refused call: the stable code of the reason (`item_not_found`, `field_not_found`, `item_ambiguous`,
    /// `host_not_allowed`, `vault_locked`, ...). The same codes the agent got.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,
    /// A refused call: the advice given to the agent, in English (names and ids, no values).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub hint: String,
    /// A refused call: the names that go with the code (the closest items, the items that share a name, the
    /// fields the item has, the addresses it allows).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// `find_items`: the query as the agent wrote it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub query: String,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero_u16(v: &u16) -> bool {
    *v == 0
}
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero_usize(v: &usize) -> bool {
    *v == 0
}
#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

/// Receives audit records.
pub trait Auditor: Send + Sync {
    /// Records one event.
    fn audit(&self, ev: Event);
}

/// Writes nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct NopAuditor;

impl Auditor for NopAuditor {
    fn audit(&self, _ev: Event) {}
}

/// Current time as RFC 3339 UTC with nanoseconds, like Go's `time.RFC3339Nano`.
#[must_use]
pub fn now_string() -> String {
    let d = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = i64::try_from(d.as_secs()).unwrap_or(0);
    let (y, mo, da) = civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400);
    let mut s = format!(
        "{y:04}-{mo:02}-{da:02}T{:02}:{:02}:{:02}",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    );
    let ns = d.subsec_nanos();
    if ns != 0 {
        let frac = format!("{ns:09}");
        s.push('.');
        s.push_str(frac.trim_end_matches('0'));
    }
    s.push('Z');
    s
}

/// Days since 1970-01-01 to (year, month, day), proleptic Gregorian (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_000), (2024, 10, 4));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
    }

    #[test]
    fn secret_never_prints() {
        let s = SecretBytes::new(b"hunter2".to_vec());
        assert_eq!(format!("{s:?} {s}"), "[REDACTED] [REDACTED]");
        let sec = Secret::new("x".as_bytes().to_vec());
        assert!(!format!("{sec:?}").contains('x') || format!("{sec:?}").contains("[REDACTED]"));
    }

    #[test]
    fn event_omits_empty() {
        let ev = Event {
            time: "t".into(),
            tool: "exec".into(),
            ..Event::default()
        };
        assert_eq!(
            serde_json::to_string(&ev).unwrap(),
            r#"{"t":"t","tool":"exec"}"#
        );
    }
}
