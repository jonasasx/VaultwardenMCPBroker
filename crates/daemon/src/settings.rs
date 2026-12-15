//! Settings (`settings.json`), the administrator's policy (`policy.json`) and the "always" decisions
//! (`decisions.json`).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError, RwLock};
use std::time::SystemTime;

use engine::{Decision, DecisionStore};
use serde::{Deserialize, Serialize};

use crate::clock::{Clock, rfc3339};
use crate::fsutil;
use crate::integrity::{Integrity, Verdict};

/// Retention periods the unlock dialog offers, in days (`0`: until the daemon stops).
pub const RETENTION_CHOICES: [u32; 6] = [0, 1, 3, 7, 14, 30];
/// Ceiling when there is no `policy.json`.
pub const DEFAULT_MAX_RETENTION_DAYS: u32 = 30;

// ---------------------------------------------------------------- policy

/// What the administrator allows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Policy {
    /// Longest retention of the key, in days.
    pub max_retention_days: u32,
    /// The file exists but cannot be read: the ceiling falls to zero (fail closed).
    pub invalid: bool,
    /// The administrator accepts a server that asks for a weak key derivation (PBKDF2 below 100 000 passes,
    /// Argon2id with little memory or few passes). Off by default: such parameters are what a hostile server
    /// would set to get a cheaply guessable hash of the master password.
    pub allow_weak_kdf: bool,
    /// The server the connection form offers when none is saved yet (`policy.json`: `default_server`); empty
    /// when the administrator gave none or the value is not a valid address.
    pub default_server: String,
    /// The administrator pins the strict mode (`policy.json`: `"user_verification": "ask"`): the operating system
    /// asks the person before key material leaves and before a protection is weakened, and the setting
    /// `user_verification` cannot be turned back to `off` (docs/user-verification.md). Any other word (the former
    /// `off` included) leaves the choice to the setting, whose default is `off`.
    pub user_verification_ask: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            max_retention_days: DEFAULT_MAX_RETENTION_DAYS,
            invalid: false,
            allow_weak_kdf: false,
            default_server: String::new(),
            user_verification_ask: false,
        }
    }
}

#[derive(Deserialize)]
struct PolicyFile {
    max_retention_days: Option<u32>,
    allow_weak_kdf: Option<bool>,
    default_server: Option<String>,
    user_verification: Option<String>,
}

/// Whether the text of a policy file that cannot be parsed says `"user_verification": "ask"`.
fn damaged_policy_pins_ask(bytes: &[u8]) -> bool {
    let compact: String = String::from_utf8_lossy(bytes)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    compact.contains("\"user_verification\":\"ask\"")
}

/// Whether a policy file pins the strict mode. Pinning only strengthens, so a file of any owner may do it: a process
/// that writes `ask` there makes the machine ask more, not less.
fn wants_ask(p: &PolicyFile) -> bool {
    p.user_verification
        .as_ref()
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("ask"))
}

impl Policy {
    /// Reads `policy.json`. No file: the default ceiling. A damaged file: ceiling zero.
    #[must_use]
    pub fn load(path: &Path) -> Policy {
        match std::fs::read(path) {
            Ok(b) => match serde_json::from_slice::<PolicyFile>(&b) {
                Ok(p) => {
                    let ask = wants_ask(&p);
                    Policy {
                        max_retention_days: p
                            .max_retention_days
                            .unwrap_or(DEFAULT_MAX_RETENTION_DAYS),
                        invalid: false,
                        allow_weak_kdf: p.allow_weak_kdf.unwrap_or(false),
                        default_server: p
                            .default_server
                            .map(|u| u.trim().trim_end_matches('/').to_string())
                            .filter(|u| check_server(u).is_ok())
                            .unwrap_or_default(),
                        user_verification_ask: ask,
                    }
                }
                Err(_) => Policy {
                    max_retention_days: 0,
                    invalid: true,
                    // a file that cannot be parsed still pins the strict mode when it plainly says so: damage
                    // must not turn a stricter setting off
                    user_verification_ask: damaged_policy_pins_ask(&b),
                    ..Policy::default()
                },
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Policy::default(),
            Err(_) => Policy {
                max_retention_days: 0,
                invalid: true,
                ..Policy::default()
            },
        }
    }

    /// Whether `days` is a permitted retention.
    #[must_use]
    pub fn allows(&self, days: u32) -> bool {
        RETENTION_CHOICES.contains(&days) && days <= self.max_retention_days
    }

    /// The permitted values.
    #[must_use]
    pub fn choices(&self) -> Vec<u32> {
        RETENTION_CHOICES
            .into_iter()
            .filter(|d| *d <= self.max_retention_days)
            .collect()
    }

    /// The largest permitted value not above `wanted`.
    #[must_use]
    pub fn clamp(&self, wanted: u32) -> u32 {
        self.choices()
            .into_iter()
            .rfind(|d| *d <= wanted)
            .unwrap_or(0)
    }
}

// ---------------------------------------------------------------- settings

/// Whether this machine has no screen: the daemon then opens no browser and tells agents to ask the user to run
/// `vaultwarden-mcp-broker watch` or `vaultwarden-mcp-broker unlock` in a terminal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeadlessMode {
    /// Decide by the session: no desktop (Windows session 0), no `DISPLAY` (Linux) means no screen.
    #[default]
    #[serde(rename = "auto")]
    Auto,
    /// No screen, whatever the session says.
    #[serde(rename = "true")]
    On,
    /// A screen is there, whatever the session says.
    #[serde(rename = "false")]
    Off,
}

