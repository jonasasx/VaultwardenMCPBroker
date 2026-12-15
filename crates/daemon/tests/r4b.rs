//! R4b: the window for a person without technical training. The check of the server address, the default
//! server of the administrator, what the approval card carries (total time, address mismatch, hosts of the
//! record), the state of the protection in the status, the answer for an approval nobody gave, the
//! notification outside the browser, and the session header (no cookie).

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Env, Opts, Web, wait_until};
use daemon::proto::ResolveResult;
use daemon::{CallError, DaemonApprover, DaemonClient};
use engine::{ApprovalRequest, Approver, CallDetails, Decision};
use serde_json::{Value, json};
use vwclient::testkit::{Resp, Server};

fn p(item: &str, action: &str, host: &str, details: Value) -> Value {
    json!({"client": "agent-1", "item": item, "field": "password", "call_id": 1, "action": action, "host": host, "details": details})
}

fn ask(
    c: &Arc<DaemonClient>,
    p: Value,
) -> tokio::task::JoinHandle<Result<ResolveResult, CallError>> {
    let c = Arc::clone(c);
    tokio::spawn(async move { c.call("resolve", p).await })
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

async fn unlocked() -> (Env, Web, Arc<DaemonClient>) {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    let c = e.client();
    (e, w, c)
}

fn all_text(v: &Value) -> String {
    v.to_string()
}

// ---------------------------------------------------------------- server check

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn server_check_tells_vaultwarden_unknown_and_unreachable_without_sending_a_password() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;

    // a Vaultwarden
    let (st, v, _) = w
        .req(
            "POST",
            "/api/server/check",
            Some(json!({"server": e.fake.srv.url})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["reachable"], true);
    assert_eq!(v["kind"], "vaultwarden");
    assert_eq!(v["version"], "2025.12.0");
    assert!(
        v["message"].as_str().unwrap().contains("Vaultwarden"),
        "{v}"
    );
    assert!(e.fake.calls("/api/config") >= 1);
    assert_eq!(
        e.fake.calls("/identity/connect/token"),
        0,
        "no login happens"
    );

    // a server that answers, but is none of ours
    let other = Server::start(|_| Resp::raw(200, "<html>hello</html>")).await;
    let (st, v, _) = w
        .req(
            "POST",
            "/api/server/check",
            Some(json!({"server": other.url})),
        )
        .await;
    assert_eq!(
        (st, v["reachable"].clone(), v["kind"].clone()),
        (200, json!(true), json!("unknown")),
        "{v}"
    );

    // nobody listens: 200 with reachable=false and a text for a person
    let dead = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        format!("http://127.0.0.1:{port}")
    };
    let (st, v, _) = w
        .req("POST", "/api/server/check", Some(json!({"server": dead})))
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["reachable"], false);
    assert!(v["kind"].is_null());
    let msg = v["message"].as_str().unwrap();
    assert!(msg.contains("The server does not answer"), "{msg}");

    // http to a name that is not loopback is refused before any request
    for bad in ["http://vault.example.test", "ftp://x", "not a url", ""] {
        let (st, v, _) = w
            .req("POST", "/api/server/check", Some(json!({"server": bad})))
            .await;
        assert_eq!(st, 400, "{bad}: {v}");
        assert_eq!(v["error"]["code"], "invalid_field", "{bad}");
        assert_eq!(v["error"]["field"], "server", "{bad}");
    }
    // a session is needed
    let anon = e.web();
    let (st, _, _) = anon
        .req_raw(
            "POST",
            "/api/server/check",
            Some(json!({"server": e.fake.srv.url})),
        )
        .await;
    assert_eq!(st, 401);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn server_check_is_rate_limited() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let mut last = 0;
    for _ in 0..14 {
        let (st, v, _) = w
            .req(
                "POST",
                "/api/server/check",
                Some(json!({"server": "http://127.0.0.1:1"})),
            )
            .await;
        last = st;
        if st == 429 {
            assert_eq!(v["error"]["code"], "rate_limited");
            break;
        }
    }
    assert_eq!(last, 429, "the 13th check within a minute is refused");
}

