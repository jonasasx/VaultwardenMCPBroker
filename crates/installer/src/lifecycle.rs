//! Installation, update and removal: each is a list of steps with a status, so that a dry run, the console and
//! a message box all show the same thing.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use daemon::{ClientConfig, DaemonClient};
use sha2::{Digest, Sha256};

use crate::agents::{self, AgentError, AgentId, Link, Outcome, disconnect, status};
use crate::autostart;
use crate::cli;
use crate::config::{Config, EXE_NAME, VERSION};
use crate::hub;
#[cfg(windows)]
use crate::registry;
use crate::release::Version;
use crate::update;
use crate::wrap;

/// Result of one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepStatus {
    /// Done.
    Done,
    /// Nothing to do, or not applicable.
    Skipped,
    /// A dry run: would be done.
    Planned,
    /// Failed.
    Failed,
}

/// One step.
#[derive(Clone, Debug)]
pub struct Step {
    /// What it is about.
    pub title: String,
    /// How it ended.
    pub status: StepStatus,
    /// Details, ready to show.
    pub detail: String,
}

/// The outcome of a command of the installer.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Steps in order.
    pub steps: Vec<Step>,
    /// The address of the management window, when it was opened.
    pub window_url: Option<String>,
    /// The version that was installed before the program file was replaced.
    pub from_version: Option<String>,
    /// The version of the new file.
    pub to_version: Option<String>,
    /// The program file was replaced (or an attempt was made): the result is worth remembering.
    pub attempted: bool,
    /// The new file did not start and the old one was put back.
    pub rolled_back: bool,
}

impl Report {
    fn push(&mut self, title: impl Into<String>, status: StepStatus, detail: impl Into<String>) {
        self.steps.push(Step {
            title: title.into(),
            status,
            detail: detail.into(),
        });
    }

    /// No step failed.
    #[must_use]
    pub fn ok(&self) -> bool {
        self.steps.iter().all(|s| s.status != StepStatus::Failed)
    }

    /// The report as text for a console or a message box.
    #[must_use]
    pub fn render(&self) -> String {
        let mut s = String::new();
        let marks = [
            i18n::t!("installer.mark.done"),
            i18n::t!("installer.mark.skipped"),
            i18n::t!("installer.mark.planned"),
            i18n::t!("installer.mark.failed"),
        ];
        let width = marks.iter().map(|m| m.chars().count()).max().unwrap_or(0);
        for st in &self.steps {
            let mark = &marks[match st.status {
                StepStatus::Done => 0,
                StepStatus::Skipped => 1,
                StepStatus::Planned => 2,
                StepStatus::Failed => 3,
            }];
            s.push_str(&format!("{mark:<width$} {}", st.title));
            if !st.detail.is_empty() {
                s.push_str(&format!(": {}", st.detail));
            }
            s.push('\n');
        }
        s
    }
}

/// Options of `setup` and `update`.
#[derive(Clone, Debug, Default)]
pub struct SetupOpts {
    /// Do not open the window.
    pub no_open: bool,
    /// Do not connect agents.
    pub no_agents: bool,
    /// Show the plan, change nothing.
    pub dry_run: bool,
    /// Install this file instead of the running one (`update`).
    pub source: Option<PathBuf>,
    /// The SHA-256 the file must have (lower-case hex): typed by the user or taken from a signed manifest. The
    /// file is neither started nor installed without it.
    pub expected_sha256: Option<String>,
    /// Allow an older or equal version.
    pub force: bool,
    /// The version the file must report (the one in the signed manifest).
    pub expected_version: Option<String>,
    /// Check, right before the restart, that no request waits for an answer and that the user agreed to lose
    /// a key that lives in memory only. `None`: no check (an update by hand from a terminal that is watching).
    pub gate: Option<GateOpts>,
    /// Remember the result in `update.json` and name where the update came from (`auto`, `manual`, `rollback`).
    pub record: Option<String>,
    /// This is `rollback`: the version that is replaced is not offered again by the automatic update.
    pub is_rollback: bool,
}

/// The conditions of a restart that must not lose anything.
#[derive(Clone, Copy, Debug, Default)]
pub struct GateOpts {
    /// The user agreed that the vault is locked by the restart when the key is kept in memory only.
    pub allow_lock: bool,
}

/// Options of `uninstall`.
#[derive(Clone, Debug, Default)]
pub struct UninstallOpts {
    /// Also delete the data and the stored key.
    pub purge: bool,
    /// Show the plan, change nothing.
    pub dry_run: bool,
}

// ---------- the daemon ----------

fn client(cfg: &Config) -> Arc<DaemonClient> {
    DaemonClient::new(ClientConfig {
        endpoint: cfg.data.endpoint(),
        client_hint: "installer".into(),
        args: Vec::new(),
        spawn: None,
        start_wait: Duration::ZERO,
    })
}

/// The daemon answers on its pipe. The installer is usually another copy of the program than the daemon (the
/// downloaded file against the installed one), and the daemon refuses clients of another image with `forbidden`:
/// that answer still says it is alive.
async fn running(cfg: &Config) -> bool {
    matches!(
        tokio::time::timeout(Duration::from_secs(12), client(cfg).status()).await,
        Ok(Ok(_) | Err(daemon::CallError::Daemon(_)))
    )
}

fn daemon_pid(cfg: &Config) -> Option<u32> {
    let b = std::fs::read(cfg.data.info()).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&b).ok()?;
    u32::try_from(v.get("pid")?.as_u64()?).ok()
}

#[cfg(windows)]
fn no_window(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000);
}