impl HeadlessMode {
    /// Parses `auto`, `true` or `false`.
    #[must_use]
    pub fn parse(s: &str) -> Option<HeadlessMode> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(HeadlessMode::Auto),
            "true" => Some(HeadlessMode::On),
            "false" => Some(HeadlessMode::Off),
            _ => None,
        }
    }

    /// The name used in `settings.json`, the API and the CLI.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            HeadlessMode::Auto => "auto",
            HeadlessMode::On => "true",
            HeadlessMode::Off => "false",
        }
    }

    /// Whether the machine counts as one without a screen (`auto` looks at the session).
    #[must_use]
    pub fn resolve(self) -> bool {
        self.resolve_with(None)
    }

    /// Like [`HeadlessMode::resolve`]; `screen` replaces the look at the session (tests, and a daemon that is told).
    #[must_use]
    pub fn resolve_with(self, screen: Option<bool>) -> bool {
        match self {
            HeadlessMode::On => true,
            HeadlessMode::Off => false,
            HeadlessMode::Auto => !screen.unwrap_or_else(crate::sys::graphical_session),
        }
    }
}

/// What the daemon does about a new release.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdatePolicy {
    /// Check, download, verify and install by itself when nothing is waiting for an answer. An explicit choice:
    /// code arrives without a question, so it is never the default.
    #[serde(rename = "auto")]
    Auto,
    /// Check and tell (the default); installing is the user's click or command, a forced update too.
    #[default]
    #[serde(rename = "notify")]
    Notify,
    /// No checks.
    #[serde(rename = "off")]
    Off,
}

impl UpdatePolicy {
    /// Parses `auto`, `notify` or `off`.
    #[must_use]
    pub fn parse(s: &str) -> Option<UpdatePolicy> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(UpdatePolicy::Auto),
            "notify" => Some(UpdatePolicy::Notify),
            "off" => Some(UpdatePolicy::Off),
            _ => None,
        }
    }

    /// The name used in `settings.json`, the API and the CLI.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            UpdatePolicy::Auto => "auto",
            UpdatePolicy::Notify => "notify",
            UpdatePolicy::Off => "off",
        }
    }
}

/// Whether a person answers the approval questions of the agents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApprovalMode {
    /// A person answers (the default): once, always for a site, or deny.
    #[default]
    #[serde(rename = "ask")]
    Ask,
    /// Unattended: every call is allowed without a question (the audit trail marks it `allowed_auto`). Host binding,
    /// the locked vault and the scrubbing of the output stay as they are.
    #[serde(rename = "allow_all")]
    AllowAll,
}

impl ApprovalMode {
    /// Parses `ask` or `allow_all`.
    #[must_use]
    pub fn parse(s: &str) -> Option<ApprovalMode> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ask" => Some(ApprovalMode::Ask),
            "allow_all" => Some(ApprovalMode::AllowAll),
            _ => None,
        }
    }

    /// The name used in `settings.json`, the API and the CLI.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ApprovalMode::Ask => "ask",
            ApprovalMode::AllowAll => "allow_all",
        }
    }
}

/// Whether the operating system asks the person before key material leaves and before a protection is weakened
/// (docs/user-verification.md). The default is that nobody asks: a process of the same operating system user can read
/// the key store anyway, so the question would stop only the work of the person.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UserVerification {
    /// Nothing is asked (the default). Who called is still written to the audit trail.
    #[default]
    #[serde(rename = "off")]
    Off,
    /// Strict mode, opt-in: Windows Hello, the password prompt, polkit or a dialog with a code on the screen.
    #[serde(rename = "ask")]
    Ask,
}

impl UserVerification {
    /// Parses `off` or `ask`.
    #[must_use]
    pub fn parse(s: &str) -> Option<UserVerification> {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" => Some(UserVerification::Off),
            "ask" => Some(UserVerification::Ask),
            _ => None,
        }
    }

    /// The name used in `settings.json`, the API and the CLI.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            UserVerification::Off => "off",
            UserVerification::Ask => "ask",
        }
    }
}

