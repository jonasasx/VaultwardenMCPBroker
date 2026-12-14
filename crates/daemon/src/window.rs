//! The management window as seen by the daemon: one-time login tokens, window sessions, "is the window open",
//! the throttled opening of the browser and the confirmation codes of changes that weaken the protection.
//!
//! The window is served over HTTP on 127.0.0.1, which any session of the machine reaches. The daemon itself puts
//! something on a screen (a browser, a notification) only when its own session is the one of the user at the
//! console ([`Window::shows_ui`]); a person who asks for the window (`open`) gets the address and starts the
//! browser in the session where he sits ([`Window::url_for_user`]). In every other case the daemon only tells the
//! agent what to ask the user and reports the state.
//!
//! Every token and every session is journalled with the agent that asked for it, when there is one. A session
//! remembers whether an agent opened it (`opened_by_agent`) and when it was created: changes that weaken the
//! protection need a session that is fresh and was not opened by an agent.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use serde_json::json;

use crate::audit::AuditLog;
use crate::clock::Clock;
use crate::fsutil;

/// Lifetime of a one-time login token. The token is single-use as well.
pub const TOKEN_TTL: Duration = Duration::from_secs(30);
/// Lifetime of a window session.
pub const SESSION_TTL: Duration = Duration::from_secs(12 * 3600);
/// A session younger than this may change the settings that weaken the protection.
pub const FRESH_SESSION: Duration = Duration::from_secs(10 * 60);
/// Lifetime of a confirmation code.
pub const CONFIRM_TTL: Duration = Duration::from_secs(120);
/// Wrong attempts before a confirmation code is void.
pub const CONFIRM_TRIES: u32 = 3;
/// The window counts as open while the page polled the API this recently.
pub const OPEN_WINDOW: Duration = Duration::from_secs(20);
/// Minimum interval between two automatic openings.
pub const REOPEN_EVERY: Duration = Duration::from_secs(60);

/// Starts the default browser on `url` in the session of the calling process. The address appears in no output
/// and in no helper process: on Windows `ShellExecute` hands it to the registered handler.
///
/// # Errors
/// When the system refuses to start a handler.
pub fn launch_browser(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        // ShellExecute with the default handler of the URL: no helper process (`rundll32`, `cmd`) that carries
        // the address in its own command line
        crate::sys::shell_open(url)
    }
    #[cfg(not(windows))]
    {
        let mut cmd;
        #[cfg(target_os = "macos")]
        {
            cmd = std::process::Command::new("open");
            cmd.arg(url);
        }
        #[cfg(not(target_os = "macos"))]
        {
            cmd = std::process::Command::new("xdg-open");
            cmd.arg(url);
        }
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let mut child = cmd.spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

/// Opens a URL in the default browser.
pub trait Opener: Send + Sync {
    /// Opens `url`.
    fn open(&self, url: &str);
}

/// The system browser in the session of the daemon. Used only for what the daemon does on its own initiative
/// while its session is the one of the user at the console (a pending approval, a click on a notification); the
/// window that a person asks for is opened by the process that he started.
#[derive(Clone, Copy, Debug, Default)]
pub struct BrowserOpener;

impl Opener for BrowserOpener {
    fn open(&self, url: &str) {
        let _ = launch_browser(url);
    }
}

/// Shows a notification outside the browser: the user may be in another program when an agent asks.
pub trait Notifier: Send + Sync {
    /// Shows `text` under `title`; `on_click` runs when the user clicks the notification. It must not block.
    fn notify(&self, title: &str, text: &str, on_click: Box<dyn FnOnce() + Send>);
}

/// The system notification: a balloon from a hidden notification-area icon (a toast on current Windows). Other
/// systems show nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemNotifier;

impl Notifier for SystemNotifier {
    fn notify(&self, title: &str, text: &str, on_click: Box<dyn FnOnce() + Send>) {
        #[cfg(windows)]
        crate::sys::balloon(title, text, on_click);
        #[cfg(not(windows))]
        {
            let _ = (title, text, on_click);
        }
    }
}

/// Shows nothing (tests, development builds).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoNotifier;

impl Notifier for NoNotifier {
    fn notify(&self, _title: &str, _text: &str, _on_click: Box<dyn FnOnce() + Send>) {}
}

/// A friendly agent name for a notification.
fn agent_label(id: &str) -> String {
    match id {
        "claude-code" | "claude" => "Claude Code".into(),
        "codex" => "Codex".into(),
        "qwen-code" | "qwen" => "Qwen Code".into(),
        "agent-hub" | "agent_hub" | "agent-hub-validator" => "Agent Hub".into(),
        "" | "unknown" => i18n::t!("daemon.window.agentUnknown"),
        other => other.chars().filter(|c| !c.is_control()).take(40).collect(),
    }
}

/// Never opens anything (tests, `VW_MCP_BROKER_NO_BROWSER` of a development build).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoBrowser;

impl Opener for NoBrowser {
    fn open(&self, _url: &str) {}
}

/// What the daemon knows about a window session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionInfo {
    /// When the session was created.
    pub created: SystemTime,
    /// The agent that asked for the window this session came from (`None`: nobody recognised).
    pub opened_by_agent: Option<String>,
}

