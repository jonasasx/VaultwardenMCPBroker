//! Start and stop of a daemon: one instance per user (an exclusive lock file), the IPC listener, the window
//! server, the timer.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::allow_all::AllowAll;
use crate::app::App;
use crate::approvals::{Approvals, DEFAULT_TIMEOUT};
use crate::audit::AuditLog;
use crate::clock::{Clock, SystemClock, rfc3339};
use crate::fsutil;
use crate::gate::Gate;
use crate::http;
use crate::integrations::Integrations;
use crate::integrity::Integrity;
use crate::ipc::Listener;
use crate::ipc_server;
use crate::paths::{Paths, policy_path};
use crate::protector::{Protector, Purpose, platform_protector};
use crate::session_store::SessionStore;
use crate::settings::{DecisionsFileStore, HeadlessMode, Policy, SettingsStore, UserVerification};
use crate::sys;
use crate::vault::{RestoreTiming, Vault};
use crate::verify::{UserVerifier, Verifier};
use crate::window::{
    BrowserOpener, NoBrowser, NoNotifier, Notifier, Opener, SystemNotifier, Window,
};

/// Everything configurable about a daemon. [`DaemonConfig::new`] gives the production defaults for a data
/// directory; tests override single fields.
pub struct DaemonConfig {
    /// Data directory.
    pub paths: Paths,
    /// `policy.json`.
    pub policy_path: PathBuf,
    /// IPC endpoint (default: derived from the data directory).
    pub endpoint: Option<String>,
    /// Only a client running this image may use the IPC; `None` disables the check (tests only).
    pub allowed_image: Option<PathBuf>,
    /// Opens the browser.
    pub opener: Arc<dyn Opener>,
    /// Announces a waiting approval outside the browser.
    pub notifier: Arc<dyn Notifier>,
    /// Clock.
    pub clock: Arc<dyn Clock>,
    /// Protection of the stored key (default: the platform's).
    pub protector: Option<Box<dyn Protector>>,
    /// Preferred port of the window.
    pub http_port: u16,
    /// How long an approval request waits.
    pub approval_timeout: Duration,
    /// Whether the session has a screen, when it is not to be looked up (tests); `None`: ask the system.
    pub screen: Option<bool>,
    /// Whether the session of the daemon is one that a person sees (interactive, connected, not locked), when it
    /// is not to be looked up (tests); `None`: ask the system. Only then does the daemon open a browser or show a notification itself.
    pub console: Option<bool>,
    /// How long a request on a machine without a screen waits for somebody to watch the queue.
    pub headless_grace: Duration,
    /// Period of the background timer; `None`: the caller drives `Vault::tick` itself.
    pub tick_every: Option<Duration>,
    /// Restore the stored key at start (the start waits a little for it, the restore goes on in the background).
    pub restore: bool,
    /// Pauses, per-attempt limit and waits of the restore (see [`RestoreTiming`]).
    pub restore_timing: RestoreTiming,
    /// Agents and wrapping for the window.
    pub integrations: Option<Arc<dyn Integrations>>,
    /// Updates of the program (checks, install); `None`: this build has none.
    pub updater: Option<Arc<dyn crate::updates::Updater>>,
    /// How often the background task of the `auto` policy looks.
    pub update_timing: crate::updates::AutoTiming,
    /// Protection of the key of the files' checksums (default: the platform's, with an entropy file of its own).
    pub integrity_protector: Option<Box<dyn Protector>>,
    /// Asks the person on the screen (Windows Hello, the system password prompt, a dialog with a code). The
    /// default is the backend of the system; a development build also reads `VW_MCP_BROKER_VERIFIER`. Tests
    /// pass a fake: the real dialogs do not run in CI.
    pub verifier: Arc<dyn UserVerifier>,
    /// Development builds only: serve the window also to a caller that has an agent among its parent
    /// processes. Always false in a release build.
    pub skip_agent_check: bool,
}

