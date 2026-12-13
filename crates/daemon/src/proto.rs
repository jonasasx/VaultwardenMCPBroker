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
    /// `hello`, `resolve`, `approve`, `audit`, `status`, `lock`, `open_window` (and `login_token` in a dev build).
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
    /// The key phrase typed to confirm a change that weakens the protection did not match.
    pub const INVALID_CONFIRM_PHRASE: &str = "invalid_confirm_phrase";
    /// A transferred session cannot be used (format, version, lifetime, another server).
    pub const BAD_TRANSFER: &str = "bad_transfer";
    /// Daemon-side failure.
    pub const INTERNAL: &str = "internal";
}

/// What the user is told when a command that belongs to a person is started by an agent or without a terminal.
pub const HUMAN_REQUIRED_TEXT: &str = "Это действие выполняет человек: откройте терминал сами (на этой машине по SSH или за клавиатурой) и запустите команду там. Из процесса агента или без терминала она не работает";

/// What an agent is told when the vault is locked on a machine without a screen.
pub const LOCKED_HEADLESS_TEXT: &str = "Хранилище заблокировано, а брокер сам окно не показывает: на этой машине нет экрана или брокер работает не в сессии пользователя. Попроси пользователя открыть окно ярлыком «Vaultwarden MCP Broker» в меню «Пуск» или выполнить команды в терминале на этой машине: `vaultwarden-mcp-broker unlock` (пароль от хранилища) или `vaultwarden-mcp-broker watch` (запросы)";

/// What an agent is told when a request waits and nobody watches the queue on a machine without a screen.
pub const APPROVAL_HEADLESS_TEXT: &str = "Запрос ждёт ответа пользователя, а брокер сам окно не показывает (на этой машине нет экрана или брокер работает не в сессии пользователя) и никто не следит за запросами. Попроси пользователя открыть окно ярлыком «Vaultwarden MCP Broker» в меню «Пуск» или выполнить команды в терминале на этой машине: `vaultwarden-mcp-broker watch` (запросы) или `vaultwarden-mcp-broker unlock` (пароль от хранилища)";

/// What `vaultwarden-mcp-broker open` says on a machine without a screen.
pub const HEADLESS_TEXT: &str = "На этой машине нет экрана, окно открыть нельзя. Работайте из терминала: `vaultwarden-mcp-broker unlock` (пароль от хранилища), `vaultwarden-mcp-broker watch` (запросы агентов), `vaultwarden-mcp-broker status` (состояние)";

/// Where the user finds the program by himself: the entry of the "Start" menu on Windows, of the menu of applications
/// elsewhere (or the terminal command that every system has).
#[cfg(windows)]
pub const MENU_PATH: &str = "меню «Пуск» → «Vaultwarden MCP Broker»";
/// Where the user finds the program by himself: the entry of the "Start" menu on Windows, of the menu of applications
/// elsewhere (or the terminal command that every system has).
#[cfg(not(windows))]
pub const MENU_PATH: &str = "меню приложений → «Vaultwarden MCP Broker» или команда `vaultwarden-mcp-broker open` в терминале";

/// "From the menu" in the sentence «Откройте «Vaultwarden MCP Broker» из меню …».
#[cfg(windows)]
pub const FROM_MENU: &str = "из меню «Пуск»";
/// "From the menu" in the sentence «Откройте «Vaultwarden MCP Broker» из меню …».
#[cfg(not(windows))]
pub const FROM_MENU: &str = "из меню приложений";

/// What an agent is told when it asks for the window (and what the user sees when an agent started the command).
#[cfg(windows)]
pub const WINDOW_FORBIDDEN_TEXT: &str =
    "Окно нужно открыть самому: меню «Пуск» → «Vaultwarden MCP Broker»";
/// What an agent is told when it asks for the window (and what the user sees when an agent started the command).
#[cfg(not(windows))]
pub const WINDOW_FORBIDDEN_TEXT: &str = "Окно нужно открыть самому: меню приложений → «Vaultwarden MCP Broker» или команда `vaultwarden-mcp-broker open` в терминале";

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

/// Russian text for the code (the user or the agent may see it).
#[must_use]
pub fn message(code: &str) -> &'static str {
    match code {
        code::FORBIDDEN => "Доступ закрыт: запрос пришёл не от программы брокера",
        code::BAD_REQUEST => "Некорректный запрос",
        code::HELLO_REQUIRED => "Сначала нужно представиться (hello)",
        code::NO_METHOD => "Неизвестный метод",
        code::LOCKED => "Хранилище заблокировано: разблокируйте его в окне брокера",
        code::NOT_FOUND => "Запись или поле не найдены",
        code::AMBIGUOUS => "Найдено несколько записей или полей с таким именем",
        code::UNAVAILABLE => "Сервер хранилища недоступен",
        code::BAD_RESPONSE => "Значение не удалось расшифровать",
        code::DENIED => "Пользователь не разрешил использовать секрет",
        code::HOST_DENIED => {
            "Секрет нельзя отправить на этот адрес: он привязан к адресам из своей записи"
        }
        code::APPROVAL_TIMEOUT => "Пользователь не ответил на запрос вовремя",
        code::WINDOW_FORBIDDEN => WINDOW_FORBIDDEN_TEXT,
        code::LOCKED_HEADLESS => LOCKED_HEADLESS_TEXT,
        code::APPROVAL_HEADLESS => APPROVAL_HEADLESS_TEXT,
        code::HEADLESS => HEADLESS_TEXT,
        code::HUMAN_REQUIRED => HUMAN_REQUIRED_TEXT,
        code::SHUTTING_DOWN => "Брокер останавливается",
        code::RATE_LIMITED => "Слишком много попыток. Подождите минуту и повторите",
        code::INVALID_CREDENTIALS => "Неверный пароль от хранилища или код подтверждения",
        code::NO_PENDING_UNLOCK => "Вход не начат или истёк. Введите пароль от хранилища заново",
        code::LOCKED_REQUIRED => "Сначала заблокируйте хранилище: vaultwarden-mcp-broker lock",
        code::BAD_TRANSFER => "Переданный вход не подходит",
        _ => "Внутренняя ошибка брокера",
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
