//! Shared state of a running daemon.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use serde::Serialize;

use crate::allow_all::AllowAll;
use crate::approvals::Approvals;
use crate::audit::AuditLog;
use crate::clock::{Clock, rfc3339};
use crate::gate::Gate;
use crate::integrations::Integrations;
use crate::paths::Paths;
use crate::settings::{DecisionsFileStore, Policy, SettingsStore};
use crate::updates::Updater;
use crate::vault::Vault;
use crate::verify::Verifier;
use crate::window::Window;

/// A connected IPC client, as shown in the window.
#[derive(Clone, Debug, Serialize)]
pub struct ClientInfo {
    /// Connection id.
    pub id: u64,
    /// Process id.
    pub pid: Option<u32>,
    /// Image file name of the process.
    pub image: String,
    /// Agent found from the process tree (or the name the client gave with `--client`).
    pub agent: Option<String>,
    /// The parent chain, nearest first (image names).
    pub parents: Vec<String>,
    /// Arguments the client reports for itself (`mcp`, `wrap -- npx ...`), cut to 8.
    pub args: Vec<String>,
    /// When it connected, RFC 3339.
    pub connected_at: String,
    /// Its last request, RFC 3339.
    pub last_request: String,
}

/// Limits attempts: at most `max` per `window`.
pub struct RateLimiter {
    max: usize,
    window: Duration,
    hits: Mutex<VecDeque<SystemTime>>,
}

impl RateLimiter {
    /// A limiter.
    #[must_use]
    pub fn new(max: usize, window: Duration) -> Self {
        RateLimiter {
            max,
            window,
            hits: Mutex::new(VecDeque::new()),
        }
    }

    /// Counts an attempt. `Err(seconds)` tells how long to wait when the limit is reached.
    ///
    /// # Errors
    /// The number of seconds until the next attempt is allowed.
    pub fn hit(&self, now: SystemTime) -> Result<(), u64> {
        let mut h = self.hits.lock().unwrap_or_else(PoisonError::into_inner);
        while h
            .front()
            .is_some_and(|t| now.duration_since(*t).unwrap_or_default() >= self.window)
        {
            h.pop_front();
        }
        if h.len() >= self.max {
            let oldest = h.front().copied().unwrap_or(now);
            let wait = self
                .window
                .saturating_sub(now.duration_since(oldest).unwrap_or_default());
            return Err(wait.as_secs().max(1));
        }
        h.push_back(now);
        Ok(())
    }

    /// Takes the latest counted attempt back: it ended well and is no reason to hold the next one off.
    pub fn refund(&self) {
        self.hits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_back();
    }
}

/// Everything the IPC server and the window need.
pub struct App {
    /// Clock.
    pub clock: Arc<dyn Clock>,
    /// Files.
    pub paths: Paths,
    /// Settings.
    pub settings: Arc<SettingsStore>,
    /// Administrator policy.
    pub policy: Policy,
    /// The vault.
    pub vault: Arc<Vault>,
    /// "Always" decisions.
    pub decisions: Arc<DecisionsFileStore>,
    /// Pending approvals.
    pub approvals: Arc<Approvals>,
    /// Audit journal.
    pub audit: Arc<AuditLog>,
    /// Window state.
    pub window: Arc<Window>,
    /// The gate.
    pub gate: Gate,
    /// The unattended mode.
    pub allow_all: Arc<AllowAll>,
    /// The user verification: what the person must answer on the screen before key material leaves or the
    /// protection is weakened (docs/user-verification.md).
    pub verifier: Arc<Verifier>,
    /// Only a client running this image may use the IPC (`None`: no check, tests only).
    pub allowed_image: Option<PathBuf>,
    /// Limits `POST /api/unlock`.
    pub unlock_limiter: RateLimiter,
    /// Limits `POST /api/server/check`.
    pub check_limiter: RateLimiter,
    /// Limits the commands of the terminal that change something (`cli_*`).
    pub cli_limiter: RateLimiter,
    /// A development build only: open the window also for a caller that has an agent among its parents (tests
    /// run under an agent themselves). Always false in a release build.
    pub skip_agent_check: bool,
    /// What a start-up check of `settings.json` and `decisions.json` found (`None`: nothing).
    tamper_notice: Mutex<Option<String>>,
    /// The daemon is being stopped: set before anything is torn down, so that no client reads a state that the
    /// teardown has already emptied (the pending requests are withdrawn when their connections close).
    pub stopping: AtomicBool,
    /// Tests: the parent chain that stands in for the one of the next caller of `open_window`.
    #[cfg(any(test, feature = "dev-env"))]
    chain_override: Mutex<Option<Vec<crate::sys::ProcInfo>>>,
    /// Agents and wrapping (plugged in by the binary; none in tests and bare daemons).
    integrations: OnceLock<Arc<dyn Integrations>>,
    /// Updates of the program (plugged in by the binary; none in tests and bare daemons).
    updater: OnceLock<Arc<dyn Updater>>,
    /// The check or the install that the window started and that is still running, or just ended.
    pub update_job: Mutex<Option<crate::updates::Job>>,
    /// Daemon version.
    pub version: &'static str,
    /// Start time.
    pub started: SystemTime,
    clients: Mutex<HashMap<u64, ClientInfo>>,
    next_conn: AtomicU64,
}

