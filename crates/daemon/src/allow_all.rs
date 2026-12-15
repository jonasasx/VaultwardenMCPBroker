//! The unattended mode (`approval_mode = allow_all`): the daemon allows every call without asking a person.
//!
//! What it takes away is the question. It does not touch the locked vault, a record that is not found, the host
//! binding of a record that has URIs, the scrubbing of the output or the audit trail (the gate marks every call it
//! lets through `allowed_auto`). Only a person turns it on: the window (a risk dialog, a one-time code, a session
//! that no agent opened) and the terminal (`settings set approval_mode allow_all`, the verification of the person, no agent among
//! the parents) are the two ways, and neither is open to an agent (docs/daemon.md, "Unattended mode").
//!
//! The end of a timed mode is checked on every use, not by a timer: it holds across a restart (the end is in the
//! settings) and nothing has to run at the moment it passes. It is checked against the wall clock and against a
//! monotonic one, so putting the wall clock back does not stretch it; an end that is further away than the daemon
//! ever sets (more than 7 days) was not written by the daemon, and the mode goes off.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};

use crate::audit::AuditLog;
use crate::clock::{Clock, parse_rfc3339, rfc3339};
use crate::settings::{ALLOW_ALL_MAX, ApprovalMode, Settings, SettingsStore};

/// How far past the longest duration an end may lie before it counts as one the daemon never wrote.
const END_SLACK: Duration = Duration::from_secs(120);

/// The unattended mode while it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Active {
    /// When it ends (`None`: until a person turns it off).
    pub until: Option<SystemTime>,
}

/// A clock that does not follow the wall clock: the time since a fixed start. A timed mode also ends by this one,
/// so putting the wall clock back does not stretch it.
pub trait Monotonic: Send + Sync {
    /// The time since the clock started.
    fn elapsed(&self) -> Duration;
}

/// The system's monotonic clock.
#[derive(Debug)]
pub struct SystemMonotonic(Instant);

impl SystemMonotonic {
    /// Starts counting now.
    #[must_use]
    pub fn new() -> Self {
        SystemMonotonic(Instant::now())
    }
}

impl Default for SystemMonotonic {
    fn default() -> Self {
        Self::new()
    }
}

impl Monotonic for SystemMonotonic {
    fn elapsed(&self) -> Duration {
        self.0.elapsed()
    }
}

/// The monotonic end of the timed mode that is on now.
struct Armed {
    until: SystemTime,
    end: Duration,
}

/// Reads and ends the unattended mode.
pub struct AllowAll {
    settings: Arc<SettingsStore>,
    clock: Arc<dyn Clock>,
    audit: Arc<AuditLog>,
    mono: Arc<dyn Monotonic>,
    armed: Mutex<Option<Armed>>,
}

impl AllowAll {
    /// The mode over the settings of the daemon.
    #[must_use]
    pub fn new(settings: Arc<SettingsStore>, clock: Arc<dyn Clock>, audit: Arc<AuditLog>) -> Self {
        Self::with_monotonic(settings, clock, audit, Arc::new(SystemMonotonic::new()))
    }

    /// Like [`AllowAll::new`] with a monotonic clock of the caller (tests).
    #[must_use]
    pub fn with_monotonic(
        settings: Arc<SettingsStore>,
        clock: Arc<dyn Clock>,
        audit: Arc<AuditLog>,
        mono: Arc<dyn Monotonic>,
    ) -> Self {
        let a = AllowAll {
            settings,
            clock,
            audit,
            mono,
            armed: Mutex::new(None),
        };
        // a mode that ended while the daemon was off is closed (and journalled) now
        let _ = a.active();
        a
    }

    /// The mode if it is on. A mode whose end has passed (or whose end cannot be trusted) is switched off here, in
    /// the settings, and journalled: the answer is `None` for the call that finds it.
    #[must_use]
    pub fn active(&self) -> Option<Active> {
        let s = self.settings.get();
        if s.approval_mode != ApprovalMode::AllowAll {
            *self.armed.lock().unwrap_or_else(PoisonError::into_inner) = None;
            return None;
        }
        let Some(text) = s.allow_all_until.as_deref() else {
            return Some(Active { until: None });
        };
        let now = self.clock.now();
        let Some(until) = parse_rfc3339(text) else {
            self.switch_off(&s, "invalid end");
            return None;
        };
        if now >= until {
            self.switch_off(&s, "expired");
            return None;
        }
        if until > now + ALLOW_ALL_MAX + END_SLACK {
            // further away than the daemon ever sets: edited, or the wall clock was put back
            self.switch_off(&s, "end out of range");
            return None;
        }
        let mut armed = self.armed.lock().unwrap_or_else(PoisonError::into_inner);
        let end = match armed.as_ref() {
            Some(a) if a.until == until => a.end,
            _ => {
                let end = self.mono.elapsed()
                    + until
                        .duration_since(now)
                        .unwrap_or_default()
                        .min(ALLOW_ALL_MAX);
                *armed = Some(Armed { until, end });
                end
            }
        };
        drop(armed);
        if self.mono.elapsed() >= end {
            self.switch_off(&s, "expired (monotonic clock)");
            return None;
        }
        Some(Active { until: Some(until) })
    }