impl DaemonConfig {
    /// Production defaults for `paths`.
    #[must_use]
    pub fn new(paths: Paths) -> Self {
        // debug switches: a development build or tests only
        let dev = |name: &str| {
            cfg!(any(test, feature = "dev-env"))
                && std::env::var_os(name).is_some_and(|v| !v.is_empty())
        };
        let no_browser = dev("VW_MCP_BROKER_NO_BROWSER");
        DaemonConfig {
            paths,
            policy_path: policy_path(),
            endpoint: None,
            allowed_image: sys::current_exe().ok(),
            opener: if no_browser {
                Arc::new(NoBrowser)
            } else {
                Arc::new(BrowserOpener)
            },
            notifier: if no_browser || cfg!(any(test, feature = "dev-env")) {
                Arc::new(NoNotifier)
            } else {
                Arc::new(SystemNotifier)
            },
            clock: Arc::new(SystemClock),
            protector: None,
            http_port: http::DEFAULT_PORT,
            approval_timeout: DEFAULT_TIMEOUT,
            screen: None,
            console: None,
            headless_grace: crate::approvals::HEADLESS_GRACE,
            tick_every: Some(Duration::from_secs(10)),
            restore: true,
            restore_timing: RestoreTiming::default(),
            integrations: None,
            updater: None,
            update_timing: crate::updates::AutoTiming::default(),
            integrity_protector: None,
            verifier: crate::verify::system_backend(),
            skip_agent_check: dev("VW_MCP_BROKER_SKIP_AGENT_CHECK"),
        }
    }
}

/// Why a daemon did not start.
#[derive(Debug)]
pub enum StartError {
    /// Another daemon of this user already runs.
    AlreadyRunning,
    /// Any other failure.
    Io(io::Error),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StartError::AlreadyRunning => f.write_str("daemon is already running"),
            StartError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for StartError {}

impl From<io::Error> for StartError {
    fn from(e: io::Error) -> Self {
        StartError::Io(e)
    }
}

/// The exclusive lock of a data directory: one daemon, or one offline writer, at a time.
///
/// The lock is given back by an explicit unlock, on every way out (the guard's `Drop`), not by closing the file.
/// Closing is not enough: Windows releases the locks of a closed file "when resources allow", and on Unix a
/// `flock` belongs to the open file description, which a process forked by another thread at that moment keeps
/// open until its `exec`. A daemon started right after the holder is gone would then find the directory taken.
struct DirLock(Option<std::fs::File>);

impl DirLock {
    /// Takes the lock of `paths`.
    ///
    /// # Errors
    /// [`StartError::AlreadyRunning`] when it is held; I/O errors otherwise.
    fn acquire(paths: &Paths) -> Result<DirLock, StartError> {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(paths.lock())?;
        match file.try_lock() {
            Ok(()) => Ok(DirLock(Some(file))),
            Err(std::fs::TryLockError::WouldBlock) => Err(StartError::AlreadyRunning),
            Err(std::fs::TryLockError::Error(e)) => Err(StartError::Io(e)),
        }
    }