/// The approval mode a fresh installation starts with. One line to change it; the first-run step of the window
/// preselects it (`approval_default` in the status) and shows the notice `wizard.requests.defaultNotice` when it is
/// not `ask`.
pub const DEFAULT_APPROVAL_MODE: ApprovalMode = ApprovalMode::Ask;

/// The durations of the timed unattended mode, as the window and `--for` name them.
pub const ALLOW_ALL_DURATIONS: [(&str, u64); 3] = [("1h", 3_600), ("24h", 86_400), ("7d", 604_800)];

/// Parses an unattended duration: `1h`, `24h`, `7d`; `forever` and the empty string mean until it is turned off
/// (`Ok(None)`).
///
/// # Errors
/// `Err(())` for anything else.
#[allow(clippy::result_unit_err)]
pub fn parse_allow_all_for(s: &str) -> Result<Option<std::time::Duration>, ()> {
    let s = s.trim().to_ascii_lowercase();
    if s.is_empty() || s == "forever" {
        return Ok(None);
    }
    ALLOW_ALL_DURATIONS
        .iter()
        .find(|(n, _)| *n == s)
        .map(|(_, secs)| Some(std::time::Duration::from_secs(*secs)))
        .ok_or(())
}

/// The longest end of the unattended mode that the daemon itself sets (7 days); a later one in the file was
/// not written by it.
pub const ALLOW_ALL_MAX: std::time::Duration = std::time::Duration::from_secs(604_800);

/// A change of the settings that takes protection away. Each needs the verification of the person from every way in
/// (the window, the terminal and the installer) while the strict mode is on; in the default mode nothing is asked
/// (docs/user-verification.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weakening {
    /// Questions on the first use are turned off.
    AskOnFirstUse,
    /// The binding of a value to the host of the item is turned off.
    BindHost,
    /// The unattended mode comes on, or its end moves away.
    Unattended,
    /// Updates install themselves.
    AutoUpdate,
    /// The program stops looking for updates: a fixed version stays, security fixes and a required update included.
    UpdatesOff,
    /// The saved sign-in is kept longer than the default.
    Retention,
    /// The vault locks after a longer idle time, or never.
    IdleLock,
    /// The vault password goes to another server from now on.
    ServerAddress,
    /// The machine is declared to have no screen: the verification itself would no longer find one.
    Headless,
    /// The strict mode is turned back to `off`: nothing asks the person from now on.
    UserVerification,
}

impl Weakening {
    /// The key of the sentence in the dictionary (`daemon.verify.weaken.<key>`).
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Weakening::AskOnFirstUse => "askOnFirstUse",
            Weakening::BindHost => "bindHost",
            Weakening::Unattended => "unattended",
            Weakening::AutoUpdate => "autoUpdate",
            Weakening::UpdatesOff => "updatesOff",
            Weakening::Retention => "retention",
            Weakening::IdleLock => "idleLock",
            Weakening::ServerAddress => "serverAddress",
            Weakening::Headless => "headless",
            Weakening::UserVerification => "userVerification",
        }
    }
}

/// What `new` takes away from `old`. Empty: the change is not a weakening.
#[must_use]
pub fn weakenings(old: &Settings, new: &Settings) -> Vec<Weakening> {
    let mut v = Vec::new();
    if old.ask_on_first_use && !new.ask_on_first_use {
        v.push(Weakening::AskOnFirstUse);
    }
    if old.bind_host && !new.bind_host {
        v.push(Weakening::BindHost);
    }
    if crate::http::allow_all_widened(old, new) {
        v.push(Weakening::Unattended);
    }
    if old.update_policy != UpdatePolicy::Auto && new.update_policy == UpdatePolicy::Auto {
        v.push(Weakening::AutoUpdate);
    }
    if old.update_policy != UpdatePolicy::Off && new.update_policy == UpdatePolicy::Off {
        v.push(Weakening::UpdatesOff);
    }
    // longer than before and longer than the default (7 days): a longer period is more time for a copy of
    // `session.bin` to be useful; shortening, or going up to the default, is not asked
    // (`0`, until the daemon stops, is the shortest and is smaller than any number of days)
    if new.retention_days > old.retention_days
        && new.retention_days > Settings::default().retention_days
    {
        v.push(Weakening::Retention);
    }
    // a longer time before the vault locks by itself (`0` is never, the longest)
    let idle = |m: u32| if m == 0 { u32::MAX } else { m };
    if idle(new.idle_lock_minutes) > idle(old.idle_lock_minutes) {
        v.push(Weakening::IdleLock);
    }
    if !old.server.is_empty() && new.server != old.server {
        v.push(Weakening::ServerAddress);
    }
    if old.headless != HeadlessMode::On && new.headless == HeadlessMode::On {
        v.push(Weakening::Headless);
    }
    if old.user_verification == UserVerification::Ask
        && new.user_verification == UserVerification::Off
    {
        v.push(Weakening::UserVerification);
    }
    v
}