    /// Whether the mode is on (see [`AllowAll::active`]).
    #[must_use]
    pub fn is_on(&self) -> bool {
        self.active().is_some()
    }

    /// Back to `ask`, as the settings stood in `seen`; nothing happens when somebody changed them meanwhile.
    fn switch_off(&self, seen: &Settings, why: &str) {
        let _g = self.settings.txn();
        let mut cur = self.settings.get();
        if cur.approval_mode != seen.approval_mode || cur.allow_all_until != seen.allow_all_until {
            return;
        }
        cur.approval_mode = ApprovalMode::Ask;
        cur.allow_all_until = None;
        let saved = self.settings.set(cur).is_ok();
        *self.armed.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.audit.daemon_event(
            "settings",
            &[
                ("note", json!(format!("approval_mode=ask ({why})"))),
                ("status", json!(if saved { "ok" } else { "error" })),
                ("initiator", json!("daemon")),
            ],
        );
    }

    /// The state for the window, the terminal and the status: `{"mode": "ask"|"allow_all", "until": RFC 3339|null}`.
    #[must_use]
    pub fn state_json(&self) -> Value {
        match self.active() {
            Some(a) => json!({
                "mode": ApprovalMode::AllowAll.as_str(),
                "until": a.until.map(rfc3339),
            }),
            None => json!({"mode": ApprovalMode::Ask.as_str(), "until": Value::Null}),
        }
    }

    /// Fixes the end of a timed mode that a person asked for: `now + duration`.
    #[must_use]
    pub fn end_after(&self, d: Duration) -> String {
        rfc3339(self.clock.now() + d)
    }