    /// Gives the lock back at once.
    fn release(&mut self) {
        if let Some(f) = self.0.take() {
            let _ = f.unlock();
        }
    }
}

impl Drop for DirLock {
    fn drop(&mut self) {
        self.release();
    }
}

/// A running daemon.
pub struct Daemon {
    /// The shared state (tests reach into it).
    pub app: Arc<App>,
    /// Port of the window server.
    pub http_port: u16,
    /// The IPC endpoint.
    pub endpoint: String,
    stops: Vec<Arc<Notify>>,
    tasks: Vec<JoinHandle<()>>,
    lock: DirLock,
}

impl Daemon {
    /// Starts a daemon.
    ///
    /// # Errors
    /// [`StartError::AlreadyRunning`] when the lock is held; I/O errors otherwise.
    pub async fn start(cfg: DaemonConfig) -> Result<Daemon, StartError> {
        let paths = cfg.paths.clone();
        fsutil::ensure_private_dir(&paths.dir)?;
        let lock = DirLock::acquire(&paths)?;
        let clock = cfg.clock;
        let policy = Policy::load(&cfg.policy_path);
        let audit = Arc::new(AuditLog::new(paths.audit_dir(), Arc::clone(&clock)));
        audit.prune();
        // the files of settings and decisions are checked against the checksums of the daemon's own writes
        let integrity_protector = cfg.integrity_protector.unwrap_or_else(|| {
            platform_protector(&paths.dir.join("integrity.entropy"), Purpose::Integrity)
        });
        let integrity = Arc::new(Integrity::open(&paths, Some(integrity_protector)));
        let (settings, settings_notice) =
            SettingsStore::load_checked(paths.settings(), &policy, Some(Arc::clone(&integrity)));
        let settings = Arc::new(settings);
        // an explicit language in the settings is the language of this process (`auto` leaves what the entry
        // point chose)
        {
            let lang = settings.get().language;
            if lang != i18n::AUTO {
                crate::lang::apply_setting(&lang);
            }
        }
        let (decisions, decisions_notice) = DecisionsFileStore::load_checked(
            paths.decisions(),
            Arc::clone(&clock),
            Some(Arc::clone(&integrity)),
        );
        let decisions = Arc::new(decisions);
        let tamper_notice = match (settings_notice, decisions_notice) {
            (Some(a), Some(b)) => Some(format!("{a} {b}")),
            (a, b) => a.or(b),
        };
        if let Some(n) = &tamper_notice {
            audit.daemon_event(
                "integrity",
                &[
                    (
                        "note",
                        json!("a state file was changed outside the daemon: reset"),
                    ),
                    ("status", json!("error")),
                    ("detail", json!(n)),
                ],
            );
        }
        let protector = cfg
            .protector
            .unwrap_or_else(|| platform_protector(&paths.entropy(), Purpose::Session));
        let store = SessionStore::new(paths.session(), protector);
        let vault = Vault::new(
            Arc::clone(&clock),
            Arc::clone(&settings),
            policy.clone(),
            store,
            Arc::clone(&audit),
        );
        let window = Arc::new(Window::new(Arc::clone(&clock), cfg.opener));
        window.set_audit(Arc::clone(&audit));
        window.set_notifier(cfg.notifier);
        {
            // no screen: by the setting, or by the session when the setting says `auto`
            let st = Arc::clone(&settings);
            let screen = cfg.screen;
            window.set_headless_source(Arc::new(move || st.get().headless.resolve_with(screen)));
        }
        {
            // the daemon puts things on a screen only in an interactive session that somebody is connected to (the
            // console, or a remote one) and that is not locked
            // a daemon that is told it has a screen (tests) is told it sits in such a session too
            let console = cfg.console.or(cfg.screen);
            window.set_console_source(Arc::new(move || {
                console.unwrap_or_else(sys::in_active_session)
            }));
        }
        {
            // a person who asks for the window opens the browser in his own session: it has a screen when the
            // setting says so, or (`auto`) when that session is not the service session 0
            let st = Arc::clone(&settings);
            let screen = cfg.screen.or_else(sys::dev_session_override);
            window.set_caller_screen_source(Arc::new(move |session| match st.get().headless {
                HeadlessMode::On => false,
                HeadlessMode::Off => true,
                HeadlessMode::Auto => screen
                    .unwrap_or_else(|| session.map_or_else(sys::graphical_session, |s| s != 0)),
            }));
        }
        let approvals = Arc::new(Approvals::new(
            Arc::clone(&clock),
            cfg.approval_timeout,
            Arc::clone(&window),
            Arc::clone(&audit),
        ));
        approvals.set_headless_grace(cfg.headless_grace);
        let allow_all = Arc::new(AllowAll::new(
            Arc::clone(&settings),
            Arc::clone(&clock),
            Arc::clone(&audit),
        ));
        approvals.set_allow_all(Arc::clone(&allow_all));
        let gate = Gate::new(
            Arc::clone(&vault),
            Arc::clone(&settings),
            Arc::clone(&decisions),
            Arc::clone(&approvals),
            Arc::clone(&audit),
            Arc::clone(&window),
            Arc::clone(&clock),
            Arc::clone(&allow_all),
        );
        // the lock file keeps the daemon and the installer to one prompt at a time, however many processes ask
        let verifier = Arc::new(
            Verifier::new(
                cfg.verifier,
                Arc::clone(&clock),
                !(policy.user_verification_ask
                    || settings.get().user_verification == UserVerification::Ask),
            )
            .with_lock_file(paths.dir.join(crate::verify::LOCK_FILE)),
        );
        {
            // the strict mode is a setting (or the pin of the administrator's policy): turning it on or off takes
            // effect at once
            let st = Arc::clone(&settings);
            let pinned = policy.user_verification_ask;
            verifier.set_strict_source(Arc::new(move || {
                pinned || st.get().user_verification == UserVerification::Ask
            }));
        }
        {
            // the prompt appears on the screen of the user: the daemon needs one, and a session that a
            // person sees (see `session.rs`)
            let w = Arc::clone(&window);
            verifier.set_screen_source(Arc::new(move || w.shows_ui()));
            // the words of a refusal: what is wrong with the session (a test that fixes the answer has none)
            let fixed = cfg.console.or(cfg.screen).is_some();
            verifier.set_problem_source(Arc::new(move || {
                if fixed { None } else { sys::session_problem() }
            }));
        }
        let endpoint = cfg.endpoint.unwrap_or_else(|| paths.endpoint());
        let mut app = App::new(
            clock,
            paths.clone(),
            settings,
            policy,
            vault,
            decisions,
            approvals,
            audit,
            Arc::clone(&window),
            gate,
            allow_all,
            verifier,
            cfg.allowed_image,
        );
        app.skip_agent_check = cfg.skip_agent_check;
        let app = Arc::new(app);
        if let Some(n) = tamper_notice {
            app.set_tamper_notice(n);
        }

        if let Some(i) = cfg.integrations {
            app.set_integrations(i);
        }
        if let Some(u) = cfg.updater {
            app.set_updater(u);
        }
        // The lock is ours, so a taken endpoint belongs to a daemon that is going away (an update starts the next one
        // as the old one exits; the connections of the old one close a moment after it): it is waited for briefly
        let bind_deadline = tokio::time::Instant::now() + Duration::from_millis(500);
        let listener = loop {
            match Listener::bind(&endpoint) {
                Ok(l) => break l,
                Err(e)
                    if (e.kind() == io::ErrorKind::AddrInUse
                        || e.kind() == io::ErrorKind::PermissionDenied)
                        && tokio::time::Instant::now() < bind_deadline =>
                {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                Err(e) => {
                    return Err(
                        if e.kind() == io::ErrorKind::AddrInUse
                            || e.kind() == io::ErrorKind::PermissionDenied
                        {
                            StartError::AlreadyRunning
                        } else {
                            StartError::Io(e)
                        },
                    );
                }
            }
        };
        let http_listener = http::bind(cfg.http_port).await?;
        let http_port = http_listener.local_addr()?.port();
        window.set_port(http_port);

        let info = json!({
            "pid": std::process::id(),
            "http_port": http_port,
            "endpoint": endpoint,
            "started": rfc3339(app.clock.now()),
            "version": app.version,
        });
        fsutil::write_private(&paths.info(), info.to_string().as_bytes())?;

        app.audit.daemon_event(
            "daemon",
            &[
                ("note", json!("start")),
                ("version", json!(app.version)),
                ("key_store", crate::protector::key_store_json()),
            ],
        );
        // The stored key comes back in the background, with short pauses after a transient failure. The start
        // waits a little for it: a client that connects meanwhile waits in the pipe backlog instead of being told
        // "locked" for a vault that is about to open. A slow server does not hold the daemon back: it serves in the
        // state "restoring", and a request that needs the vault waits for the restore for a bounded time.
        app.vault.set_restore_timing(cfg.restore_timing.clone());
        let s_restore = Arc::new(Notify::new());
        let mut restore_task = None;
        if cfg.restore && app.vault.begin_restore() {
            let (vault, stop) = (Arc::clone(&app.vault), Arc::clone(&s_restore));
            restore_task = Some(tokio::spawn(async move {
                tokio::select! {
                    () = stop.notified() => {}
                    () = vault.run_restore() => {}
                }
            }));
            app.vault.wait_restored(cfg.restore_timing.start_wait).await;
        }
        let (s_ipc, s_http, s_tick) = (
            Arc::new(Notify::new()),
            Arc::new(Notify::new()),
            Arc::new(Notify::new()),
        );
        let mut tasks = vec![
            tokio::spawn(ipc_server::serve(
                Arc::clone(&app),
                listener,
                Arc::clone(&s_ipc),
            )),
            tokio::spawn(http::serve(
                Arc::clone(&app),
                http_listener,
                Arc::clone(&s_http),
            )),
        ];
        let mut stops = vec![s_ipc, s_http];
        if let Some(t) = restore_task {
            tasks.push(t);
            stops.push(s_restore);
        }
        if app.updater().is_some() {
            let stop = Arc::new(Notify::new());
            tasks.push(tokio::spawn(crate::updates::run_auto(
                Arc::clone(&app),
                cfg.update_timing,
                Arc::clone(&stop),
            )));
            stops.push(stop);
        }
        if let Some(period) = cfg.tick_every {
            let vault = Arc::clone(&app.vault);
            let audit = Arc::clone(&app.audit);
            let stop = Arc::clone(&s_tick);
            tasks.push(tokio::spawn(async move {
                let mut n: u64 = 0;
                loop {
                    tokio::select! {
                        () = stop.notified() => return,
                        () = tokio::time::sleep(period) => {}
                    }
                    vault.tick().await;
                    n += 1;
                    if n.is_multiple_of(8640) {
                        audit.prune();
                    }
                }
            }));
            stops.push(s_tick);
        }
        Ok(Daemon {
            app,
            http_port,
            endpoint,
            stops,
            tasks,
            lock,
        })
    }

    /// Orderly stop: the key leaves memory, `session.bin` stays so that the next start restores it.
    pub async fn stop(mut self) {
        self.app
            .stopping
            .store(true, std::sync::atomic::Ordering::SeqCst);
        for s in &self.stops {
            s.notify_one();
        }
        for mut t in self.tasks.drain(..) {
            // A task that does not finish in time is cancelled and awaited: dropping its handle would leave it
            // running with its listener, and the next start would find the endpoint taken.
            if tokio::time::timeout(Duration::from_secs(2), &mut t)
                .await
                .is_err()
            {
                t.abort();
                let _ = t.await;
            }
        }
        self.app.vault.shutdown();
        self.app
            .audit
            .daemon_event("daemon", &[("note", json!("stop"))]);
        let _ = std::fs::remove_file(self.app.paths.info());
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.endpoint);
        crate::ipc::wait_endpoint_free(&self.endpoint).await;
        self.release_lock();
    }

