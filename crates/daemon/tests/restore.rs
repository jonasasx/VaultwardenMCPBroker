//! The restore of the saved sign-in after a start: a transient failure is retried after short pauses, a request
//! that needs the vault waits for the restore (bounded), the state is told as "restoring", and a permanent
//! refusal does not spin.

mod common;

use std::time::{Duration, Instant};

use common::{Env, Opts};
use daemon::proto::ResolveResult;
use daemon::vault::RestoreTiming;
use daemon::{CallError, DaemonClient};
use serde_json::{Value, json};

fn timing(backoff_ms: &[u64], start_wait_ms: u64, call_wait_ms: u64) -> RestoreTiming {
    RestoreTiming {
        attempt_timeout: Duration::from_secs(5),
        backoff: backoff_ms
            .iter()
            .map(|ms| Duration::from_millis(*ms))
            .collect(),
        call_wait: Duration::from_millis(call_wait_ms),
        start_wait: Duration::from_millis(start_wait_ms),
    }
}

/// A daemon that has unlocked once and is stopped: the next start restores the saved sign-in.
async fn stopped_with_saved_key() -> Env {
    let mut e = Env::new(Opts::trusted()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    // nothing is asked: the restore is what is tested
    let (st, v, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"ask_on_first_use": false})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    e.stop().await;
    e
}

fn audit_notes(e: &Env) -> Vec<Value> {
    let mut out = Vec::new();
    for f in std::fs::read_dir(e.app().paths.audit_dir()).unwrap() {
        let text = std::fs::read_to_string(f.unwrap().path()).unwrap();
        out.extend(
            text.lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok()),
        );
    }
    out.into_iter().filter(|v| v["tool"] == "vault").collect()
}

fn notes(e: &Env) -> Vec<String> {
    audit_notes(e)
        .iter()
        .filter_map(|v| v["note"].as_str().map(str::to_string))
        .collect()
}

async fn resolve(c: &DaemonClient) -> Result<ResolveResult, CallError> {
    c.call(
        "resolve",
        json!({"client": "agent-x", "item": "test-item", "field": "password", "call_id": 1,
               "action": "exec", "host": "",
               "details": {"scheme": "https", "method": "GET", "path": "/x"}}),
    )
    .await
}