/// The `headless` mode written in a settings file (the installer reads it before a daemon exists); `Auto` when
/// the file or the field is missing.
#[must_use]
pub fn headless_mode_in(path: &Path) -> HeadlessMode {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| {
            v.get("headless")
                .and_then(|h| h.as_str().and_then(HeadlessMode::parse))
        })
        .unwrap_or_default()
}

/// Whether the strict mode is on for the data of a program that is not running (the installer reads it before a
/// daemon exists): the administrator's policy pins it, or the settings file asks for it. Anything unreadable is the
/// default, `off`.
#[must_use]
pub fn strict_in(settings: &Path, policy: &Path) -> bool {
    if Policy::load(policy).user_verification_ask {
        return true;
    }
    std::fs::read(settings)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get("user_verification")?.as_str().map(str::to_string))
        .is_some_and(|v| v == "ask")
}

/// The user's settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// File format version.
    pub version: u32,
    /// Vaultwarden server URL.
    pub server: String,
    /// Account e-mail.
    pub email: String,
    /// Retention offered by default in the unlock dialog.
    pub retention_days: u32,
    /// Ask on the first use of a (client, record, scope).
    pub ask_on_first_use: bool,
    /// Release a value over HTTP only to a host from the record's URIs.
    pub bind_host: bool,
    /// Lock after this many idle minutes (`0`: never).
    pub idle_lock_minutes: u32,
    /// Device identifier presented to the server (kept so that Vaultwarden lists one device).
    pub device_id: String,
    /// A machine without a screen (`auto`, `true`, `false`).
    pub headless: HeadlessMode,
    /// What to do about a new release (`auto`, `notify`, `off`).
    pub update_policy: UpdatePolicy,
    /// Language of the texts: `auto` (follow the system) or a language id (`en`, `ru`, `pt-BR`, ...).
    pub language: String,
    /// `ask` (default) or `allow_all` (unattended). A person switches it, in the window or in a terminal.
    pub approval_mode: ApprovalMode,
    /// The end of the unattended mode, RFC 3339 (`None`: until a person turns it off). Meaningful only with
    /// `allow_all`; once it has passed the daemon goes back to `ask` by itself.
    pub allow_all_until: Option<String>,
    /// `off` (the default) or `ask`: whether the operating system asks the person before key material leaves and
    /// before a protection is weakened. Turning it on needs nothing; turning it back off while it is on is
    /// verified. An administrator's `policy.json` may pin `ask`.
    pub user_verification: UserVerification,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            version: 1,
            server: String::new(),
            email: String::new(),
            retention_days: 7,
            ask_on_first_use: true,
            bind_host: true,
            idle_lock_minutes: 0,
            device_id: String::new(),
            headless: HeadlessMode::Auto,
            update_policy: UpdatePolicy::Notify,
            language: i18n::AUTO.to_string(),
            approval_mode: DEFAULT_APPROVAL_MODE,
            allow_all_until: None,
            user_verification: UserVerification::Off,
        }
    }
}

/// The `language` written in a settings file (`auto`, or a language id): read without a running daemon, for the
/// entry points that choose the language before they do anything else. `None` when there is no file, no field or
/// an invalid value.
#[must_use]
pub fn read_language_setting(path: &Path) -> Option<String> {
    let v = serde_json::from_slice::<serde_json::Value>(&std::fs::read(path).ok()?).ok()?;
    let lang = v.get("language")?.as_str()?;
    i18n::is_valid_setting(lang).then(|| lang.to_string())
}

/// A rejected settings value, with the field and a message in the language of the daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid {
    /// Field name.
    pub field: &'static str,
    /// Text for the user.
    pub message: String,
}

/// Checks a server URL: `https://`, or `http://` to a loopback host.
///
/// # Errors
/// A message for the user.
pub fn check_server(url: &str) -> Result<(), String> {
    let bad = || i18n::t!("daemon.settings.serverHttps");
    let url = url.trim();
    let (scheme, rest) = url.split_once("://").ok_or_else(bad)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty()
        || authority.contains('@')
        || authority
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(i18n::t!("daemon.settings.serverInvalid"));
    }
    match scheme.to_ascii_lowercase().as_str() {
        "https" => Ok(()),
        "http" => {
            let host = if let Some(r) = authority.strip_prefix('[') {
                r.split(']').next().unwrap_or("")
            } else {
                authority.rsplit_once(':').map_or(authority, |(h, _)| h)
            };
            if host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1" {
                Ok(())
            } else {
                Err(bad())
            }
        }
        _ => Err(bad()),
    }
}

