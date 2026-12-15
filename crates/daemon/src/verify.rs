//! User verification: a factor that the agent's processes cannot supply (docs/user-verification.md).
//!
//! The checks that tell a person from an agent (`tty` flags reported by the client, the names of the parent
//! processes) are hints: a process that is detached from the agent's tree (`nohup`, `setsid`, a scheduler, a pty
//! made by `script`) passes them. What a person can do and a process cannot is to answer something that the
//! operating system shows on the screen of the user. So the daemon itself, in the session of the user, asks the
//! system for a decision before it does something that hands out key material or weakens the protection:
//!
//! * **System** ([`Mode::System`]): the operating system authenticates the person (Windows Hello, the password
//!   prompt of macOS, polkit on Linux). The answer comes from the system to the daemon; nothing about it passes
//!   through a client.
//! * **Challenge** ([`Mode::Challenge`]): where the system has nothing to authenticate with, the daemon shows a
//!   dialog with a random code. The code is only in that dialog: it is never in an IPC answer, an HTTP response,
//!   the audit trail or a log. The person types it back at the place where he asked (the terminal, the window).
//!   This stops a process that cannot see the screen; it does not stop one that can read the dialog and type
//!   (docs/user-verification.md, "Limits").
//! * **Unavailable**: no screen, or the daemon is not in the session of the user. The operation is refused
//!   (fail closed).
//!
//! All of this is the opt-in strict mode (`user_verification = ask`, or pinned by the administrator's
//! `policy.json`). In the default mode, `off`, nothing is asked: a process of the same operating system user can read
//! the key store anyway, and the question would stop only the work of the person (docs/user-verification.md).
//!
//! The backends are behind [`UserVerifier`] so that tests drive the rest with a fake; the real dialogs do not run in
//! CI.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

use crate::app::RateLimiter;
use crate::clock::Clock;
use crate::fsutil;

/// How long the system prompt may stay open. Shorter than the request time of the window (90 s).
pub const AUTH_TIMEOUT: Duration = Duration::from_secs(75);
/// Lifetime of a challenge code.
pub const CHALLENGE_TTL: Duration = Duration::from_secs(120);
/// Wrong codes before a challenge is void.
pub const CHALLENGE_TRIES: u32 = 3;
/// A window session that was verified stays so for this long (decisions on requests only).
pub const SESSION_VERIFIED_FOR: Duration = Duration::from_secs(5 * 60);
/// New prompts (a system prompt or a dialog) per [`PROMPT_WINDOW`]: an agent cannot flood the screen.
pub const PROMPTS_PER_WINDOW: usize = 8;
/// The window of the prompt limit.
pub const PROMPT_WINDOW: Duration = Duration::from_secs(5 * 60);
/// The file in the data directory that serializes the prompts of the daemon and of the installer.
pub const LOCK_FILE: &str = "verify.lock";

/// How long a lock that somebody holds for a moment is waited for ([`Verifier::take_lock`]).
const LOCK_WAIT: Duration = Duration::from_millis(500);

/// Where the reason of a missing session comes from (`None`: there is none).
pub type ProblemSource = Arc<dyn Fn() -> Option<crate::session::Problem> + Send + Sync>;

/// What a verification is for. A grant is tied to it: a code that was shown for one purpose does not do for another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Purpose {
    /// The saved sign-in leaves for another computer (`send`).
    Export,
    /// A setting that weakens the protection.
    Settings,
    /// An answer "allow" to a request of an agent.
    Approve,
    /// The program is replaced with a file whose hash the caller typed (`update --from <file> --sha256 <hash>`): the
    /// hash carries no authority, so the person is asked.
    Program,
}

impl Purpose {
    /// The name in the audit trail.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Purpose::Export => "export",
            Purpose::Settings => "settings",
            Purpose::Approve => "approve",
            Purpose::Program => "program",
        }
    }
}

/// How the person is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The operating system authenticates the person.
    System,
    /// A dialog shows a code that the person types back.
    Challenge,
}

impl Mode {
    /// The name in the API.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::System => "system",
            Mode::Challenge => "challenge",
        }
    }
}

/// The result of a system prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The person was authenticated.
    Granted,
    /// The person declined or failed to authenticate.
    Denied,
    /// Nobody answered in time.
    TimedOut,
    /// The prompt could not be shown.
    Failed,
}

/// What a backend does. Implementations never decide anything beyond the answer of the person.
pub trait UserVerifier: Send + Sync {
    /// How a person can be asked right now; `None` when there is no way (no screen, no dialog program).
    fn mode(&self) -> Option<Mode>;

    /// [`Mode::System`]: asks the system to authenticate the person and waits for the answer, at most `timeout`.
    /// `reason` is the sentence the system shows.
    fn authenticate(&self, reason: &str, timeout: Duration) -> Outcome;

    /// [`Mode::Challenge`]: shows a dialog with `reason` and `code` and returns at once; `done` runs when the dialog
    /// is closed (or could not be shown). The person is expected to type the code where he asked.
    fn show_challenge(&self, reason: &str, code: &str, done: Box<dyn FnOnce() + Send>);
}

/// Why an operation was not verified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Denied {
    /// [`Mode::Challenge`]: a dialog with a code is on the screen. Type the code and ask again with the proof.
    Required {
        /// Names the challenge; the proof carries it back.
        id: String,
    },
    /// The person declined.
    Refused,
    /// Nobody answered.
    TimedOut,
    /// The prompt could not be shown.
    Failed,
    /// Nothing can ask the person on this machine now: no screen, or the daemon is not in an interactive session
    /// (the service session 0, a machine over SSH).
    Unavailable,
    /// The session of the daemon is not connected to anybody (a remote session whose client has gone).
    SessionDisconnected,
    /// The session of the daemon is locked.
    SessionLocked,
    /// The session is fine, but the system has nothing to ask with (no prompt program, an unclear answer of the
    /// system).
    NoPrompt,
    /// Another prompt is open, or too many prompts were started.
    Busy,
    /// The code was wrong; the same challenge accepts `left` more tries.
    WrongCode {
        /// The challenge.
        id: String,
        /// Tries left.
        left: u32,
    },
    /// The challenge is unknown, void or too old.
    Expired,
}

/// The answer to a challenge.
#[derive(Clone, Debug)]
pub struct Proof {
    /// The challenge named in [`Denied::Required`].
    pub id: String,
    /// What the person typed.
    pub code: String,
}

