//! The `destination` request of the IPC (`http_request` with `destination_item`): the URIs of a record, never a
//! value, under the rules of a placeholder of the record at the same address.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Env, Opts, Web};
use daemon::proto::DestinationResult;
use daemon::{CallError, DaemonClient};
use serde_json::{Value, json};

async fn setup() -> (Env, Web, Arc<DaemonClient>) {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    let c = e.client();
    (e, w, c)
}

fn params(item: &str, call: u64, host: &str) -> Value {
    json!({"client": "agent-x", "item": item, "call_id": call, "host": host,
           "details": {"scheme": "https", "method": "GET", "path": "/api/card/254"}})
}

async fn destination(c: &DaemonClient, p: Value) -> Result<DestinationResult, CallError> {
    c.call("destination", p).await
}

fn code_of<T>(r: &Result<T, CallError>) -> &str {
    match r {
        Err(CallError::Daemon(code) | CallError::Detail { code, .. }) => code,
        _ => "",
    }
}

async fn wait_pending(w: &Web, n: usize) -> Vec<Value> {
    for _ in 0..200 {
        let (st, v, _) = w.req("GET", "/api/approvals", None).await;
        assert_eq!(st, 200, "{v}");
        let p = v["approvals"].as_array().unwrap().clone();
        if p.len() == n {
            return p;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("expected {n} pending approvals");
}

async fn set(w: &Web, body: Value) {
    let (st, v, _) = w.req("PUT", "/api/settings", Some(body)).await;
    assert_eq!(st, 200, "{v}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_uris_come_back_for_an_address_they_admit_and_no_question_is_asked() {
    let (e, _w, c) = setup().await;
    let r = destination(&c, params("test-item", 1, "app.example.test:8443"))
        .await
        .unwrap();
    assert_eq!(r.note, "uri_match");
    assert_eq!(
        r.uris,
        vec![
            "https://app.example.test:8443/login",
            "https://other.example.test"
        ]
    );
    assert_eq!(e.app().approvals.count(), 0);
    // the answer has no field for a value at all
    let raw: Value = c
        .call("destination", params("test-item", 2, "other.example.test"))
        .await
        .unwrap();
    let text = raw.to_string();
    for v in ["pw-VALUE-1", "tok-VALUE", "custom-pw-VALUE", "note-VALUE"] {
        assert!(!text.contains(v), "a value of the item is in the answer");
    }
    assert!(raw.get("value_b64").is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_address_the_uris_do_not_admit_is_refused_without_a_question() {
    let (e, w, c) = setup().await;
    for (call, host) in [
        (1, "evil.example.test"),
        (2, "app.example.test"),
        (3, "app.example.test:9999"),
    ] {
        let r = destination(&c, params("test-item", call, host)).await;
        assert_eq!(code_of(&r), "host_denied", "{host}");
    }
    // the scheme is part of the address
    let mut p = params("test-item", 4, "app.example.test:8443");
    p["details"]["scheme"] = json!("http");
    assert_eq!(code_of(&destination(&c, p).await), "host_denied");
    // switching the binding off and the questions on does not turn a refusal into a question
    set(&w, json!({"bind_host": false})).await;
    let r = destination(&c, params("test-item", 5, "evil.example.test")).await;
    assert_eq!(code_of(&r), "host_denied");
    set(&w, json!({"ask_on_first_use": false})).await;
    let r = destination(&c, params("test-item", 6, "evil.example.test")).await;
    assert_eq!(code_of(&r), "host_denied");
    assert_eq!(e.app().approvals.count(), 0);
    // the refusals are in the journal with the item
    let denied: Vec<Value> = e
        .app()
        .audit
        .read(None, 10_000)
        .into_iter()
        .filter(|v| v["tool"] == "approval" && v["status"] == "denied")
        .collect();
    assert!(denied.len() >= 4, "{denied:?}");
    assert!(
        denied
            .iter()
            .all(|v| v["destination_item"] == "test-item" && v["placeholders"] == json!([]))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn missing_ambiguous_and_item_without_uris() {
    let (_e, _w, c) = setup().await;
    let r = destination(&c, params("no-such-record", 1, "app.example.test:8443")).await;
    assert_eq!(code_of(&r), "not_found");
    let r = destination(&c, params("dup-name", 2, "app.example.test:8443")).await;
    assert_eq!(code_of(&r), "ambiguous");
    // an item with no address answers with none: the engine refuses it, nothing was asked or released
    let r = destination(&c, params("with-item-key", 3, "anywhere.example.test"))
        .await
        .unwrap();
    assert!(r.uris.is_empty());
    assert_eq!(r.note, "no_uri");
    // an empty name is a malformed request
    let r = destination(&c, params("", 4, "app.example.test:8443")).await;
    assert_eq!(code_of(&r), "bad_request");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_locked_vault_refuses() {
    let e = Env::new(Opts::default()).await;
    let c = e.client();
    let r = destination(&c, params("test-item", 1, "app.example.test:8443")).await;
    assert_eq!(code_of(&r), "locked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_the_binding_off_the_first_use_is_asked_as_for_a_value() {
    let (e, w, c) = setup().await;
    set(&w, json!({"bind_host": false})).await;
    let c2 = Arc::clone(&c);
    let t = tokio::spawn(async move {
        destination(&c2, params("test-item", 1, "app.example.test:8443")).await
    });
    let p = wait_pending(&w, 1).await;
    assert_eq!(p[0]["item"], "test-item");
    assert_eq!(p[0]["host"], "app.example.test:8443");
    assert_eq!(p[0]["scope"], "http:app.example.test:8443");
    assert_eq!(p[0]["fields"], json!([]));
    let (st, v, _) = w
        .req(
            "POST",
            &format!("/api/approvals/{}", p[0]["id"].as_str().unwrap()),
            Some(json!({"decision": "deny"})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    let r = t.await.unwrap();
    assert_eq!(code_of(&r), "denied");
    assert_eq!(e.app().approvals.count(), 0);
    // allowed once: the answer carries the URIs and says how
    let c2 = Arc::clone(&c);
    let t = tokio::spawn(async move {
        destination(&c2, params("test-item", 2, "app.example.test:8443")).await
    });
    let p = wait_pending(&w, 1).await;
    let (st, v, _) = w
        .req(
            "POST",
            &format!("/api/approvals/{}", p[0]["id"].as_str().unwrap()),
            Some(json!({"decision": "allow_once"})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    let r = t.await.unwrap().unwrap();
    assert_eq!(r.note, "allow_once");
    assert_eq!(r.uris.len(), 2);
    // and with the questions off nothing is asked
    set(&w, json!({"ask_on_first_use": false})).await;
    let r = destination(&c, params("test-item", 3, "app.example.test:8443"))
        .await
        .unwrap();
    assert_eq!(r.note, "ask_off");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_unattended_mode_asks_nobody_and_keeps_the_binding() {
    let (e, w, c) = setup().await;
    let (st, v, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"approval_mode": "allow_all", "allow_all_for": ""})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    let r = destination(&c, params("test-item", 1, "app.example.test:8443"))
        .await
        .unwrap();
    assert_eq!(r.note, "uri_match");
    assert!(r.settings.allow_all);
    let r = destination(&c, params("test-item", 2, "evil.example.test")).await;
    assert_eq!(code_of(&r), "host_denied");
    // the person turned the binding off: the URIs still decide
    set(&w, json!({"bind_host": false})).await;
    let r = destination(&c, params("test-item", 3, "evil.example.test")).await;
    assert_eq!(code_of(&r), "host_denied");
    let r = destination(&c, params("test-item", 4, "app.example.test:8443"))
        .await
        .unwrap();
    assert_eq!(r.note, "uri_match");
    assert_eq!(e.app().approvals.count(), 0);
}

#[test]
fn a_daemon_without_the_method_reads_as_an_unavailable_source() {
    // an older daemon answers `no_such_method`: the client reports it like any source that cannot answer
    assert_eq!(
        CallError::Daemon("no_such_method".into()).kind(),
        engine::ErrorKind::Unavailable
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_always_answer_for_an_address_is_not_kept() {
    let (e, w, c) = setup().await;
    set(&w, json!({"bind_host": false})).await;
    for call in 1..=2 {
        let c2 = Arc::clone(&c);
        let t = tokio::spawn(async move {
            destination(&c2, params("test-item", call, "app.example.test:8443")).await
        });
        let p = wait_pending(&w, 1).await;
        let (st, v, _) = w
            .req(
                "POST",
                &format!("/api/approvals/{}", p[0]["id"].as_str().unwrap()),
                Some(json!({"decision": "allow_always"})),
            )
            .await;
        assert_eq!(st, 200, "{v}");
        assert_eq!(t.await.unwrap().unwrap().note, "allow_once");
    }
    // and a value of the same item to the same host is still a question
    let c2 = Arc::clone(&c);
    let t = tokio::spawn(async move {
        c2.call::<Value>(
            "resolve",
            json!({"client": "agent-x", "item": "test-item", "field": "password", "call_id": 9,
                   "action": "http_request", "host": "app.example.test:8443"}),
        )
        .await
    });
    let p = wait_pending(&w, 1).await;
    assert_eq!(p[0]["item"], "test-item");
    drop((e, t));
}