/// Asks the process to end: `taskkill /F` on Windows; on Unix SIGTERM (the daemon closes its files and removes
/// its socket; `stop_daemon` sends SIGKILL when it is still there after a few seconds).
fn terminate(pid: u32) {
    #[cfg(windows)]
    {
        let sysroot = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        let mut cmd = std::process::Command::new(sysroot.join("System32").join("taskkill.exe"));
        cmd.args(["/PID", &pid.to_string(), "/F"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        no_window(&mut cmd);
        let _ = cmd.status();
    }
    #[cfg(unix)]
    {
        let _ = daemon::sys::signal_process(pid, false);
    }
}

/// Stops the daemon of this data directory. `Ok(false)`: it did not run.
///
/// # Errors
/// When the process cannot be identified or does not stop.
pub async fn stop_daemon(cfg: &Config) -> Result<bool, String> {
    if !running(cfg).await {
        return Ok(false);
    }
    let pid = daemon_pid(cfg).ok_or_else(|| i18n::t!("installer.daemon.pidUnknown"))?;
    let image = daemon::sys::process_image_path(pid)
        .ok_or_else(|| i18n::t!("installer.daemon.processNotFound"))?;
    let is_broker = image
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(EXE_NAME))
        || image.to_string_lossy().contains(".old-");
    if !is_broker {
        return Err(i18n::t!("installer.daemon.notBroker"));
    }
    terminate(pid);
    for i in 0..40 {
        // "ended" is the exit of the process, not the loss of its image name: a process that has ended stays
        // as an object, with its id and image, while any other process holds a handle to it (the one that
        // started the daemon, for instance)
        if !running(cfg).await && !daemon::sys::process_alive(pid) {
            return Ok(true);
        }
        #[cfg(unix)]
        if i == 25 {
            let _ = daemon::sys::signal_process(pid, true);
        }
        let _ = i;
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    Err(i18n::t!("installer.daemon.didNotStop"))
}

/// Starts the daemon from `exe` and waits until it answers.
///
/// # Errors
/// When it does not start.
pub async fn start_daemon(cfg: &Config, exe: &Path) -> Result<(), String> {
    if running(cfg).await {
        return Ok(());
    }
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("daemon");
    if cfg.data_dir_overridden {
        cmd.arg("--data-dir").arg(&cfg.data.dir);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW
        cmd.creation_flags(0x0000_0008 | 0x0000_0200 | 0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // a group of its own: a Ctrl-C in the terminal of the installer does not stop the daemon
        cmd.process_group(0);
    }
    cmd.spawn().map_err(|e| {
        i18n::t!(
            "installer.daemon.startFailed",
            detail = cli::sanitize(&e.to_string(), &cfg.home)
        )
    })?;
    for _ in 0..80 {
        if running(cfg).await {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    Err(i18n::t!("installer.daemon.noAnswerAfterStart"))
}

// ---------- files ----------

fn sha256(p: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.finalize().to_vec())
}

/// Whether `a` is a lower version than `b` (semver precedence; text that is not a version falls back to the
/// numbers it starts with).
fn is_older(a: &str, b: &str) -> bool {
    match (Version::parse(a), Version::parse(b)) {
        (Some(x), Some(y)) => x < y,
        _ => version_tuple(a) < version_tuple(b),
    }
}

fn version_tuple(v: &str) -> Vec<u64> {
    v.split(['.', '-', '+'])
        .map_while(|p| p.parse::<u64>().ok())
        .collect()
}

/// The version a program reports with `version`.
#[must_use]
pub fn program_version(exe: &Path) -> Option<String> {
    let o = cli::run(exe, &["version".to_string()], Duration::from_secs(8)).ok()?;
    if !o.success() {
        return None;
    }
    let t = o.stdout.trim().to_string();
    (!t.is_empty() && !version_tuple(&t).is_empty() && t.len() < 40).then_some(t)
}

fn clean_leftovers(dir: &Path) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.filter_map(Result::ok) {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with(&format!("{EXE_NAME}.old-"))
                || n.starts_with(&format!("{EXE_NAME}.new-"))
            {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// Puts `src` in place of `dst`. A running program cannot be overwritten or deleted on Windows, but it can be
/// renamed: the old file is renamed aside. It is returned, so that the caller can put it back when the new
/// program does not start; after a healthy start the caller removes it, and a leftover goes on a later run.
#[cfg(not(unix))]
fn replace_file(src: &Path, dst: &Path) -> std::io::Result<Option<PathBuf>> {
    let dir = dst
        .parent()
        .ok_or_else(|| std::io::Error::other("no dir"))?;
    std::fs::create_dir_all(dir)?;
    clean_leftovers(dir);
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let tmp = dir.join(format!("{EXE_NAME}.new-{stamp}"));
    std::fs::copy(src, &tmp)?;
    if dst.exists() {
        let old = dir.join(format!("{EXE_NAME}.old-{stamp}"));
        if let Err(e) = std::fs::rename(dst, &old) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        if let Err(e) = std::fs::rename(&tmp, dst) {
            let _ = std::fs::rename(&old, dst);
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        return Ok(Some(old));
    } else if let Err(e) = std::fs::rename(&tmp, dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(None)
}

/// Puts `src` in place of `dst`: a copy next to it (mode 0755), then a rename over it. The processes that run the
/// old file keep it, the next start takes the new one; there is never a half-written program at `dst`. The old
/// file stays reachable under the returned name (a hard link, else a copy), so that the caller can put it back.
#[cfg(unix)]
fn replace_file(src: &Path, dst: &Path) -> std::io::Result<Option<PathBuf>> {
    use std::os::unix::fs::PermissionsExt;
    let dir = dst
        .parent()
        .ok_or_else(|| std::io::Error::other("no dir"))?;
    std::fs::create_dir_all(dir)?;
    clean_leftovers(dir);
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let tmp = dir.join(format!("{EXE_NAME}.new-{stamp}"));
    std::fs::copy(src, &tmp)?;
    let old = if dst.exists() {
        let old = dir.join(format!("{EXE_NAME}.old-{stamp}"));
        if std::fs::hard_link(dst, &old).is_err() {
            std::fs::copy(dst, &old)?;
        }
        Some(old)
    } else {
        None
    };
    let put = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
        .and_then(|()| std::fs::rename(&tmp, dst));
    if put.is_err() {
        let _ = std::fs::remove_file(&tmp);
        if let Some(o) = &old {
            let _ = std::fs::remove_file(o);
        }
    }
    put.map(|()| old)
}

fn io_text(cfg: &Config, e: &std::io::Error) -> String {
    cli::sanitize(&e.to_string(), &cfg.home)
}

#[cfg(windows)]
fn today(cfg_time: SystemTime) -> String {
    daemon::clock::rfc3339(cfg_time)
        .chars()
        .take(10)
        .filter(char::is_ascii_digit)
        .collect()
}

// ---------- the shortcut in the "Start" menu ----------

/// File name of the shortcut in the "Start" menu: the name the window and the texts send the user to.
#[cfg(windows)]
pub const SHORTCUT_FILE: &str = "Vaultwarden MCP Broker.lnk";
/// File name of the launcher in the menu of applications.
#[cfg(not(windows))]
pub const SHORTCUT_FILE: &str = "vaultwarden-mcp-broker.desktop";
fn shortcut_title() -> String {
    if cfg!(windows) {
        i18n::t!("installer.shortcut.titleWindows")
    } else {
        i18n::t!("installer.shortcut.titleOther")
    }
}

/// The shortcut of the user's "Start" menu.
#[must_use]
pub fn shortcut_path(cfg: &Config) -> PathBuf {
    cfg.start_menu.join(SHORTCUT_FILE)
}

/// What the shortcut must hold: the installed program with `open`, the same data directory as the autostart.
#[must_use]
pub fn shortcut_spec(cfg: &Config) -> crate::shortcut::Spec {
    let exe = cfg.exe_path();
    let mut arguments = "open".to_string();
    if cfg.data_dir_overridden {
        #[cfg(windows)]
        arguments.push_str(&format!(" --data-dir \"{}\"", cfg.data.dir.display()));
        // the arguments go into the `Exec` line of a desktop entry: its own quoting
        #[cfg(not(windows))]
        arguments.push_str(&format!(
            " --data-dir {}",
            autostart::desktop_quote(&cfg.data.dir.display().to_string())
                .unwrap_or_else(|_| "\"\"".into())
        ));
    }
    crate::shortcut::Spec {
        working_dir: cfg.install_dir.clone(),
        icon: exe.clone(),
        target: exe,
        arguments,
        description: i18n::t!("installer.shortcut.description"),
    }
}

/// How the shortcut stands against what it must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutState {
    /// No file.
    Missing,
    /// A file with another target, arguments, folder, icon or text, or one that is not a shortcut.
    Outdated,
    /// As it must be.
    Current,
}

/// Compares the shortcut in the "Start" menu with what it must be.
#[must_use]
pub fn shortcut_state(cfg: &Config) -> ShortcutState {
    let path = shortcut_path(cfg);
    if !path.exists() {
        return ShortcutState::Missing;
    }
    match crate::shortcut::read(&path) {
        Some(cur) if cur.same_as(&shortcut_spec(cfg)) => ShortcutState::Current,
        _ => ShortcutState::Outdated,
    }
}

fn shortcut_step(cfg: &Config, dry: bool, r: &mut Report) {
    let t = shortcut_title();
    let t = t.as_str();
    if cfg!(target_os = "macos") {
        r.push(
            i18n::t!("installer.shortcut.titleMacos"),
            StepStatus::Skipped,
            i18n::t!("installer.shortcut.macosNone"),
        );
        return;
    }
    let state = shortcut_state(cfg);
    if state == ShortcutState::Current {
        r.push(
            t,
            StepStatus::Skipped,
            i18n::t!("installer.shortcut.exists"),
        );
        return;
    }
    let (plan, done) = if state == ShortcutState::Missing {
        (
            i18n::t!("installer.shortcut.planCreate"),
            i18n::t!("installer.shortcut.created"),
        )
    } else {
        (
            i18n::t!("installer.shortcut.planUpdate"),
            i18n::t!("installer.shortcut.updated"),
        )
    };
    if dry {
        r.push(t, StepStatus::Planned, plan);
        return;
    }
    match crate::shortcut::write(&shortcut_path(cfg), &shortcut_spec(cfg)) {
        Ok(()) => r.push(t, StepStatus::Done, done),
        Err(e) => r.push(t, StepStatus::Failed, io_text(cfg, &e)),
    }
}

/// Only the shortcut step of `setup`, as a report of its own (tests, repair of the shortcut alone).
#[must_use]
pub fn ensure_shortcut(cfg: &Config, dry_run: bool) -> Report {
    let mut r = Report::default();
    shortcut_step(cfg, dry_run, &mut r);
    r
}

fn shortcut_removal_step(cfg: &Config, dry: bool, r: &mut Report) {
    let t = shortcut_title();
    let t = t.as_str();
    let path = shortcut_path(cfg);
    if !path.exists() {
        r.push(
            t,
            StepStatus::Skipped,
            i18n::t!("installer.shortcut.missing"),
        );
    } else if dry {
        r.push(
            t,
            StepStatus::Planned,
            i18n::t!("installer.shortcut.planRemove"),
        );
    } else {
        match std::fs::remove_file(&path) {
            Ok(()) => r.push(t, StepStatus::Done, i18n::t!("installer.shortcut.removed")),
            Err(e) => r.push(t, StepStatus::Failed, io_text(cfg, &e)),
        }
    }
}

// ---------- setup / update ----------

/// The title of the step that refuses to restart the broker now (the command tells what to do next).
#[must_use]
pub fn restart_deferred_title() -> String {
    i18n::t!("installer.step.restartDeferred")
}

/// The title of the step "Starting the broker".
fn start_title() -> String {
    i18n::t!("installer.step.startBroker")
}

/// The text of the "Starting the broker" step after a start: what is true of the vault after a restart.
fn start_detail(restarted: bool, unlocked: Option<bool>) -> String {
    match (restarted, unlocked) {
        (false, _) => i18n::t!("installer.start.started"),
        (true, Some(true)) => i18n::t!("installer.start.restartedKeyRestored"),
        (true, Some(false)) => i18n::t!("installer.start.restartedLocked"),
        (true, None) => i18n::t!("installer.start.restarted"),
    }
}

fn status_args(cfg: &Config) -> Vec<String> {
    // the answer is read by the program, in English whatever the language of the user is
    let mut args = vec!["status".to_string(), "--lang".into(), "en".into()];
    if cfg.data_dir_overridden {
        args.push("--data-dir".into());
        args.push(cfg.data.dir.display().to_string());
    }
    args
}

/// The new program answers: its daemon is up and serves `status` to the program itself (only a client of the
/// daemon's own image is served), and the program reports the version it was expected to.
async fn healthy(cfg: &Config, exe: &Path, expected: &str) -> Result<(), String> {
    if !running(cfg).await {
        return Err(i18n::t!("installer.start.noAnswer"));
    }
    let ok = cli::run(exe, &status_args(cfg), Duration::from_secs(20)).is_ok_and(|o| o.success());
    if !ok {
        return Err(i18n::t!("installer.start.statusFailed"));
    }
    match program_version(exe) {
        Some(v) if v == expected => Ok(()),
        other => Err(i18n::t!(
            "installer.start.wrongVersion",
            found = other.unwrap_or_default(),
            expected = expected
        )),
    }
}

/// Why the restart must wait: a request of an agent is waiting, or the key lives in memory only and the user has
/// not agreed to lock the vault. `None`: go on (also when no daemon runs).
async fn gate_refusal(cfg: &Config, g: GateOpts) -> Option<String> {
    match tokio::time::timeout(Duration::from_secs(12), client(cfg).status()).await {
        Ok(Ok(s)) => daemon::updates::gate(s.pending_approvals, s.memory_only, g.allow_lock)
            .err()
            .map(|b| b.text().to_string()),
        // alive but it does not serve this program (another image): its state is unknown
        Ok(Err(daemon::CallError::Daemon(_))) if !g.allow_lock => {
            Some(i18n::t!("installer.gate.unknownState"))
        }
        _ => None,
    }
}

/// Whether the vault of the running daemon is unlocked, asked through the installed program (only a client of
/// the daemon's own image is served). `None`: no clear answer.
fn vault_unlocked(cfg: &Config, exe: &Path) -> Option<bool> {
    let args = status_args(cfg);
    let o = cli::run(exe, &args, Duration::from_secs(15)).ok()?;
    if !o.success() {
        return None;
    }
    // the English lines of `status` (asked with `--lang en`, see `status_args`)
    let unlocked = i18n::tl!(i18n::Lang::En, "cli.status.unlockedUntil", time = "");
    let unlocked = unlocked.split('{').next().unwrap_or_default().trim_end();
    let locked = i18n::tl!(i18n::Lang::En, "cli.status.locked");
    if o.stdout.contains(unlocked) {
        Some(true)
    } else if o.stdout.contains(locked.as_str()) {
        Some(false)
    } else {
        None
    }
}

/// Installation, repair and update: the same steps; a repeated run changes only what differs. An update file
/// is checked against its expected SHA-256 first, on a private copy, before anything starts it.
pub async fn setup(cfg: &Config, o: &SetupOpts) -> Report {
    let mut opts = o.clone();
    let mut staged: Option<PathBuf> = None;
    if let Some(src) = &o.source {
        let verified = match &o.expected_sha256 {
            None => Err(i18n::t!("installer.setup.noHash")),
            Some(h) => crate::release::stage_and_verify(src, &cfg.data.dir, h),
        };
        match verified {
            Ok(copy) => {
                opts.source = Some(copy.clone());
                staged = Some(copy);
            }
            Err(why) => {
                let mut r = Report::default();
                r.push(
                    i18n::t!("installer.step.verifyFile"),
                    StepStatus::Failed,
                    why,
                );
                return r;
            }
        }
    }
    let rep = setup_checked(cfg, &opts).await;
    if let Some(copy) = staged {
        crate::release::discard(&copy);
    }
    if let Some(source) = &o.record
        && !o.dry_run
    {
        finish_record(cfg, o, source, &rep);
    }
    rep
}

/// Remembers how an update or a rollback ended, for the window and for the next automatic check.
fn finish_record(cfg: &Config, o: &SetupOpts, source: &str, rep: &Report) {
    let how = match source {
        "auto" => i18n::t!("installer.how.auto"),
        "rollback" => i18n::t!("installer.how.rollback"),
        _ => i18n::t!("installer.how.manual"),
    };
    update::update_state(cfg, |s| {
        s.applying_since = None;
        if !rep.attempted {
            return;
        }
        let from = rep.from_version.clone().unwrap_or_default();
        let to = rep.to_version.clone().unwrap_or_default();
        let failed = rep
            .steps
            .iter()
            .find(|st| st.status == StepStatus::Failed)
            .map(|st| st.detail.clone())
            .unwrap_or_default();
        let (outcome, detail) = if rep.rolled_back {
            (
                "rolled_back",
                i18n::t!(
                    "installer.record.rolledBack",
                    to = to,
                    failed = failed,
                    from = from
                ),
            )
        } else if rep.ok() {
            (
                "applied",
                i18n::t!("installer.record.applied", from = from, to = to, how = how),
            )
        } else {
            ("failed", failed)
        };
        s.last_apply = Some(update::Applied {
            at: daemon::clock::rfc3339(SystemTime::now()),
            from: from.clone(),
            to,
            outcome: outcome.into(),
            detail,
        });
        if rep.ok() && o.is_rollback {
            s.skip_version = Some(from).filter(|v| !v.is_empty());
        }
    });
}

/// Keeps the file that was replaced for `rollback`, and removes the leftovers of the replacement.
fn finish_backup(cfg: &Config, old: &Path, version: Option<&str>) {
    let kept = update::previous_file(cfg);
    if let (Some(v), Some(dir)) = (version.filter(|v| !v.is_empty()), kept.parent())
        && std::fs::create_dir_all(dir).is_ok()
        && std::fs::copy(old, &kept).is_ok()
    {
        let _ = daemon::sys::restrict_to_owner(dir, true);
        if let Ok(h) = crate::release::sha256_file(&kept) {
            update::update_state(cfg, |s| {
                s.previous = Some(update::Previous {
                    version: v.to_string(),
                    sha256: h,
                });
            });
        }
    }
    if std::fs::remove_file(old).is_err() && old.exists() {
        // Windows: the program that is running this very update was started from that file
        schedule_file_removal(old);
    }
    if let Some(d) = old.parent() {
        clean_leftovers(d);
    }
}

/// The new program did not start: stops whatever runs, puts the old file back and starts the daemon from it.
async fn roll_back(cfg: &Config, dst: &Path, old: &Path) -> Result<(), String> {
    let _ = stop_daemon(cfg).await;
    let dir = dst
        .parent()
        .ok_or_else(|| i18n::t!("installer.rollback.noDir"))?;
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    // the name keeps the `.old-<digits>` form that the daemon accepts for a client of an outdated image
    let failed = dir.join(format!("{EXE_NAME}.old-{stamp}9"));
    let _ = std::fs::rename(dst, &failed);
    std::fs::rename(old, dst).map_err(|e| {
        i18n::t!(
            "installer.rollback.restoreFailed",
            detail = io_text(cfg, &e)
        )
    })?;
    let _ = std::fs::remove_file(&failed);
    start_daemon(cfg, dst).await
}

/// Puts the previous program file back (the one that the last update replaced).
pub async fn rollback(cfg: &Config, dry_run: bool, allow_lock: bool) -> Report {
    let st = update::load_state(cfg);
    let file = update::previous_file(cfg);
    let Some(prev) = st.previous.filter(|_| file.is_file()) else {
        let mut r = Report::default();
        r.push(
            i18n::t!("installer.step.rollback"),
            StepStatus::Failed,
            i18n::t!("installer.rollback.noPrevious"),
        );
        return r;
    };
    let opts = SetupOpts {
        no_open: true,
        dry_run,
        source: Some(file),
        expected_sha256: Some(prev.sha256),
        expected_version: Some(prev.version),
        force: true,
        gate: Some(GateOpts { allow_lock }),
        record: Some("rollback".into()),
        is_rollback: true,
        ..SetupOpts::default()
    };
    setup(cfg, &opts).await
}

async fn setup_checked(cfg: &Config, o: &SetupOpts) -> Report {
    let mut r = Report::default();
    let dry = o.dry_run;
    let dst = cfg.exe_path();
    let src = o.source.clone().unwrap_or_else(|| cfg.self_exe.clone());
    let src_version = if o.source.is_some() {
        match program_version(&src) {
            Some(v) => v,
            None => {
                r.push(
                    i18n::t!("installer.step.verifyFile"),
                    StepStatus::Failed,
                    i18n::t!("installer.setup.noVersion"),
                );
                return r;
            }
        }
    } else {
        VERSION.to_string()
    };
    if let Some(ev) = &o.expected_version
        && *ev != src_version
    {
        r.push(
            i18n::t!("installer.step.verifyFile"),
            StepStatus::Failed,
            i18n::t!(
                "installer.setup.versionMismatch",
                found = src_version,
                expected = ev
            ),
        );
        return r;
    }

    // 1. the program
    let mut backup: Option<PathBuf> = None;
    let mut replaced_version: Option<String> = None;
    let mut changed = false;
    let title = i18n::t!("installer.step.program", dir = cfg.install_dir.display());
    if daemon::sys::same_path(&src, &dst) {
        r.push(
            &title,
            StepStatus::Skipped,
            i18n::t!("installer.setup.alreadyInstalled", version = src_version),
        );
    } else if dst.exists() && sha256(&src) == sha256(&dst) {
        r.push(
            &title,
            StepStatus::Skipped,
            i18n::t!("installer.setup.upToDate", version = src_version),
        );
    } else {
        let installed = dst
            .exists()
            .then(|| program_version(&dst).unwrap_or_default());
        let older = installed
            .as_ref()
            .is_some_and(|iv| !iv.is_empty() && is_older(&src_version, iv));
        if older && !o.force {
            let iv = installed.unwrap_or_default();
            if o.source.is_some() {
                r.push(
                    i18n::t!("installer.step.update"),
                    StepStatus::Failed,
                    i18n::t!(
                        "installer.setup.olderThanInstalled",
                        version = src_version,
                        installed = iv
                    ),
                );
                return r;
            }
            r.push(
                &title,
                StepStatus::Skipped,
                i18n::t!(
                    "installer.setup.newerInstalled",
                    installed = iv,
                    version = src_version
                ),
            );
        } else {
            let what = match &installed {
                Some(iv) if !iv.is_empty() => {
                    i18n::t!("installer.setup.whatUpdate", from = iv, to = src_version)
                }
                Some(_) => i18n::t!("installer.setup.whatReplace", version = src_version),
                None => i18n::t!("installer.setup.whatFresh", version = src_version),
            };
            if dry {
                r.push(
                    &title,
                    StepStatus::Planned,
                    i18n::t!(
                        "installer.setup.planCopy",
                        path = src.display(),
                        what = what
                    ),
                );
                changed = true;
            } else {
                if let Some(g) = o.gate
                    && let Some(why) = gate_refusal(cfg, g).await
                {
                    r.push(restart_deferred_title(), StepStatus::Failed, why);
                    return r;
                }
                r.attempted = true;
                r.from_version = installed.clone().filter(|v| !v.is_empty());
                r.to_version = Some(src_version.clone());
                match replace_file(&src, &dst) {
                    Ok(old) => {
                        backup = old;
                        replaced_version = r.from_version.clone();
                        r.push(&title, StepStatus::Done, what);
                        changed = true;
                    }
                    Err(e) => {
                        r.push(
                            &title,
                            StepStatus::Failed,
                            i18n::t!("installer.setup.copyFailed", detail = io_text(cfg, &e)),
                        );
                        return r;
                    }
                }
            }
        }
    }

    // 2. the daemon runs from the installed program
    let start = start_title();
    let t = start.as_str();
    let is_up = running(cfg).await;
    let from_here = is_up
        && daemon_pid(cfg)
            .and_then(daemon::sys::process_image_path)
            .is_some_and(|p| daemon::sys::same_path(&p, &dst));
    if is_up && from_here && !changed {
        r.push(
            t,
            StepStatus::Skipped,
            i18n::t!("installer.start.alreadyRunning"),
        );
    } else if dry {
        let why = if is_up {
            i18n::t!("installer.start.planRestart")
        } else {
            i18n::t!("installer.start.planStart")
        };
        r.push(t, StepStatus::Planned, why);
    } else {
        let restarted = is_up;
        let res = async {
            if is_up {
                stop_daemon(cfg).await?;
            }
            start_daemon(cfg, &dst).await
        }
        .await;
        // a replaced program is trusted only when its daemon answers
        let res = match res {
            Ok(()) if backup.is_some() => healthy(cfg, &dst, &src_version).await,
            other => other,
        };
        match res {
            Ok(()) => {
                let unlocked = if restarted {
                    vault_unlocked(cfg, &dst)
                } else {
                    None
                };
                r.push(t, StepStatus::Done, start_detail(restarted, unlocked));
                if let Some(old) = &backup {
                    finish_backup(cfg, old, replaced_version.as_deref());
                }
            }
            Err(e) => {
                r.push(t, StepStatus::Failed, e);
                if let Some(old) = &backup {
                    let t2 = i18n::t!("installer.step.rollbackToPrevious");
                    match roll_back(cfg, &dst, old).await {
                        Ok(()) => {
                            r.rolled_back = true;
                            r.push(&t2, StepStatus::Done, i18n::t!("installer.rollback.done"));
                        }
                        Err(e2) => r.push(
                            &t2,
                            StepStatus::Failed,
                            i18n::t!("installer.rollback.reinstall", detail = e2),
                        ),
                    }
                    return r;
                }
            }
        }
    }

    // 3. autostart
    let t = i18n::t!("installer.step.autostart");
    let t = t.as_str();
    if autostart::is_current(cfg, &dst) {
        r.push(
            t,
            StepStatus::Skipped,
            i18n::t!("installer.autostart.already"),
        );
    } else if dry {
        let m = autostart::method(cfg);
        r.push(
            t,
            StepStatus::Planned,
            format!("{}: {}", m.label(), autostart::location(cfg, m)),
        );
    } else {
        match autostart::install(cfg, &dst) {
            Ok(how) => r.push(t, StepStatus::Done, how),
            Err(e) => r.push(t, StepStatus::Failed, io_text(cfg, &e)),
        }
    }

    // 4. the uninstall entry ("Installed apps" of Windows)
    #[cfg(windows)]
    {
        let t = i18n::t!("installer.step.uninstallEntry");
        let t = t.as_str();
        let cur = registry::get_uninstall(cfg);
        let final_version = if changed {
            src_version.clone()
        } else {
            program_version(&dst).unwrap_or_else(|| src_version.clone())
        };
        let same = cur.as_ref().is_some_and(|c| {
            c.version == final_version && c.location == cfg.install_dir.display().to_string()
        });
        if same {
            r.push(
                t,
                StepStatus::Skipped,
                i18n::t!("installer.uninstallEntry.exists"),
            );
        } else if dry {
            r.push(
                t,
                StepStatus::Planned,
                i18n::t!(
                    "installer.uninstallEntry.planWrite",
                    key = cfg.uninstall_key(),
                    version = final_version
                ),
            );
        } else {
            let size_kb =
                std::fs::metadata(&dst).map_or(0, |m| u32::try_from(m.len() / 1024).unwrap_or(0));
            match registry::set_uninstall(
                cfg,
                &dst,
                &final_version,
                &today(SystemTime::now()),
                size_kb,
            ) {
                Ok(()) => r.push(
                    t,
                    StepStatus::Done,
                    i18n::t!("installer.uninstallEntry.done"),
                ),
                Err(e) => r.push(t, StepStatus::Failed, io_text(cfg, &e)),
            }
        }
    }

    // 5. the shortcut in the "Start" menu: the way back to the window after the first start
    shortcut_step(cfg, dry, &mut r);

    // 6. agents
    if o.no_agents {
        r.push(
            i18n::t!("installer.step.connectAgents"),
            StepStatus::Skipped,
            i18n::t!("installer.agentStep.disabledByFlag"),
        );
    } else {
        for id in AgentId::ALL {
            let t = i18n::t!("installer.step.connect", agent = id.display());
            match agents::connect(cfg, id, &dst, dry) {
                Ok(d) if d.outcome == Outcome::Already => r.push(
                    &t,
                    StepStatus::Skipped,
                    i18n::t!("installer.agentStep.alreadyConnected"),
                ),
                Ok(d) => {
                    let what = if d.outcome == Outcome::Repaired {
                        i18n::t!("installer.agentStep.entryUpdated")
                    } else {
                        i18n::t!("installer.agentStep.connected")
                    };
                    if dry {
                        r.push(&t, StepStatus::Planned, d.commands.join(" ; "));
                    } else {
                        r.push(&t, StepStatus::Done, what);
                    }
                }
                Err(AgentError::NotInstalled) => r.push(
                    &t,
                    StepStatus::Skipped,
                    i18n::t!("installer.agentStep.notInstalled"),
                ),
                Err(e) => r.push(&t, StepStatus::Failed, e.to_string()),
            }
        }
        hub_setup_step(cfg, &dst, &mut r);
    }

    // 7. the window
    let t = i18n::t!("installer.step.window");
    let t = t.as_str();
    // a development build can have the address printed instead of a browser (tests); a release build cannot
    let no_browser = cfg!(any(test, feature = "dev-env"))
        && std::env::var_os("VW_MCP_BROKER_NO_BROWSER").is_some_and(|v| !v.is_empty());
    // no screen (an SSH session, a server): nothing to open, the next step is in the terminal
    let headless = daemon::settings::headless_mode_in(&cfg.data.settings()).resolve();
    if o.no_open {
        r.push(t, StepStatus::Skipped, i18n::t!("installer.window.noOpen"));
    } else if headless {
        r.push(
            t,
            StepStatus::Skipped,
            i18n::t!("installer.window.headless"),
        );
    } else if dry {
        r.push(
            t,
            StepStatus::Planned,
            i18n::t!("installer.window.planOpen"),
        );
    } else if r
        .steps
        .iter()
        .any(|s| s.title == start && s.status == StepStatus::Failed)
    {
        r.push(
            t,
            StepStatus::Skipped,
            i18n::t!("installer.window.brokerNotRunning"),
        );
    } else {
        // the installed program asks its daemon: only a client of the same image is served
        // (`--lang en`: the answer is read by this program, see below)
        let mut args = vec!["open".to_string(), "--lang".into(), "en".into()];
        if no_browser {
            args.push("--no-browser".into());
        }
        if cfg.data_dir_overridden {
            args.push("--data-dir".into());
            args.push(cfg.data.dir.display().to_string());
        }
        match cli::run(&dst, &args, Duration::from_secs(30)) {
            Ok(out) if out.success() => {
                if no_browser {
                    r.push(
                        t,
                        StepStatus::Skipped,
                        i18n::t!("installer.window.browserDisabled"),
                    );
                    r.window_url = Some(out.stdout.trim().to_string());
                } else {
                    r.push(t, StepStatus::Done, i18n::t!("installer.window.opened"));
                }
            }
            Ok(out) if out.stderr.contains(window_forbidden_en().as_str()) => r.push(
                t,
                StepStatus::Failed,
                i18n::t!(
                    "installer.window.openYourself",
                    menu = daemon::proto::menu_path()
                ),
            ),
            _ => r.push(
                t,
                StepStatus::Failed,
                i18n::t!(
                    "installer.window.noAnswer",
                    menu = daemon::proto::menu_path()
                ),
            ),
        }
    }
    r
}

/// What `open` says in English when an agent started it (the installer asks it with `--lang en`).
fn window_forbidden_en() -> String {
    if cfg!(windows) {
        i18n::tl!(i18n::Lang::En, "daemon.proto.windowForbiddenWindows")
    } else {
        i18n::tl!(i18n::Lang::En, "daemon.proto.windowForbiddenOther")
    }
}

// ---------- uninstall ----------

#[cfg(windows)]
fn safe_for_cmd(p: &Path) -> bool {
    let s = p.to_string_lossy();
    p.is_absolute() && !s.contains(['"', '%', '&', '^', '|', '<', '>', '!', '\r', '\n'])
}

/// Windows cannot delete the file of a running program: a helper waits for the program to end and deletes it.
#[cfg(windows)]
fn schedule_removal(dir: &Path) -> bool {
    if !safe_for_cmd(dir) {
        return false;
    }
    let sysroot =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let script = format!(
        "ping -n 4 127.0.0.1 >nul & del /f /q \"{d}\\{EXE_NAME}\" \"{d}\\{EXE_NAME}.old-*\" \"{d}\\{EXE_NAME}.new-*\" & rmdir \"{d}\"",
        d = dir.display()
    );
    let mut cmd = std::process::Command::new(sysroot.join("System32").join("cmd.exe"));
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // cmd does not read `\"`: the script goes in as it is, in the outer quotes that `/C` strips
        cmd.raw_arg(format!("/D /C \"{script}\""));
        cmd.creation_flags(0x0000_0008 | 0x0000_0200 | 0x0800_0000);
    }
    #[cfg(not(windows))]
    cmd.arg(&script);
    cmd.spawn().is_ok()
}

/// A helper that waits a few seconds, until the program that is running from `file` has ended, and deletes it.
#[cfg(windows)]
fn schedule_file_removal(file: &Path) {
    if !safe_for_cmd(file) {
        return;
    }
    let sysroot =
        std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let script = format!(
        "ping -n 5 127.0.0.1 >nul & del /f /q \"{}\"",
        file.display()
    );
    let mut cmd = std::process::Command::new(sysroot.join("System32").join("cmd.exe"));
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    {
        use std::os::windows::process::CommandExt;
        cmd.raw_arg(format!("/D /C \"{script}\""));
        cmd.creation_flags(0x0000_0008 | 0x0000_0200 | 0x0800_0000);
    }
    let _ = cmd.spawn();
}

/// Unix deletes a running program at once: nothing to schedule.
#[cfg(not(windows))]
fn schedule_file_removal(_: &Path) {}

/// Unix deletes a running program at once: nothing to schedule.
#[cfg(not(windows))]
fn schedule_removal(_: &Path) -> bool {
    false
}

fn remove_program_files(cfg: &Config) -> (StepStatus, String) {
    let dir = &cfg.install_dir;
    if !dir.exists() {
        return (
            StepStatus::Skipped,
            i18n::t!("installer.remove.alreadyGone"),
        );
    }
    let mut stuck = false;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.filter_map(Result::ok) {
            let n = e.file_name().to_string_lossy().into_owned();
            if (n == EXE_NAME || n.starts_with(&format!("{EXE_NAME}.")))
                && std::fs::remove_file(e.path()).is_err()
            {
                stuck = true;
            }
        }
    }
    if !stuck && cfg.install_dir_is_shared() {
        // ~/.local/bin belongs to the user: only the program goes
        return (
            StepStatus::Done,
            i18n::t!("installer.remove.programRemoved"),
        );
    }
    if !stuck && std::fs::remove_dir(dir).is_ok() {
        return (StepStatus::Done, i18n::t!("installer.remove.filesRemoved"));
    }
    if !stuck && std::fs::read_dir(dir).is_ok_and(|mut r| r.next().is_some()) {
        return (StepStatus::Done, i18n::t!("installer.remove.foreignFiles"));
    }
    if schedule_removal(dir) {
        (StepStatus::Done, i18n::t!("installer.remove.scheduled"))
    } else {
        (StepStatus::Failed, i18n::t!("installer.remove.failed"))
    }
}

fn purge_data(cfg: &Config) -> (StepStatus, String) {
    let dir = &cfg.data.dir;
    for f in [
        "session.bin",
        "session.entropy",
        "integrity.key",
        "integrity.entropy",
    ] {
        let _ = daemon::fsutil::wipe_and_remove(&dir.join(f));
    }
    daemon::protector::forget_platform_keys(dir);
    let _ = std::fs::remove_file(cfg.data.endpoint());
    let _ = std::fs::remove_dir_all(dir.join("audit"));
    // folders of update files that were checked and did not finish
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.filter_map(Result::ok) {
            if e.file_name().to_string_lossy().starts_with("update-") {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    let _ = std::fs::remove_dir_all(dir.join(update::PREVIOUS_DIR));
    for f in [
        "update.json",
        "settings.json",
        "decisions.json",
        "integrity.json",
        "daemon.lock",
        "daemon.json",
        "daemon.log",
        "wrap-backups.json",
        "daemon.sock",
    ] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    match std::fs::remove_dir(dir) {
        Ok(()) => (
            StepStatus::Done,
            i18n::t!("installer.purge.done", dir = dir.display()),
        ),
        Err(_) if !dir.exists() => (StepStatus::Skipped, i18n::t!("installer.purge.none")),
        Err(_) => (StepStatus::Done, i18n::t!("installer.purge.foreignFiles")),
    }
}

/// Removal: agents first (so that no agent keeps a dead command), then the daemon, autostart and files.
pub async fn uninstall(cfg: &Config, o: &UninstallOpts) -> Report {
    let mut r = Report::default();
    let dry = o.dry_run;
    let exe = cfg.exe_path();

    for id in wrap::wrapped_ids(cfg) {
        let t = i18n::t!("installer.step.restoreEntry", id = id);
        match wrap::unwrap(cfg, &id, &exe, dry) {
            Ok(d) if dry => r.push(&t, StepStatus::Planned, d.commands.join(" ; ")),
            Ok(_) => r.push(
                &t,
                StepStatus::Done,
                i18n::t!("installer.uninstall.entryRestored"),
            ),
            Err(e) => r.push(&t, StepStatus::Failed, e.to_string()),
        }
    }
    for id in AgentId::ALL {
        let t = i18n::t!("installer.step.disconnect", agent = id.display());
        match disconnect(cfg, id, dry) {
            Ok(d) if d.outcome == Outcome::Already => r.push(
                &t,
                StepStatus::Skipped,
                i18n::t!("installer.uninstall.wasNotConnected"),
            ),
            Ok(d) if dry => r.push(&t, StepStatus::Planned, d.commands.join(" ; ")),
            Ok(_) => r.push(
                &t,
                StepStatus::Done,
                i18n::t!("installer.uninstall.entryRemoved"),
            ),
            Err(AgentError::NotInstalled) => r.push(
                &t,
                StepStatus::Skipped,
                i18n::t!("installer.agentStep.notInstalled"),
            ),
            Err(e) => r.push(&t, StepStatus::Failed, e.to_string()),
        }
    }
    let hub = hub::status(cfg, &cfg.exe_path());
    if hub.installed && hub.link != hub::HubLink::NotListed {
        r.push(
            i18n::t!("installer.step.disconnectHub"),
            StepStatus::Skipped,
            i18n::t!("installer.uninstall.hubManual"),
        );
    }
    let t = i18n::t!("installer.step.stopBroker");
    let t = t.as_str();
    if dry {
        let up = running(cfg).await;
        r.push(
            t,
            if up {
                StepStatus::Planned
            } else {
                StepStatus::Skipped
            },
            if up {
                i18n::t!("installer.uninstall.planStop")
            } else {
                i18n::t!("installer.uninstall.notRunning")
            },
        );
    } else {
        match stop_daemon(cfg).await {
            Ok(true) => r.push(t, StepStatus::Done, i18n::t!("installer.uninstall.stopped")),
            Ok(false) => r.push(
                t,
                StepStatus::Skipped,
                i18n::t!("installer.uninstall.wasNotRunning"),
            ),
            Err(e) => r.push(t, StepStatus::Failed, e),
        }
    }

    let t = i18n::t!("installer.step.autostartRemove");
    let t = t.as_str();
    if dry {
        let has = autostart::is_present(cfg);
        r.push(
            t,
            if has {
                StepStatus::Planned
            } else {
                StepStatus::Skipped
            },
            if has {
                i18n::t!("installer.uninstall.planRemoveAutostart")
            } else {
                i18n::t!("installer.uninstall.autostartWasNotSet")
            },
        );
    } else {
        match autostart::remove(cfg) {
            Ok(true) => r.push(
                t,
                StepStatus::Done,
                i18n::t!("installer.uninstall.autostartRemoved"),
            ),
            Ok(false) => r.push(
                t,
                StepStatus::Skipped,
                i18n::t!("installer.uninstall.autostartWasNotSet"),
            ),
            Err(e) => r.push(t, StepStatus::Failed, io_text(cfg, &e)),
        }
    }

    #[cfg(windows)]
    {
        let t = i18n::t!("installer.step.uninstallEntry");
        let t = t.as_str();
        if dry {
            let has = registry::get_uninstall(cfg).is_some();
            r.push(
                t,
                if has {
                    StepStatus::Planned
                } else {
                    StepStatus::Skipped
                },
                if has {
                    i18n::t!("installer.uninstall.planRemoveEntry")
                } else {
                    i18n::t!("installer.uninstall.entryNone")
                },
            );
        } else {
            match registry::remove_uninstall(cfg) {
                Ok(true) => r.push(
                    t,
                    StepStatus::Done,
                    i18n::t!("installer.uninstall.entryDeleted"),
                ),
                Ok(false) => r.push(
                    t,
                    StepStatus::Skipped,
                    i18n::t!("installer.uninstall.entryWasNone"),
                ),
                Err(e) => r.push(t, StepStatus::Failed, io_text(cfg, &e)),
            }
        }
    }

    shortcut_removal_step(cfg, dry, &mut r);

    let t = i18n::t!("installer.step.programFiles");
    let t = t.as_str();
    if dry {
        r.push(
            t,
            StepStatus::Planned,
            if cfg.install_dir_is_shared() {
                i18n::t!(
                    "installer.uninstall.planDelete",
                    path = cfg.exe_path().display()
                )
            } else {
                i18n::t!(
                    "installer.uninstall.planDelete",
                    path = cfg.install_dir.display()
                )
            },
        );
    } else {
        let (s, d) = remove_program_files(cfg);
        r.push(t, s, d);
    }

    let t = i18n::t!("installer.step.data");
    let t = t.as_str();
    if o.purge {
        if dry {
            r.push(
                t,
                StepStatus::Planned,
                i18n::t!(
                    "installer.uninstall.planPurge",
                    dir = cfg.data.dir.display()
                ),
            );
        } else {
            let (s, d) = purge_data(cfg);
            r.push(t, s, d);
        }
    } else {
        r.push(
            t,
            StepStatus::Skipped,
            i18n::t!("installer.uninstall.dataKept", dir = cfg.data.dir.display()),
        );
    }
    r
}

// ---------- status ----------

/// A short description of how agents are connected, for `agents status`.
#[must_use]
pub fn agents_status_lines(cfg: &Config) -> Vec<String> {
    let exe = cfg.exe_path();
    let mut v = Vec::new();
    for id in AgentId::ALL {
        let s = status(cfg, id, &exe);
        let text = match (&s.cli, &s.link) {
            (None, _) => i18n::t!("installer.agentsStatus.notInstalled"),
            (Some(_), Ok(Link::Connected)) => i18n::t!("installer.agentsStatus.connected"),
            (Some(_), Ok(Link::NotConnected)) => {
                i18n::t!("installer.agentsStatus.notConnected")
            }
            (Some(_), Ok(Link::Stale)) => i18n::t!("installer.agentsStatus.stale"),
            (Some(_), Ok(Link::Foreign)) => i18n::t!("installer.agentsStatus.foreign"),
            (Some(_), Err(e)) => e.to_string(),
        };
        v.push(format!("{:<12} {text}", id.display()));
    }
    v.push(format!(
        "{:<12} {}",
        hub::HUB_NAME,
        hub::status(cfg, &exe).line()
    ));
    v
}

/// The step "Connecting: Agent Hub" of `setup`: the hub takes a server only after a person confirms it in the hub,
/// so the step reports the state and where the entry is, and changes nothing.
fn hub_setup_step(cfg: &Config, exe: &Path, r: &mut Report) {
    let t = i18n::t!("installer.step.connectHub");
    let t = t.as_str();
    let s = hub::status(cfg, exe);
    match s.view() {
        hub::View::NotFound => r.push(
            t,
            StepStatus::Skipped,
            i18n::t!("installer.agentStep.notInstalled"),
        ),
        hub::View::Connected => r.push(
            t,
            StepStatus::Skipped,
            i18n::t!("installer.hubStep.connected"),
        ),
        hub::View::Manual => r.push(t, StepStatus::Skipped, i18n::t!("installer.hubStep.manual")),
    }
}

#[cfg(test)]
mod tests {
    use super::start_detail;
    use i18n::Lang;

    #[test]
    fn restart_message_says_what_is_true_of_the_vault() {
        assert_eq!(start_detail(false, None), "started");
        assert_eq!(start_detail(false, Some(false)), "started");
        let restored = start_detail(true, Some(true));
        assert!(
            restored.contains("restored without a password"),
            "{restored}"
        );
        let locked = start_detail(true, Some(false));
        assert!(locked.contains("the vault is locked"), "{locked}");
        assert!(!locked.contains("restored"), "{locked}");
        assert_eq!(start_detail(true, None), "restarted");
    }

    #[test]
    fn one_key_renders_in_both_languages() {
        let en = i18n::tl!(Lang::En, "installer.start.started");
        let ru = i18n::tl!(Lang::Ru, "installer.start.started");
        assert_eq!(en, "started");
        assert_ne!(en, ru);
        assert!(!ru.is_empty());
        let en = i18n::tl!(Lang::En, "installer.setup.upToDate", version = "1.2.3");
        let ru = i18n::tl!(Lang::Ru, "installer.setup.upToDate", version = "1.2.3");
        assert!(en.contains("1.2.3") && ru.contains("1.2.3"));
        assert_ne!(en, ru);
    }

    /// The installer reads the English lines of `status` and `open`: the keys it relies on must exist.
    #[test]
    fn the_keys_read_from_child_output_exist() {
        for key in [
            "cli.status.unlockedUntil",
            "cli.status.locked",
            "daemon.proto.windowForbiddenWindows",
            "daemon.proto.windowForbiddenOther",
        ] {
            assert_ne!(i18n::translate(Lang::En, key, &[]), key, "{key}");
        }
    }
}