impl Proof {
    /// Reads `{"verify": {"id": "...", "code": "..."}}` out of the parameters or the body of a request.
    #[must_use]
    pub fn from_json(v: &Value) -> Option<Proof> {
        let p = v.get("verify")?;
        Some(Proof {
            id: p.get("id")?.as_str()?.to_string(),
            code: p.get("code")?.as_str()?.to_string(),
        })
    }
}

struct Pending {
    purpose: Purpose,
    /// Who asked (the process of an IPC client, a window session): only that caller may answer or reuse it.
    owner: String,
    code: String,
    exp: SystemTime,
    tries: u32,
}

/// The service: it asks, remembers the open challenges, limits the prompts.
pub struct Verifier {
    backend: Arc<dyn UserVerifier>,
    clock: Arc<dyn Clock>,
    /// The strict mode is not on (the value when no source is set).
    off: bool,
    /// Where "the strict mode is on" comes from (set once by the daemon: the setting or the pin of the policy), so
    /// that turning it on or off takes effect at once.
    strict: OnceLock<Arc<dyn Fn() -> bool + Send + Sync>>,
    /// Whether the daemon may put something on the screen of the user (set by the daemon).
    screen: OnceLock<Arc<dyn Fn() -> bool + Send + Sync>>,
    /// Why the session cannot show a prompt (for the text of the refusal only; the decision is `screen`).
    problem: OnceLock<ProblemSource>,
    limiter: RateLimiter,
    /// Which rule ended the last call with [`Denied::Busy`], for the audit trail.
    busy_why: Mutex<&'static str>,
    pending: Mutex<HashMap<String, Pending>>,
    /// A system prompt is open.
    prompt_open: AtomicBool,
    /// A challenge dialog is open (it cannot be closed from here).
    dialog_open: Arc<AtomicBool>,
    /// A file that only one process at a time can lock while a prompt is open: the daemon and the installer share it,
    /// so that processes that an agent spawns in a loop cannot open many prompts at once.
    lock_file: Option<std::path::PathBuf>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A random challenge code of six digits.
fn make_code() -> Option<String> {
    let b = fsutil::random_bytes(4).ok()?;
    let n = u32::from_le_bytes([*b.first()?, *b.get(1)?, *b.get(2)?, *b.get(3)?]);
    Some(format!("{:06}", n % 1_000_000))
}

fn ct_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

impl Verifier {
    /// A service over `backend`. `off`: the strict mode is not on (until [`Verifier::set_strict_source`]).
    #[must_use]
    pub fn new(backend: Arc<dyn UserVerifier>, clock: Arc<dyn Clock>, off: bool) -> Self {
        Verifier {
            backend,
            clock,
            off,
            strict: OnceLock::new(),
            screen: OnceLock::new(),
            problem: OnceLock::new(),
            limiter: RateLimiter::new(PROMPTS_PER_WINDOW, PROMPT_WINDOW),
            busy_why: Mutex::new(""),
            pending: Mutex::new(HashMap::new()),
            prompt_open: AtomicBool::new(false),
            dialog_open: Arc::new(AtomicBool::new(false)),
            lock_file: None,
        }
    }

    /// Shares the "one prompt at a time" rule with the other processes that use the same data directory.
    #[must_use]
    pub fn with_lock_file(mut self, path: std::path::PathBuf) -> Self {
        self.lock_file = Some(path);
        self
    }

    /// Takes the cross-process lock for the time of a prompt; `Ok(None)` when no lock file is configured.
    ///
    /// A lock that another holder lets go within [`LOCK_WAIT`] is waited for: a child process that a program of this
    /// machine started while the lock was held keeps its copy of the descriptor until it has run `exec` (macOS
    /// shows this), and that is no second dialog. A lock held for the time of a dialog ends in [`Denied::Busy`].
    async fn take_lock(&self) -> Result<Option<std::fs::File>, Denied> {
        let Some(path) = &self.lock_file else {
            return Ok(None);
        };
        if let Some(dir) = path.parent() {
            // a first run: the data folder does not exist yet
            let _ = std::fs::create_dir_all(dir);
        }
        let f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .map_err(|_| Denied::Failed)?;
        let deadline = tokio::time::Instant::now() + LOCK_WAIT;
        loop {
            match f.try_lock() {
                Ok(()) => return Ok(Some(f)),
                Err(std::fs::TryLockError::WouldBlock) => {
                    if tokio::time::Instant::now() >= deadline {
                        return Err(self.busy("lock"));
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                Err(std::fs::TryLockError::Error(_)) => return Err(Denied::Failed),
            }
        }
    }

    fn busy(&self, why: &'static str) -> Denied {
        *lock(&self.busy_why) = why;
        Denied::Busy
    }

    /// Which rule ended the last call with [`Denied::Busy`]: `prompt`, `lock`, `limit`, `owner`, `dialog`.
    #[must_use]
    pub fn busy_reason(&self) -> &'static str {
        *lock(&self.busy_why)
    }

    /// Where "the daemon may show something on the screen of the user" comes from (set once by the daemon: it
    /// has a screen and sits in a session that a person sees).
    pub fn set_screen_source(&self, f: Arc<dyn Fn() -> bool + Send + Sync>) {
        let _ = self.screen.set(f);
    }

    /// Where the reason that the session cannot show a prompt comes from (set once by the daemon). It only chooses
    /// the words of a refusal; whether a prompt is possible is decided by [`Verifier::set_screen_source`].
    pub fn set_problem_source(&self, f: ProblemSource) {
        let _ = self.problem.set(f);
    }

    /// The refusal for "nothing can ask": the session is disconnected or locked, there is no interactive session,
    /// or the session is fine and the system has nothing to ask with.
    fn unavailable(&self) -> Denied {
        if self.screen.get().is_none_or(|f| f()) {
            return Denied::NoPrompt;
        }
        match self.problem.get().and_then(|f| f()) {
            Some(crate::session::Problem::Disconnected) => Denied::SessionDisconnected,
            Some(crate::session::Problem::Locked) => Denied::SessionLocked,
            _ => Denied::Unavailable,
        }
    }

    /// Where "the strict mode is on" comes from (set once by the daemon).
    pub fn set_strict_source(&self, f: Arc<dyn Fn() -> bool + Send + Sync>) {
        let _ = self.strict.set(f);
    }

    /// The strict mode is not on: nothing is asked, and who called is only written to the audit trail.
    #[must_use]
    pub fn is_off(&self) -> bool {
        self.strict.get().map_or(self.off, |f| !f())
    }

    /// How a person can be asked now (`None`: not at all).
    #[must_use]
    pub fn mode(&self) -> Option<Mode> {
        if !self.screen.get().is_none_or(|f| f()) {
            return None;
        }
        self.backend.mode()
    }

    /// `system`, `challenge`, `unavailable` or `off`, for the status of the window and of the terminal.
    #[must_use]
    pub fn state(&self) -> &'static str {
        if self.is_off() {
            "off"
        } else {
            self.mode().map_or("unavailable", Mode::as_str)
        }
    }

