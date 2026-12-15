//! Updates of the program, as the daemon sees them: the window shows the state and asks for a check or an
//! install, and a background task does the same by itself under the `auto` policy (an explicit choice: the default
//! is `notify`, which only shows that a version is there, and so does a forced update).
//!
//! The daemon knows only the [`Updater`] interface; `crates/installer` implements it (it downloads, verifies the
//! signed manifest and the file, and starts the helper that replaces the program and restarts the daemon) and
//! `crates/broker` plugs it in. What the daemon decides itself is *when* an install may start ([`gate`]): never
//! while an agent's request waits for an answer, and, when the key lives in memory only, never without the
//! user's consent, because the restart locks the vault.
//!
//! Texts come from the dictionary of the daemon (`crates/i18n`, keys `daemon.updates.*`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use hyper::body::Incoming;
use hyper::{Method, Request, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::app::App;
use crate::clock::{rfc3339, unix_secs};
use crate::http::{Resp, err, json_resp, parse, read_body};
use crate::integrations::Fail;
use crate::settings::UpdatePolicy;
use crate::window::SessionInfo;

/// The window was opened by an agent.
fn text_agent_window() -> String {
    i18n::t!("daemon.updates.agentWindow")
}

/// No updater in this build.
fn text_unavailable() -> String {
    i18n::t!("daemon.updates.unavailable")
}

/// Nothing to install.
fn text_no_update() -> String {
    i18n::t!("daemon.updates.noUpdate")
}

/// Another check or install is still running.
fn text_busy() -> String {
    i18n::t!("daemon.updates.busy")
}

fn internal_error() -> Resp {
    err(
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal",
        &i18n::t!("daemon.updates.internal"),
    )
}

/// State of the update as the window shows it (`state`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateState {
    /// Never checked.
    Unchecked,
    /// The newest version is installed.
    UpToDate,
    /// A newer version is published.
    Available,
    /// An install has started; the daemon restarts in a few seconds.
    Applying,
    /// The last check failed.
    Error,
}

/// The result of the last install, kept across the restart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyRecord {
    /// When it ended, RFC 3339.
    pub at: String,
    /// Version before.
    pub from: String,
    /// Version that was offered.
    pub to: String,
    /// `applied`, `rolled_back` or `failed`.
    pub outcome: String,
    /// A sentence for the user.
    pub detail: String,
}

/// What the updater knows now.
#[derive(Clone, Debug, Serialize)]
pub struct UpdateStatus {
    /// Version of the running program.
    pub current: String,
    /// State.
    pub state: UpdateState,
    /// The newest version seen at the last check.
    pub latest: Option<String>,
    /// The installed version is below the `min_version` of the manifest.
    pub forced: bool,
    /// Release notes.
    pub notes: Option<String>,
    /// Time of the last check, RFC 3339.
    pub checked_at: Option<String>,
    /// Time of the last check, Unix seconds.
    #[serde(skip)]
    pub checked_unix: Option<u64>,
    /// Why the last check failed.
    pub error: Option<String>,
    /// The result of the last install.
    pub last_apply: Option<ApplyRecord>,
    /// A previous version is kept and `rollback` works.
    pub can_rollback: bool,
    /// The automatic install leaves this version alone (the user rolled it back, or it failed a short while ago).
    #[serde(skip)]
    pub auto_hold: bool,
}

/// What a job of the window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    /// Ask the release server.
    Check,
    /// Download, verify and start the helper that installs.
    Apply,
}

/// How far a job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobPhase {
    /// Still working: the window asks `GET /api/update` again.
    Running,
    /// Finished without an error.
    Done,
    /// Finished with `error`.
    Failed,
}

/// Why a job failed.
#[derive(Clone, Debug, Serialize)]
pub struct JobError {
    /// The code of the window API (`update_check_failed`, `update_download_failed`, ...).
    pub code: String,
    /// The text for the user, in the language of the daemon.
    pub message: String,
}

/// A check or an install that the window started. The request that starts it answers at once (a check over a slow
/// network or a download takes longer than the window waits for one answer); the window reads the progress from
/// `GET /api/update`, field `job`. Only one job runs at a time; the last one stays visible until the next starts.
#[derive(Clone, Debug, Serialize)]
pub struct Job {
    /// Number of the job, unique in this process.
    pub id: u64,
    /// What it does.
    pub kind: JobKind,
    /// How far it is.
    pub phase: JobPhase,
    /// When it started, RFC 3339.
    pub started_at: String,
    /// When it ended, RFC 3339.
    pub finished_at: Option<String>,
    /// Why it failed.
    pub error: Option<JobError>,
}

static JOB_SEQ: AtomicU64 = AtomicU64::new(1);

/// How old the last check may be before an open window checks again.
pub const OPEN_CHECK_AFTER: Duration = Duration::from_secs(600);

