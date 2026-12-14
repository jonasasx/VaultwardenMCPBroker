//! The queue of approval requests the user answers in the window.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use engine::Decision;
use serde::Serialize;
use serde_json::json;
use tokio::sync::oneshot;

use crate::allow_all::AllowAll;
use crate::audit::AuditLog;
use crate::clock::{Clock, rfc3339};
use crate::fsutil;
use crate::proto::WireDetails;
use crate::window::Window;

/// How long a request waits for the user (the window shows the last 30 s in red).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);

/// On a machine without a screen a request waits this long for somebody to look at the queue (a terminal with
/// `vaultwarden-mcp-broker watch`); then the agent is told to ask the user to start it.
pub const HEADLESS_GRACE: Duration = Duration::from_secs(20);

/// What the user is asked.
#[derive(Clone, Debug, Serialize)]
pub struct Pending {
    /// Identifier used to answer.
    pub id: String,
    /// The agent name the client reported.
    pub client: String,
    /// The agent found from the process tree (`null` when not recognised).
    pub agent: Option<String>,
    /// The record.
    pub item: String,
    /// Fields of the record the call uses.
    pub fields: Vec<String>,
    /// Request host for HTTP.
    pub host: String,
    /// `http_request`, `exec`, `write_file`, `mcp_tool`.
    pub action: String,
    /// Scope of an "always" decision.
    pub scope: String,
    /// `http_request`: the HTTP method.
    pub method: Option<String>,
    /// `http_request`: the path as typed (placeholders unexpanded), without the query.
    pub path: Option<String>,
    /// `exec`: the command as typed, first 300 characters; wrapped MCP: tool and arguments.
    pub command_preview: Option<String>,
    /// `write_file`: the target file.
    pub file_path: Option<String>,
    /// `write_file`: first 300 characters of the template as typed.
    pub template_preview: Option<String>,
    /// "Always" may be answered: only for an `http_request` to a host.
    pub always_allowed: bool,
    /// `http_request`: the record has URIs and none admits the request origin.
    pub host_mismatch: bool,
    /// Host names of the record's URIs (up to three).
    pub record_hosts: Vec<String>,
    /// When the request arrived, RFC 3339.
    pub created: String,
    /// When it times out, RFC 3339.
    pub expires_at: String,
    /// Seconds left.
    pub seconds_left: u64,
    /// How long the request waits in all (for a progress bar).
    pub total_seconds: u64,
}

/// A request to be queued.
#[derive(Clone, Debug)]
pub struct AskRequest {
    /// Agent name.
    pub client: String,
    /// Agent from the process tree.
    pub agent: Option<String>,
    /// Record.
    pub item: String,
    /// Fields used.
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

/// The outcome of a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The user allowed (`AllowOnce` or `AllowAlways`).
    Allow(Decision),
    /// The user refused.
    Deny,
    /// Nobody answered in time (counts as a refusal).
    Timeout,
    /// A machine without a screen and nobody watches the queue: the agent is told to ask for `watch`.
    NoViewer,
}

fn some(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

struct Entry {
    info: Pending,
    deadline: SystemTime,
    tx: Option<oneshot::Sender<Decision>>,
    /// Answered by the unattended mode, not by a person.
    auto: bool,
}

/// The queue.
pub struct Approvals {
    inner: Mutex<HashMap<String, Entry>>,
    clock: Arc<dyn Clock>,
    timeout: Duration,
    headless_grace: Mutex<Duration>,
    window: Arc<Window>,
    audit: Arc<AuditLog>,
    /// The unattended mode: a request that arrives while it is on is answered at once (set by the daemon).
    allow_all: OnceLock<Arc<AllowAll>>,
}

struct Guard<'a>(&'a Approvals, String);

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.0.lock().remove(&self.1);
    }
}

impl Approvals {
    /// A queue with the given timeout.
    #[must_use]
    pub fn new(
        clock: Arc<dyn Clock>,
        timeout: Duration,
        window: Arc<Window>,
        audit: Arc<AuditLog>,
    ) -> Self {
        Approvals {
            inner: Mutex::new(HashMap::new()),
            clock,
            timeout,
            headless_grace: Mutex::new(HEADLESS_GRACE),
            window,
            audit,
            allow_all: OnceLock::new(),
        }
    }

    /// Plugs in the unattended mode (once).
    pub fn set_allow_all(&self, a: Arc<AllowAll>) {
        let _ = self.allow_all.set(a);
    }

    fn allow_all_on(&self) -> bool {
        self.allow_all.get().is_some_and(|a| a.is_on())
    }

    /// Answers a pending request for the unattended mode: allowed once, or refused when the record has URIs and
    /// none admits the host (nobody is there to look at it). False when the request is gone.
    fn decide_auto(&self, id: &str) -> bool {
        let mut g = self.lock();
        let Some(e) = g.get_mut(id) else {
            return false;
        };
        let d = if e.info.host_mismatch {
            Decision::Deny
        } else {
            Decision::AllowOnce
        };
        // marked only when this call is the one that answers (a person may have been a moment earlier)
        let Some(tx) = e.tx.take() else {
            return false;
        };
        e.auto = true;
        drop(g);
        tx.send(d).is_ok()
    }

    /// The unattended mode was switched on: answers every request that waits (see `decide_auto`). Returns how
    /// many were answered. A request that arrives later checks the mode itself, after it is queued, so none is
    /// left waiting between the two.
    pub fn auto_resolve_pending(&self) -> usize {
        let ids: Vec<String> = self.lock().keys().cloned().collect();
        ids.iter().filter(|id| self.decide_auto(id)).count()
    }