    /// Journals a change of the mode made by a person (`via`: `window` or `cli`).
    pub fn journal_change(&self, old: &Settings, new: &Settings, via: &str, agent: Option<&str>) {
        if old.approval_mode == new.approval_mode && old.allow_all_until == new.allow_all_until {
            return;
        }
        let note = match new.approval_mode {
            ApprovalMode::AllowAll => format!(
                "approval_mode=allow_all until={}",
                new.allow_all_until.as_deref().unwrap_or("forever")
            ),
            ApprovalMode::Ask => "approval_mode=ask (turned off by a person)".to_string(),
        };
        self.audit.daemon_event(
            "settings",
            &[
                ("note", json!(note)),
                ("status", json!("ok")),
                ("initiator", json!(via)),
                ("agent", json!(agent)),
            ],
        );
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;
    use crate::clock::from_unix_secs;
    use crate::settings::Policy;

    /// A clock that can be put anywhere, back included.
    struct SetClock(AtomicU64);

    impl SetClock {
        fn at(&self, secs: u64) {
            self.0.store(secs, Ordering::SeqCst);
        }
    }

    impl Clock for SetClock {
        fn now(&self) -> SystemTime {
            from_unix_secs(self.0.load(Ordering::SeqCst))
        }
    }

    struct SetMono(AtomicU64);

    impl SetMono {
        fn at(&self, secs: u64) {
            self.0.store(secs, Ordering::SeqCst);
        }
    }

    impl Monotonic for SetMono {
        fn elapsed(&self) -> Duration {
            Duration::from_secs(self.0.load(Ordering::SeqCst))
        }
    }

    const T0: u64 = 1_800_000_000;

    struct Rig {
        a: AllowAll,
        settings: Arc<SettingsStore>,
        clock: Arc<SetClock>,
        mono: Arc<SetMono>,
        dir: engine::testkit::TmpDir,
    }

    fn rig() -> Rig {
        let dir = engine::testkit::tmp_dir();
        let clock = Arc::new(SetClock(AtomicU64::new(T0)));
        let mono = Arc::new(SetMono(AtomicU64::new(0)));
        let settings = Arc::new(SettingsStore::load(
            dir.join("settings.json"),
            &Policy::default(),
        ));
        let audit = Arc::new(AuditLog::new(dir.join("audit"), clock.clone()));
        let a = AllowAll::with_monotonic(Arc::clone(&settings), clock.clone(), audit, mono.clone());
        Rig {
            a,
            settings,
            clock,
            mono,
            dir,
        }
    }

    impl Rig {
        fn on(&self, until: Option<u64>) {
            let mut s = self.settings.get();
            s.approval_mode = ApprovalMode::AllowAll;
            s.allow_all_until = until.map(|t| rfc3339(from_unix_secs(t)));
            self.settings.set(s).unwrap();
        }

        fn mode(&self) -> ApprovalMode {
            self.settings.get().approval_mode
        }

        fn journal(&self) -> String {
            std::fs::read_dir(self.dir.join("audit"))
                .map(|rd| {
                    rd.flatten()
                        .map(|f| std::fs::read_to_string(f.path()).unwrap_or_default())
                        .collect::<String>()
                })
                .unwrap_or_default()
        }
    }

    #[test]
    fn ask_is_the_default_and_a_mode_without_an_end_lasts() {
        let r = rig();
        assert!(r.a.active().is_none());
        r.on(None);
        assert_eq!(r.a.active(), Some(Active { until: None }));
        r.clock.at(T0 + 365 * 86_400);
        r.mono.at(365 * 86_400);
        assert!(r.a.is_on(), "no end: until a person turns it off");
    }

    #[test]
    fn a_timed_mode_ends_by_the_wall_clock_and_is_closed_in_the_settings() {
        let r = rig();
        r.on(Some(T0 + 3_600));
        assert_eq!(
            r.a.active(),
            Some(Active {
                until: Some(from_unix_secs(T0 + 3_600))
            })
        );
        r.clock.at(T0 + 3_599);
        assert!(r.a.is_on());
        r.clock.at(T0 + 3_600);
        assert!(!r.a.is_on());
        assert_eq!(r.mode(), ApprovalMode::Ask);
        assert!(r.settings.get().allow_all_until.is_none());
        assert!(
            r.journal().contains("approval_mode=ask (expired)"),
            "{}",
            r.journal()
        );
    }

    #[test]
    fn putting_the_wall_clock_back_does_not_stretch_the_mode() {
        let r = rig();
        r.on(Some(T0 + 3_600));
        assert!(r.a.is_on());
        // two days back: the end is far ahead by the wall clock, but an hour has passed by the monotonic one
        r.clock.at(T0 - 2 * 86_400);
        r.mono.at(3_599);
        assert!(r.a.is_on());
        r.mono.at(3_600);
        assert!(!r.a.is_on());
        assert!(r.journal().contains("monotonic"), "{}", r.journal());
        assert_eq!(r.mode(), ApprovalMode::Ask);
    }

    #[test]
    fn an_end_the_daemon_never_sets_switches_the_mode_off() {
        let r = rig();
        // 30 days: the longest the daemon sets is 7
        r.on(Some(T0 + 30 * 86_400));
        assert!(!r.a.is_on());
        assert!(r.journal().contains("end out of range"));
        // 7 days exactly is fine
        r.on(Some(T0 + 7 * 86_400));
        assert!(r.a.is_on());
    }

    #[test]
    fn an_end_that_cannot_be_read_switches_the_mode_off() {
        let r = rig();
        let mut s = r.settings.get();
        s.approval_mode = ApprovalMode::AllowAll;
        s.allow_all_until = Some("tomorrow".into());
        r.settings.set(s).unwrap();
        assert!(!r.a.is_on());
        assert_eq!(r.mode(), ApprovalMode::Ask);
        assert!(r.journal().contains("invalid end"));
    }

    #[test]
    fn a_mode_that_ended_while_the_daemon_was_off_is_closed_at_start() {
        let r = rig();
        r.on(Some(T0 + 60));
        r.clock.at(T0 + 120);
        let audit = Arc::new(AuditLog::new(r.dir.join("audit"), r.clock.clone()));
        let again = AllowAll::new(Arc::clone(&r.settings), r.clock.clone(), audit);
        assert!(!again.is_on());
        assert_eq!(r.mode(), ApprovalMode::Ask);
    }

    #[test]
    fn a_new_end_is_armed_again_by_the_monotonic_clock() {
        let r = rig();
        r.on(Some(T0 + 600));
        assert!(r.a.is_on());
        r.mono.at(500);
        r.clock.at(T0 + 500);
        r.on(Some(T0 + 500 + 3_600));
        assert!(r.a.is_on());
        r.mono.at(500 + 3_599);
        r.clock.at(T0 + 500 + 3_599);
        assert!(r.a.is_on());
        r.mono.at(500 + 3_600);
        assert!(!r.a.is_on());
    }

    #[test]
    fn the_durations_are_parsed() {
        use crate::settings::parse_allow_all_for as p;
        assert_eq!(p("1h"), Ok(Some(Duration::from_secs(3_600))));
        assert_eq!(p(" 24H "), Ok(Some(Duration::from_secs(86_400))));
        assert_eq!(p("7d"), Ok(Some(Duration::from_secs(604_800))));
        assert_eq!(p(""), Ok(None));
        assert_eq!(p("forever"), Ok(None));
        for bad in ["2h", "30d", "1", "week", "-1h"] {
            assert!(p(bad).is_err(), "{bad}");
        }
    }
}