    /// Gives the lock of the data directory back at once (see [`DirLock`]).
    fn release_lock(&mut self) {
        self.lock.release();
    }

    /// Stops the tasks at once, without any cleanup: what a crash looks like from the outside (tests). It returns
    /// when every task is gone, so the listeners they owned are closed: `abort` only asks the runtime to drop a
    /// task, and a daemon started right after it could still find the endpoint taken.
    pub async fn crash(mut self) {
        for t in &self.tasks {
            t.abort();
        }
        for t in self.tasks.drain(..) {
            let _ = t.await;
        }
        self.app.vault.shutdown();
        crate::ipc::wait_endpoint_free(&self.endpoint).await;
        self.release_lock();
    }
}

/// Returns when the operating system asks the daemon to stop: Ctrl-C, and on Unix also SIGTERM (`systemctl stop`,
/// `kill`, the installer). A process without a console never gets Ctrl-C and waits for the OS to end it.
async fn wait_for_stop() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = term.recv() => {}
                r = tokio::signal::ctrl_c() => {
                    if r.is_err() {
                        std::future::pending::<()>().await;
                    }
                }
            }
            return;
        }
    }
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// The `vaultwarden-mcp-broker daemon` entry point: runs until Ctrl-C (on Unix also SIGTERM).
///
/// # Errors
/// When the daemon cannot start.
pub async fn run(cfg: DaemonConfig) -> Result<(), StartError> {
    let d = Daemon::start(cfg).await?;
    wait_for_stop().await;
    d.stop().await;
    Ok(())
}