/// Registers a new job. `Err` carries the job that is still running.
fn begin(app: &App, kind: JobKind) -> Result<Job, Job> {
    let mut g = app
        .update_job
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(j) = g.as_ref().filter(|j| j.phase == JobPhase::Running) {
        return Err(j.clone());
    }
    let job = Job {
        id: JOB_SEQ.fetch_add(1, Ordering::SeqCst),
        kind,
        phase: JobPhase::Running,
        started_at: rfc3339(app.clock.now()),
        finished_at: None,
        error: None,
    };
    *g = Some(job.clone());
    Ok(job)
}

fn finish(app: &App, id: u64, r: Result<(), Fail>) {
    let mut g = app
        .update_job
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(j) = g.as_mut().filter(|j| j.id == id) {
        j.finished_at = Some(rfc3339(app.clock.now()));
        match r {
            Ok(()) => j.phase = JobPhase::Done,
            Err(f) => {
                j.phase = JobPhase::Failed;
                j.error = Some(JobError {
                    code: f.code.to_string(),
                    message: f.message,
                });
            }
        }
    }
}

fn spawn_check(app: &Arc<App>, u: Arc<dyn Updater>) -> Result<Job, Job> {
    let job = begin(app, JobKind::Check)?;
    let app = Arc::clone(app);
    let id = job.id;
    tokio::spawn(async move {
        let r = u.check().await.map(|_| ());
        finish(&app, id, r);
    });
    Ok(job)
}

/// The window asks for the state: look for a new version when the last look is older than [`OPEN_CHECK_AFTER`].
/// Not under `off`, not while an install runs, not while another job is going.
fn check_on_open(app: &Arc<App>, u: &Arc<dyn Updater>, st: &UpdateStatus) {
    if app.settings.get().update_policy == UpdatePolicy::Off || st.state == UpdateState::Applying {
        return;
    }
    let now = unix_secs(app.clock.now());
    let stale = st
        .checked_unix
        .is_none_or(|t| now.saturating_sub(t) >= OPEN_CHECK_AFTER.as_secs());
    if stale {
        let _ = spawn_check(app, Arc::clone(u));
    }
}

/// What the daemon asks of the installer.
#[async_trait]
pub trait Updater: Send + Sync {
    /// The state without the network.
    async fn status(&self) -> UpdateStatus;
    /// Asks the release server, verifies the manifest and returns the new state.
    async fn check(&self) -> Result<UpdateStatus, Fail>;
    /// Downloads and verifies the new version and starts the helper that installs it a moment later. Returns
    /// when the helper is started. The caller has already passed [`gate`].
    async fn apply(&self, allow_lock: bool) -> Result<UpdateStatus, Fail>;
}

/// Why an install may not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    /// Requests of agents wait for an answer.
    ApprovalsPending,
    /// The key is kept in memory only and the user has not agreed to lock the vault.
    ConsentRequired,
}

impl Blocked {
    /// The code of the window API.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Blocked::ApprovalsPending => "approvals_pending",
            Blocked::ConsentRequired => "consent_required",
        }
    }

    /// The text for the user, in the language of the daemon.
    #[must_use]
    pub fn text(self) -> String {
        match self {
            Blocked::ApprovalsPending => i18n::t!("daemon.updates.approvalsPending"),
            Blocked::ConsentRequired => i18n::t!("daemon.updates.consentRequired"),
        }
    }
}

/// May an install start now? `pending`: unanswered requests; `memory_only`: the vault is unlocked and its key is
/// not stored (retention 0), so a restart locks it; `allow_lock`: the user agreed to that.
///
/// # Errors
/// The reason.
pub fn gate(pending: usize, memory_only: bool, allow_lock: bool) -> Result<(), Blocked> {
    if pending > 0 {
        return Err(Blocked::ApprovalsPending);
    }
    if memory_only && !allow_lock {
        return Err(Blocked::ConsentRequired);
    }
    Ok(())
}

fn gate_now(app: &App, allow_lock: bool) -> Result<(), Blocked> {
    let v = app.vault.status();
    gate(
        app.approvals.count(),
        v.unlocked && v.memory_only,
        allow_lock,
    )
}

/// The whole object of `GET /api/update`.
async fn view(app: &App) -> Option<Value> {
    let u = app.updater()?;
    let st = u.status().await;
    let blocked = (st.state == UpdateState::Available)
        .then(|| gate_now(app, false).err())
        .flatten();
    let mut v = serde_json::to_value(&st).ok()?;
    let o = v.as_object_mut()?;
    o.insert("enabled".into(), json!(true));
    o.insert(
        "policy".into(),
        json!(app.settings.get().update_policy.as_str()),
    );
    o.insert("blocked".into(), json!(blocked.map(Blocked::code)));
    o.insert("blocked_text".into(), json!(blocked.map(Blocked::text)));
    let job = app
        .update_job
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    o.insert("job".into(), json!(job));
    Some(v)
}