    /// The part of the status answers: `mode` is what would ask now (`off` when the strict mode is not on).
    #[must_use]
    pub fn status_json(&self) -> Value {
        json!({"mode": self.state(), "strict": !self.is_off()})
    }

    /// Asks for a decision of the person, or checks the answer to a challenge.
    ///
    /// With no proof: a system prompt is shown and awaited; a challenge dialog is shown and [`Denied::Required`] is
    /// returned, then the caller asks the person for the code and calls again with the proof. With the check turned
    /// off (the default) the call succeeds at once. `owner` names the caller (the process of an IPC client, a
    /// window session): a challenge belongs to it, and another caller can neither answer it nor burn its tries.
    ///
    /// # Errors
    /// See [`Denied`].
    pub async fn require(
        &self,
        purpose: Purpose,
        reason: &str,
        proof: Option<&Proof>,
        owner: &str,
    ) -> Result<(), Denied> {
        if self.is_off() {
            return Ok(());
        }
        let mode = self.mode().ok_or_else(|| self.unavailable())?;
        if let Some(p) = proof {
            return self.answer(purpose, owner, p);
        }
        match mode {
            Mode::System => self.system(reason).await,
            Mode::Challenge => self.challenge(purpose, owner, reason).await,
        }
    }

    async fn system(&self, reason: &str) -> Result<(), Denied> {
        if self
            .prompt_open
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(self.busy("prompt"));
        }
        let guard = match self.take_lock().await {
            Ok(g) => g,
            Err(d) => {
                self.prompt_open.store(false, Ordering::SeqCst);
                return Err(d);
            }
        };
        if self.limiter.hit(self.clock.now()).is_err() {
            self.prompt_open.store(false, Ordering::SeqCst);
            return Err(self.busy("limit"));
        }
        let backend = Arc::clone(&self.backend);
        let reason = reason.to_string();
        let run = tokio::task::spawn_blocking(move || backend.authenticate(&reason, AUTH_TIMEOUT));
        let out = tokio::time::timeout(AUTH_TIMEOUT + Duration::from_secs(5), run).await;
        self.prompt_open.store(false, Ordering::SeqCst);
        drop(guard);
        match out {
            Ok(Ok(Outcome::Granted)) => {
                // a prompt that the person answered with yes does not count against the limit that stops a flood of
                // prompts nobody wants
                self.limiter.refund();
                Ok(())
            }
            Ok(Ok(Outcome::Denied)) => Err(Denied::Refused),
            Ok(Ok(Outcome::TimedOut)) | Err(_) => Err(Denied::TimedOut),
            Ok(Ok(Outcome::Failed) | Err(_)) => Err(Denied::Failed),
        }
    }

    async fn challenge(&self, purpose: Purpose, owner: &str, reason: &str) -> Result<(), Denied> {
        let now = self.clock.now();
        // a challenge of this purpose that is still alive keeps its code: its dialog is on the screen, or was
        // closed by the person and is shown again, but a second dialog is never stacked on a first. It belongs to
        // the caller that started it: another caller is told that a question is open, and learns nothing about it.
        let live = {
            let mut p = lock(&self.pending);
            p.retain(|_, c| c.exp > now);
            p.iter()
                .find(|(_, c)| c.purpose == purpose)
                .map(|(id, c)| (id.clone(), c.code.clone(), c.owner.clone()))
        };
        if live.as_ref().is_some_and(|(_, _, o)| o != owner) {
            return Err(self.busy("owner"));
        }
        if self
            .dialog_open
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return match live {
                Some((id, _, _)) => Err(Denied::Required { id }),
                None => Err(self.busy("dialog")),
            };
        }
        let guard = match self.take_lock().await {
            Ok(g) => g,
            Err(d) => {
                self.dialog_open.store(false, Ordering::SeqCst);
                return Err(d);
            }
        };
        if self.limiter.hit(now).is_err() {
            self.dialog_open.store(false, Ordering::SeqCst);
            return Err(self.busy("limit"));
        }
        let (id, code) = match live {
            Some((id, code, _)) => (id, code),
            None => {
                // a failure of the random source ends the call: no empty or fixed code
                let (Some(code), Ok(id)) = (make_code(), fsutil::random_hex(16)) else {
                    self.dialog_open.store(false, Ordering::SeqCst);
                    return Err(Denied::Failed);
                };
                lock(&self.pending).insert(
                    id.clone(),
                    Pending {
                        purpose,
                        owner: owner.to_string(),
                        code: code.clone(),
                        exp: now + CHALLENGE_TTL,
                        tries: 0,
                    },
                );
                (id, code)
            }
        };
        let flag = Arc::clone(&self.dialog_open);
        self.backend.show_challenge(
            reason,
            &code,
            Box::new(move || {
                flag.store(false, Ordering::SeqCst);
                drop(guard);
            }),
        );
        Err(Denied::Required { id })
    }

    fn answer(&self, purpose: Purpose, owner: &str, p: &Proof) -> Result<(), Denied> {
        let now = self.clock.now();
        let mut map = lock(&self.pending);
        let Some(c) = map.get_mut(&p.id) else {
            return Err(Denied::Expired);
        };
        // a caller that did not start this challenge learns nothing and burns nothing
        if c.owner != owner {
            return Err(Denied::Expired);
        }
        if c.exp <= now || c.purpose != purpose {
            map.remove(&p.id);
            return Err(Denied::Expired);
        }
        let typed: String = p.code.chars().filter(|ch| !ch.is_whitespace()).collect();
        if ct_eq(&c.code, &typed) {
            map.remove(&p.id);
            return Ok(());
        }
        c.tries += 1;
        if c.tries >= CHALLENGE_TRIES {
            map.remove(&p.id);
            return Err(Denied::Expired);
        }
        Err(Denied::WrongCode {
            id: p.id.clone(),
            left: CHALLENGE_TRIES - c.tries,
        })
    }
}