    /// How long a request on a machine without a screen waits for a viewer (tests shorten it).
    pub fn set_headless_grace(&self, d: Duration) {
        *self
            .headless_grace
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = d;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Entry>> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queues a request and waits for the answer. Dropping the future (the client went away) removes the request.
    pub async fn ask(&self, req: AskRequest) -> Answer {
        let id = fsutil::random_hex(8).unwrap_or_else(|_| "0".into());
        let now = self.clock.now();
        let deadline = now + self.timeout;
        let (tx, rx) = oneshot::channel();
        self.lock().insert(
            id.clone(),
            Entry {
                info: Pending {
                    id: id.clone(),
                    client: req.client.clone(),
                    agent: req.agent.clone(),
                    item: req.item.clone(),
                    fields: req.fields.clone(),
                    host: req.host.clone(),
                    action: req.action.clone(),
                    scope: req.scope.clone(),
                    method: some(&req.details.method),
                    path: some(&req.details.path),
                    command_preview: some(&req.details.command_preview),
                    file_path: some(&req.details.file_path),
                    template_preview: some(&req.details.template_preview),
                    always_allowed: engine::always_allowed(&req.action),
                    host_mismatch: req.host_mismatch,
                    record_hosts: req.record_hosts.iter().take(3).cloned().collect(),
                    created: rfc3339(now),
                    expires_at: rfc3339(deadline),
                    seconds_left: self.timeout.as_secs(),
                    total_seconds: self.timeout.as_secs(),
                },
                deadline,
                tx: Some(tx),
                auto: false,
            },
        );
        let _guard = Guard(self, id.clone());
        // the unattended mode is checked after the request is queued: the switch answers what is queued, so a
        // request is answered either here or by the switch
        let auto_now = self.allow_all_on() && self.decide_auto(&id);
        if !auto_now {
            // the notification outside the browser first: the window may be open in a tab nobody looks at
            let who = req.agent.as_deref().unwrap_or(&req.client);
            self.window.notify_pending(who, &req.item);
            self.window.request_open("approvals");
        }
        let to_answer = |r: Result<Decision, oneshot::error::RecvError>| match r {
            Ok(Decision::Deny) | Err(_) => Answer::Deny,
            Ok(d) => Answer::Allow(d),
        };
        let mut rx = rx;
        let grace = *self
            .headless_grace
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let answer = if self.window.unattended() && grace < self.timeout {
            // the daemon shows nothing itself (no screen, or another session than the user's): if nobody looks at
            // the queue within the grace period, the agent is told to ask for it
            match tokio::time::timeout(grace, &mut rx).await {
                Ok(r) => to_answer(r),
                Err(_) if !self.window.terminal_open() && !self.window.is_open() => {
                    Answer::NoViewer
                }
                Err(_) => match tokio::time::timeout(self.timeout - grace, rx).await {
                    Ok(r) => to_answer(r),
                    Err(_) => Answer::Timeout,
                },
            }
        } else {
            match tokio::time::timeout(self.timeout, rx).await {
                Ok(r) => to_answer(r),
                Err(_) => Answer::Timeout,
            }
        };
        let auto = self.lock().get(&id).is_some_and(|e| e.auto);
        let (decision, status) = match answer {
            Answer::Allow(Decision::AllowAlways) => ("allow_always", "ok"),
            Answer::Allow(_) if auto => ("allowed_auto", "ok"),
            Answer::Allow(_) => ("allow_once", "ok"),
            Answer::Deny => ("deny", "denied"),
            Answer::Timeout => ("timeout", "timeout"),
            Answer::NoViewer => ("no_viewer", "error"),
        };
        let placeholders: Vec<String> = req
            .fields
            .iter()
            .map(|f| format!("{}:{f}", req.item))
            .collect();
        let mut fields = vec![
            ("client", json!(req.client)),
            ("agent", json!(req.agent)),
            ("action", json!(req.action)),
            ("host", json!(req.host)),
            ("placeholders", json!(placeholders)),
            ("decision", json!(decision)),
            ("status", json!(status)),
            ("note", json!(req.scope)),
        ];
        if auto {
            // answered by the unattended mode (a request that was waiting when a person switched it on)
            fields.push(("auto", json!(true)));
        }
        self.audit.daemon_event("approval", &fields);
        answer
    }

    /// The pending requests, oldest first.
    #[must_use]
    pub fn list(&self) -> Vec<Pending> {
        let now = self.clock.now();
        let mut v: Vec<Pending> = self
            .lock()
            .values()
            .map(|e| {
                let mut p = e.info.clone();
                p.seconds_left = e.deadline.duration_since(now).unwrap_or_default().as_secs();
                p
            })
            .collect();
        v.sort_by(|a, b| a.created.cmp(&b.created).then(a.id.cmp(&b.id)));
        v
    }

    /// The action of a pending request (`None`: answered, timed out or withdrawn).
    #[must_use]
    pub fn action_of(&self, id: &str) -> Option<String> {
        self.lock().get(id).map(|e| e.info.action.clone())
    }

    /// Number of pending requests.
    #[must_use]
    pub fn count(&self) -> usize {
        self.lock().len()
    }

    /// Answers a request; false when there is none with this id (answered, timed out or withdrawn).
    pub fn decide(&self, id: &str, d: Decision) -> bool {
        let tx = self.lock().get_mut(id).and_then(|e| e.tx.take());
        tx.is_some_and(|tx| tx.send(d).is_ok())
    }
}