/// Serves `/api/update…`; the session was checked by the caller.
pub async fn handle(
    app: &Arc<App>,
    method: &Method,
    segs: &[&str],
    req: Request<Incoming>,
    info: &SessionInfo,
) -> Resp {
    let Some(u) = app.updater() else {
        return err(
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable",
            &text_unavailable(),
        );
    };
    match (method, segs) {
        (&Method::GET, ["update"]) => {
            check_on_open(app, &u, &u.status().await);
            match view(app).await {
                Some(v) => json_resp(StatusCode::OK, &v),
                None => internal_error(),
            }
        }
        // starts the check and answers at once; a check that is already running is not started twice
        (&Method::POST, ["update", "check"]) => {
            let _ = spawn_check(app, Arc::clone(&u));
            match view(app).await {
                Some(v) => json_resp(StatusCode::ACCEPTED, &v),
                None => internal_error(),
            }
        }
        (&Method::POST, ["update", "apply"]) => {
            if app.strict() && info.opened_by_agent.is_some() {
                return err(
                    StatusCode::FORBIDDEN,
                    "session_opened_by_agent",
                    &text_agent_window(),
                );
            }
            let body = match read_body(req).await {
                Ok(b) => b,
                Err(r) => return r,
            };
            #[derive(Deserialize, Default)]
            #[serde(default)]
            struct B {
                allow_lock: bool,
            }
            let b: B = if body.is_empty() {
                B::default()
            } else {
                match parse(&body) {
                    Ok(b) => b,
                    Err(r) => return r,
                }
            };
            if u.status().await.state != UpdateState::Available {
                return err(StatusCode::CONFLICT, "no_update", &text_no_update());
            }
            if let Err(bl) = gate_now(app, b.allow_lock) {
                return err(StatusCode::CONFLICT, bl.code(), &bl.text());
            }
            let Ok(job) = begin(app, JobKind::Apply) else {
                return err(StatusCode::CONFLICT, "update_busy", &text_busy());
            };
            let id = job.id;
            let app2 = Arc::clone(app);
            let agent = info.opened_by_agent.clone();
            let allow_lock = b.allow_lock;
            tokio::spawn(async move {
                let r = u.apply(allow_lock).await.map(|_| ());
                if r.is_ok() {
                    app2.audit.daemon_event(
                        "update",
                        &[
                            ("note", json!("install started from the window")),
                            ("via", json!("window")),
                            ("agent", json!(agent)),
                        ],
                    );
                }
                finish(&app2, id, r);
            });
            match view(app).await {
                Some(v) => json_resp(
                    StatusCode::ACCEPTED,
                    &json!({"result": "started", "update": v}),
                ),
                None => internal_error(),
            }
        }
        _ => err(
            StatusCode::NOT_FOUND,
            "not_found",
            &i18n::t!("daemon.http.notFound"),
        ),
    }
}

/// How old a successful check may be before the background task asks the release server again.
pub const CHECK_EVERY: Duration = Duration::from_secs(3600);

/// How often the background task looks.
#[derive(Clone, Copy, Debug)]
pub struct AutoTiming {
    /// Wait before the first look after the start.
    pub first_delay: Duration,
    /// How often the task wakes up.
    pub poll: Duration,
    /// How old a successful check may be before the next one.
    pub check_every: Duration,
    /// How long to wait after a failed check.
    pub retry_after_error: Duration,
}

impl Default for AutoTiming {
    fn default() -> Self {
        AutoTiming {
            first_delay: Duration::from_secs(90),
            poll: Duration::from_secs(60),
            check_every: CHECK_EVERY,
            retry_after_error: Duration::from_secs(600),
        }
    }
}

/// One look of the background task. Returns `true` when an install was started.
pub async fn auto_step(app: &Arc<App>, timing: &AutoTiming) -> bool {
    let Some(u) = app.updater() else {
        return false;
    };
    let policy = app.settings.get().update_policy;
    if policy == UpdatePolicy::Off {
        return false;
    }
    let mut st = u.status().await;
    if st.state == UpdateState::Applying {
        return false;
    }
    let now = unix_secs(app.clock.now());
    let wait = if st.state == UpdateState::Error {
        timing.retry_after_error
    } else {
        timing.check_every
    };
    let due = st
        .checked_unix
        .is_none_or(|t| now.saturating_sub(t) >= wait.as_secs());
    if due && let Ok(s) = u.check().await {
        st = s;
    }
    if st.state != UpdateState::Available || st.auto_hold {
        return false;
    }
    // only the `auto` policy installs by itself. A forced update (the installed version is below the `min_version` of
    // the manifest) is shown, never installed behind the user's back under `notify`: whoever holds the signing key
    // would otherwise decide for every installation (docs/releasing.md, "Threat model of updates")
    if policy != UpdatePolicy::Auto {
        return false;
    }
    if gate_now(app, false).is_err() {
        return false;
    }
    match u.apply(false).await {
        Ok(_) => {
            app.audit.daemon_event(
                "update",
                &[("note", json!("install started by the automatic update"))],
            );
            true
        }
        Err(_) => false,
    }
}

/// The background task: runs [`auto_step`] until `stop` fires.
pub async fn run_auto(app: Arc<App>, timing: AutoTiming, stop: Arc<Notify>) {
    let mut delay = timing.first_delay;
    loop {
        tokio::select! {
            () = stop.notified() => return,
            () = tokio::time::sleep(delay) => {}
        }
        if auto_step(&app, &timing).await {
            return;
        }
        delay = timing.poll;
    }
}