/// The wire form of a refusal, shared by the IPC (`cli_*`) and the window (`/api/*`).
impl Denied {
    /// The error code.
    #[must_use]
    pub fn code(&self) -> &'static str {
        use crate::proto::code;
        match self {
            Denied::Required { .. } => code::VERIFICATION_REQUIRED,
            Denied::Refused => code::VERIFICATION_DENIED,
            Denied::TimedOut => code::VERIFICATION_TIMEOUT,
            Denied::Failed => code::VERIFICATION_FAILED,
            Denied::Unavailable
            | Denied::SessionDisconnected
            | Denied::SessionLocked
            | Denied::NoPrompt => code::VERIFICATION_UNAVAILABLE,
            Denied::Busy => code::VERIFICATION_BUSY,
            Denied::WrongCode { .. } => code::INVALID_VERIFICATION_CODE,
            Denied::Expired => code::VERIFICATION_EXPIRED,
        }
    }

    /// The text for the person.
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Denied::Required { .. } => i18n::t!("daemon.verify.required"),
            Denied::Refused => i18n::t!("daemon.verify.refused"),
            Denied::TimedOut => i18n::t!("daemon.verify.timedOut"),
            Denied::Failed => i18n::t!("daemon.verify.failed"),
            Denied::Unavailable => i18n::t!("daemon.verify.unavailable"),
            Denied::SessionDisconnected => i18n::t!("daemon.verify.sessionDisconnected"),
            Denied::SessionLocked => i18n::t!("daemon.verify.sessionLocked"),
            Denied::NoPrompt => i18n::t!("daemon.verify.noPrompt"),
            Denied::Busy => i18n::t!("daemon.verify.busy"),
            Denied::WrongCode { left, .. } => i18n::t!("daemon.verify.wrongCode", left = *left),
            Denied::Expired => i18n::t!("daemon.verify.expired"),
        }
    }

    /// The data that goes with the code: the challenge to answer.
    #[must_use]
    pub fn data(&self) -> Value {
        match self {
            Denied::Required { id } => json!({"id": id, "mode": "challenge"}),
            Denied::WrongCode { id, left } => json!({"id": id, "mode": "challenge", "left": left}),
            _ => json!({}),
        }
    }
}

/// Asks the person for `purpose` and journals the outcome (`tool: verify`: the purpose, the way in, the caller, what is
/// being done, the result; never a code). `detail` says what is being done, in the language of the daemon. `via` is
/// `cli`, `window` or `installer`; `owner` names the caller (see [`Verifier::require`]); `caller` is the agent that
/// was seen among the ancestors of the caller or that opened the window, when there is one. With the strict mode off
/// nothing is asked and the entry says so (`mode: off`): the action is journalled all the same, with its caller.
///
/// # Errors
/// See [`Denied`].
pub async fn require_user(
    app: &crate::app::App,
    purpose: Purpose,
    detail: &str,
    proof: Option<&Proof>,
    via: &str,
    owner: &str,
    caller: Option<&str>,
) -> Result<(), Denied> {
    let r = app
        .verifier
        .require(purpose, &reason_text(purpose, detail), proof, owner)
        .await;
    let (status, why) = match &r {
        Ok(()) => ("ok", ""),
        Err(Denied::Required { .. }) => ("pending", ""),
        Err(d) => ("denied", d.code()),
    };
    app.audit.daemon_event(
        "verify",
        &[
            ("note", json!(purpose.as_str())),
            ("via", json!(via)),
            ("agent", json!(caller)),
            ("detail", json!(detail)),
            ("status", json!(status)),
            ("error", json!(why)),
            (
                "busy",
                json!(if matches!(r, Err(Denied::Busy)) {
                    app.verifier.busy_reason()
                } else {
                    ""
                }),
            ),
            ("mode", json!(app.verifier.state())),
        ],
    );
    r
}

/// The sentence for the dialog that says which protections a change takes away, and the new values in the words of
/// the settings (`bind_host=false`, `retention_days=14`, `server=https://…`), which no language changes: an agent
/// that sets the language of the daemon cannot hide what is asked.
#[must_use]
pub fn weakening_detail(
    ws: &[crate::settings::Weakening],
    new: &crate::settings::Settings,
) -> String {
    use crate::settings::Weakening as W;
    ws.iter()
        .map(|w| {
            let (text, value) = match w {
                W::AskOnFirstUse => (
                    i18n::t!("daemon.verify.weaken.askOnFirstUse"),
                    "ask_on_first_use=false".to_string(),
                ),
                W::BindHost => (
                    i18n::t!("daemon.verify.weaken.bindHost"),
                    "bind_host=false".to_string(),
                ),
                W::Unattended => (
                    i18n::t!("daemon.verify.weaken.unattended"),
                    format!(
                        "approval_mode=allow_all, allow_all_until={}",
                        new.allow_all_until.as_deref().unwrap_or("never")
                    ),
                ),
                W::AutoUpdate => (
                    i18n::t!("daemon.verify.weaken.autoUpdate"),
                    "update_policy=auto".to_string(),
                ),
                W::UpdatesOff => (
                    i18n::t!("daemon.verify.weaken.updatesOff"),
                    "update_policy=off".to_string(),
                ),
                W::Retention => (
                    i18n::t!("daemon.verify.weaken.retention"),
                    format!("retention_days={}", new.retention_days),
                ),
                W::IdleLock => (
                    i18n::t!("daemon.verify.weaken.idleLock"),
                    format!("idle_lock_minutes={}", new.idle_lock_minutes),
                ),
                W::ServerAddress => (
                    i18n::t!("daemon.verify.weaken.serverAddress"),
                    format!("server={}", new.server),
                ),
                W::Headless => (
                    i18n::t!("daemon.verify.weaken.headless"),
                    "headless=true".to_string(),
                ),
                W::UserVerification => (
                    i18n::t!("daemon.verify.weaken.userVerification"),
                    "user_verification=off".to_string(),
                ),
            };
            format!("{text} [{value}]")
        })
        .collect::<Vec<_>>()
        .join("; ")
}

// ---------------------------------------------------------------- what the person is told in the dialogs

/// The head of the sentence a prompt shows, in a language.
fn reason_head(purpose: Purpose, lang: i18n::Lang) -> String {
    let key = match purpose {
        Purpose::Export => "daemon.verify.reasonExport",
        Purpose::Settings => "daemon.verify.reasonSettings",
        Purpose::Approve => "daemon.verify.reasonApprove",
        Purpose::Program => "daemon.verify.reasonProgram",
    };
    i18n::translate(lang, key, &[])
}

