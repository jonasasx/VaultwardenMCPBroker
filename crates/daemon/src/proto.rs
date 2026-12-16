//! Messages of the IPC protocol (JSON inside the frames of [`crate::ipc`]).
//!
//! Request: `{"id":1,"method":"resolve","params":{...}}`. Answer: `{"id":1,"ok":true,"result":{...}}` or
//! `{"id":1,"ok":false,"error":{"code":"locked","message":"..."}}`. One request at a time per connection.

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

/// A request.
#[derive(Debug, Deserialize)]
pub struct Request {
    /// Echoed in the answer.
    pub id: u64,
    /// `hello`, `resolve`, `destination`, `find_items`, `approve`, `audit`, `status`, `lock`, `open_window` (and `login_token` in a dev build).
    pub method: String,
    /// Method parameters.
    #[serde(default)]
    pub params: serde_json::Value,
}

/// Error codes of the protocol.
pub mod code {
    /// The client's process is not this program.
    pub const FORBIDDEN: &str = "forbidden";
    /// Malformed request.
    pub const BAD_REQUEST: &str = "bad_request";
    /// A request before `hello`.
    pub const HELLO_REQUIRED: &str = "hello_required";
    /// Unknown method.
    pub const NO_METHOD: &str = "no_such_method";
    /// The vault is locked.
    pub const LOCKED: &str = "locked";
    /// No such record or field.
    pub const NOT_FOUND: &str = "not_found";
    /// The daemon is stopping: what it answers to the terminal commands from then on.
    pub const SHUTTING_DOWN: &str = "shutting_down";
    /// Several records or fields match.
    pub const AMBIGUOUS: &str = "ambiguous";
    /// The vault server cannot be reached.
    pub const UNAVAILABLE: &str = "unavailable";
    /// A value could not be decrypted.
    pub const BAD_RESPONSE: &str = "bad_response";
    /// The user refused.
    pub const DENIED: &str = "denied";
    /// The host does not match the record.
    pub const HOST_DENIED: &str = "host_denied";
    /// Nobody answered the approval in time.
    pub const APPROVAL_TIMEOUT: &str = "approval_timeout";
    /// The window is not opened for a caller that has an agent among its parent processes.
    pub const WINDOW_FORBIDDEN: &str = "window_forbidden";
    /// The vault is locked and the machine has no screen: `vaultwarden-mcp-broker unlock` in a terminal.
    pub const LOCKED_HEADLESS: &str = "locked_headless";
    /// A request waits and nobody watches the queue of a machine without a screen: `vaultwarden-mcp-broker watch`.
    pub const APPROVAL_HEADLESS: &str = "approval_headless";
    /// The machine has no screen: there is no window to open.
    pub const HEADLESS: &str = "headless";
    /// The action belongs to a person at a terminal: no terminal, or an agent among the parent processes.
    pub const HUMAN_REQUIRED: &str = "human_required";
    /// The call needs a confirmation the person has not given yet.
    pub const CONFIRMATION_REQUIRED: &str = "confirmation_required";
    /// A rejected input value (the answer names the field).
    pub const INVALID_FIELD: &str = "invalid_field";
    /// Too many attempts.
    pub const RATE_LIMITED: &str = "rate_limited";
    /// The action needs the vault to be locked first.
    pub const LOCKED_REQUIRED: &str = "locked_required";
    /// The password or the code was wrong.
    pub const INVALID_CREDENTIALS: &str = "invalid_credentials";
    /// No unlock waits for a second-factor code.
    pub const NO_PENDING_UNLOCK: &str = "no_pending_unlock";
    /// The second factor of the account is not supported.
    pub const TWOFACTOR_UNSUPPORTED: &str = "twofactor_unsupported";
    /// The server asks to confirm a new device.
    pub const NEW_DEVICE: &str = "new_device";
    /// A dialog with a code is on the screen: type the code and ask again with it (data: `id`, `mode`).
    pub const VERIFICATION_REQUIRED: &str = "verification_required";
    /// The person declined the question of the operating system.
    pub const VERIFICATION_DENIED: &str = "verification_denied";
    /// Nobody answered the question of the operating system.
    pub const VERIFICATION_TIMEOUT: &str = "verification_timeout";
    /// The question of the operating system could not be shown.
    pub const VERIFICATION_FAILED: &str = "verification_failed";
    /// Nothing on this machine can ask the person now (no screen, or the daemon is not in his session).
    pub const VERIFICATION_UNAVAILABLE: &str = "verification_unavailable";
    /// Another question is open, or too many were started.
    pub const VERIFICATION_BUSY: &str = "verification_busy";
    /// The code typed back was wrong (data: `id`, `left`).
    pub const INVALID_VERIFICATION_CODE: &str = "invalid_verification_code";
    /// The challenge is unknown, used up or too old.
    pub const VERIFICATION_EXPIRED: &str = "verification_expired";
    /// The state changed while the person was asked: ask again.
    pub const CONFLICT: &str = "conflict";
    /// A transferred session cannot be used (format, version, lifetime, another server).
    pub const BAD_TRANSFER: &str = "bad_transfer";
    /// Daemon-side failure.
    pub const INTERNAL: &str = "internal";
}