async fn status_until(e: &Env, want: &str, within: Duration) -> Value {
    let w = e.web_login().await;
    let end = Instant::now() + within;
    loop {
        let st = w.status().await;
        if st["state"] == want {
            return st;
        }
        assert!(
            Instant::now() < end,
            "no state {want} within {within:?}: {st}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_transport_error_on_the_first_attempt_is_retried_after_a_short_pause() {
    let mut e = stopped_with_saved_key().await;
    // the connection is cut off at the first request, then the server answers
    e.fake.st().drop_next = 1;
    e.restore_timing = timing(&[100, 100], 10_000, 5_000);
    let began = Instant::now();
    e.start().await;
    // the start waited for the restore: it is open a fraction of a second after the failure, not a minute later
    let w = e.web_login().await;
    let st = w.status().await;
    assert_eq!(st["state"], "unlocked", "{st}");
    assert!(
        began.elapsed() < Duration::from_secs(5),
        "{:?}",
        began.elapsed()
    );
    let n = notes(&e);
    assert!(n.contains(&"restore_attempt_failed".to_string()), "{n:?}");
    assert!(n.contains(&"restored".to_string()), "{n:?}");
    let failed = audit_notes(&e)
        .into_iter()
        .find(|v| v["note"] == "restore_attempt_failed")
        .unwrap();
    assert_eq!(failed["attempt"], 1);
    assert!(
        failed["cause"].as_str().unwrap().contains("transport"),
        "{failed}"
    );
    assert!(failed["ms"].is_u64());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_state_says_restoring_while_the_attempt_is_in_flight() {
    let mut e = stopped_with_saved_key().await;
    e.fake.st().sync_delay_ms = 1_000;
    e.restore_timing = timing(&[100], 0, 5_000);
    e.start().await;
    // the start did not wait: the daemon serves while the saved sign-in is being checked
    let w = e.web_login().await;
    let st = w.status().await;
    assert_eq!(st["state"], "locked", "{st}");
    assert_eq!(st["lock_reason"], "restoring", "{st}");
    assert_eq!(st["restore_pending"], true);
    let st = status_until(&e, "unlocked", Duration::from_secs(10)).await;
    assert_eq!(st["lock_reason"], Value::Null);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_during_the_restore_waits_for_it_and_succeeds() {
    let mut e = stopped_with_saved_key().await;
    e.fake.st().sync_delay_ms = 800;
    e.restore_timing = timing(&[100], 0, 10_000);
    e.start().await;
    assert!(e.app().vault.is_restoring());
    let c = e.client();
    let began = Instant::now();
    let got = resolve(&c).await.expect("the call waited for the restore");
    assert!(!format!("{got:?}").is_empty());
    assert!(
        began.elapsed() >= Duration::from_millis(300),
        "it came back at once: {:?}",
        began.elapsed()
    );
    assert!(e.app().vault.is_unlocked());
    assert!(!e.app().vault.is_restoring());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_waits_only_for_the_bounded_time() {
    let mut e = stopped_with_saved_key().await;
    e.fake.st().sync_delay_ms = 1_500;
    e.restore_timing = timing(&[100], 0, 150);
    e.start().await;
    let c = e.client();
    let began = Instant::now();
    let r = resolve(&c).await;
    let code = r
        .as_ref()
        .err()
        .and_then(CallError::code)
        .map(str::to_string);
    assert!(
        matches!(code.as_deref(), Some("locked" | "locked_headless")),
        "{r:?}"
    );
    assert!(
        began.elapsed() < Duration::from_millis(1_200),
        "{:?}",
        began.elapsed()
    );
    // the restore itself goes on and ends
    status_until(&e, "unlocked", Duration::from_secs(10)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_stays_down_ends_as_unreachable_after_the_pauses_and_keeps_the_key() {
    let mut e = stopped_with_saved_key().await;
    {
        let mut st = e.fake.st();
        // more failures than attempts
        st.drop_next = 100;
    }
    e.restore_timing = timing(&[30, 30], 10_000, 5_000);
    e.start().await;
    let w = e.web_login().await;
    let st = w.status().await;
    assert_eq!(st["state"], "locked", "{st}");
    assert_eq!(st["lock_reason"], "server_unreachable", "{st}");
    assert_eq!(st["restore_pending"], true);
    assert!(e.data_dir().join("session.bin").exists());
    let failed = notes(&e)
        .into_iter()
        .filter(|n| n == "restore_attempt_failed")
        .count();
    // the first attempt and one after each pause, then it stops until the timer
    assert_eq!(failed, 3);
    // the timer retries and the server is back
    e.fake.st().drop_next = 0;
    e.clock.advance(Duration::from_secs(61));
    e.app().vault.tick().await;
    let st = w.status().await;
    assert_eq!(st["state"], "unlocked", "{st}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_revoked_sign_in_does_not_spin_and_reports_why() {
    let mut e = stopped_with_saved_key().await;
    {
        // the server no longer knows the refresh token
        let mut st = e.fake.st();
        st.refresh = "something-else".into();
        st.access = "revoked".into();
    }
    let before = e.fake.calls("/identity/connect/token");
    e.restore_timing = timing(&[100, 100, 100], 10_000, 5_000);
    e.start().await;
    let w = e.web_login().await;
    let st = w.status().await;
    assert_eq!(st["state"], "locked", "{st}");
    assert_eq!(st["lock_reason"], "auth_failed", "{st}");
    assert_eq!(st["restore_pending"], false);
    assert!(!e.data_dir().join("session.bin").exists());
    // let the pauses pass: nothing tries again
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(e.fake.calls("/identity/connect/token") - before, 1);
    let n = notes(&e);
    assert!(!n.contains(&"restore_attempt_failed".to_string()), "{n:?}");
    assert!(n.contains(&"auth_failed".to_string()), "{n:?}");
    // a call is refused as locked at once, without a wait
    let c = e.client();
    let began = Instant::now();
    assert!(resolve(&c).await.is_err());
    assert!(began.elapsed() < Duration::from_secs(2));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_damaged_saved_key_does_not_spin_either() {
    let mut e = stopped_with_saved_key().await;
    let file = e.data_dir().join("session.bin");
    let mut bad = std::fs::read(&file).unwrap();
    let n = bad.len() / 2;
    bad[n] ^= 0xff;
    std::fs::write(&file, &bad).unwrap();
    let before = e.fake.calls("/api/sync");
    e.restore_timing = timing(&[100, 100], 10_000, 5_000);
    e.start().await;
    let w = e.web_login().await;
    let st = w.status().await;
    assert_eq!(st["lock_reason"], "tampered", "{st}");
    assert!(!file.exists());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(e.fake.calls("/api/sync"), before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn locking_during_the_restore_wins_over_the_restore() {
    let mut e = stopped_with_saved_key().await;
    e.fake.st().sync_delay_ms = 600;
    e.restore_timing = timing(&[100], 0, 5_000);
    e.start().await;
    assert!(e.app().vault.is_restoring());
    e.app().vault.lock(daemon::vault::LockReason::Manual);
    // the answer of the server arrives after the lock and must not open the vault
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    assert!(!e.app().vault.is_unlocked());
    assert!(!e.app().vault.is_restoring());
    let w = e.web_login().await;
    assert_eq!(w.status().await["lock_reason"], "manual");
}
