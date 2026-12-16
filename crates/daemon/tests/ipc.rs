//! The IPC and the policy gate: who may connect, which values leave the daemon, approvals (once, always,
//! timeout, revocation), the window that opens by itself, damaged input, parallel load, latency.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{Env, Opts, Web, wait_until};
use daemon::proto::ResolveResult;
use daemon::{CallError, DaemonClient};
use serde_json::{Value, json};

const PW: &str = "pw-VALUE-1";
const USER: &str = "alice";

async fn setup(opts: Opts) -> (Env, Web, Arc<DaemonClient>) {
    let e = Env::new(opts).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    let c = e.client();
    (e, w, c)
}

fn params(client: &str, item: &str, field: &str, call: u64, action: &str, host: &str) -> Value {
    json!({"client": client, "item": item, "field": field, "call_id": call, "action": action, "host": host})
}

async fn resolve(c: &DaemonClient, p: Value) -> Result<ResolveResult, CallError> {
    c.call("resolve", p).await
}

fn value(r: &ResolveResult) -> Vec<u8> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .decode(r.value_b64.as_bytes())
        .unwrap()
}

async fn pending(w: &Web) -> Vec<Value> {
    let (st, v, _) = w.req("GET", "/api/approvals", None).await;
    assert_eq!(st, 200, "{v}");
    v["approvals"].as_array().unwrap().clone()
}