/// The sentence a prompt shows for each purpose: in the language of the daemon, and in English next to it when that is
/// another language (the language is a setting that anything with access to the settings can change, so the person
/// can always read what is asked), then what is being done.
#[must_use]
pub fn reason_text(purpose: Purpose, detail: &str) -> String {
    let local = reason_head(purpose, i18n::language());
    let english = reason_head(purpose, i18n::Lang::En);
    let head = if local == english {
        local
    } else {
        format!("{local} / {english}")
    };
    if detail.is_empty() {
        head
    } else {
        format!("{head}: {detail}")
    }
}

/// The text of a challenge dialog. The code is only here.
#[must_use]
pub fn challenge_text(reason: &str, code: &str) -> String {
    i18n::t!("daemon.verify.dialog", reason = reason, code = code)
}

/// A verifier for a command that runs without a daemon (the installer before the first start): the backend of
/// the system, the administrator's policy from `policy_file`, and the screen of this process.
#[must_use]
pub fn standalone(policy_file: &std::path::Path, data_dir: &std::path::Path) -> Verifier {
    let policy = crate::settings::Policy::load(policy_file);
    let strict = policy.user_verification_ask
        || crate::settings::strict_in(&data_dir.join("settings.json"), policy_file);
    let v = Verifier::new(
        system_backend(),
        Arc::new(crate::clock::SystemClock),
        !strict,
    )
    .with_lock_file(data_dir.join(LOCK_FILE));
    v.set_screen_source(Arc::new(|| {
        crate::sys::graphical_session() && crate::sys::in_active_session()
    }));
    v.set_problem_source(Arc::new(crate::sys::session_problem));
    v
}

// ---------------------------------------------------------------- backends

/// The backend of this system. A development build (`dev-env`, and every test) never touches the real screen of the
/// machine that builds it: it reads `VW_MCP_BROKER_VERIFIER` ([`dev_backend`]) and, without that, cannot ask at all.
#[must_use]
pub fn system_backend() -> Arc<dyn UserVerifier> {
    if crate::DEV_ENV {
        return dev_backend().unwrap_or_else(|| Arc::new(Scripted::new(None, Outcome::Failed)));
    }
    #[cfg(windows)]
    {
        Arc::new(crate::hello::WindowsVerifier::new())
    }
    #[cfg(target_os = "macos")]
    {
        Arc::new(MacVerifier)
    }
    #[cfg(target_os = "linux")]
    {
        Arc::new(LinuxVerifier)
    }
}

/// Development and test builds only: `VW_MCP_BROKER_VERIFIER` = `approve`, `deny`, `unavailable` or `challenge`
/// (the code is written to the file named by `VW_MCP_BROKER_VERIFIER_SHOWN`, which stands for the screen).
/// Without the variable, and in every release build, `None`.
#[must_use]
pub fn dev_backend() -> Option<Arc<dyn UserVerifier>> {
    if !crate::DEV_ENV {
        return None;
    }
    let v = std::env::var("VW_MCP_BROKER_VERIFIER").ok()?;
    let shown = std::env::var_os("VW_MCP_BROKER_VERIFIER_SHOWN").map(std::path::PathBuf::from);
    let b = match v.as_str() {
        "approve" => Scripted::new(Some(Mode::System), Outcome::Granted),
        "deny" => Scripted::new(Some(Mode::System), Outcome::Denied),
        "challenge" => Scripted::new(Some(Mode::Challenge), Outcome::Denied).write_to(shown),
        _ => Scripted::new(None, Outcome::Failed),
    };
    Some(Arc::new(b))
}

/// A backend that answers as told and records what it was asked. For tests and development builds; a release build
/// never selects it.
pub struct Scripted {
    mode: Mutex<Option<Mode>>,
    outcome: Mutex<Outcome>,
    prompts: Mutex<Vec<String>>,
    shown: Mutex<Vec<(String, String)>>,
    file: Mutex<Option<std::path::PathBuf>>,
    on_show: Mutex<Option<ShowHook>>,
}

/// What a test does when the "screen" shows a code (it types the code at a fake terminal, say).
type ShowHook = Box<dyn Fn(&str) + Send + Sync>;

impl Scripted {
    /// A backend with this mode (`None`: unavailable) and system outcome.
    #[must_use]
    pub fn new(mode: Option<Mode>, outcome: Outcome) -> Self {
        Scripted {
            mode: Mutex::new(mode),
            outcome: Mutex::new(outcome),
            prompts: Mutex::new(Vec::new()),
            shown: Mutex::new(Vec::new()),
            file: Mutex::new(None),
            on_show: Mutex::new(None),
        }
    }

    /// Calls `f` with the code of every challenge, as the person who reads the screen would.
    #[must_use]
    pub fn on_show(self, f: impl Fn(&str) + Send + Sync + 'static) -> Self {
        *lock(&self.on_show) = Some(Box::new(f));
        self
    }

    /// Calls `f` with the code of every challenge from now on (a test harness that is already shared).
    pub fn set_on_show(&self, f: impl Fn(&str) + Send + Sync + 'static) {
        *lock(&self.on_show) = Some(Box::new(f));
    }

    /// Writes the code of every challenge to this file, as a screen would show it.
    #[must_use]
    pub fn write_to(self, path: Option<std::path::PathBuf>) -> Self {
        *lock(&self.file) = path;
        self
    }

    /// Changes the mode.
    pub fn set_mode(&self, m: Option<Mode>) {
        *lock(&self.mode) = m;
    }

    /// Changes the answer of the system prompt.
    pub fn set_outcome(&self, o: Outcome) {
        *lock(&self.outcome) = o;
    }

    /// The reasons of the system prompts so far.
    #[must_use]
    pub fn prompts(&self) -> Vec<String> {
        lock(&self.prompts).clone()
    }

    /// The `(reason, code)` of the challenge dialogs so far: what was on the screen.
    #[must_use]
    pub fn shown(&self) -> Vec<(String, String)> {
        lock(&self.shown).clone()
    }
}

impl UserVerifier for Scripted {
    fn mode(&self) -> Option<Mode> {
        *lock(&self.mode)
    }

    fn authenticate(&self, reason: &str, _timeout: Duration) -> Outcome {
        lock(&self.prompts).push(reason.to_string());
        *lock(&self.outcome)
    }

    fn show_challenge(&self, reason: &str, code: &str, done: Box<dyn FnOnce() + Send>) {
        lock(&self.shown).push((reason.to_string(), code.to_string()));
        if let Some(f) = lock(&self.file).as_ref() {
            let _ = std::fs::write(f, code);
        }
        if let Some(f) = lock(&self.on_show).as_ref() {
            f(code);
        }
        done();
    }
}