/// What the user is told when a command that belongs to a person is started by an agent or without a terminal.
#[must_use]
pub fn human_required_text() -> String {
    i18n::t!("daemon.proto.humanRequired")
}

/// What an agent is told when the vault is locked on a machine without a screen.
#[must_use]
pub fn locked_headless_text() -> String {
    i18n::t!("daemon.proto.lockedHeadless")
}

/// What an agent is told when a request waits and nobody watches the queue on a machine without a screen.
#[must_use]
pub fn approval_headless_text() -> String {
    i18n::t!("daemon.proto.approvalHeadless")
}

/// What `vaultwarden-mcp-broker open` says on a machine without a screen.
#[must_use]
pub fn headless_text() -> String {
    i18n::t!("daemon.proto.headless")
}

/// Where the user finds the program by himself: the entry of the "Start" menu on Windows, of the menu of applications
/// elsewhere (or the terminal command that every system has).
#[must_use]
pub fn menu_path() -> String {
    if cfg!(windows) {
        i18n::t!("daemon.proto.menuPathWindows")
    } else {
        i18n::t!("daemon.proto.menuPathOther")
    }
}

/// What an agent is told when it asks for the window (and what the user sees when an agent started the command).
#[must_use]
pub fn window_forbidden_text() -> String {
    if cfg!(windows) {
        i18n::t!("daemon.proto.windowForbiddenWindows")
    } else {
        i18n::t!("daemon.proto.windowForbiddenOther")
    }
}

/// What the call does, as typed (placeholders unexpanded); the daemon shows it in the approval card and uses the
/// scheme for the host binding. No value is ever in it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct WireDetails {
    /// Scheme of an `http_request`.
    pub scheme: String,
    /// HTTP method.
    pub method: String,
    /// Path as typed, without the query.
    pub path: String,
    /// `exec`: the command; wrapped MCP: tool and arguments.
    pub command_preview: String,
    /// `write_file`: the file.
    pub file_path: String,
    /// `write_file`: the start of the template.
    pub template_preview: String,
}

impl From<&engine::CallDetails> for WireDetails {
    fn from(d: &engine::CallDetails) -> Self {
        WireDetails {
            scheme: d.scheme.clone(),
            method: d.method.clone(),
            path: d.path.clone(),
            command_preview: d.command_preview.clone(),
            file_path: d.file_path.clone(),
            template_preview: d.template_preview.clone(),
        }
    }
}

impl WireDetails {
    /// The same with every text cut to the size the card shows (a client cannot make the daemon hold more).
    #[must_use]
    pub fn bounded(mut self) -> Self {
        let cut = |s: &mut String, n: usize| {
            if s.chars().count() > n {
                *s = s.chars().take(n).collect();
            }
        };
        cut(&mut self.scheme, 8);
        cut(&mut self.method, 16);
        cut(&mut self.path, 512);
        cut(&mut self.command_preview, 400);
        cut(&mut self.file_path, 512);
        cut(&mut self.template_preview, 400);
        self
    }
}

/// The text for the code in the language of the daemon (the user or the agent may see it).
#[must_use]
pub fn message(code: &str) -> String {
    match code {
        code::FORBIDDEN => i18n::t!("daemon.proto.msg.forbidden"),
        code::BAD_REQUEST => i18n::t!("daemon.msg.badRequest"),
        code::HELLO_REQUIRED => i18n::t!("daemon.proto.msg.helloRequired"),
        code::NO_METHOD => i18n::t!("daemon.proto.msg.noMethod"),
        code::LOCKED => i18n::t!("daemon.proto.msg.locked"),
        code::NOT_FOUND => i18n::t!("daemon.proto.msg.notFound"),
        code::AMBIGUOUS => i18n::t!("daemon.proto.msg.ambiguous"),
        code::UNAVAILABLE => i18n::t!("daemon.proto.msg.unavailable"),
        code::BAD_RESPONSE => i18n::t!("daemon.proto.msg.badResponse"),
        code::DENIED => i18n::t!("daemon.proto.msg.denied"),
        code::HOST_DENIED => i18n::t!("daemon.proto.msg.hostDenied"),
        code::APPROVAL_TIMEOUT => i18n::t!("daemon.proto.msg.approvalTimeout"),
        code::WINDOW_FORBIDDEN => window_forbidden_text(),
        code::LOCKED_HEADLESS => locked_headless_text(),
        code::APPROVAL_HEADLESS => approval_headless_text(),
        code::HEADLESS => headless_text(),
        code::HUMAN_REQUIRED => human_required_text(),
        code::SHUTTING_DOWN => i18n::t!("daemon.proto.msg.shuttingDown"),
        code::RATE_LIMITED => i18n::t!("daemon.proto.msg.rateLimited"),
        code::INVALID_CREDENTIALS => i18n::t!("daemon.msg.invalidCredentials"),
        code::NO_PENDING_UNLOCK => i18n::t!("daemon.msg.noPendingUnlock"),
        code::LOCKED_REQUIRED => i18n::t!("daemon.proto.msg.lockedRequired"),
        code::BAD_TRANSFER => i18n::t!("daemon.proto.msg.badTransfer"),
        _ => i18n::t!("daemon.proto.msg.internal"),
    }
}