impl App {
    /// Assembles the state.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        clock: Arc<dyn Clock>,
        paths: Paths,
        settings: Arc<SettingsStore>,
        policy: Policy,
        vault: Arc<Vault>,
        decisions: Arc<DecisionsFileStore>,
        approvals: Arc<Approvals>,
        audit: Arc<AuditLog>,
        window: Arc<Window>,
        gate: Gate,
        allow_all: Arc<AllowAll>,
        verifier: Arc<Verifier>,
        allowed_image: Option<PathBuf>,
    ) -> App {
        let started = clock.now();
        App {
            clock,
            paths,
            settings,
            policy,
            vault,
            decisions,
            approvals,
            audit,
            window,
            gate,
            allow_all,
            verifier,
            allowed_image,
            unlock_limiter: RateLimiter::new(5, Duration::from_secs(60)),
            check_limiter: RateLimiter::new(12, Duration::from_secs(60)),
            cli_limiter: RateLimiter::new(60, Duration::from_secs(60)),
            skip_agent_check: false,
            tamper_notice: Mutex::new(None),
            stopping: AtomicBool::new(false),
            #[cfg(any(test, feature = "dev-env"))]
            chain_override: Mutex::new(None),
            integrations: OnceLock::new(),
            updater: OnceLock::new(),
            update_job: Mutex::new(None),
            version: env!("CARGO_PKG_VERSION"),
            started,
            clients: Mutex::new(HashMap::new()),
            next_conn: AtomicU64::new(1),
        }
    }

    /// Tests: the chain of parent processes that `open_window` sees for every caller from now on.
    #[cfg(any(test, feature = "dev-env"))]
    pub fn set_chain_override(&self, chain: Option<Vec<crate::sys::ProcInfo>>) {
        *self
            .chain_override
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = chain;
    }

    /// The chain of parent processes of a client, nearest first.
    #[must_use]
    pub fn parent_chain_of(&self, pid: Option<u32>) -> Vec<crate::sys::ProcInfo> {
        #[cfg(any(test, feature = "dev-env"))]
        if let Some(c) = self
            .chain_override
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            return c;
        }
        pid.map(|p| crate::sys::parent_chain(p, 10))
            .unwrap_or_default()
    }

    /// Remembers the message about files that were changed behind the daemon's back.
    pub fn set_tamper_notice(&self, text: String) {
        *self
            .tamper_notice
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(text);
    }

    /// The message about changed files, if any: shown in the window until the daemon restarts.
    #[must_use]
    pub fn tamper_notice(&self) -> Option<String> {
        self.tamper_notice
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// A person changed the settings: journals a change of the approval mode and, when the unattended mode has
    /// just come on, answers the requests that wait.
    pub fn settings_changed(
        &self,
        old: &crate::settings::Settings,
        new: &crate::settings::Settings,
        via: &str,
        agent: Option<&str>,
    ) {
        if old.user_verification != new.user_verification {
            self.window.clear_verified();
        }
        if old.approval_mode == new.approval_mode && old.allow_all_until == new.allow_all_until {
            return;
        }
        self.allow_all.journal_change(old, new, via, agent);
        if self.allow_all.is_on() {
            self.approvals.auto_resolve_pending();
        }
    }

    /// Journals every change of a setting except the approval mode (which has its own entry), with the way in (`via`: `window`, `cli`, `installer`) and the agent seen among the callers, so that every
    /// change of a setting has its caller in the trail whatever the mode. The values are not secret.
    pub fn journal_settings_diff(
        &self,
        old: &crate::settings::Settings,
        new: &crate::settings::Settings,
        via: &str,
        agent: Option<&str>,
    ) {
        let mut notes: Vec<String> = Vec::new();
        if old.ask_on_first_use != new.ask_on_first_use {
            notes.push(format!("ask_on_first_use={}", new.ask_on_first_use));
        }
        if old.bind_host != new.bind_host {
            notes.push(format!("bind_host={}", new.bind_host));
        }
        if old.update_policy != new.update_policy {
            notes.push(format!("update_policy={}", new.update_policy.as_str()));
        }
        if old.retention_days != new.retention_days {
            notes.push(format!("retention_days={}", new.retention_days));
        }
        if old.headless != new.headless {
            notes.push(format!("headless={}", new.headless.as_str()));
        }
        if old.server != new.server {
            notes.push(format!("server={}", journal_url(&new.server)));
        }
        if old.email != new.email {
            notes.push(format!("email={}", new.email));
        }
        if old.idle_lock_minutes != new.idle_lock_minutes {
            notes.push(format!("idle_lock_minutes={}", new.idle_lock_minutes));
        }
        if old.language != new.language {
            notes.push(format!("language={}", new.language));
        }
        if old.user_verification != new.user_verification {
            notes.push(format!(
                "user_verification={}",
                new.user_verification.as_str()
            ));
        }
        if notes.is_empty() {
            return;
        }
        self.audit.daemon_event(
            "settings",
            &[
                ("note", serde_json::json!(notes.join(" "))),
                ("status", serde_json::json!("ok")),
                ("initiator", serde_json::json!(via)),
                ("agent", serde_json::json!(agent)),
            ],
        );
    }

    /// Whether the strict mode is on (`user_verification = ask`, or pinned by the administrator): the operating
    /// system asks the person before key material leaves and before a protection is weakened, and the hints of the
    /// terminal and the window (a terminal flag, an agent among the parents, a window an agent opened) refuse.
    /// Off (the default): nothing refuses by who the caller is, and every such action is journalled with its caller.
    #[must_use]
    pub fn strict(&self) -> bool {
        !self.verifier.is_off()
    }

    /// The verification part of the status answers of the window and the terminal.
    #[must_use]
    pub fn verification_json(&self) -> serde_json::Value {
        let mut v = self.verifier.status_json();
        if let Some(o) = v.as_object_mut() {
            o.insert(
                "setting".into(),
                serde_json::json!(self.settings.get().user_verification.as_str()),
            );
            o.insert(
                "pinned".into(),
                serde_json::json!(self.policy.user_verification_ask),
            );
        }
        v
    }

    /// Plugs in the agents and wrapping (once).
    pub fn set_integrations(&self, i: Arc<dyn Integrations>) {
        let _ = self.integrations.set(i);
    }

    /// The agents and wrapping, when plugged in.
    #[must_use]
    pub fn integrations(&self) -> Option<Arc<dyn Integrations>> {
        self.integrations.get().cloned()
    }

    /// Plugs in the updater (once).
    pub fn set_updater(&self, u: Arc<dyn Updater>) {
        let _ = self.updater.set(u);
    }

    /// The updater, when plugged in.
    #[must_use]
    pub fn updater(&self) -> Option<Arc<dyn Updater>> {
        self.updater.get().cloned()
    }

    /// What the window may offer.
    #[must_use]
    pub fn capabilities(&self) -> serde_json::Value {
        let on = self.integrations.get().is_some();
        serde_json::json!({"clients": on, "wrap": on, "updates": self.updater.get().is_some()})
    }

    /// A new connection id.
    pub fn next_conn_id(&self) -> u64 {
        self.next_conn.fetch_add(1, Ordering::Relaxed)
    }

    /// Registers a verified client.
    pub fn add_client(&self, c: ClientInfo) {
        self.clients
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(c.id, c);
    }

    /// Notes a request of a client.
    pub fn touch_client(&self, id: u64) {
        let now = rfc3339(self.clock.now());
        if let Some(c) = self
            .clients
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(&id)
        {
            c.last_request = now;
        }
    }

    /// Forgets a client.
    pub fn remove_client(&self, id: u64) {
        self.clients
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id);
        self.gate.forget_connection(id);
    }

    /// The connected clients, oldest first.
    #[must_use]
    pub fn clients(&self) -> Vec<ClientInfo> {
        let mut v: Vec<ClientInfo> = self
            .clients
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect();
        v.sort_by_key(|c| c.id);
        v
    }
}

/// An agent application found on this machine.
#[derive(Clone, Debug, Serialize)]
pub struct FoundAgent {
    /// Identifier.
    pub id: &'static str,
    /// Display name.
    pub name: &'static str,
    /// Its configuration directory exists.
    pub found: bool,
}

/// Looks for the agents the broker serves (by their configuration directories in the home directory).
#[must_use]
pub fn found_agents() -> Vec<FoundAgent> {
    let home =
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    [
        ("claude-code", "Claude Code", ".claude"),
        ("codex", "Codex", ".codex"),
        ("qwen-code", "Qwen Code", ".qwen"),
        ("agent-hub", "Agent Hub", ".agent-hub"),
    ]
    .into_iter()
    .map(|(id, name, dir)| FoundAgent {
        id,
        name,
        found: home.as_ref().is_some_and(|h| h.join(dir).is_dir()),
    })
    .collect()
}

/// A server address for the journal: without a query or a fragment.
#[must_use]
pub fn journal_url(url: &str) -> String {
    url.split(['?', '#']).next().unwrap_or("").to_string()
}