/// Runs a program from a fixed absolute path, with no environment lookups of the program name, and returns its exit
/// status. Used by the backends that call the system's own prompt tools.
#[cfg(not(windows))]
fn run_fixed(path: &str, args: &[&str], timeout: Duration) -> Option<std::process::ExitStatus> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(path)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return Some(s),
            Ok(None) if start.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(100));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// macOS: the system's own authorization prompt (the password, or Touch ID where the system offers it) through
/// `osascript`, which runs `true` with administrator privileges. The decision is the exit status.
#[cfg(target_os = "macos")]
struct MacVerifier;

#[cfg(target_os = "macos")]
impl UserVerifier for MacVerifier {
    fn mode(&self) -> Option<Mode> {
        let p = std::path::Path::new("/usr/bin/osascript");
        (p.is_file() && crate::sys::owned_by_administrator(p)).then_some(Mode::System)
    }

    fn authenticate(&self, _reason: &str, timeout: Duration) -> Outcome {
        match run_fixed(
            "/usr/bin/osascript",
            &[
                "-e",
                "do shell script \"/usr/bin/true\" with administrator privileges",
            ],
            timeout,
        ) {
            Some(s) if s.success() => Outcome::Granted,
            Some(_) => Outcome::Denied,
            None => Outcome::TimedOut,
        }
    }

    fn show_challenge(&self, _reason: &str, _code: &str, done: Box<dyn FnOnce() + Send>) {
        done();
    }
}

/// Linux: polkit (`pkexec` runs `true` as the administrator, which asks the person for the password in the
/// graphical session); without it a dialog of `zenity` or `kdialog` with a code. The programs are taken from fixed
/// directories, never through `PATH`.
#[cfg(target_os = "linux")]
struct LinuxVerifier;

/// What the Linux machine can show: a pure function of the session and of the programs found, so that it is tested
/// on every platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinuxTool {
    /// `pkexec`.
    Polkit,
    /// `zenity`.
    Zenity,
    /// `kdialog`.
    Kdialog,
}

/// Chooses the tool: nothing without a graphical session, polkit first, then the dialogs.
#[must_use]
pub fn linux_pick(graphical: bool, exists: &dyn Fn(&str) -> bool) -> Option<(LinuxTool, String)> {
    if !graphical {
        return None;
    }
    let find = |name: &str| {
        ["/usr/bin", "/bin"]
            .iter()
            .map(|d| format!("{d}/{name}"))
            .find(|p| exists(p))
    };
    find("pkexec")
        .map(|p| (LinuxTool::Polkit, p))
        .or_else(|| find("zenity").map(|p| (LinuxTool::Zenity, p)))
        .or_else(|| find("kdialog").map(|p| (LinuxTool::Kdialog, p)))
}

#[cfg(target_os = "linux")]
impl LinuxVerifier {
    fn tool() -> Option<(LinuxTool, String)> {
        // a program counts only when root owns it and its folder and nobody else can write to them: a program that
        // the user planted in a folder of his own would answer yes for the person
        linux_pick(crate::sys::graphical_session(), &|p| {
            let path = std::path::Path::new(p);
            path.is_file() && crate::sys::owned_by_administrator(path)
        })
    }
}

#[cfg(target_os = "linux")]
impl UserVerifier for LinuxVerifier {
    fn mode(&self) -> Option<Mode> {
        Self::tool().map(|(t, _)| match t {
            LinuxTool::Polkit => Mode::System,
            LinuxTool::Zenity | LinuxTool::Kdialog => Mode::Challenge,
        })
    }

    fn authenticate(&self, _reason: &str, timeout: Duration) -> Outcome {
        let Some((LinuxTool::Polkit, path)) = Self::tool() else {
            return Outcome::Failed;
        };
        // 126: not authorized or dismissed; 127: no authentication agent could be reached
        match run_fixed(&path, &["/usr/bin/true"], timeout) {
            Some(s) if s.success() => Outcome::Granted,
            Some(s) if s.code() == Some(127) => Outcome::Failed,
            Some(_) => Outcome::Denied,
            None => Outcome::TimedOut,
        }
    }