/// Parameters of `hello`.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HelloParams {
    /// Protocol version the client speaks.
    pub protocol: u32,
    /// The client's own arguments.
    pub args: Vec<String>,
    /// Agent name given on the command line (`--client`), if any.
    pub client_hint: String,
}

/// Settings the client needs for its own checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireSettings {
    /// Ask on first use.
    pub ask_on_first_use: bool,
    /// Bind to the record's host.
    pub bind_host: bool,
    /// The unattended mode is on: no question is asked (a daemon that does not know the field means `false`).
    #[serde(default)]
    pub allow_all: bool,
}

/// Result of `hello`.
#[derive(Debug, Serialize, Deserialize)]
pub struct HelloResult {
    /// Protocol version of the daemon.
    pub protocol: u32,
    /// Daemon version.
    pub daemon_version: String,
    /// The vault is locked.
    pub locked: bool,
    /// Current settings.
    pub settings: WireSettings,
    /// Agent as the daemon sees it (`None` when not recognised).
    pub agent: Option<String>,
}

/// Parameters of `resolve`.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ResolveParams {
    /// Agent name.
    pub client: String,
    /// Record name.
    pub item: String,
    /// Field.
    pub field: String,
    /// Call id.
    pub call_id: u64,
    /// Action.
    pub action: String,
    /// Request host.
    pub host: String,
    /// Wrapped MCP server name.
    pub scope_name: String,
    /// What the call does.
    pub details: WireDetails,
}

/// Parameters of `destination` (the URIs of a record for `http_request` with `destination_item`).
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DestinationParams {
    /// Agent name.
    pub client: String,
    /// Record name.
    pub item: String,
    /// Call id.
    pub call_id: u64,
    /// Request host.
    pub host: String,
    /// What the call does.
    pub details: WireDetails,
}

/// Result of `destination`.
#[derive(Debug, Serialize, Deserialize)]
pub struct DestinationResult {
    /// URIs of the record.
    pub uris: Vec<String>,
    /// What admitted the address.
    pub note: String,
    /// Settings now.
    pub settings: WireSettings,
}

/// Result of `resolve`. The value is base64; the frame buffer is wiped by the reader.
#[derive(Debug, Deserialize)]
pub struct ResolveResult {
    /// The value, base64.
    pub value_b64: Zeroizing<String>,
    /// URIs of the record.
    pub uris: Vec<String>,
    /// What admitted the release.
    pub note: String,
    /// Settings now.
    pub settings: WireSettings,
}

/// The longest query of `find_items` the daemon reads, in characters.
pub const MAX_QUERY_CHARS: usize = 500;
/// The most items one `find_items` returns.
pub const MAX_FIND_LIMIT: usize = 100;

/// Parameters of `find_items`.
#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FindItemsParams {
    /// Agent name.
    pub client: String,
    /// Words to look for; empty lists the items.
    pub query: String,
    /// The most items to return.
    pub limit: usize,
}

impl Default for FindItemsParams {
    fn default() -> Self {
        FindItemsParams {
            client: String::new(),
            query: String::new(),
            limit: 20,
        }
    }
}

/// Result of `find_items`: the metadata of the items, never a value.
#[derive(Debug, Serialize, Deserialize)]
pub struct FindItemsResult {
    /// The items, best match first.
    pub items: Vec<engine::ItemMeta>,
    /// How many items matched in all.
    pub matched: usize,
}

/// Parameters of `approve`.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ApproveParams {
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

/// Result of `approve`.
#[derive(Debug, Serialize, Deserialize)]
pub struct ApproveResult {
    /// `deny`, `allow_once` or `allow_always`.
    pub decision: String,
    /// Settings now.
    pub settings: WireSettings,
}

/// Result of `status`.
#[derive(Debug, Serialize, Deserialize)]
pub struct StatusResult {
    /// Daemon version.
    pub version: String,
    /// Unlocked now.
    pub unlocked: bool,
    /// Why locked.
    pub lock_reason: Option<String>,
    /// Expiry of the key, RFC 3339.
    pub expires_at: Option<String>,
    /// Pending approvals.
    pub pending_approvals: usize,
    /// Port of the window.
    pub window_port: u16,
    /// Server.
    pub server: String,
    /// Account.
    pub email: String,
    /// Unlocked, and the key is kept in memory only (retention 0): a restart of the daemon locks the vault.
    #[serde(default)]
    pub memory_only: bool,
}
