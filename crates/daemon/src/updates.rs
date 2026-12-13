//! Updates of the program, as the daemon sees them: the window shows the state and asks for a check or an
//! install, and a background task does the same by itself under the `auto` policy.
//!
//! The daemon knows only the [`Updater`] interface; `crates/installer` implements it (it downloads, verifies the
//! signed manifest and the file, and starts the helper that replaces the program and restarts the daemon) and
//! `crates/broker` plugs it in. What the daemon decides itself is *when* an install may start ([`gate`]): never
//! while an agent's request waits for an answer, and, when the key lives in memory only, never without the
//! user's consent, because the restart locks the vault.
//!
//! Texts are constants at the top of the file so that they are easy to extract for translation.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use hyper::body::Incoming;
use hyper::{Method, Request, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::app::App;
use crate::clock::unix_secs;
use crate::http::{Resp, err, json_resp, parse, read_body};
use crate::integrations::{Fail, FailKind};
use crate::settings::UpdatePolicy;
use crate::window::SessionInfo;

/// Why an install cannot start now: requests are waiting.
pub const TEXT_APPROVALS_PENDING: &str =
    "Есть неотвеченные запросы агентов. Ответьте на них, обновление начнётся после этого";
/// Why an install needs the user's word: the restart locks the vault.
pub const TEXT_CONSENT_REQUIRED: &str = "Пароль хранится только в памяти (срок хранения 0): после обновления брокер перезапустится, хранилище будет заблокировано, пароль придётся ввести снова";
/// The window was opened by an agent.
pub const TEXT_AGENT_WINDOW: &str =
    "Это окно открыл агент, а не вы: здесь обновление отключено. Закройте окно и откройте его сами";
/// No updater in this build.
pub const TEXT_UNAVAILABLE: &str = "Обновления в этой сборке брокера недоступны";
/// Nothing to install.
pub const TEXT_NO_UPDATE: &str = "Новой версии нет. Сначала проверьте обновления";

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

    /// The text for the user.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Blocked::ApprovalsPending => TEXT_APPROVALS_PENDING,
            Blocked::ConsentRequired => TEXT_CONSENT_REQUIRED,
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
    Some(v)
}

fn fail(f: &Fail) -> Resp {
    let status = match f.kind {
        FailKind::NotFound => StatusCode::NOT_FOUND,
        FailKind::Conflict => StatusCode::CONFLICT,
        FailKind::Failed => StatusCode::BAD_GATEWAY,
        FailKind::Timeout => StatusCode::GATEWAY_TIMEOUT,
        FailKind::Invalid => StatusCode::BAD_REQUEST,
    };
    err(status, f.code, &f.message)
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
            TEXT_UNAVAILABLE,
        );
    };
    match (method, segs) {
        (&Method::GET, ["update"]) => match view(app).await {
            Some(v) => json_resp(StatusCode::OK, &v),
            None => err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "Внутренняя ошибка",
            ),
        },
        (&Method::POST, ["update", "check"]) => match u.check().await {
            Ok(_) => match view(app).await {
                Some(v) => json_resp(StatusCode::OK, &v),
                None => err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "Внутренняя ошибка",
                ),
            },
            Err(f) => fail(&f),
        },
        (&Method::POST, ["update", "apply"]) => {
            if info.opened_by_agent.is_some() {
                return err(
                    StatusCode::FORBIDDEN,
                    "session_opened_by_agent",
                    TEXT_AGENT_WINDOW,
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
                return err(StatusCode::CONFLICT, "no_update", TEXT_NO_UPDATE);
            }
            if let Err(bl) = gate_now(app, b.allow_lock) {
                return err(StatusCode::CONFLICT, bl.code(), bl.text());
            }
            match u.apply(b.allow_lock).await {
                Ok(_) => {
                    app.audit.daemon_event(
                        "update",
                        &[("note", json!("install started from the window"))],
                    );
                    match view(app).await {
                        Some(v) => {
                            json_resp(StatusCode::OK, &json!({"result": "started", "update": v}))
                        }
                        None => err(
                            StatusCode::INTERNAL_SERVER_ERROR,
                            "internal",
                            "Внутренняя ошибка",
                        ),
                    }
                }
                Err(f) => fail(&f),
            }
        }
        _ => err(StatusCode::NOT_FOUND, "not_found", "Не найдено"),
    }
}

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
            check_every: Duration::from_secs(6 * 3600),
            retry_after_error: Duration::from_secs(3600),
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
    // a forced update (the installed version is below `min_version`) goes without asking, unless the user switched
    // the checks off
    if policy != UpdatePolicy::Auto && !st.forced {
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