/// Checks an e-mail loosely (the server decides whether the account exists).
///
/// # Errors
/// A message for the user.
pub fn check_email(email: &str) -> Result<(), String> {
    let e = email.trim();
    let ok = e.len() <= 254
        && e.split_once('@').is_some_and(|(l, d)| {
            !l.is_empty() && d.contains('.') && !e.contains(char::is_whitespace)
        });
    if ok {
        Ok(())
    } else {
        Err(i18n::t!("daemon.settings.emailInvalid"))
    }
}

impl Settings {
    /// Validates the values the user can change.
    ///
    /// # Errors
    /// The first invalid field.
    pub fn validate(&self, policy: &Policy) -> Result<(), Invalid> {
        if !self.server.is_empty() {
            check_server(&self.server).map_err(|message| Invalid {
                field: "server",
                message,
            })?;
        }
        if !self.email.is_empty() {
            check_email(&self.email).map_err(|message| Invalid {
                field: "email",
                message,
            })?;
        }
        if !policy.allows(self.retention_days) {
            return Err(Invalid {
                field: "retention_days",
                message: i18n::t!(
                    "daemon.settings.retentionChoices",
                    choices = RETENTION_CHOICES.map(|d| d.to_string()).join(", "),
                    count = policy.max_retention_days
                ),
            });
        }
        if policy.user_verification_ask && self.user_verification != UserVerification::Ask {
            return Err(Invalid {
                field: "user_verification",
                message: i18n::t!("daemon.settings.userVerificationPinned"),
            });
        }
        if self.idle_lock_minutes > 1440 {
            return Err(Invalid {
                field: "idle_lock_minutes",
                message: i18n::t!("daemon.settings.idleLockRange"),
            });
        }
        if !i18n::is_valid_setting(&self.language) {
            return Err(Invalid {
                field: "language",
                message: language_invalid_text(),
            });
        }
        if let Some(u) = &self.allow_all_until
            && (self.approval_mode != ApprovalMode::AllowAll
                || crate::clock::parse_rfc3339(u).is_none())
        {
            return Err(Invalid {
                field: "allow_all_until",
                message: i18n::t!("daemon.settings.allowAllUntilInvalid"),
            });
        }
        Ok(())
    }
}

/// The settings file in memory.
pub struct SettingsStore {
    /// Held by whoever reads the settings, changes a copy and writes it back (`txn`).
    txn: Mutex<()>,
    path: PathBuf,
    cur: RwLock<Settings>,
    integrity: Option<std::sync::Arc<Integrity>>,
}

/// The file name the checksum is recorded under.
const SETTINGS_FILE: &str = "settings.json";
/// The name under which the strict mode is sealed in the integrity record (`ask` when it is on).
const USER_VERIFICATION_MARK: &str = "user_verification";
const DECISIONS_FILE: &str = "decisions.json";

/// The text of a rejected `language`: the values that are accepted.
#[must_use]
pub fn language_invalid_text() -> String {
    let ids: Vec<&str> = i18n::Lang::ALL.iter().map(|l| l.id()).collect();
    i18n::t!(
        "daemon.settings.languageInvalid",
        values = format!("{}, {}", i18n::AUTO, ids.join(", "))
    )
}

/// What the daemon says when it finds `settings.json` changed outside of itself.
#[must_use]
pub fn settings_tampered_text() -> String {
    i18n::t!("daemon.settings.tampered")
}

/// What the daemon says when it finds `decisions.json` changed outside of itself.
#[must_use]
pub fn decisions_tampered_text() -> String {
    i18n::t!("daemon.settings.decisionsTampered")
}

impl SettingsStore {
    /// Loads `path`; a missing or unreadable file gives the defaults (the next save rewrites it).
    #[must_use]
    pub fn load(path: impl Into<PathBuf>, policy: &Policy) -> Self {
        Self::load_checked(path, policy, None).0
    }

