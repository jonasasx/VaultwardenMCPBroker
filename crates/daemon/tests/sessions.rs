//! A daemon in another session than the user's: it opens no browser and shows no notification (nobody would
//! see them), tells the agent what to ask the user, and still serves the window to a person who opens it (the
//! window is plain HTTP on 127.0.0.1) and gives him the address for his own session.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Env, Opts, Web};
use daemon::proto::ResolveResult;
use daemon::{CallError, DaemonClient};
use serde_json::{Value, json};

fn ask_exec(
    c: &Arc<DaemonClient>,
    call: u64,
) -> tokio::task::JoinHandle<Result<ResolveResult, CallError>> {
    let c = Arc::clone(c);
    tokio::spawn(async move {
        c.call(
            "resolve",
            json!({"client": "alpha", "item": "test-item", "field": "password",
                   "call_id": call, "action": "exec", "host": ""}),
        )
        .await
    })
}

fn code_of<T: std::fmt::Debug>(r: &Result<T, CallError>) -> String {
    match r {
        Err(CallError::Daemon(c) | CallError::Detail { code: c, .. }) => c.clone(),
        other => format!("not a daemon error: {other:?}"),
    }
}

async fn pending(w: &Web, n: usize) -> Vec<Value> {
    for _ in 0..200 {
        let (st, v, _) = w.req("GET", "/api/approvals", None).await;
        assert_eq!(st, 200, "{v}");
        let a = v["approvals"].as_array().unwrap().clone();
        if a.len() == n {
            return a;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("expected {n} pending approvals");
}

async fn wait_until(what: &str, f: impl Fn() -> bool) {
    for _ in 0..200 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("{what}");
}

fn away() -> Opts {
    Opts {
        console: Some(false),
        ..Opts::default()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_locked_vault_outside_the_console_session_opens_nothing_and_tells_the_agent() {
    let e = Env::new(away()).await;
    let c = e.client();
    let s = c.call::<Value>("cli_status", json!({})).await.unwrap();
    assert_eq!(
        (
            s["mode"]["headless"].as_bool(),
            s["mode"]["shows_ui"].as_bool()
        ),
        (Some(false), Some(false)),
        "the daemon has a screen but is not in the session of the user: the status says so"
    );
    let r = ask_exec(&c, 1).await.unwrap();
    assert_eq!(code_of(&r), "locked_headless", "{r:?}");
    assert_eq!(e.opener.count(), 0, "no browser where nobody looks");
    assert_eq!(e.notifier.count(), 0, "no notification either");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_same_call_in_the_console_session_opens_the_window() {
    // the counterpart of the test above: only the session differs
    let e = Env::new(Opts::default()).await;
    let c = e.client();
    let s = c.call::<Value>("cli_status", json!({})).await.unwrap();
    assert_eq!(s["mode"]["shows_ui"].as_bool(), Some(true));
    let r = ask_exec(&c, 1).await.unwrap();
    assert_eq!(code_of(&r), "locked", "{r:?}");
    assert_eq!(e.opener.count(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_open_window_serves_a_daemon_in_another_session() {
    // the daemon cannot ask the person on a screen, so only the administrator's policy lets the answer through
    let e = Env::new(Opts {
        console: Some(false),
        policy_json: Some(r#"{"user_verification": "off"}"#.into()),
        ..Opts::default()
    })
    .await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    let c = e.client();
    // a window that a person opened: the page polls, so a request is not told "nobody looks"
    let h = ask_exec(&c, 1);
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(
        !h.is_finished(),
        "the request waits longer than the grace period while a window is open"
    );
    let cards = pending(&w, 1).await;
    let (st, v, _) = w
        .req(
            "POST",
            &format!("/api/approvals/{}", cards[0]["id"].as_str().unwrap()),
            Some(json!({"decision": "allow_once"})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    assert!(h.await.unwrap().is_ok());
    assert_eq!(e.opener.count(), 0);
    assert_eq!(e.notifier.count(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_request_nobody_watches_outside_the_console_session_is_declined_with_the_hint() {
    let e = Env::new(away()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    // the window that logged in a moment ago is not open any more
    e.clock.advance(Duration::from_secs(60));
    let c = e.client();
    let r = ask_exec(&c, 1).await.unwrap();
    assert_eq!(code_of(&r), "approval_headless", "{r:?}");
    assert_eq!(e.opener.count(), 0);
    assert_eq!(
        e.notifier.count(),
        0,
        "no balloon in a session nobody sits in"
    );
    let ev = e.app().audit.read(None, 1000);
    assert!(
        ev.iter()
            .any(|v| v["tool"] == "approval" && v["decision"] == "no_viewer")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn in_the_console_session_a_pending_request_is_announced_by_the_daemon() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    e.clock.advance(Duration::from_secs(60));
    let c = e.client();
    let h = ask_exec(&c, 1);
    wait_until("a notification", || e.notifier.count() == 1).await;
    wait_until("the browser", || e.opener.count() == 1).await;
    let mut w2 = e.web();
    w2.login(e.app()).await;
    let cards = pending(&w2, 1).await;
    let (st, v, _) = w2
        .req(
            "POST",
            &format!("/api/approvals/{}", cards[0]["id"].as_str().unwrap()),
            Some(json!({"decision": "allow_once"})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    assert!(h.await.unwrap().is_ok());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_person_gets_the_address_from_a_daemon_in_another_session() {
    let e = Env::new(away()).await;
    let c = e.client();
    let raw: Value = c
        .call("open_window", json!({"view": "status"}))
        .await
        .expect("the address");
    let url = raw["url"].as_str().expect("the address");
    assert!(
        url.starts_with(&format!("http://127.0.0.1:{}/#token=", e.port())),
        "{url}"
    );
    assert_eq!(e.opener.count(), 0, "the daemon opens nothing for `open`");
    // the client type hands out the same address, wrapped so that it is wiped from memory
    let url2 = c.open_window("status").await.expect("the address");
    assert!(url2.contains("#token="));
    assert_ne!(url.to_string(), url2.to_string(), "every address is new");
    // and a window logged in with it works
    let mut w = e.web();
    w.login_url(&url2).await;
    let (st, _, _) = w.req("GET", "/api/status", None).await;
    assert_eq!(st, 200);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_caller_in_a_session_without_a_screen_gets_no_address() {
    let e = Env::new(away()).await;
    let c = e.client();
    // the setting `true` says the machine has no screen at all
    let w = e.web_login().await;
    // declaring that the machine has no screen is a weakening of its own (the check that asks the person would
    // find no screen either); a daemon outside the session of the user cannot ask, so it refuses the change from the
    // window, and the test stores the value as the person would have done in his own session
    let (st, v, _) = w
        .req("PUT", "/api/settings", Some(json!({"headless": "true"})))
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (503, Some("verification_unavailable")),
        "{v}"
    );
    let mut stored = e.app().settings.get();
    stored.headless = daemon::settings::HeadlessMode::On;
    e.app().settings.set(stored).unwrap();
    let r = c.call::<Value>("open_window", json!({})).await;
    assert_eq!(code_of(&r), "headless", "{r:?}");
}
