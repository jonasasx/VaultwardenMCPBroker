//! Updates in the daemon: the window routes over a fake `Updater`, the conditions of an install (no request
//! waits, the key that lives in memory needs consent) and the background task of the `auto` policy.

mod common;

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use common::{Env, Opts};
use daemon::approvals::AskRequest;
use daemon::integrations::{Fail, FailKind};
use daemon::proto::WireDetails;
use daemon::updates::{AutoTiming, Blocked, UpdateState, UpdateStatus, Updater, auto_step, gate};
use serde_json::{Value, json};

struct FakeUpdater {
    st: Mutex<UpdateStatus>,
    calls: Mutex<Vec<String>>,
    check_to: Mutex<Option<UpdateStatus>>,
    /// The time (Unix seconds) that a finished check writes as `checked_unix`: what the real updater does.
    stamp: Mutex<Option<u64>>,
    /// A check waits here until the test lets it go (a slow network).
    gate: Mutex<Option<Arc<tokio::sync::Notify>>>,
    /// The next check fails with this text.
    check_err: Mutex<Option<String>>,
}

fn status(state: UpdateState) -> UpdateStatus {
    UpdateStatus {
        current: "0.1.1".into(),
        state,
        latest: (state == UpdateState::Available).then(|| "0.2.0".to_string()),
        forced: false,
        notes: None,
        checked_at: None,
        checked_unix: None,
        error: None,
        last_apply: None,
        can_rollback: false,
        auto_hold: false,
    }
}

impl FakeUpdater {
    fn new(st: UpdateStatus) -> Arc<FakeUpdater> {
        Arc::new(FakeUpdater {
            st: Mutex::new(st),
            calls: Mutex::new(Vec::new()),
            check_to: Mutex::new(None),
            stamp: Mutex::new(None),
            gate: Mutex::new(None),
            check_err: Mutex::new(None),
        })
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl Updater for FakeUpdater {
    async fn status(&self) -> UpdateStatus {
        self.st.lock().unwrap().clone()
    }
    async fn check(&self) -> Result<UpdateStatus, Fail> {
        self.calls.lock().unwrap().push("check".into());
        let gate = self.gate.lock().unwrap().clone();
        if let Some(g) = gate {
            g.notified().await;
        }
        if let Some(m) = self.check_err.lock().unwrap().take() {
            return Err(Fail {
                kind: FailKind::Failed,
                code: "update_check_failed",
                message: m,
            });
        }
        if let Some(n) = self.check_to.lock().unwrap().take() {
            *self.st.lock().unwrap() = n;
        }
        if let Some(t) = *self.stamp.lock().unwrap() {
            self.st.lock().unwrap().checked_unix = Some(t);
        }
        Ok(self.st.lock().unwrap().clone())
    }
    async fn apply(&self, allow_lock: bool) -> Result<UpdateStatus, Fail> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("apply {allow_lock}"));
        if self.st.lock().unwrap().latest.as_deref() == Some("broken") {
            return Err(Fail {
                kind: FailKind::Failed,
                code: "update_download_failed",
                message: "плохо".into(),
            });
        }
        self.st.lock().unwrap().state = UpdateState::Applying;
        Ok(self.st.lock().unwrap().clone())
    }
}

fn timing() -> AutoTiming {
    AutoTiming::default()
}

/// The last check of the fake is from this moment: the window does not look again by itself.
fn fresh(e: &Env, fake: &FakeUpdater) {
    let now = daemon::clock::unix_secs(e.clock_now());
    fake.st.lock().unwrap().checked_unix = Some(now);
    *fake.stamp.lock().unwrap() = Some(now);
}