    /// Like [`SettingsStore::load`], and checks the file against its checksum. A file changed outside of the
    /// daemon is replaced by the defaults; the second part of the answer is the notice for the user.
    #[must_use]
    pub fn load_checked(
        path: impl Into<PathBuf>,
        policy: &Policy,
        integrity: Option<std::sync::Arc<Integrity>>,
    ) -> (Self, Option<String>) {
        let path = path.into();
        let bytes = std::fs::read(&path).ok();
        let mut notice = None;
        let mut s: Settings = Settings::default();
        let mut tampered = integrity
            .as_ref()
            .is_some_and(|i| i.check(SETTINGS_FILE, bytes.as_deref()) == Verdict::Tampered);
        // the unattended mode is new: a file that says it is on, and that the daemon cannot show it wrote itself
        // (no checksum recorded: both files of the check were removed, or this is a first start), is not believed
        if !tampered
            && let (Some(i), Some(b)) = (&integrity, &bytes)
            && serde_json::from_slice::<Settings>(b)
                .is_ok_and(|f| f.approval_mode == ApprovalMode::AllowAll)
            && !i.is_recorded(SETTINGS_FILE, b)
        {
            tampered = true;
        }
        if tampered {
            notice = Some(settings_tampered_text());
            // the strict mode survives an edit: the daemon recorded a checksum of the word `ask` when it saved it, so a
            // file edited to `off`, damaged or deleted does not turn it off; an edited file that asks for more
            // care is believed too (a limit: removing the key and the record together makes everything untrusted)
            let sealed = integrity
                .as_ref()
                .is_some_and(|i| i.is_recorded(USER_VERIFICATION_MARK, b"ask"));
            let asked = bytes
                .as_deref()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(b).ok())
                .and_then(|v| v.get("user_verification")?.as_str().map(str::to_string))
                .is_some_and(|v| v == "ask");
            if sealed || asked {
                s.user_verification = UserVerification::Ask;
            }
        } else if let Some(b) = &bytes {
            s = serde_json::from_slice(b).unwrap_or_default();
        }
        if policy.user_verification_ask {
            s.user_verification = UserVerification::Ask;
        }
        if !policy.allows(s.retention_days) {
            s.retention_days = policy.clamp(s.retention_days);
        }
        if !i18n::is_valid_setting(&s.language) {
            s.language = i18n::AUTO.to_string();
        }
        let store = SettingsStore {
            txn: Mutex::new(()),
            path,
            cur: RwLock::new(s),
            integrity,
        };
        if tampered {
            // the safe settings replace the edited file and are recorded
            let cur = store.get();
            let _ = store.set(cur);
        } else if let (Some(i), Some(b)) = (&store.integrity, &bytes) {
            i.record(SETTINGS_FILE, b);
        }
        (store, notice)
    }

    /// The lock of a read-modify-write: a writer that takes a copy with [`SettingsStore::get`], changes it and
    /// saves it with [`SettingsStore::set`] holds this meanwhile, so that no writer saves a copy that an
    /// earlier writer has already made stale (a mode that a person turned off must not come back). Not
    /// re-entrant, and not to be held across an `await`.
    pub fn txn(&self) -> std::sync::MutexGuard<'_, ()> {
        self.txn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A copy of the current settings.
    #[must_use]
    pub fn get(&self) -> Settings {
        self.cur
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Replaces the settings and saves them.
    ///
    /// # Errors
    /// When the file cannot be written.
    pub fn set(&self, s: Settings) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(&s).map_err(std::io::Error::other)?;
        fsutil::write_private(&self.path, &bytes)?;
        if let Some(i) = &self.integrity {
            i.record(SETTINGS_FILE, &bytes);
            i.record(
                USER_VERIFICATION_MARK,
                s.user_verification.as_str().as_bytes(),
            );
        }
        *self.cur.write().unwrap_or_else(PoisonError::into_inner) = s;
        Ok(())
    }
}

impl engine::SettingsSource for SettingsStore {
    fn settings(&self) -> engine::Settings {
        let s = self.get();
        engine::Settings {
            ask_on_first_use: s.ask_on_first_use,
            bind_host: s.bind_host,
            // the end of a timed mode is judged by `AllowAll`, which the engine does not see; the daemon tells its
            // clients through `WireSettings`
            allow_all: false,
        }
    }
}

// ---------------------------------------------------------------- decisions

/// One stored "always" decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredDecision {
    /// Identifier for revocation.
    pub id: String,
    /// The agent.
    pub client: String,
    /// The record.
    pub item: String,
    /// Scope: `http:host`, `exec`, `write_file`, `mcp:name`.
    pub scope: String,
    /// Always `allow_always`.
    pub decision: String,
    /// When the user decided, RFC 3339.
    pub created: String,
}

#[derive(Serialize, Deserialize, Default)]
struct DecisionsFile {
    version: u32,
    items: Vec<StoredDecision>,
}

/// `decisions.json`: the "always" decisions, one per (client, record, scope).
pub struct DecisionsFileStore {
    path: PathBuf,
    items: Mutex<Vec<StoredDecision>>,
    clock: std::sync::Arc<dyn Clock>,
    integrity: Option<std::sync::Arc<Integrity>>,
}

impl DecisionsFileStore {
    /// Loads `path` (missing or damaged file: empty).
    #[must_use]
    pub fn load(path: impl Into<PathBuf>, clock: std::sync::Arc<dyn Clock>) -> Self {
        Self::load_checked(path, clock, None).0
    }