/// Why a setting could not be written without a daemon.
#[derive(Debug)]
pub enum OfflineError {
    /// A daemon runs: it owns the settings, use the window or `settings set`.
    Running,
    /// The file could not be written.
    Io(String),
}

/// Changes the settings in the data of a program that is not running (the installer, before the first start).
///
/// # Errors
/// [`OfflineError`].
pub fn update_settings_offline(
    paths: &Paths,
    policy_file: &std::path::Path,
    change: impl FnOnce(&mut crate::settings::Settings),
) -> Result<(), OfflineError> {
    let io_err = |e: io::Error| OfflineError::Io(e.to_string());
    fsutil::ensure_private_dir(&paths.dir).map_err(io_err)?;
    let _lock = DirLock::acquire(paths).map_err(|e| match e {
        StartError::AlreadyRunning => OfflineError::Running,
        StartError::Io(e) => OfflineError::Io(e.to_string()),
    })?;
    let policy = Policy::load(policy_file);
    let protector = platform_protector(&paths.dir.join("integrity.entropy"), Purpose::Integrity);
    let integrity = Arc::new(Integrity::open(paths, Some(protector)));
    let (store, _) = SettingsStore::load_checked(paths.settings(), &policy, Some(integrity));
    let _txn = store.txn();
    let old = store.get();
    let mut s = old.clone();
    change(&mut s);
    store.set(s.clone()).map_err(io_err)?;
    journal_offline(paths, &old, &s);
    Ok(())
}