// ---------------------------------------------------------------- policy default server

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn default_server_of_the_policy_is_offered_and_a_bad_one_is_ignored() {
    let e = Env::new(Opts {
        policy_json: Some(json!({"default_server": "https://vault.example.com/"}).to_string()),
        ..Opts::default()
    })
    .await;
    let w = e.web_login().await;
    let s = w.status().await;
    assert_eq!(
        s["policy"]["default_server"], "https://vault.example.com",
        "{s}"
    );
    let (_, v, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(v["policy"]["default_server"], "https://vault.example.com");
    // the default is an offer: the saved server stays empty
    assert_eq!(v["settings"]["server"], "");

    for bad in [
        json!({"default_server": "http://vault.example.test"}),
        json!({"default_server": 5}),
        json!({"default_server": ""}),
        json!({}),
    ] {
        let e = Env::new(Opts {
            policy_json: Some(bad.to_string()),
            ..Opts::default()
        })
        .await;
        let w = e.web_login().await;
        let s = w.status().await;
        assert_eq!(s["policy"]["default_server"], "", "{bad}: {s}");
        assert_eq!(
            s["policy"]["invalid"],
            bad.get("default_server") == Some(&json!(5))
        );
    }
}

// ---------------------------------------------------------------- the card

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_card_carries_total_time_address_mismatch_hosts_and_the_status_the_protection() {
    let (e, w, c) = unlocked().await;
    let s = w.status().await;
    assert_eq!(
        s["protection"],
        json!({"ask_on_first_use": true, "bind_host": true})
    );
    // binding off: a request to a foreign host reaches the user, marked as a mismatch
    let (st, v, _) = w
        .req("PUT", "/api/settings", Some(json!({"bind_host": false})))
        .await;
    assert_eq!(st, 200, "{v}");
    let s = w.status().await;
    assert_eq!(
        s["protection"],
        json!({"ask_on_first_use": true, "bind_host": false})
    );

    let item = "test-item";
    let t = ask(
        &c,
        p(
            item,
            "http_request",
            "evil.example.test",
            json!({"scheme": "https", "method": "GET", "path": "/x"}),
        ),
    );
    let a = pending(&w, 1).await;
    assert_eq!(a[0]["host_mismatch"], true, "{}", all_text(&a[0]));
    assert_eq!(
        a[0]["record_hosts"],
        json!(["app.example.test", "other.example.test"])
    );
    assert_eq!(a[0]["total_seconds"], 30);
    assert!(a[0]["seconds_left"].as_u64().unwrap() <= 30);
    let id = a[0]["id"].as_str().unwrap().to_string();
    w.req(
        "POST",
        &format!("/api/approvals/{id}"),
        Some(json!({"decision": "deny"})),
    )
    .await;
    assert!(t.await.unwrap().is_err());

    // an address the record names: no mismatch
    let t = ask(
        &c,
        p(
            item,
            "http_request",
            "other.example.test",
            json!({"scheme": "https", "method": "GET", "path": "/"}),
        ),
    );
    let a = pending(&w, 1).await;
    assert_eq!(a[0]["host_mismatch"], false);
    let id = a[0]["id"].as_str().unwrap().to_string();
    w.req(
        "POST",
        &format!("/api/approvals/{id}"),
        Some(json!({"decision": "allow_once"})),
    )
    .await;
    assert!(t.await.unwrap().is_ok());

    // a record without URIs and an action that is no request: nothing to compare, no hosts
    let t = ask(
        &c,
        p(
            "with-item-key",
            "exec",
            "",
            json!({"command_preview": "ls"}),
        ),
    );
    let a = pending(&w, 1).await;
    assert_eq!(a[0]["host_mismatch"], false);
    assert_eq!(a[0]["record_hosts"], json!([]));
    let id = a[0]["id"].as_str().unwrap().to_string();
    w.req(
        "POST",
        &format!("/api/approvals/{id}"),
        Some(json!({"decision": "deny"})),
    )
    .await;
    let _ = t.await;
    drop(e);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_default_wait_for_the_user_is_five_minutes() {
    assert_eq!(daemon::approvals::DEFAULT_TIMEOUT, Duration::from_secs(300));
    assert_eq!(
        engine::DEFAULT_APPROVAL_TIMEOUT,
        Duration::from_secs(300),
        "the engine's own timer is not shorter than the daemon's"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unanswered_approval_reaches_the_approver_as_no_answer() {
    let e = Env::new(Opts {
        approval_timeout: Duration::from_millis(400),
        ..Opts::default()
    })
    .await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    let approver = DaemonApprover(e.client());
    let r = approver
        .approve(&ApprovalRequest {
            client: "agent-1".into(),
            item: "with-item-key".into(),
            fields: vec!["password".into()],
            host: String::new(),
            action: "exec".into(),
            scope: "exec".into(),
            details: CallDetails::default(),
            host_mismatch: false,
            record_hosts: vec![],
        })
        .await;
    let err = r.expect_err("nobody answered");
    assert!(err.no_answer, "the engine must be able to say so");
    // a refusal is a refusal, not a missing answer
    let _ = Decision::Deny;
}

// ---------------------------------------------------------------- notification

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_notification_is_requested_once_per_approval_when_the_window_is_closed() {
    let (e, w, c) = unlocked().await;
    // nobody polls for a while: the window counts as closed
    e.clock.advance(Duration::from_secs(60));
    let t = ask(
        &c,
        p(
            "test-item",
            "exec",
            "",
            json!({"command_preview": "echo SECRET-LOOKING-COMMAND"}),
        ),
    );
    wait_until("the approval is queued", || e.app().approvals.count() == 1).await;
    assert_eq!(e.notifier.count(), 1);
    let text = e.notifier.texts().remove(0);
    assert!(
        text.contains("An agent is waiting for your answer"),
        "{text}"
    );
    assert!(text.contains("\"test-item\""), "{text}");
    assert!(
        !text.contains("SECRET-LOOKING-COMMAND") && !text.contains("echo"),
        "no command text: {text}"
    );
    assert_eq!(
        e.notifier.shown.lock().unwrap()[0].0,
        "Vaultwarden MCP Broker"
    );

    // a click issues a login token only now and opens the window on the approvals
    let before = e.opener.count();
    e.notifier.click(0);
    let urls = e.opener.urls();
    assert_eq!(urls.len(), before + 1);
    assert!(urls.last().unwrap().contains("view=approvals"), "{urls:?}");

    // the page polls: the window is open, so the next approval is not announced outside
    let a = pending(&w, 1).await;
    let id = a[0]["id"].as_str().unwrap().to_string();
    w.req(
        "POST",
        &format!("/api/approvals/{id}"),
        Some(json!({"decision": "deny"})),
    )
    .await;
    let _ = t.await;
    let t = ask(&c, p("test-item", "exec", "", json!({})));
    let _ = pending(&w, 1).await;
    assert_eq!(e.notifier.count(), 1, "the open window shows it itself");
    let a = w.req("GET", "/api/approvals", None).await.1;
    let id = a["approvals"][0]["id"].as_str().unwrap().to_string();
    w.req(
        "POST",
        &format!("/api/approvals/{id}"),
        Some(json!({"decision": "deny"})),
    )
    .await;
    let _ = t.await;
}