    /// Like [`DecisionsFileStore::load`], and checks the file against its checksum: a file changed outside of
    /// the daemon is emptied. Decisions for `exec`, `write_file` and wrapped MCP tools (an older version
    /// stored them) are dropped: "always" exists for HTTP hosts only. The second part is the notice.
    #[must_use]
    pub fn load_checked(
        path: impl Into<PathBuf>,
        clock: std::sync::Arc<dyn Clock>,
        integrity: Option<std::sync::Arc<Integrity>>,
    ) -> (Self, Option<String>) {
        let path = path.into();
        let bytes = std::fs::read(&path).ok();
        let tampered = integrity
            .as_ref()
            .is_some_and(|i| i.check(DECISIONS_FILE, bytes.as_deref()) == Verdict::Tampered);
        let mut items: Vec<StoredDecision> = if tampered {
            Vec::new()
        } else {
            bytes
                .as_deref()
                .and_then(|b| serde_json::from_slice::<DecisionsFile>(b).ok())
                .map(|f| f.items)
                .unwrap_or_default()
        };
        let before = items.len();
        items.retain(|d| d.scope.starts_with("http:"));
        let pruned = items.len() != before;
        let store = DecisionsFileStore {
            path,
            items: Mutex::new(items.clone()),
            clock,
            integrity,
        };
        if tampered || pruned {
            store.save(&items);
        } else if let (Some(i), Some(b)) = (&store.integrity, &bytes) {
            i.record(DECISIONS_FILE, b);
        }
        (store, tampered.then(decisions_tampered_text))
    }

    fn save(&self, items: &[StoredDecision]) {
        let f = DecisionsFile {
            version: 1,
            items: items.to_vec(),
        };
        if let Ok(b) = serde_json::to_vec_pretty(&f)
            && fsutil::write_private(&self.path, &b).is_ok()
            && let Some(i) = &self.integrity
        {
            i.record(DECISIONS_FILE, &b);
        }
    }

    /// All stored decisions.
    #[must_use]
    pub fn list(&self) -> Vec<StoredDecision> {
        self.items
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Revokes a decision; false when there is none with this id.
    pub fn revoke(&self, id: &str) -> bool {
        let mut g = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        let before = g.len();
        g.retain(|d| d.id != id);
        let removed = g.len() != before;
        if removed {
            self.save(&g);
        }
        removed
    }
}

impl DecisionStore for DecisionsFileStore {
    fn get(&self, client: &str, item: &str, scope: &str) -> Option<Decision> {
        self.items
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|d| d.client == client && d.item == item && d.scope == scope)
            .then_some(Decision::AllowAlways)
    }