    fn show_challenge(&self, reason: &str, code: &str, done: Box<dyn FnOnce() + Send>) {
        let Some((tool, path)) = Self::tool() else {
            done();
            return;
        };
        let text = challenge_text(reason, code);
        std::thread::spawn(move || {
            let args: Vec<&str> = match tool {
                LinuxTool::Kdialog => vec!["--msgbox", &text],
                _ => vec!["--info", "--no-markup", "--text", &text],
            };
            let _ = run_fixed(&path, &args, CHALLENGE_TTL + Duration::from_secs(30));
            done();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;

    fn verifier(
        mode: Option<Mode>,
        outcome: Outcome,
    ) -> (Verifier, Arc<Scripted>, Arc<ManualClock>) {
        let b = Arc::new(Scripted::new(mode, outcome));
        let clock = Arc::new(ManualClock::new());
        let v = Verifier::new(b.clone(), clock.clone(), false);
        (v, b, clock)
    }

    async fn code_of(v: &Verifier, b: &Scripted) -> (String, String) {
        let Err(Denied::Required { id }) = v.require(Purpose::Export, "r", None, "o").await else {
            panic!("a challenge was expected");
        };
        let shown = b.shown();
        (id, shown.last().expect("a dialog was shown").1.clone())
    }

    #[tokio::test]
    async fn nothing_passes_without_a_yes() {
        for outcome in [Outcome::Denied, Outcome::TimedOut, Outcome::Failed] {
            let (v, b, _) = verifier(Some(Mode::System), outcome);
            let r = v.require(Purpose::Export, "r", None, "o").await;
            assert!(r.is_err(), "{outcome:?} must not pass");
            assert_eq!(b.prompts().len(), 1);
        }
        let (v, _, _) = verifier(Some(Mode::System), Outcome::Granted);
        assert_eq!(v.require(Purpose::Export, "r", None, "o").await, Ok(()));
    }

    #[tokio::test]
    async fn no_way_to_ask_fails_closed() {
        let (v, b, _) = verifier(None, Outcome::Granted);
        assert_eq!(v.state(), "unavailable");
        // the session is fine (nothing says otherwise), the system has nothing to ask with
        assert_eq!(
            v.require(Purpose::Settings, "r", None, "o").await,
            Err(Denied::NoPrompt)
        );
        // a proof does not help either
        let p = Proof {
            id: "x".into(),
            code: "123456".into(),
        };
        assert_eq!(
            v.require(Purpose::Settings, "r", Some(&p), "o").await,
            Err(Denied::NoPrompt)
        );
        assert!(b.prompts().is_empty() && b.shown().is_empty());
    }

    #[tokio::test]
    async fn the_screen_decides_too() {
        let (v, _, _) = verifier(Some(Mode::System), Outcome::Granted);
        v.set_screen_source(Arc::new(|| false));
        assert_eq!(
            v.require(Purpose::Export, "r", None, "o").await,
            Err(Denied::Unavailable)
        );
    }

    /// The refusal names what is wrong, and every wording keeps the one code and the 503 of the window.
    #[tokio::test]
    async fn the_refusal_says_why() {
        use crate::session::Problem;
        let cases = [
            (Some(Problem::Locked), Denied::SessionLocked),
            (Some(Problem::Disconnected), Denied::SessionDisconnected),
            (Some(Problem::NoInteractiveSession), Denied::Unavailable),
            (None, Denied::Unavailable),
        ];
        for (problem, want) in cases {
            let (v, b, _) = verifier(Some(Mode::System), Outcome::Granted);
            v.set_screen_source(Arc::new(|| false));
            v.set_problem_source(Arc::new(move || problem));
            let got = v.require(Purpose::Export, "r", None, "o").await;
            assert_eq!(got, Err(want.clone()), "{problem:?}");
            assert_eq!(want.code(), code_unavailable(), "{problem:?}");
            // nothing was asked, nothing was shown
            assert!(b.prompts().is_empty() && b.shown().is_empty());
        }
        // a session that a person sees, and a system that cannot ask: the prompt is what is missing
        let (v, _, _) = verifier(None, Outcome::Granted);
        v.set_screen_source(Arc::new(|| true));
        v.set_problem_source(Arc::new(|| None));
        assert_eq!(
            v.require(Purpose::Export, "r", None, "o").await,
            Err(Denied::NoPrompt)
        );
        // four distinct texts
        let texts: std::collections::HashSet<String> = [
            Denied::Unavailable,
            Denied::SessionDisconnected,
            Denied::SessionLocked,
            Denied::NoPrompt,
        ]
        .iter()
        .map(Denied::text)
        .collect();
        assert_eq!(texts.len(), 4);
    }

    fn code_unavailable() -> &'static str {
        crate::proto::code::VERIFICATION_UNAVAILABLE
    }

    #[tokio::test]
    async fn the_policy_can_turn_the_check_off() {
        let b = Arc::new(Scripted::new(None, Outcome::Failed));
        let v = Verifier::new(b, Arc::new(ManualClock::new()), true);
        assert_eq!(v.state(), "off");
        assert_eq!(v.require(Purpose::Export, "r", None, "o").await, Ok(()));
    }

    #[tokio::test]
    async fn the_code_is_only_on_the_screen() {
        let (v, b, _) = verifier(Some(Mode::Challenge), Outcome::Denied);
        let r = v.require(Purpose::Export, "send it", None, "o").await;
        let Err(denied) = r else {
            panic!("a challenge, not a pass");
        };
        let shown = b.shown();
        assert_eq!(shown.len(), 1);
        let code = &shown[0].1;
        assert_eq!(code.len(), 6);
        // nothing the caller gets back (code, text, data) holds the code
        let wire = format!("{} {} {}", denied.code(), denied.text(), denied.data());
        assert!(!wire.contains(code.as_str()), "{wire}");
    }

    #[tokio::test]
    async fn only_the_right_code_for_the_right_purpose_passes() {
        let (v, b, _) = verifier(Some(Mode::Challenge), Outcome::Denied);
        let (id, code) = code_of(&v, &b).await;
        // another purpose: the challenge is void
        let ok = Proof {
            id: id.clone(),
            code: code.clone(),
        };
        assert_eq!(
            v.require(Purpose::Approve, "r", Some(&ok), "o").await,
            Err(Denied::Expired)
        );
        assert_eq!(
            v.require(Purpose::Export, "r", Some(&ok), "o").await,
            Err(Denied::Expired),
            "the challenge died with the wrong use"
        );
        let (id, code) = {
            // a fresh challenge needs a closed dialog; the fake closes it at once
            code_of(&v, &b).await
        };
        let wrong = Proof {
            id: id.clone(),
            code: "000000".into(),
        };
        let wrong = if code == "000000" {
            Proof {
                id: id.clone(),
                code: "111111".into(),
            }
        } else {
            wrong
        };
        assert_eq!(
            v.require(Purpose::Export, "r", Some(&wrong), "o").await,
            Err(Denied::WrongCode {
                id: id.clone(),
                left: 2
            })
        );
        let good = Proof {
            id: id.clone(),
            code: format!("{} {}", &code[..3], &code[3..]),
        };
        assert_eq!(
            v.require(Purpose::Export, "r", Some(&good), "o").await,
            Ok(())
        );
        assert_eq!(
            v.require(Purpose::Export, "r", Some(&good), "o").await,
            Err(Denied::Expired),
            "a code works once"
        );
    }

    #[tokio::test]
    async fn three_wrong_codes_void_the_challenge() {
        let (v, b, _) = verifier(Some(Mode::Challenge), Outcome::Denied);
        let (id, code) = code_of(&v, &b).await;
        let wrong = Proof {
            id: id.clone(),
            code: if code == "999999" {
                "000000".into()
            } else {
                "999999".into()
            },
        };
        assert!(matches!(
            v.require(Purpose::Export, "r", Some(&wrong), "o").await,
            Err(Denied::WrongCode { left: 2, .. })
        ));
        assert!(matches!(
            v.require(Purpose::Export, "r", Some(&wrong), "o").await,
            Err(Denied::WrongCode { left: 1, .. })
        ));
        assert_eq!(
            v.require(Purpose::Export, "r", Some(&wrong), "o").await,
            Err(Denied::Expired)
        );
        let good = Proof { id, code };
        assert_eq!(
            v.require(Purpose::Export, "r", Some(&good), "o").await,
            Err(Denied::Expired),
            "the right code is too late"
        );
    }

    #[tokio::test]
    async fn a_challenge_expires_and_a_live_one_is_not_stacked() {
        let (v, b, clock) = verifier(Some(Mode::Challenge), Outcome::Denied);
        let (id, code) = code_of(&v, &b).await;
        let (id2, code2) = code_of(&v, &b).await;
        assert_eq!(
            (&id, &code),
            (&id2, &code2),
            "the same challenge keeps its code"
        );
        assert_eq!(
            b.shown().len(),
            2,
            "the person closed the dialog (the fake does at once): it is shown again"
        );
        clock.advance(CHALLENGE_TTL + Duration::from_secs(1));
        let p = Proof { id, code };
        assert_eq!(
            v.require(Purpose::Export, "r", Some(&p), "o").await,
            Err(Denied::Expired)
        );
    }

    #[tokio::test]
    async fn prompts_are_limited() {
        let (v, b, _) = verifier(Some(Mode::System), Outcome::Denied);
        for _ in 0..PROMPTS_PER_WINDOW {
            assert_eq!(
                v.require(Purpose::Export, "r", None, "o").await,
                Err(Denied::Refused)
            );
        }
        assert_eq!(
            v.require(Purpose::Export, "r", None, "o").await,
            Err(Denied::Busy)
        );
        assert_eq!(b.prompts().len(), PROMPTS_PER_WINDOW);
    }

    #[test]
    fn the_linux_tool_comes_from_fixed_directories() {
        let has = |set: &'static [&'static str]| move |p: &str| set.contains(&p);
        assert_eq!(
            linux_pick(false, &has(&["/usr/bin/pkexec"])),
            None,
            "no screen, no tool"
        );
        assert_eq!(
            linux_pick(true, &has(&["/usr/bin/pkexec", "/usr/bin/zenity"])),
            Some((LinuxTool::Polkit, "/usr/bin/pkexec".into()))
        );
        assert_eq!(
            linux_pick(true, &has(&["/usr/bin/kdialog", "/usr/bin/zenity"])),
            Some((LinuxTool::Zenity, "/usr/bin/zenity".into()))
        );
        assert_eq!(
            linux_pick(true, &has(&["/usr/local/bin/kdialog"])),
            None,
            "a folder that the user may own is not looked in"
        );
        assert_eq!(
            linux_pick(true, &has(&["pkexec"])),
            None,
            "a bare name is never looked up"
        );
    }

    #[test]
    fn the_challenge_text_has_the_code_once() {
        let t = challenge_text("Send the key", "482917");
        assert_eq!(t.matches("482917").count(), 1);
    }

    #[tokio::test]
    async fn a_challenge_belongs_to_the_caller_that_started_it() {
        let (v, b, _) = verifier(Some(Mode::Challenge), Outcome::Denied);
        let Err(Denied::Required { id }) = v.require(Purpose::Export, "r", None, "pid:1").await
        else {
            panic!("a challenge");
        };
        let code = b.shown()[0].1.clone();
        // another caller is told that a question is open and learns nothing, not even the id
        assert_eq!(
            v.require(Purpose::Export, "r", None, "pid:2").await,
            Err(Denied::Busy)
        );
        // it cannot answer, and a guess of it burns nothing of the first caller's tries
        let wrong = Proof {
            id: id.clone(),
            code: "000000".into(),
        };
        for _ in 0..5 {
            assert_eq!(
                v.require(Purpose::Export, "r", Some(&wrong), "pid:2").await,
                Err(Denied::Expired)
            );
        }
        let right = Proof { id, code };
        assert_eq!(
            v.require(Purpose::Export, "r", Some(&right), "pid:2").await,
            Err(Denied::Expired)
        );
        assert_eq!(
            v.require(Purpose::Export, "r", Some(&right), "pid:1").await,
            Ok(())
        );
    }

    #[tokio::test]
    async fn granted_prompts_do_not_use_up_the_limit() {
        let (v, b, _) = verifier(Some(Mode::System), Outcome::Granted);
        for _ in 0..(PROMPTS_PER_WINDOW * 3) {
            assert_eq!(v.require(Purpose::Export, "r", None, "o").await, Ok(()));
        }
        assert_eq!(b.prompts().len(), PROMPTS_PER_WINDOW * 3);
    }

    /// A backend that keeps the dialog "open" until the test closes it.
    struct Hold {
        done: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    }
    impl UserVerifier for Hold {
        fn mode(&self) -> Option<Mode> {
            Some(Mode::Challenge)
        }
        fn authenticate(&self, _: &str, _: Duration) -> Outcome {
            Outcome::Failed
        }
        fn show_challenge(&self, _: &str, _: &str, done: Box<dyn FnOnce() + Send>) {
            *lock(&self.done) = Some(done);
        }
    }

    #[tokio::test]
    async fn processes_that_share_a_data_directory_open_one_dialog_at_a_time() {
        let dir = std::env::temp_dir().join(format!("vwmb-verify-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lock_path = dir.join(LOCK_FILE);
        let mk = || {
            let hold = Arc::new(Hold {
                done: Mutex::new(None),
            });
            let v = Verifier::new(hold.clone(), Arc::new(ManualClock::new()), false)
                .with_lock_file(lock_path.clone());
            (v, hold)
        };
        let (a, hold_a) = mk();
        let (b, _hold_b) = mk();
        assert!(matches!(
            a.require(Purpose::Export, "r", None, "pid:1").await,
            Err(Denied::Required { .. })
        ));
        // the second process (another installer an agent spawned) finds the screen taken
        assert_eq!(
            b.require(Purpose::Export, "r", None, "pid:2").await,
            Err(Denied::Busy)
        );
        // the dialog is closed: the lock goes
        let done = lock(&hold_a.done).take().unwrap();
        done();
        assert!(matches!(
            b.require(Purpose::Export, "r", None, "pid:2").await,
            Err(Denied::Required { .. })
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_lock_that_is_let_go_a_moment_later_is_waited_for() {
        let dir = std::env::temp_dir().join(format!("vwmb-verify-wait-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lock_path = dir.join(LOCK_FILE);
        let (v, b, _) = verifier(Some(Mode::System), Outcome::Granted);
        let v = v.with_lock_file(lock_path.clone());
        // somebody holds the lock for a moment (a child process between fork and exec, say) and lets it go
        let holder = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
            .unwrap();
        holder.lock().unwrap();
        let release = tokio::spawn(async move {
            for _ in 0..5 {
                tokio::task::yield_now().await;
            }
            drop(holder);
        });
        assert_eq!(v.require(Purpose::Export, "r", None, "o").await, Ok(()));
        release.await.unwrap();
        assert_eq!(b.prompts().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_reason_names_the_action_in_english_next_to_another_language() {
        // English: once
        let t = reason_text(
            Purpose::Settings,
            "turn off address binding [bind_host=false]",
        );
        assert!(t.starts_with("Weaken the protection: "), "{t}");
        assert!(t.contains("[bind_host=false]"));
        assert_eq!(t.matches("Weaken the protection").count(), 1);
    }
}