/// Asks `GET /api/update` until the job that the window started has ended, and returns the answer.
async fn wait_job(w: &common::Web) -> Value {
    for _ in 0..200 {
        let (code, v, _) = w.req("GET", "/api/update", None).await;
        assert_eq!(code, 200, "{v}");
        if v["job"]["phase"] != "running" && !v["job"].is_null() {
            return v;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("the job did not end");
}

/// A request of an agent that waits for an answer.
async fn pending_request(e: &Env) {
    let app = Arc::clone(e.app());
    tokio::spawn(async move {
        app.approvals
            .ask(AskRequest {
                client: "t".into(),
                agent: None,
                item: "Item".into(),
                fields: vec!["password".into()],
                host: "example.com".into(),
                action: "http_request".into(),
                scope: "example.com".into(),
                details: WireDetails::default(),
                host_mismatch: false,
                record_hosts: vec![],
            })
            .await
    });
    for _ in 0..100 {
        if e.app().approvals.count() == 1 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("the request did not queue");
}

#[test]
fn the_gate_names_the_reason() {
    assert_eq!(gate(0, false, false), Ok(()));
    assert_eq!(gate(2, false, true), Err(Blocked::ApprovalsPending));
    assert_eq!(gate(0, true, false), Err(Blocked::ConsentRequired));
    assert_eq!(gate(0, true, true), Ok(()));
    // waiting requests outrank consent
    assert_eq!(gate(1, true, true), Err(Blocked::ApprovalsPending));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_an_updater_the_routes_say_so() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    assert_eq!(w.status().await["capabilities"]["updates"], false);
    for (m, p) in [
        ("GET", "/api/update"),
        ("POST", "/api/update/check"),
        ("POST", "/api/update/apply"),
    ] {
        let (code, v, _) = w.req(m, p, Some(json!({}))).await;
        assert_eq!(code, 503, "{m} {p}");
        assert_eq!(v["error"]["code"], "unavailable");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_window_shows_the_state_and_applies_under_the_conditions() {
    let e = Env::new(Opts::default()).await;
    let fake = FakeUpdater::new(status(UpdateState::Available));
    e.app().set_updater(fake.clone());
    fresh(&e, &fake);
    let w = e.web_login().await;
    assert_eq!(w.status().await["capabilities"]["updates"], true);

    let (code, v, _) = w.req("GET", "/api/update", None).await;
    assert_eq!(code, 200, "{v}");
    assert_eq!(v["enabled"], true);
    assert_eq!(v["current"], "0.1.1");
    assert_eq!(v["latest"], "0.2.0");
    assert_eq!(v["state"], "available");
    assert_eq!(
        v["policy"], "notify",
        "the default is to tell, not to install"
    );
    assert!(v["blocked"].is_null());

    // a request waits for an answer: no install, and the window is told why
    pending_request(&e).await;
    let (_, v, _) = w.req("GET", "/api/update", None).await;
    assert_eq!(v["blocked"], "approvals_pending");
    assert!(
        v["blocked_text"]
            .as_str()
            .unwrap()
            .contains("Requests from agents")
    );
    let (code, v, _) = w
        .req(
            "POST",
            "/api/update/apply",
            Some(json!({"allow_lock": true})),
        )
        .await;
    assert_eq!(code, 409, "{v}");
    assert_eq!(v["error"]["code"], "approvals_pending");
    assert!(fake.calls().is_empty(), "nothing was started");
    let id = e.app().approvals.list()[0].id.clone();
    assert!(e.app().approvals.decide(&id, engine::Decision::Deny));

    // the key lives in memory only: consent is needed
    e.unlock(&w, 0).await;
    let (_, v, _) = w.req("GET", "/api/update", None).await;
    assert_eq!(v["blocked"], "consent_required");
    let (code, v, _) = w.req("POST", "/api/update/apply", Some(json!({}))).await;
    assert_eq!(code, 409, "{v}");
    assert_eq!(v["error"]["code"], "consent_required");
    assert!(fake.calls().is_empty());
    let (code, v, _) = w
        .req(
            "POST",
            "/api/update/apply",
            Some(json!({"allow_lock": true})),
        )
        .await;
    // the request answers at once: the work goes on in a job that the window follows
    assert_eq!(code, 202, "{v}");
    assert_eq!(v["result"], "started");
    assert_eq!(v["update"]["job"]["kind"], "apply");
    let v = wait_job(&w).await;
    assert_eq!(v["job"]["phase"], "done", "{v}");
    assert_eq!(v["state"], "applying");
    assert_eq!(fake.calls(), vec!["apply true"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stored_key_needs_no_consent_and_nothing_to_install_is_a_conflict() {
    let e = Env::new(Opts::default()).await;
    let fake = FakeUpdater::new(status(UpdateState::UpToDate));
    e.app().set_updater(fake.clone());
    fresh(&e, &fake);
    let w = e.web_login().await;
    let (code, v, _) = w.req("POST", "/api/update/apply", Some(json!({}))).await;
    assert_eq!(code, 409, "{v}");
    assert_eq!(v["error"]["code"], "no_update");

    *fake.st.lock().unwrap() = status(UpdateState::Available);
    fresh(&e, &fake);
    e.unlock(&w, 7).await;
    let (code, v, _) = w.req("POST", "/api/update/apply", Some(json!({}))).await;
    assert_eq!(code, 202, "{v}");
    assert_eq!(wait_job(&w).await["job"]["phase"], "done");
    assert_eq!(fake.calls(), vec!["apply false"]);

    // a failure of the updater reaches the window with its code, in the job
    *fake.st.lock().unwrap() = {
        let mut s = status(UpdateState::Available);
        s.latest = Some("broken".into());
        s
    };
    fresh(&e, &fake);
    let (code, v, _) = w.req("POST", "/api/update/apply", Some(json!({}))).await;
    assert_eq!(code, 202, "{v}");
    let v = wait_job(&w).await;
    assert_eq!(v["job"]["phase"], "failed", "{v}");
    assert_eq!(v["job"]["error"]["code"], "update_download_failed");
    assert_eq!(v["job"]["error"]["message"], "плохо");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn check_now_answers_at_once_and_shows_the_new_state_when_the_job_ends() {
    let e = Env::new(Opts::default()).await;
    let fake = FakeUpdater::new(status(UpdateState::Available));
    *fake.check_to.lock().unwrap() = Some(status(UpdateState::UpToDate));
    let gate = Arc::new(tokio::sync::Notify::new());
    *fake.gate.lock().unwrap() = Some(gate.clone());
    e.app().set_updater(fake.clone());
    fresh(&e, &fake);
    let w = e.web_login().await;

    // the check is held (a slow network): the request does not wait for it
    let (code, v, _) = w.req("POST", "/api/update/check", Some(json!({}))).await;
    assert_eq!(code, 202, "{v}");
    assert_eq!(v["job"]["kind"], "check");
    assert_eq!(v["job"]["phase"], "running");
    assert_eq!(v["state"], "available", "the old state until it ends");
    let id = v["job"]["id"].clone();
    // a second click joins the running job instead of starting another check, and an install waits for it
    let (code, v, _) = w.req("POST", "/api/update/check", Some(json!({}))).await;
    assert_eq!((code, &v["job"]["id"]), (202, &id), "{v}");
    let (code, v, _) = w.req("POST", "/api/update/apply", Some(json!({}))).await;
    assert_eq!(code, 409, "{v}");
    assert_eq!(v["error"]["code"], "update_busy");
    let (_, v, _) = w.req("GET", "/api/update", None).await;
    assert_eq!(v["job"]["phase"], "running");

    gate.notify_one();
    let v = wait_job(&w).await;
    assert_eq!(v["job"]["id"], id);
    assert_eq!(v["job"]["phase"], "done", "{v}");
    assert_eq!(v["state"], "up_to_date");
    assert_eq!(fake.calls(), vec!["check"], "one check for both clicks");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failed_check_is_told_by_the_job() {
    let e = Env::new(Opts::default()).await;
    let fake = FakeUpdater::new(status(UpdateState::UpToDate));
    *fake.check_err.lock().unwrap() = Some("нет связи".into());
    e.app().set_updater(fake.clone());
    fresh(&e, &fake);
    let w = e.web_login().await;
    let (code, v, _) = w.req("POST", "/api/update/check", Some(json!({}))).await;
    assert_eq!(code, 202, "{v}");
    let v = wait_job(&w).await;
    assert_eq!(v["job"]["phase"], "failed", "{v}");
    assert_eq!(v["job"]["error"]["code"], "update_check_failed");
    assert_eq!(v["job"]["error"]["message"], "нет связи");
    // the next click starts a new job
    let (code, v2, _) = w.req("POST", "/api/update/check", Some(json!({}))).await;
    assert_eq!(code, 202);
    assert_ne!(v2["job"]["id"], v["job"]["id"]);
    assert_eq!(wait_job(&w).await["job"]["phase"], "done");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_open_window_checks_when_the_last_check_is_older_than_ten_minutes() {
    use daemon::settings::UpdatePolicy;
    assert_eq!(daemon::updates::OPEN_CHECK_AFTER.as_secs(), 600);
    let e = Env::new(Opts::default()).await;
    let fake = FakeUpdater::new(status(UpdateState::UpToDate));
    e.app().set_updater(fake.clone());
    fresh(&e, &fake);
    let w = e.web_login().await;

    // a check of a minute ago stands
    e.clock.advance(std::time::Duration::from_secs(60));
    let (_, v, _) = w.req("GET", "/api/update", None).await;
    assert!(v["job"].is_null(), "{v}");
    assert!(fake.calls().is_empty());

    // the next look is more than ten minutes later: the window looks again, once
    e.clock.advance(std::time::Duration::from_secs(600));
    // (the check that follows records this moment, as the real one does)
    *fake.stamp.lock().unwrap() = Some(daemon::clock::unix_secs(e.clock_now()));
    w.req("GET", "/api/update", None).await;
    assert_eq!(wait_job(&w).await["job"]["phase"], "done");
    w.req("GET", "/api/update", None).await;
    assert_eq!(fake.calls(), vec!["check"], "and the check is recorded");

    // under `off` the program does not look at all
    set_policy(&e, UpdatePolicy::Off);
    e.clock.advance(std::time::Duration::from_secs(3600));
    w.req("GET", "/api/update", None).await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(fake.calls(), vec!["check"]);
}

#[test]
fn the_background_task_looks_every_hour_after_a_minute_and_a_half() {
    let t = AutoTiming::default();
    assert_eq!(t.first_delay.as_secs(), 90);
    assert_eq!(t.check_every.as_secs(), 3600);
    assert_eq!(daemon::updates::CHECK_EVERY.as_secs(), 3600);
    assert!(t.retry_after_error <= t.check_every);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_policy_is_a_setting_with_three_values() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let (_, v, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(
        v["settings"]["update_policy"], "notify",
        "a fresh installation tells about versions and installs none by itself"
    );
    for p in ["off", "notify", "auto"] {
        let before = e.verifier.prompts().len();
        let (code, v, _) = w
            .req("PUT", "/api/settings", Some(json!({"update_policy": p})))
            .await;
        assert_eq!(code, 200, "{v}");
        assert_eq!(v["settings"]["update_policy"], p);
        // `auto` and `off` are weakenings (code arrives unasked, or fixes stop arriving): the person is asked; `notify`
        // is not
        assert_eq!(
            e.verifier.prompts().len() - before,
            usize::from(p != "notify"),
            "{p}"
        );
    }
    // `auto` is refused when the person says no, and stays what it was
    set_policy(&e, daemon::settings::UpdatePolicy::Notify);
    e.verifier.set_outcome(daemon::verify::Outcome::Denied);
    let (code, v, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"update_policy": "auto"})),
        )
        .await;
    assert_eq!(
        (code, v["error"]["code"].as_str()),
        (403, Some("verification_denied")),
        "{v}"
    );
    assert_eq!(e.app().settings.get().update_policy.as_str(), "notify");
    e.verifier.set_outcome(daemon::verify::Outcome::Granted);
    let (code, v, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"update_policy": "sometimes"})),
        )
        .await;
    assert_eq!(code, 400, "{v}");
    assert_eq!(v["error"]["field"], "update_policy");
}

fn set_policy(e: &Env, p: daemon::settings::UpdatePolicy) {
    let mut s = e.app().settings.get();
    s.update_policy = p;
    e.app().settings.set(s).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_background_task_installs_under_auto_only_when_nothing_blocks() {
    let e = Env::new(Opts::default()).await;
    let t = timing();

    // auto (an explicit choice: the default is `notify`), a newer version, nothing in the way: checked and installed
    set_policy(&e, daemon::settings::UpdatePolicy::Auto);
    let fake = FakeUpdater::new(status(UpdateState::UpToDate));
    *fake.check_to.lock().unwrap() = Some(status(UpdateState::Available));
    e.app().set_updater(fake.clone());
    assert!(auto_step(e.app(), &t).await);
    assert_eq!(fake.calls(), vec!["check", "apply false"]);
    // an install that is on its way is not started twice
    assert!(!auto_step(e.app(), &t).await);
    assert_eq!(fake.calls().len(), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_background_task_respects_the_policy_the_hold_and_the_conditions() {
    use daemon::settings::UpdatePolicy;
    let e = Env::new(Opts::default()).await;
    let t = timing();
    let fake = FakeUpdater::new(status(UpdateState::Available));
    // a check that is fresh is not repeated
    fake.st.lock().unwrap().checked_unix = Some(daemon::clock::unix_secs(e.clock_now()));
    e.app().set_updater(fake.clone());

    // notify (the default): the user decides, a forced update included: it is shown and never installed behind his back
    assert_eq!(e.app().settings.get().update_policy, UpdatePolicy::Notify);
    assert!(!auto_step(e.app(), &t).await);
    fake.st.lock().unwrap().forced = true;
    assert!(
        !auto_step(e.app(), &t).await,
        "a forced update is not installed under notify"
    );
    assert!(
        !fake.calls().iter().any(|c| c.starts_with("apply")),
        "{:?}",
        fake.calls()
    );
    // under `auto` it is installed, as before
    set_policy(&e, UpdatePolicy::Auto);
    assert!(auto_step(e.app(), &t).await);
    set_policy(&e, UpdatePolicy::Notify);
    fake.st.lock().unwrap().state = UpdateState::Available;
    fake.st.lock().unwrap().forced = false;
    fake.calls.lock().unwrap().clear();

    // off: nothing, not even a check
    set_policy(&e, UpdatePolicy::Off);
    fake.st.lock().unwrap().checked_unix = None;
    assert!(!auto_step(e.app(), &t).await);
    assert!(fake.calls().is_empty());
    fake.st.lock().unwrap().checked_unix = Some(daemon::clock::unix_secs(e.clock_now()));

    set_policy(&e, UpdatePolicy::Auto);
    // a version that was rolled back, or that failed a while ago, is left alone
    fake.st.lock().unwrap().auto_hold = true;
    assert!(!auto_step(e.app(), &t).await);
    fake.st.lock().unwrap().auto_hold = false;

    // a request waits
    pending_request(&e).await;
    assert!(!auto_step(e.app(), &t).await);
    let id = e.app().approvals.list()[0].id.clone();
    e.app().approvals.decide(&id, engine::Decision::Deny);

    // the key is in memory only: consent cannot be given by a timer
    let w = e.web_login().await;
    e.unlock(&w, 0).await;
    assert!(!auto_step(e.app(), &t).await);
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());

    // a stored key: go
    w.req("POST", "/api/lock", Some(json!({}))).await;
    e.unlock(&w, 7).await;
    assert!(auto_step(e.app(), &t).await);
    assert_eq!(fake.calls(), vec!["apply false"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failed_check_is_retried_after_the_pause_not_at_every_look() {
    let e = Env::new(Opts::default()).await;
    let t = timing();
    let mut st = status(UpdateState::Error);
    st.error = Some("нет связи".into());
    st.checked_unix = Some(daemon::clock::unix_secs(e.clock_now()));
    let fake = FakeUpdater::new(st);
    e.app().set_updater(fake.clone());
    assert!(!auto_step(e.app(), &t).await);
    assert!(fake.calls().is_empty(), "too early to try again");
    e.clock
        .advance(t.retry_after_error + std::time::Duration::from_secs(1));
    assert!(!auto_step(e.app(), &t).await);
    assert_eq!(fake.calls(), vec!["check"]);
}