    fn put(&self, client: &str, item: &str, scope: &str, d: Decision) {
        // "always" is for an HTTP host only
        if d != Decision::AllowAlways || !engine::always_allowed_scope(scope) {
            return;
        }
        let mut g = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        if g.iter()
            .any(|x| x.client == client && x.item == item && x.scope == scope)
        {
            return;
        }
        let now: SystemTime = self.clock.now();
        g.push(StoredDecision {
            id: fsutil::random_hex(6).unwrap_or_default(),
            client: client.to_string(),
            item: item.to_string(),
            scope: scope.to_string(),
            decision: "allow_always".into(),
            created: rfc3339(now),
        });
        self.save(&g);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::clock::SystemClock;

    #[test]
    fn policy_ceiling() {
        let dir = engine::testkit::tmp_dir();
        assert_eq!(Policy::load(&dir.join("none.json")).max_retention_days, 30);
        std::fs::write(dir.join("p.json"), r#"{"max_retention_days":7}"#).unwrap();
        let p = Policy::load(&dir.join("p.json"));
        assert!(p.allows(7) && p.allows(0) && !p.allows(14) && !p.allows(5));
        assert_eq!(p.choices(), vec![0, 1, 3, 7]);
        assert_eq!(p.clamp(30), 7);
        std::fs::write(dir.join("bad.json"), "{{").unwrap();
        let b = Policy::load(&dir.join("bad.json"));
        assert!(b.invalid && b.choices() == vec![0]);
    }

    #[test]
    fn settings_roundtrip_and_validation() {
        let dir = engine::testkit::tmp_dir();
        let pol = Policy::default();
        let st = SettingsStore::load(dir.join("settings.json"), &pol);
        let mut s = st.get();
        assert!(
            s.ask_on_first_use && s.bind_host && s.retention_days == 7 && s.idle_lock_minutes == 0
        );
        s.server = "https://vw.example".into();
        s.email = "a@b.example".into();
        st.set(s.clone()).unwrap();
        let again = SettingsStore::load(dir.join("settings.json"), &pol);
        assert_eq!(again.get(), s);
        s.server = "http://evil.example".into();
        assert_eq!(s.validate(&pol).unwrap_err().field, "server");
        s.server = "http://127.0.0.1:8000".into();
        assert!(s.validate(&pol).is_ok());
        s.retention_days = 5;
        assert_eq!(s.validate(&pol).unwrap_err().field, "retention_days");
    }

    #[test]
    fn user_verification_is_off_by_default_and_turning_it_off_is_a_weakening() {
        let off = Settings::default();
        assert_eq!(off.user_verification, UserVerification::Off);
        let ask = Settings {
            user_verification: UserVerification::Ask,
            ..Settings::default()
        };
        // strengthening asks nothing; going back asks
        assert!(weakenings(&off, &ask).is_empty());
        assert_eq!(weakenings(&ask, &off), vec![Weakening::UserVerification]);
        assert!(weakenings(&ask, &ask).is_empty() && weakenings(&off, &off).is_empty());
        for (text, want) in [
            ("off", Some(UserVerification::Off)),
            (" ASK ", Some(UserVerification::Ask)),
            ("true", None),
            ("", None),
        ] {
            assert_eq!(UserVerification::parse(text), want, "{text:?}");
        }
    }

    #[test]
    fn the_policy_pins_ask_from_any_file_and_ignores_the_old_off() {
        let dir = engine::testkit::tmp_dir();
        for (body, pinned) in [
            (r#"{"user_verification":"ask"}"#, true),
            (r#"{"user_verification":" Ask "}"#, true),
            (r#"{"user_verification":"off"}"#, false),
            (r#"{"user_verification":"whatever"}"#, false),
            (r#"{"max_retention_days":7}"#, false),
        ] {
            std::fs::write(dir.join("p.json"), body).unwrap();
            let p = Policy::load(&dir.join("p.json"));
            assert_eq!(p.user_verification_ask, pinned, "{body}");
        }
        // a damaged file does not pin: the ceiling falls to zero instead
        std::fs::write(dir.join("p.json"), "{{").unwrap();
        assert!(!Policy::load(&dir.join("p.json")).user_verification_ask);
    }

    #[test]
    fn a_pinned_policy_wins_over_the_file_and_forbids_off() {
        let dir = engine::testkit::tmp_dir();
        let pol = Policy {
            user_verification_ask: true,
            ..Policy::default()
        };
        // the file says off, the policy says ask
        let st = SettingsStore::load(dir.join("settings.json"), &pol);
        assert_eq!(st.get().user_verification, UserVerification::Ask);
        let mut s = st.get();
        s.user_verification = UserVerification::Off;
        assert_eq!(s.validate(&pol).unwrap_err().field, "user_verification");
        assert!(s.validate(&Policy::default()).is_ok());
    }

    #[test]
    fn an_edited_settings_file_keeps_the_strict_mode_it_asks_for() {
        let dir = engine::testkit::tmp_dir();
        let path = dir.join("settings.json");
        let paths = crate::paths::Paths::new(dir.join("data"));
        crate::fsutil::ensure_private_dir(&paths.dir).unwrap();
        let integrity = std::sync::Arc::new(Integrity::open(&paths, None));
        let pol = Policy::default();
        let (st, _) = SettingsStore::load_checked(&path, &pol, Some(integrity.clone()));
        let mut s = st.get();
        s.user_verification = UserVerification::Ask;
        s.bind_host = true;
        st.set(s).unwrap();
        // an edit outside the daemon: the safe defaults come back, the stricter choice stays
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push(' ');
        std::fs::write(&path, text).unwrap();
        let (again, notice) = SettingsStore::load_checked(&path, &pol, Some(integrity));
        assert!(notice.is_some(), "the edit was not noticed");
        assert_eq!(again.get().user_verification, UserVerification::Ask);
        assert!(again.get().ask_on_first_use);
    }

    #[test]
    fn decisions_persist_and_revoke() {
        let dir = engine::testkit::tmp_dir();
        let c: Arc<dyn Clock> = Arc::new(SystemClock);
        let d = DecisionsFileStore::load(dir.join("decisions.json"), c.clone());
        let scope = "http:example.com";
        assert_eq!(d.get("a", "i", scope), None);
        d.put("a", "i", scope, Decision::AllowOnce);
        assert_eq!(d.get("a", "i", scope), None);
        d.put("a", "i", scope, Decision::AllowAlways);
        d.put("a", "i", scope, Decision::AllowAlways);
        assert_eq!(d.list().len(), 1);
        // exec, write_file and wrapped MCP tools have no "always"
        for s in ["exec", "write_file", "mcp:playwright"] {
            d.put("a", "i", s, Decision::AllowAlways);
            assert_eq!(d.get("a", "i", s), None, "{s}");
        }
        assert_eq!(d.list().len(), 1);
        let d2 = DecisionsFileStore::load(dir.join("decisions.json"), c);
        assert_eq!(d2.get("a", "i", scope), Some(Decision::AllowAlways));
        let id = d2.list()[0].id.clone();
        assert!(d2.revoke(&id));
        assert!(!d2.revoke(&id));
        assert_eq!(d2.get("a", "i", scope), None);
    }
}