/// Writes an action of an installer command (a program replacement, a rollback) to the audit trail with the agent
/// seen among the parents of this process: nothing asks the person in the default mode, so the trail is where the
/// action and its caller are recorded.
pub fn journal_installer_action(
    paths: &Paths,
    note: &str,
    ok: bool,
    extra: &[(&str, serde_json::Value)],
) {
    let audit = AuditLog::new(paths.audit_dir(), Arc::new(SystemClock));
    let chain = sys::parent_chain(std::process::id(), 10);
    let mut fields: Vec<(&str, serde_json::Value)> = vec![
        ("note", json!(note)),
        ("status", json!(if ok { "ok" } else { "error" })),
        ("initiator", json!("installer")),
        ("agent", json!(crate::agent::detect_agent(&chain))),
        ("pid", json!(std::process::id())),
    ];
    fields.extend(extra.iter().map(|(k, v)| (*k, v.clone())));
    audit.daemon_event("update", &fields);
}

/// Writes the change of an installer run to the audit trail: nothing asks the person in the default mode, so the
/// trail is where the action and its caller (the agent seen among the parents of this process) are recorded.
fn journal_offline(
    paths: &Paths,
    old: &crate::settings::Settings,
    new: &crate::settings::Settings,
) {
    let mut notes: Vec<String> = Vec::new();
    if old.approval_mode != new.approval_mode || old.allow_all_until != new.allow_all_until {
        notes.push(format!(
            "approval_mode={} until={}",
            new.approval_mode.as_str(),
            new.allow_all_until.as_deref().unwrap_or("forever")
        ));
    }
    if old.update_policy != new.update_policy {
        notes.push(format!("update_policy={}", new.update_policy.as_str()));
    }
    if notes.is_empty() {
        return;
    }
    let audit = AuditLog::new(paths.audit_dir(), Arc::new(SystemClock));
    let chain = sys::parent_chain(std::process::id(), 10);
    audit.daemon_event(
        "settings",
        &[
            ("note", json!(notes.join(" "))),
            ("status", json!("ok")),
            ("initiator", json!("installer")),
            ("agent", json!(crate::agent::detect_agent(&chain))),
        ],
    );
}

/// Sets the approval mode in the data of a program that is not running.
///
/// # Errors
/// [`OfflineError`].
pub fn set_approval_mode_offline(
    paths: &Paths,
    policy_file: &std::path::Path,
    clock: &dyn Clock,
    mode: crate::settings::ApprovalMode,
    duration: Option<Duration>,
) -> Result<(), OfflineError> {
    update_settings_offline(paths, policy_file, |s| {
        s.approval_mode = mode;
        s.allow_all_until = match (mode, duration) {
            (crate::settings::ApprovalMode::AllowAll, Some(d)) => Some(rfc3339(clock.now() + d)),
            _ => None,
        };
    })
}

/// Sets the update policy in the data of a program that is not running.
///
/// # Errors
/// [`OfflineError`].
pub fn set_update_policy_offline(
    paths: &Paths,
    policy_file: &std::path::Path,
    policy: crate::settings::UpdatePolicy,
) -> Result<(), OfflineError> {
    update_settings_offline(paths, policy_file, |s| s.update_policy = policy)
}

#[cfg(test)]
mod lock_tests {
    use super::*;

    /// A copy of the lock's file in another holder (a process forked at that moment keeps the descriptor until its
    /// `exec`) must not keep the directory taken once the lock is gone.
    #[test]
    fn the_lock_is_free_as_soon_as_it_is_dropped_even_if_a_copy_of_its_file_lives_on() {
        let dir = std::env::temp_dir().join(format!("vwmb-lock-{}", std::process::id()));
        let paths = Paths::new(dir.join("data"));
        fsutil::ensure_private_dir(&paths.dir).unwrap();
        let lock = DirLock::acquire(&paths).expect("first");
        assert!(matches!(
            DirLock::acquire(&paths),
            Err(StartError::AlreadyRunning)
        ));
        let copy = lock.0.as_ref().unwrap().try_clone().unwrap();
        drop(lock);
        let again = DirLock::acquire(&paths);
        drop(copy);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(again.is_ok(), "{:?}", again.err());
    }
}