struct TokenRec {
    exp: SystemTime,
    initiator: Option<String>,
}

struct SessionRec {
    exp: SystemTime,
    info: SessionInfo,
}

struct ConfirmRec {
    code: String,
    exp: SystemTime,
    tries: u32,
}

/// State of the window.
pub struct Window {
    clock: Arc<dyn Clock>,
    opener: Arc<dyn Opener>,
    audit: OnceLock<Arc<AuditLog>>,
    notifier: OnceLock<Arc<dyn Notifier>>,
    headless: OnceLock<Arc<dyn Fn() -> bool + Send + Sync>>,
    console: OnceLock<Arc<dyn Fn() -> bool + Send + Sync>>,
    caller_screen: OnceLock<CallerScreen>,
    terminal_seen: Mutex<Option<SystemTime>>,
    port: AtomicU16,
    tokens: Mutex<HashMap<String, TokenRec>>,
    sessions: Mutex<HashMap<String, SessionRec>>,
    confirms: Mutex<HashMap<String, ConfirmRec>>,
    last_seen: Mutex<Option<SystemTime>>,
    last_open: Mutex<Option<SystemTime>>,
}

/// Whether a caller in a given session (`None`: unknown) has a screen.
type CallerScreen = Arc<dyn Fn(Option<u32>) -> bool + Send + Sync>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Window {
    /// A window state with the given opener.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>, opener: Arc<dyn Opener>) -> Self {
        Window {
            clock,
            opener,
            audit: OnceLock::new(),
            notifier: OnceLock::new(),
            headless: OnceLock::new(),
            console: OnceLock::new(),
            caller_screen: OnceLock::new(),
            terminal_seen: Mutex::new(None),
            port: AtomicU16::new(0),
            tokens: Mutex::new(HashMap::new()),
            sessions: Mutex::new(HashMap::new()),
            confirms: Mutex::new(HashMap::new()),
            last_seen: Mutex::new(None),
            last_open: Mutex::new(None),
        }
    }

    /// Where tokens and sessions are journalled (set once, by the daemon).
    pub fn set_audit(&self, a: Arc<AuditLog>) {
        let _ = self.audit.set(a);
    }

    /// Where "an agent is waiting" is announced outside the browser (set once, by the daemon).
    pub fn set_notifier(&self, n: Arc<dyn Notifier>) {
        let _ = self.notifier.set(n);
    }

    /// Where "this machine has no screen" comes from (set once, by the daemon: the `headless` setting and the
    /// session). Without it the machine counts as one with a screen.
    pub fn set_headless_source(&self, f: Arc<dyn Fn() -> bool + Send + Sync>) {
        let _ = self.headless.set(f);
    }

    /// Where "the session of the daemon is the one of the user at the console" comes from (set once, by the
    /// daemon). Without it the daemon counts as being there.
    pub fn set_console_source(&self, f: Arc<dyn Fn() -> bool + Send + Sync>) {
        let _ = self.console.set(f);
    }

    /// Where "this caller of `open_window` has a screen" comes from, given the session of the caller (set once,
    /// by the daemon: the `headless` setting, the session). Without it every caller has one.
    pub fn set_caller_screen_source(&self, f: CallerScreen) {
        let _ = self.caller_screen.set(f);
    }

    /// The daemon has no screen of its own to use: no browser is opened and nobody is notified; the agent is
    /// told to ask the user to open the window with the Start menu shortcut or to run
    /// `vaultwarden-mcp-broker watch` or `vaultwarden-mcp-broker unlock` in a terminal.
    #[must_use]
    pub fn is_headless(&self) -> bool {
        self.headless.get().is_some_and(|f| f())
    }

    /// The session of the daemon is the one of the user at the console.
    #[must_use]
    pub fn on_console(&self) -> bool {
        self.console.get().is_none_or(|f| f())
    }

    /// The daemon may put something on the screen by itself (a browser, a notification): it has a screen and
    /// shares the session of the user at the console. Otherwise a browser or a balloon would appear where nobody
    /// looks, or nowhere.
    #[must_use]
    pub fn shows_ui(&self) -> bool {
        !self.is_headless() && self.on_console()
    }

    /// Nobody is told on a screen that an agent waits: the daemon shows nothing itself ([`Window::shows_ui`] is
    /// false). The user can still open the window with the Start menu shortcut or work in a terminal.
    #[must_use]
    pub fn unattended(&self) -> bool {
        !self.shows_ui()
    }

    /// Whether a caller of `open_window` in `session` has a screen to open a browser on (the `headless` setting
    /// decides when it is `true` or `false`; `auto` looks at the session of the caller).
    #[must_use]
    pub fn caller_has_screen(&self, session: Option<u32>) -> bool {
        self.caller_screen.get().is_none_or(|f| f(session))
    }

    /// A terminal (`vaultwarden-mcp-broker watch`) asked the daemon for the queue just now.
    pub fn terminal_ping(&self) {
        *lock(&self.terminal_seen) = Some(self.clock.now());
    }

    /// Someone watches the requests in a terminal: a `watch` polled the queue within [`OPEN_WINDOW`].
    #[must_use]
    pub fn terminal_open(&self) -> bool {
        let now = self.clock.now();
        lock(&self.terminal_seen)
            .is_some_and(|t| now.duration_since(t).unwrap_or_default() < OPEN_WINDOW)
    }

    /// An agent waits for an answer. When the window is not open (nobody polls the API), shows a notification
    /// "An agent is waiting for your answer…" whose click opens the window; the login token is issued at the click, not
    /// here. The text names the agent and the record, never a value or a command. Returns whether a
    /// notification was requested.
    pub fn notify_pending(self: &Arc<Self>, agent: &str, item: &str) -> bool {
        if self.is_open() || self.port() == 0 || !self.shows_ui() {
            return false;
        }
        let Some(n) = self.notifier.get() else {
            return false;
        };
        let item: String = item.chars().filter(|c| !c.is_control()).take(60).collect();
        let text = i18n::t!(
            "daemon.window.pending",
            agent = agent_label(agent),
            item = item
        );
        let w = Arc::clone(self);
        n.notify(
            "Vaultwarden MCP Broker",
            &text,
            Box::new(move || {
                w.open_for_user("approvals", None);
            }),
        );
        true
    }

    fn journal(&self, note: &str, agent: &Option<String>, via: &str) {
        if let Some(a) = self.audit.get() {
            a.daemon_event(
                "window",
                &[
                    ("note", json!(note)),
                    ("agent", json!(agent)),
                    ("via", json!(via)),
                    ("status", json!("ok")),
                ],
            );
        }
    }

    /// The port of the local HTTP server.
    pub fn set_port(&self, p: u16) {
        self.port.store(p, Ordering::SeqCst);
    }

    /// The port of the local HTTP server (0 before it starts).
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port.load(Ordering::SeqCst)
    }

    /// A URL that logs the browser in once: `http://127.0.0.1:<port>/#token=...&view=<view>`.
    #[must_use]
    pub fn login_url(&self, view: &str) -> String {
        self.login_url_for(view, None, "auto")
    }

    /// Like [`Window::login_url`], noting which agent asked for the window (`initiator`) and through what
    /// (`via`: `open`, `auto`, `dev`). The issue is journalled.
    #[must_use]
    pub fn login_url_for(&self, view: &str, initiator: Option<&str>, via: &str) -> String {
        let token = fsutil::random_hex(32).unwrap_or_default();
        let now = self.clock.now();
        let initiator = initiator.map(str::to_string);
        {
            let mut t = lock(&self.tokens);
            t.retain(|_, r| r.exp > now);
            t.insert(
                token.clone(),
                TokenRec {
                    exp: now + TOKEN_TTL,
                    initiator: initiator.clone(),
                },
            );
        }
        self.journal("login token issued", &initiator, via);
        format!(
            "http://127.0.0.1:{}/#token={token}&view={view}",
            self.port()
        )
    }

    /// Exchanges a one-time token for a session id; the token dies on first use.
    #[must_use]
    pub fn redeem(&self, token: &str) -> Option<String> {
        let now = self.clock.now();
        let rec = lock(&self.tokens).remove(token)?;
        if rec.exp <= now {
            return None;
        }
        let id = fsutil::random_hex(32).ok()?;
        {
            let mut s = lock(&self.sessions);
            s.retain(|_, r| r.exp > now);
            s.insert(
                id.clone(),
                SessionRec {
                    exp: now + SESSION_TTL,
                    info: SessionInfo {
                        created: now,
                        opened_by_agent: rec.initiator.clone(),
                    },
                },
            );
        }
        self.journal("window session created", &rec.initiator, "token");
        Some(id)
    }

    /// The session with this id, when it is valid; a valid one marks the window as seen.
    #[must_use]
    pub fn session(&self, id: &str) -> Option<SessionInfo> {
        let now = self.clock.now();
        let info = lock(&self.sessions)
            .get(id)
            .filter(|r| r.exp > now)
            .map(|r| r.info.clone());
        if info.is_some() {
            *lock(&self.last_seen) = Some(now);
        }
        info
    }

    /// Whether the session id is valid; a valid one marks the window as seen.
    #[must_use]
    pub fn check_session(&self, id: &str) -> bool {
        self.session(id).is_some()
    }

    /// The session is younger than [`FRESH_SESSION`].
    #[must_use]
    pub fn is_fresh(&self, info: &SessionInfo) -> bool {
        self.clock
            .now()
            .duration_since(info.created)
            .is_ok_and(|age| age <= FRESH_SESSION)
    }

    /// Drops a session (sign-out).
    pub fn end_session(&self, id: &str) {
        lock(&self.sessions).remove(id);
        lock(&self.confirms).remove(id);
    }

    /// Issues a one-time confirmation code for the session (six digits, [`CONFIRM_TTL`]); the window shows it
    /// to the user, who types it back with the change. A new code replaces the old one.
    #[must_use]
    pub fn issue_confirm(&self, sid: &str) -> String {
        let n = fsutil::random_bytes(4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        let code = format!("{:06}", n % 1_000_000);
        lock(&self.confirms).insert(
            sid.to_string(),
            ConfirmRec {
                code: code.clone(),
                exp: self.clock.now() + CONFIRM_TTL,
                tries: 0,
            },
        );
        code
    }

    /// Checks and consumes the code of the session. A wrong code counts; after [`CONFIRM_TRIES`] the code is void.
    #[must_use]
    pub fn consume_confirm(&self, sid: &str, code: &str) -> bool {
        let now = self.clock.now();
        let mut c = lock(&self.confirms);
        let Some(rec) = c.get_mut(sid) else {
            return false;
        };
        if rec.exp <= now {
            c.remove(sid);
            return false;
        }
        if rec.code == code.trim() {
            c.remove(sid);
            return true;
        }
        rec.tries += 1;
        if rec.tries >= CONFIRM_TRIES {
            c.remove(sid);
        }
        false
    }

    /// The page polled the API recently.
    #[must_use]
    pub fn is_open(&self) -> bool {
        let now = self.clock.now();
        lock(&self.last_seen)
            .is_some_and(|t| now.duration_since(t).unwrap_or_default() < OPEN_WINDOW)
    }

    /// Opens the window in the browser unless it is open already or was opened less than a minute ago, and only
    /// when the daemon shows things on the screen of the user ([`Window::shows_ui`]).
    /// Returns true when the browser was started. This is the daemon's own initiative (a pending approval, a
    /// locked vault): the token is not attributed to any agent.
    pub fn request_open(&self, view: &str) -> bool {
        if self.is_open() || self.port() == 0 || !self.shows_ui() {
            return false;
        }
        let now = self.clock.now();
        {
            let mut lo = lock(&self.last_open);
            if lo.is_some_and(|t| now.duration_since(t).unwrap_or_default() < REOPEN_EVERY) {
                return false;
            }
            *lo = Some(now);
        }
        let url = self.login_url_for(view, None, "auto");
        self.opener.open(&url);
        true
    }

    /// Opens the window now, in the session of the daemon: the user clicked the notification that the daemon
    /// showed. Returns false before the server runs or when the daemon shows nothing itself.
    pub fn open_for_user(&self, view: &str, initiator: Option<&str>) -> bool {
        if self.port() == 0 || !self.shows_ui() {
            return false;
        }
        *lock(&self.last_open) = Some(self.clock.now());
        let url = self.login_url_for(view, initiator, "open");
        self.opener.open(&url);
        true
    }

    /// The address that logs a browser in once, for a person who asked for the window (`vaultwarden-mcp-broker
    /// open`, the Start menu shortcut). The daemon opens nothing: the caller starts the browser in the session
    /// where the person sits. Counts as the opening of the window for the throttle of automatic openings.
    /// `None` before the server runs.
    #[must_use]
    pub fn url_for_user(&self, view: &str, initiator: Option<&str>) -> Option<String> {
        if self.port() == 0 {
            return None;
        }
        *lock(&self.last_open) = Some(self.clock.now());
        Some(self.login_url_for(view, initiator, "open"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;

    struct Rec(Mutex<Vec<String>>);
    impl Opener for Rec {
        fn open(&self, url: &str) {
            lock(&self.0).push(url.to_string());
        }
    }

    fn token_of(url: &str) -> String {
        url.split("token=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap()
            .to_string()
    }

    #[test]
    fn token_is_single_use_and_lives_thirty_seconds() {
        let clock = Arc::new(ManualClock::new());
        let w = Window::new(clock.clone(), Arc::new(NoBrowser));
        w.set_port(1234);
        let tok = token_of(&w.login_url("approvals"));
        let sid = w.redeem(&tok).unwrap();
        assert!(w.redeem(&tok).is_none());
        assert!(w.check_session(&sid));
        assert!(!w.check_session("nope"));
        let t2 = token_of(&w.login_url("x"));
        clock.advance(Duration::from_secs(31));
        assert!(w.redeem(&t2).is_none(), "a token older than 30 s is void");
        assert_eq!(TOKEN_TTL, Duration::from_secs(30));
        let t3 = token_of(&w.login_url("x"));
        clock.advance(Duration::from_secs(29));
        assert!(w.redeem(&t3).is_some());
    }

    #[test]
    fn opening_is_throttled_and_skipped_when_open() {
        let clock = Arc::new(ManualClock::new());
        let rec = Arc::new(Rec(Mutex::new(Vec::new())));
        let w = Window::new(clock.clone(), rec.clone());
        w.set_port(1);
        assert!(w.request_open("approvals"));
        assert!(!w.request_open("approvals"));
        clock.advance(Duration::from_secs(59));
        assert!(!w.request_open("approvals"));
        clock.advance(Duration::from_secs(2));
        assert!(w.request_open("unlock"));
        assert_eq!(lock(&rec.0).len(), 2);
        assert!(lock(&rec.0)[1].ends_with("view=unlock"));
        // an open window suppresses opening
        let t = token_of(&w.login_url("x"));
        let sid = w.redeem(&t).unwrap();
        assert!(w.check_session(&sid) && w.is_open());
        clock.advance(Duration::from_secs(100));
        assert!(w.check_session(&sid));
        assert!(!w.request_open("approvals"));
        clock.advance(OPEN_WINDOW + Duration::from_secs(1));
        assert!(!w.is_open());
        assert!(w.request_open("approvals"));
    }

    #[test]
    fn the_session_remembers_who_opened_it_and_how_old_it_is() {
        let clock = Arc::new(ManualClock::new());
        let w = Window::new(clock.clone(), Arc::new(NoBrowser));
        w.set_port(1);
        let by_agent = w
            .redeem(&token_of(&w.login_url_for(
                "status",
                Some("claude-code"),
                "dev",
            )))
            .unwrap();
        let by_user = w.redeem(&token_of(&w.login_url("status"))).unwrap();
        assert_eq!(
            w.session(&by_agent).unwrap().opened_by_agent.as_deref(),
            Some("claude-code")
        );
        assert_eq!(w.session(&by_user).unwrap().opened_by_agent, None);
        let info = w.session(&by_user).unwrap();
        assert!(w.is_fresh(&info));
        clock.advance(FRESH_SESSION + Duration::from_secs(1));
        assert!(
            !w.is_fresh(&info),
            "a session older than 10 minutes is not fresh"
        );
        assert!(w.check_session(&by_user), "but it is still a valid session");
        clock.advance(SESSION_TTL);
        assert!(!w.check_session(&by_user));
    }

    #[test]
    fn the_daemon_shows_things_only_in_the_session_of_the_user() {
        let clock = Arc::new(ManualClock::new());
        let rec = Arc::new(Rec(Mutex::new(Vec::new())));
        let w = Arc::new(Window::new(clock.clone(), rec.clone()));
        w.set_port(1);
        let shown = Arc::new(Mutex::new(0usize));
        struct Count(Arc<Mutex<usize>>);
        impl Notifier for Count {
            fn notify(&self, _: &str, _: &str, _: Box<dyn FnOnce() + Send>) {
                *lock(&self.0) += 1;
            }
        }
        w.set_notifier(Arc::new(Count(shown.clone())));
        let here = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let h = here.clone();
        w.set_console_source(Arc::new(move || h.load(Ordering::SeqCst)));
        assert!(w.shows_ui() && !w.unattended());

        // in another session: no browser, no balloon, no opening by a click; the state says why
        here.store(false, Ordering::SeqCst);
        assert!(!w.shows_ui() && w.unattended() && !w.on_console() && !w.is_headless());
        assert!(!w.request_open("approvals"));
        assert!(!w.notify_pending("claude-code", "Item"));
        assert!(!w.open_for_user("approvals", None));
        assert_eq!((lock(&rec.0).len(), *lock(&shown)), (0, 0));

        // but a person who asks for the window gets his address, and the daemon still opens nothing
        let url = w.url_for_user("status", None).expect("an address");
        assert!(url.starts_with("http://127.0.0.1:1/#token=") && url.ends_with("view=status"));
        assert!(w.redeem(&token_of(&url)).is_some());
        assert_eq!(lock(&rec.0).len(), 0);

        // back at the console: everything as before
        here.store(true, Ordering::SeqCst);
        clock.advance(REOPEN_EVERY + Duration::from_secs(1));
        assert!(w.notify_pending("claude-code", "Item"));
        assert!(w.request_open("approvals"));
        assert_eq!((lock(&rec.0).len(), *lock(&shown)), (1, 1));
    }

    #[test]
    fn a_machine_without_a_screen_shows_nothing_in_any_session() {
        let clock = Arc::new(ManualClock::new());
        let w = Arc::new(Window::new(clock, Arc::new(NoBrowser)));
        w.set_port(1);
        w.set_headless_source(Arc::new(|| true));
        assert!(w.on_console() && w.is_headless() && !w.shows_ui() && w.unattended());
        assert!(!w.request_open("approvals"));
        assert!(!w.open_for_user("approvals", None));
        // the address for a person is a different matter: his own session decides whether it has a screen
        assert!(w.url_for_user("status", None).is_some());
    }

    #[test]
    fn the_address_for_a_person_needs_the_server_and_counts_as_an_opening() {
        let clock = Arc::new(ManualClock::new());
        let w = Window::new(clock.clone(), Arc::new(NoBrowser));
        assert!(w.url_for_user("status", None).is_none(), "no server yet");
        w.set_port(7);
        assert!(w.url_for_user("status", None).is_some());
        assert!(
            !w.request_open("approvals"),
            "the window was just opened for the person: no second opening at once"
        );
    }

    #[test]
    fn the_caller_screen_comes_from_the_source_and_defaults_to_yes() {
        let w = Window::new(Arc::new(ManualClock::new()), Arc::new(NoBrowser));
        assert!(w.caller_has_screen(Some(0)) && w.caller_has_screen(None));
        w.set_caller_screen_source(Arc::new(|s| s.is_some_and(|s| s != 0)));
        assert!(w.caller_has_screen(Some(2)));
        assert!(!w.caller_has_screen(Some(0)) && !w.caller_has_screen(None));
    }

    #[test]
    fn confirmation_code_is_single_use_and_limited() {
        let clock = Arc::new(ManualClock::new());
        let w = Window::new(clock.clone(), Arc::new(NoBrowser));
        let code = w.issue_confirm("s1");
        assert_eq!(code.len(), 6);
        assert!(!w.consume_confirm("s2", &code), "another session's code");
        assert!(w.consume_confirm("s1", &code));
        assert!(!w.consume_confirm("s1", &code), "used once");
        let code = w.issue_confirm("s1");
        for _ in 0..CONFIRM_TRIES {
            assert!(!w.consume_confirm("s1", "x"));
        }
        assert!(
            !w.consume_confirm("s1", &code),
            "void after three wrong attempts"
        );
        let code = w.issue_confirm("s1");
        clock.advance(CONFIRM_TTL + Duration::from_secs(1));
        assert!(!w.consume_confirm("s1", &code), "expired");
    }
}