async fn wait_pending(w: &Web, n: usize) -> Vec<Value> {
    for _ in 0..200 {
        let p = pending(w).await;
        if p.len() == n {
            return p;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("expected {n} pending approvals");
}

async fn decide(w: &Web, id: &str, d: &str) {
    let (st, v, _) = w
        .req(
            "POST",
            &format!("/api/approvals/{id}"),
            Some(json!({"decision": d})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
}

/// Asks for a value on a task and returns the handle.
fn ask(
    c: &Arc<DaemonClient>,
    p: Value,
) -> tokio::task::JoinHandle<Result<ResolveResult, CallError>> {
    let c = Arc::clone(c);
    tokio::spawn(async move { resolve(&c, p).await })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn verified_client_gets_the_value_and_a_foreign_process_does_not() {
    // this very test process is "the broker": it passes the image check
    let me = daemon::sys::current_exe().unwrap();
    let (e, w, c) = setup(Opts {
        allowed_image: Some(me),
        ..Opts::default()
    })
    .await;
    let (st, _, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"ask_on_first_use": false})),
        )
        .await;
    assert_eq!(st, 200);
    let r = resolve(&c, params("a", "test-item", "password", 1, "exec", ""))
        .await
        .unwrap();
    assert_eq!(value(&r), PW.as_bytes());
    assert_eq!(r.note, "ask_off");
    // the client list shows it with the image and the arguments it reported
    let (_, v, _) = w.req("GET", "/api/connections", None).await;
    let cl = &v["connections"][0];
    assert_eq!(cl["agent"], "test-agent");
    assert_eq!(cl["args"], json!(["mcp"]));
    assert!(!cl["image"].as_str().unwrap().is_empty());

    // another program is refused before anything else happens
    let other = if cfg!(windows) {
        r"C:\Windows\System32\cmd.exe"
    } else {
        "/bin/sh"
    };
    let e2 = Env::new(Opts {
        allowed_image: Some(other.into()),
        ..Opts::default()
    })
    .await;
    let w2 = e2.web_login().await;
    e2.unlock(&w2, 7).await;
    w2.req(
        "PUT",
        "/api/settings",
        Some(json!({"ask_on_first_use": false})),
    )
    .await;
    let c2 = e2.client();
    let r = resolve(&c2, params("a", "test-item", "password", 1, "exec", "")).await;
    assert!(
        matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "forbidden"),
        "{:?}",
        r.err()
    );
    assert!(
        matches!(c2.status().await, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "forbidden")
    );
    let (_, a, _) = w2.req("GET", "/api/audit", None).await;
    assert!(a["events"].to_string().contains("peer image mismatch"));
    drop(e);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_leaves_without_the_pair_decision() {
    let (e, w, c) = setup(Opts::default()).await;
    // item without URIs: the first use asks
    let t = ask(
        &c,
        params("agent-1", "with-item-key", "password", 1, "exec", ""),
    );
    let p = wait_pending(&w, 1).await;
    assert_eq!(p[0]["client"], "agent-1");
    assert_eq!(p[0]["item"], "with-item-key");
    assert_eq!(p[0]["action"], "exec");
    assert_eq!(p[0]["scope"], "exec");
    assert_eq!(p[0]["fields"], json!(["password"]));
    assert!(!t.is_finished(), "the value must wait for the user");
    decide(&w, p[0]["id"].as_str().unwrap(), "deny").await;
    let r = t.await.unwrap();
    assert!(
        matches!(&r, Err(CallError::Daemon(c) | CallError::Detail { code: c, .. }) if c == "denied")
    );
    assert_eq!(e.app().approvals.count(), 0);

    // a value never travels in an error or in the audit
    let audit = std::fs::read_dir(e.data_dir().join("audit"))
        .unwrap()
        .flatten()
        .map(|f| std::fs::read_to_string(f.path()).unwrap())
        .collect::<String>();
    assert!(audit.contains(r#""decision":"deny""#), "{audit}");
    for secret in ["pw-ik", PW, "tok-VALUE", "fake-master-pw"] {
        assert!(!audit.contains(secret), "{secret} leaked into the audit");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approval_times_out_as_a_refusal() {
    let (e, w, c) = setup(Opts {
        approval_timeout: Duration::from_millis(400),
        ..Opts::default()
    })
    .await;
    let t0 = Instant::now();
    let r = resolve(&c, params("a", "with-item-key", "password", 1, "exec", "")).await;
    assert!(
        matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "approval_timeout"),
        "{:?}",
        r.err()
    );
    assert!(t0.elapsed() >= Duration::from_millis(350) && t0.elapsed() < Duration::from_secs(5));
    assert_eq!(e.app().approvals.count(), 0, "the request leaves the queue");
    let (_, a, _) = w.req("GET", "/api/audit", None).await;
    assert!(a["events"].to_string().contains(r#""decision":"timeout""#));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn allow_once_allow_always_and_revocation() {
    let (mut e, mut w, c) = setup(Opts::default()).await;
    let item = "with-item-key";

    // allow once: the value of this call, nothing more
    let t = ask(&c, params("agent-1", item, "password", 10, "exec", ""));
    let p = wait_pending(&w, 1).await;
    decide(&w, p[0]["id"].as_str().unwrap(), "allow_once").await;
    let r = t.await.unwrap().unwrap();
    assert_eq!(value(&r), b"pw-ik");
    assert_eq!(r.note, "allow_once");
    // the second field of the same call is covered by the same answer
    let r = resolve(&c, params("agent-1", item, "username", 10, "exec", ""))
        .await
        .unwrap();
    assert_eq!(value(&r), b"bob");
    // "always" is not offered for exec: the card says so, the window refuses the answer, and
    // the call can still be allowed once
    let t = ask(&c, params("agent-1", item, "password", 20, "exec", ""));
    let p = wait_pending(&w, 1).await;
    assert_eq!(p[0]["always_allowed"], false);
    let (st, v, _) = w
        .req(
            "POST",
            &format!("/api/approvals/{}", p[0]["id"].as_str().unwrap()),
            Some(json!({"decision": "allow_always"})),
        )
        .await;
    assert_eq!(st, 400, "{v}");
    assert_eq!(v["error"]["code"], "invalid_field");
    assert_eq!(v["error"]["field"], "decision");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Always allow")
    );
    assert!(
        !t.is_finished(),
        "the refused answer leaves the question open"
    );
    decide(&w, p[0]["id"].as_str().unwrap(), "allow_once").await;
    t.await.unwrap().unwrap();
    let (_, d, _) = w.req("GET", "/api/decisions", None).await;
    assert_eq!(d["decisions"].as_array().unwrap().len(), 0);

    // a new call asks again; an HTTP request to a host may be answered "always"
    let host = "x.example.test";
    let t = ask(
        &c,
        params("agent-1", item, "password", 11, "http_request", host),
    );
    let p = wait_pending(&w, 1).await;
    assert_eq!(p[0]["always_allowed"], true);
    // allow always: stored for (client, record, scope)
    decide(&w, p[0]["id"].as_str().unwrap(), "allow_always").await;
    let r = t.await.unwrap().unwrap();
    assert_eq!(r.note, "allow_always");
    let (_, d, _) = w.req("GET", "/api/decisions", None).await;
    let list = d["decisions"].as_array().unwrap().clone();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["client"], "agent-1");
    assert_eq!(list[0]["item"], item);
    assert_eq!(list[0]["scope"], "http:x.example.test");
    assert!(e.data_dir().join("decisions.json").exists());

    // from now on without a question, also for a new call
    let r = resolve(
        &c,
        params("agent-1", item, "password", 12, "http_request", host),
    )
    .await
    .unwrap();
    assert_eq!(r.note, "allow_always_stored");
    assert_eq!(e.app().approvals.count(), 0);

    // the decision is for this pair only: another agent, another action, another record ask
    let t = ask(
        &c,
        params("agent-2", item, "password", 13, "http_request", host),
    );
    let p = wait_pending(&w, 1).await;
    assert_eq!(p[0]["client"], "agent-2");
    decide(&w, p[0]["id"].as_str().unwrap(), "deny").await;
    assert!(t.await.unwrap().is_err());
    let t = ask(
        &c,
        params("agent-1", item, "password", 14, "write_file", ""),
    );
    let p = wait_pending(&w, 1).await;
    assert_eq!(p[0]["scope"], "write_file");
    decide(&w, p[0]["id"].as_str().unwrap(), "deny").await;
    assert!(t.await.unwrap().is_err());

    // it survives a restart of the daemon (and of the key: restored without the password)
    e.restart().await;
    w = e.web_login().await;
    assert_eq!(w.status().await["state"], "unlocked");
    let r = resolve(
        &c,
        params("agent-1", item, "password", 15, "http_request", host),
    )
    .await
    .unwrap();
    assert_eq!(
        r.note, "allow_always_stored",
        "the old pooled connection was replaced transparently"
    );

    // revoked: asks again
    let (_, d, _) = w.req("GET", "/api/decisions", None).await;
    let id = d["decisions"][0]["id"].as_str().unwrap().to_string();
    let (st, _, _) = w.req("DELETE", &format!("/api/decisions/{id}"), None).await;
    assert_eq!(st, 200);
    let (st, _, _) = w.req("DELETE", &format!("/api/decisions/{id}"), None).await;
    assert_eq!(st, 404);
    let t = ask(
        &c,
        params("agent-1", item, "password", 16, "http_request", host),
    );
    let p = wait_pending(&w, 1).await;
    decide(&w, p[0]["id"].as_str().unwrap(), "deny").await;
    assert!(t.await.unwrap().is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_binding_comes_from_the_record_uris() {
    let (e, w, c) = setup(Opts::default()).await;
    // the host of the record: released without a question
    let r = resolve(
        &c,
        params(
            "a",
            "test-item",
            "password",
            1,
            "http_request",
            "app.example.test:8443",
        ),
    )
    .await
    .unwrap();
    assert_eq!(
        (value(&r), r.note.as_str()),
        (PW.as_bytes().to_vec(), "uri_match")
    );
    // another host: refused outright, the user is not even asked
    let r = resolve(
        &c,
        params(
            "a",
            "test-item",
            "password",
            2,
            "http_request",
            "evil.example.test",
        ),
    )
    .await;
    assert!(
        matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "host_denied"),
        "{:?}",
        r.err()
    );
    assert_eq!(e.app().approvals.count(), 0);
    // the same host with a different port is another host
    let r = resolve(
        &c,
        params(
            "a",
            "test-item",
            "password",
            3,
            "http_request",
            "app.example.test:9999",
        ),
    )
    .await;
    assert!(
        matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "host_denied")
    );
    // with the binding off the foreign host goes through the approval
    w.req("PUT", "/api/settings", Some(json!({"bind_host": false})))
        .await;
    let t = ask(
        &c,
        params(
            "a",
            "test-item",
            "password",
            4,
            "http_request",
            "evil.example.test",
        ),
    );
    let p = wait_pending(&w, 1).await;
    assert_eq!(p[0]["host"], "evil.example.test");
    assert_eq!(p[0]["scope"], "http:evil.example.test");
    decide(&w, p[0]["id"].as_str().unwrap(), "deny").await;
    assert!(t.await.unwrap().is_err());
    // and with questions off as well: nothing asks
    w.req(
        "PUT",
        "/api/settings",
        Some(json!({"ask_on_first_use": false})),
    )
    .await;
    let r = resolve(
        &c,
        params(
            "a",
            "test-item",
            "password",
            5,
            "http_request",
            "evil.example.test",
        ),
    )
    .await
    .unwrap();
    assert_eq!(r.note, "ask_off");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn not_found_and_ambiguous_names_are_reported_as_such() {
    let (_e, w, c) = setup(Opts::default()).await;
    w.req(
        "PUT",
        "/api/settings",
        Some(json!({"ask_on_first_use": false})),
    )
    .await;
    for (item, field, want) in [
        ("no-such-record", "password", "not_found"),
        ("test-item", "no-such-field", "not_found"),
        ("dup-name", "password", "ambiguous"),
    ] {
        let r = resolve(&c, params("a", item, field, 1, "exec", "")).await;
        assert!(
            matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == want),
            "{item}/{field}: {:?}",
            r.err()
        );
    }
    let r = resolve(&c, params("a", "test-item", "username", 2, "exec", ""))
        .await
        .unwrap();
    assert_eq!(value(&r), USER.as_bytes());
    assert_eq!(
        r.uris,
        vec![
            "https://app.example.test:8443/login",
            "https://other.example.test"
        ]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn locked_vault_opens_the_window_at_most_once_a_minute() {
    let e = Env::new(Opts::default()).await;
    let c = e.client();
    let r = resolve(&c, params("a", "test-item", "password", 1, "exec", "")).await;
    assert!(
        matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "locked"),
        "{:?}",
        r.err()
    );
    assert_eq!(e.opener.count(), 1);
    assert!(e.opener.urls()[0].contains("/#token="));
    assert!(e.opener.urls()[0].ends_with("view=unlock"));
    let _ = resolve(&c, params("a", "test-item", "password", 2, "exec", "")).await;
    assert_eq!(e.opener.count(), 1, "not again within a minute");
    e.clock.advance(Duration::from_secs(61));
    let _ = resolve(&c, params("a", "test-item", "password", 3, "exec", "")).await;
    assert_eq!(e.opener.count(), 2);
    // the token in the opened URL logs the page in, once
    let url = e.opener.urls()[1].clone();
    let token = url
        .split("token=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .to_string();
    let w = e.web();
    let body = json!({"token": token});
    let post = |b: Value| {
        let w = &w;
        async move {
            w.http
                .post(format!("{}/api/session", w.origin()))
                .header("origin", w.origin())
                .json(&b)
                .send()
                .await
                .unwrap()
                .status()
                .as_u16()
        }
    };
    assert_eq!(post(body.clone()).await, 200);
    assert_eq!(post(body).await, 401);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn waiting_approval_opens_the_window_unless_it_is_open() {
    let (e, w, c) = setup(Opts {
        approval_timeout: Duration::from_secs(5),
        ..Opts::default()
    })
    .await;
    // the page is open (it polls): no browser
    w.status().await;
    let t = ask(&c, params("a", "with-item-key", "password", 1, "exec", ""));
    let p = wait_pending(&w, 1).await;
    assert_eq!(e.opener.count(), 0);
    decide(&w, p[0]["id"].as_str().unwrap(), "deny").await;
    let _ = t.await;
    // the page went away (nobody polled for a while): the next request opens it, on the approvals view
    e.clock.advance(Duration::from_secs(30));
    let t = ask(&c, params("a", "with-item-key", "password", 2, "exec", ""));
    wait_until("window opened", || e.opener.count() == 1).await;
    assert!(e.opener.urls()[0].ends_with("view=approvals"));
    // a second waiting request within a minute does not open it again
    let t2 = ask(&c, params("b", "with-item-key", "password", 3, "exec", ""));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(e.opener.count(), 1);
    t.abort();
    t2.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_that_goes_away_withdraws_its_question() {
    let (e, w, c) = setup(Opts::default()).await;
    let t = ask(&c, params("a", "with-item-key", "password", 1, "exec", ""));
    wait_pending(&w, 1).await;
    t.abort();
    wait_until("question withdrawn", || e.app().approvals.count() == 0).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn damaged_input_never_crashes_the_daemon() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (e, _w, c) = setup(Opts::default()).await;
    let raw = |bytes: Vec<u8>| {
        let ep = e.endpoint();
        async move {
            let mut s = daemon::ipc::connect(&ep).await.unwrap();
            s.write_all(&bytes).await.unwrap();
            s.flush().await.unwrap();
            let mut out = Vec::new();
            let _ = tokio::time::timeout(Duration::from_millis(500), async {
                let mut buf = [0u8; 4096];
                loop {
                    match s.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => out.extend_from_slice(&buf[..n]),
                    }
                }
            })
            .await;
            out
        }
    };
    let frame = |payload: &[u8]| {
        let mut f = (payload.len() as u32).to_le_bytes().to_vec();
        f.extend_from_slice(payload);
        f
    };
    // not JSON
    let out = raw(frame(b"this is not json")).await;
    assert!(
        String::from_utf8_lossy(&out).contains("bad_request"),
        "{out:?}"
    );
    // JSON of the wrong shape
    let out = raw(frame(br#"[1,2,3]"#)).await;
    assert!(String::from_utf8_lossy(&out).contains("bad_request"));
    // a request before hello
    let out = raw(frame(
        br#"{"id":1,"method":"resolve","params":{"item":"a","field":"b"}}"#,
    ))
    .await;
    assert!(String::from_utf8_lossy(&out).contains("hello_required"));
    // unknown method after hello, and broken parameters, one request at a time on one connection
    let mut st = daemon::ipc::connect(&e.endpoint()).await.unwrap();
    for (payload, want) in [
        (
            &br#"{"id":1,"method":"hello","params":{"protocol":1}}"#[..],
            r#""ok":true"#,
        ),
        (
            &br#"{"id":2,"method":"fly","params":{}}"#[..],
            "no_such_method",
        ),
        (
            &br#"{"id":3,"method":"resolve","params":{"item":5}}"#[..],
            "bad_request",
        ),
        (
            &br#"{"id":4,"method":"resolve","params":{}}"#[..],
            "bad_request",
        ),
        (
            &br#"{"id":5,"method":"approve","params":{"fields":"x"}}"#[..],
            "bad_request",
        ),
        (
            &br#"{"id":6,"method":"audit","params":{"event":"not an object"}}"#[..],
            "bad_request",
        ),
    ] {
        daemon::ipc::write_frame(&mut st, payload).await.unwrap();
        let got = daemon::ipc::read_frame(&mut st).await.unwrap().unwrap();
        let got = String::from_utf8_lossy(&got).into_owned();
        assert!(got.contains(want), "{got}");
    }
    // a length prefix far beyond the limit, a truncated frame, random bytes
    let _ = raw(vec![0xff, 0xff, 0xff, 0xff, 1, 2, 3]).await;
    let _ = raw(vec![200, 0, 0, 0, b'{']).await;
    let _ = raw((0..=255u8).cycle().take(5000).collect()).await;
    let _ = raw(Vec::new()).await;
    // still alive and serving
    let st = c.status().await.unwrap();
    assert!(st.unlocked);
    assert!(e.app().approvals.count() == 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn crash_and_restart_lose_no_state_and_clients_reconnect() {
    let (mut e, w, c) = setup(Opts::default()).await;
    w.req(
        "PUT",
        "/api/settings",
        Some(json!({"ask_on_first_use": false})),
    )
    .await;
    let r = resolve(&c, params("a", "test-item", "password", 1, "exec", ""))
        .await
        .unwrap();
    assert_eq!(value(&r), PW.as_bytes());
    // pending question when the daemon dies
    w.req(
        "PUT",
        "/api/settings",
        Some(json!({"ask_on_first_use": true})),
    )
    .await;
    let t = ask(&c, params("a", "with-item-key", "password", 2, "exec", ""));
    wait_pending(&w, 1).await;
    e.crash().await;
    let r = t.await.unwrap();
    assert!(
        r.is_err(),
        "the question dies with the daemon: the caller sees an error, not a value"
    );
    // while the daemon is down: a clear error, no hang
    let t0 = Instant::now();
    assert!(matches!(
        c.status().await,
        Err(CallError::NoDaemon | CallError::Io)
    ));
    assert!(t0.elapsed() < Duration::from_secs(5));
    // restart: key restored from disk, settings kept, the same client object works again
    e.start().await;
    let st = c.status().await.unwrap();
    assert!(st.unlocked, "restored without the password");
    let w = e.web_login().await;
    let (_, s, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(s["settings"]["ask_on_first_use"], true);
    let r = resolve(
        &c,
        params(
            "a",
            "test-item",
            "password",
            3,
            "http_request",
            "app.example.test:8443",
        ),
    )
    .await
    .unwrap();
    assert_eq!(value(&r), PW.as_bytes());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn fifty_parallel_resolves() {
    let (_e, w, c) = setup(Opts::default()).await;
    w.req(
        "PUT",
        "/api/settings",
        Some(json!({"ask_on_first_use": false})),
    )
    .await;
    let t0 = Instant::now();
    let mut tasks = Vec::new();
    for i in 0..50u64 {
        let c = Arc::clone(&c);
        tasks.push(tokio::spawn(async move {
            let field = if i % 2 == 0 { "password" } else { "username" };
            let r = resolve(&c, params("load", "test-item", field, i, "exec", ""))
                .await
                .unwrap();
            (field, value(&r))
        }));
    }
    for t in tasks {
        let (field, v) = t.await.unwrap();
        assert_eq!(
            v,
            if field == "password" {
                PW.as_bytes()
            } else {
                USER.as_bytes()
            }
        );
    }
    eprintln!("50 parallel resolves: {:?}", t0.elapsed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn resolve_latency_over_ipc() {
    let (_e, w, c) = setup(Opts::default()).await;
    w.req(
        "PUT",
        "/api/settings",
        Some(json!({"ask_on_first_use": false})),
    )
    .await;
    let p = |i: u64| params("bench", "test-item", "password", i, "exec", "");
    for i in 0..50 {
        resolve(&c, p(i)).await.unwrap(); // warm up the connection and the caches
    }
    let n = 1000;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = Instant::now();
        resolve(&c, p(i as u64)).await.unwrap();
        samples.push(t.elapsed());
    }
    samples.sort();
    let pct = |q: f64| samples[((n as f64 * q) as usize).min(n - 1)];
    eprintln!(
        "resolve over IPC ({} build, 5 items+): p50 {:?}, p90 {:?}, p99 {:?}, max {:?}",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        pct(0.5),
        pct(0.9),
        pct(0.99),
        samples[n - 1]
    );
    assert!(pct(0.5) < Duration::from_millis(50), "{:?}", pct(0.5));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn status_lock_and_login_url_over_ipc() {
    let (e, w, c) = setup(Opts::default()).await;
    let st = c.status().await.unwrap();
    assert!(st.unlocked && st.pending_approvals == 0);
    assert_eq!(st.server, e.fake.srv.url);
    assert_eq!(st.window_port, e.port());
    let url = c.login_url("status").await.unwrap();
    assert!(url.starts_with(&format!("http://127.0.0.1:{}/#token=", e.port())));
    c.lock().await.unwrap();
    assert_eq!(w.status().await["lock_reason"], "manual");
    assert!(!e.data_dir().join("session.bin").exists());
}
