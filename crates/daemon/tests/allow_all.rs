//! The unattended mode (`approval_mode = allow_all`): what it removes (the question), what it keeps (the locked
//! vault, the lookup of the item, the host binding, the audit trail), who may switch it on (a person in the window
//! or at a terminal, never an agent), when it ends, and what a hand-edited `settings.json` does to it.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Env, Opts, Web};
use daemon::proto::ResolveResult;
use daemon::sys::ProcInfo;
use daemon::verify::Outcome;
use daemon::{CallError, DaemonClient};
use serde_json::{Value, json};

const PW_NO_URI: &str = "pw-ik";

async fn setup(opts: Opts) -> (Env, Web, Arc<DaemonClient>) {
    let e = Env::new(opts).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    let c = e.client();
    (e, w, c)
}

fn params(item: &str, call: u64, action: &str, host: &str, scope_name: &str) -> Value {
    json!({"client": "agent-x", "item": item, "field": "password", "call_id": call,
           "action": action, "host": host, "scope_name": scope_name})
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

fn ask(
    c: &Arc<DaemonClient>,
    p: Value,
) -> tokio::task::JoinHandle<Result<ResolveResult, CallError>> {
    let c = Arc::clone(c);
    tokio::spawn(async move { resolve(&c, p).await })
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

/// A person switches the mode on in the window (the fake system of the harness says yes when it is asked).
async fn enable(w: &Web, how_long: &str) -> Value {
    let (st, v, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"approval_mode": "allow_all", "allow_all_for": how_long})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    v
}

async fn disable(w: &Web) -> Value {
    let (st, v, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"approval_mode": "ask"})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    v
}

fn journal(e: &Env) -> Vec<Value> {
    e.app().audit.read(None, 10_000)
}

fn auto_events(e: &Env) -> Vec<Value> {
    journal(e)
        .into_iter()
        .filter(|v| v["tool"] == "approval" && v["decision"] == "allowed_auto")
        .collect()
}

fn proc(image: &str) -> ProcInfo {
    ProcInfo {
        pid: 4242,
        image: image.into(),
        args: String::new(),
    }
}

fn tty() -> Value {
    json!({"stdin": true, "stdout": true})
}

async fn cli(c: &DaemonClient, method: &str, mut p: Value) -> Result<Value, CallError> {
    p["tty"] = tty();
    c.call(method, p).await
}

fn code_of<T>(r: &Result<T, CallError>) -> String {
    match r {
        Err(CallError::Detail { code, .. } | CallError::Daemon(code)) => code.clone(),
        _ => String::new(),
    }
}

fn data_of<T>(r: &Result<T, CallError>) -> Value {
    match r {
        Err(CallError::Detail { data, .. }) => data.clone(),
        _ => Value::Null,
    }
}

fn settings_path(e: &Env) -> std::path::PathBuf {
    e.data_dir().join("settings.json")
}

// ---------------------------------------------------------------- what it removes

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_four_tools_ask_in_ask_mode_and_do_not_in_allow_all() {
    let (e, w, c) = setup(Opts::default()).await;
    let cases = [
        ("http_request", "evil.example.test", ""),
        ("exec", "", ""),
        ("write_file", "", ""),
        ("mcp_tool", "", "playwright"),
    ];
    // ask (the default): every call waits for a person; here the person refuses
    for (i, (action, host, scope)) in cases.iter().enumerate() {
        let t = ask(&c, params("with-item-key", i as u64, action, host, scope));
        let p = wait_pending(&w, 1).await;
        assert_eq!(p[0]["action"], *action);
        decide(&w, p[0]["id"].as_str().unwrap(), "deny").await;
        assert!(t.await.unwrap().is_err(), "{action}");
    }
    assert!(auto_events(&e).is_empty());

    enable(&w, "").await;
    for (i, (action, host, scope)) in cases.iter().enumerate() {
        let r = resolve(
            &c,
            params("with-item-key", 100 + i as u64, action, host, scope),
        )
        .await
        .unwrap_or_else(|err| panic!("{action}: {err:?}"));
        assert_eq!(value(&r), PW_NO_URI.as_bytes(), "{action}");
        assert_eq!(r.note, "allowed_auto", "{action}");
        assert!(r.settings.allow_all, "the client is told the mode is on");
    }
    assert_eq!(e.app().approvals.count(), 0, "nobody was asked");

    // every call is in the audit trail, marked, with who claimed it
    let ev = auto_events(&e);
    assert_eq!(ev.len(), 4, "{ev:?}");
    for (v, (action, host, _)) in ev.iter().rev().zip(cases.iter()) {
        assert_eq!(v["action"], *action);
        assert_eq!(v["host"], *host);
        assert_eq!(v["client"], "agent-x", "the name the client gave");
        assert_eq!(v["agent"], "test-agent", "the agent the daemon found");
        assert!(v["pid"].as_u64().is_some_and(|p| p > 0), "{v}");
        assert_eq!(v["status"], "ok");
        assert_eq!(v["auto"], true);
        assert_eq!(v["placeholders"], json!(["with-item-key:password"]));
        assert!(
            !v.to_string().contains(PW_NO_URI),
            "no value in the journal: {v}"
        );
    }

    // back to ask: the question returns
    disable(&w).await;
    let t = ask(&c, params("with-item-key", 200, "exec", "", ""));
    let p = wait_pending(&w, 1).await;
    decide(&w, p[0]["id"].as_str().unwrap(), "allow_once").await;
    assert_eq!(t.await.unwrap().unwrap().note, "allow_once");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_engine_question_is_answered_too() {
    // the engine of the agent's process asks again after the value was handed over (`approve`)
    let (e, w, c) = setup(Opts::default()).await;
    enable(&w, "1h").await;
    let r: Value = c
        .call(
            "approve",
            json!({"client": "agent-x", "item": "with-item-key", "fields": ["password"], "action": "exec", "scope": "exec"}),
        )
        .await
        .unwrap();
    assert_eq!(r["decision"], "allow_once");
    assert_eq!(r["settings"]["allow_all"], true);
    assert_eq!(e.app().approvals.count(), 0);
    assert_eq!(auto_events(&e).len(), 1);
    // an `approve` that claims a host the record does not list is refused, not asked
    let r = c
        .call::<Value>(
            "approve",
            json!({"client": "agent-x", "item": "test-item", "fields": ["password"], "action": "http_request",
                   "host": "evil.example.test", "scope": "http:evil.example.test", "host_mismatch": true}),
        )
        .await;
    assert!(
        matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "host_denied"),
        "{r:?}"
    );
    assert_eq!(e.app().approvals.count(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_request_queued_while_the_mode_is_on_is_answered_at_once() {
    // the gate answers such a request before it is queued; the queue checks again after it is queued, so that a
    // request that raced with the switch is never left waiting
    use daemon::approvals::{Answer, AskRequest};
    let (e, w, _c) = setup(Opts::default()).await;
    enable(&w, "").await;
    let req = |host_mismatch: bool| AskRequest {
        client: "agent-x".into(),
        agent: Some("test-agent".into()),
        item: "with-item-key".into(),
        fields: vec!["password".into()],
        host: String::new(),
        action: "exec".into(),
        scope: "exec".into(),
        details: daemon::proto::WireDetails::default(),
        host_mismatch,
        record_hosts: Vec::new(),
    };
    let a = e.app().approvals.ask(req(false)).await;
    assert_eq!(a, Answer::Allow(engine::Decision::AllowOnce));
    let a = e.app().approvals.ask(req(true)).await;
    assert_eq!(
        a,
        Answer::Deny,
        "a host the record does not list is not allowed unattended"
    );
    assert_eq!(e.app().approvals.count(), 0);
    assert_eq!(
        e.notifier.count(),
        0,
        "nobody is told about a question that is not asked"
    );
    assert_eq!(auto_events(&e).len(), 1);
}

// ---------------------------------------------------------------- what it keeps

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_locked_vault_a_missing_item_and_an_ambiguous_one_are_still_refused() {
    let (e, w, c) = setup(Opts::default()).await;
    enable(&w, "").await;
    let r = resolve(&c, params("no-such-item", 1, "exec", "", "")).await;
    assert!(
        matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "not_found"),
        "{:?}",
        r.err()
    );
    let r = resolve(
        &c,
        json!({"client": "agent-x", "item": "with-item-key", "field": "no-such-field", "call_id": 2, "action": "exec"}),
    )
    .await;
    assert!(
        matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "not_found"),
        "{:?}",
        r.err()
    );
    assert!(
        auto_events(&e).is_empty(),
        "a refused call is not auto-allowed"
    );

    // the vault is locked: refused, and the mode stays on for when it is unlocked again
    let (st, v, _) = w.req("POST", "/api/lock", Some(json!({}))).await;
    assert_eq!(st, 200, "{v}");
    let r = resolve(&c, params("with-item-key", 3, "exec", "", "")).await;
    assert!(
        matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "locked"),
        "{:?}",
        r.err()
    );
    assert_eq!(e.app().settings.get().approval_mode.as_str(), "allow_all");
    assert!(auto_events(&e).is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_host_binding_stays_a_hard_check_with_the_binding_on_and_off() {
    let (e, w, c) = setup(Opts::default()).await;
    enable(&w, "").await;
    // the host of the record: released, no question
    let r = resolve(
        &c,
        params("test-item", 1, "http_request", "app.example.test:8443", ""),
    )
    .await
    .unwrap();
    assert_eq!(r.note, "uri_match");
    // another host: refused outright, and nobody is asked
    let refused = |r: Result<ResolveResult, CallError>| {
        assert!(
            matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "host_denied"),
            "{:?}",
            r.err()
        );
    };
    refused(
        resolve(
            &c,
            params("test-item", 2, "http_request", "evil.example.test", ""),
        )
        .await,
    );
    // the binding switched off (a person did it): the mode does not turn the check into nothing
    let (st, v, _) = w
        .req("PUT", "/api/settings", Some(json!({"bind_host": false})))
        .await;
    assert_eq!(st, 200, "{v}");
    refused(
        resolve(
            &c,
            params("test-item", 3, "http_request", "evil.example.test", ""),
        )
        .await,
    );
    refused(
        resolve(
            &c,
            params("test-item", 4, "http_request", "app.example.test:9999", ""),
        )
        .await,
    );
    // the engine's own question is refused for such a host as well
    let r = c
        .call::<Value>(
            "approve",
            json!({"client": "agent-x", "item": "test-item", "fields": ["password"], "action": "http_request",
                   "host": "evil.example.test", "scope": "http:evil.example.test", "host_mismatch": true}),
        )
        .await;
    assert!(
        matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "host_denied"),
        "{r:?}"
    );
    assert_eq!(e.app().approvals.count(), 0);
    // the refusals are in the journal; none of them is marked as allowed
    let denied: Vec<_> = journal(&e)
        .into_iter()
        .filter(|v| v["tool"] == "approval" && v["status"] == "denied")
        .collect();
    assert!(denied.len() >= 3, "{denied:?}");
    assert!(
        auto_events(&e)
            .iter()
            .all(|v| v["host"] != "evil.example.test"),
        "a refused host is never marked as allowed"
    );
    // an item without addresses has nothing to bind to: it is released (the documented limit of the mode)
    let r = resolve(
        &c,
        params(
            "with-item-key",
            5,
            "http_request",
            "anywhere.example.test",
            "",
        ),
    )
    .await
    .unwrap();
    assert_eq!(r.note, "allowed_auto");
}

// ---------------------------------------------------------------- the end of the mode

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_timed_mode_ends_by_itself_and_questions_come_back() {
    let (e, w, c) = setup(Opts::default()).await;
    let v = enable(&w, "1h").await;
    assert_eq!(v["approval"]["mode"], "allow_all");
    let until = v["approval"]["until"].as_str().unwrap().to_string();
    assert_eq!(v["settings"]["allow_all_until"], json!(until));
    assert_eq!(w.status().await["approval"]["until"], json!(until));
    let r = resolve(&c, params("with-item-key", 1, "exec", "", ""))
        .await
        .unwrap();
    assert_eq!(r.note, "allowed_auto");

    e.clock.advance(Duration::from_secs(3_599));
    let r = resolve(&c, params("with-item-key", 2, "exec", "", ""))
        .await
        .unwrap();
    assert_eq!(r.note, "allowed_auto", "one second before the end");

    e.clock.advance(Duration::from_secs(2));
    // the very next call finds the mode over: it asks
    let t = ask(&c, params("with-item-key", 3, "exec", "", ""));
    let p = wait_pending(&w, 1).await;
    decide(&w, p[0]["id"].as_str().unwrap(), "deny").await;
    assert!(t.await.unwrap().is_err());
    let s = w.status().await;
    assert_eq!(s["approval"], json!({"mode": "ask", "until": null}));
    let (_, st, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(st["settings"]["approval_mode"], "ask");
    assert_eq!(st["settings"]["allow_all_until"], Value::Null);
    assert!(
        journal(&e)
            .iter()
            .any(|v| v["tool"] == "settings" && v["note"] == "approval_mode=ask (expired)"),
        "the end is journalled"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_mode_and_its_end_survive_a_restart_and_the_end_still_counts() {
    let (mut e, w, c) = setup(Opts::default()).await;
    enable(&w, "24h").await;
    e.restart().await;
    let w = e.web_login().await;
    let s = w.status().await;
    assert_eq!(s["approval"]["mode"], "allow_all", "{s}");
    assert!(s["tamper_notice"].is_null(), "an honest restart is quiet");
    let r = resolve(&c, params("with-item-key", 1, "exec", "", ""))
        .await
        .unwrap();
    assert_eq!(r.note, "allowed_auto");
    // the day passes while the daemon is off
    e.stop().await;
    e.clock.advance(Duration::from_secs(86_401));
    e.start().await;
    let w = e.web_login().await;
    assert_eq!(
        w.status().await["approval"],
        json!({"mode": "ask", "until": null})
    );
    let t = ask(&c, params("with-item-key", 2, "exec", "", ""));
    let p = wait_pending(&w, 1).await;
    decide(&w, p[0]["id"].as_str().unwrap(), "deny").await;
    assert!(t.await.unwrap().is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn requests_that_wait_when_the_mode_comes_on_are_answered_and_marked() {
    let (e, w, c) = setup(Opts::default()).await;
    // two requests wait for a person; one of them is for a host the record does not list (binding off)
    let (st, v, _) = w
        .req("PUT", "/api/settings", Some(json!({"bind_host": false})))
        .await;
    assert_eq!(st, 200, "{v}");
    let t1 = ask(&c, params("with-item-key", 1, "exec", "", ""));
    let t2 = ask(
        &c,
        params("test-item", 2, "http_request", "evil.example.test", ""),
    );
    wait_pending(&w, 2).await;
    enable(&w, "").await;
    // the ordinary request is allowed, the one for the foreign host is refused
    let r1 = t1.await.unwrap().unwrap();
    assert_eq!(value(&r1), PW_NO_URI.as_bytes());
    assert!(
        t2.await.unwrap().is_err(),
        "a foreign host is never allowed unattended"
    );
    assert_eq!(e.app().approvals.count(), 0);
    let ev: Vec<_> = journal(&e)
        .into_iter()
        .filter(|v| v["tool"] == "approval" && v["auto"] == true)
        .collect();
    assert_eq!(ev.len(), 2, "{ev:?}");
    assert!(
        ev.iter()
            .any(|v| v["decision"] == "allowed_auto" && v["action"] == "exec"),
        "{ev:?}"
    );
    assert!(
        ev.iter()
            .any(|v| v["decision"] == "deny" && v["host"] == "evil.example.test"),
        "{ev:?}"
    );
}

// ---------------------------------------------------------------- who may switch it on

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_window_that_an_agent_opened_cannot_switch_it_on_and_the_system_has_to_ask_the_person_in_any_window()
 {
    let e = Env::new(Opts::default()).await;
    let user = e.web_login().await;
    let mut agent = e.web();
    agent
        .login_url(
            &e.app()
                .window
                .login_url_for("status", Some("claude-code"), "dev")
                .unwrap(),
        )
        .await;
    let body = json!({"approval_mode": "allow_all", "allow_all_for": "forever"});
    let off = || async {
        let (_, s, _) = user.req_raw("GET", "/api/settings", None).await;
        s["settings"]["approval_mode"].clone()
    };
    // there is no call that hands out a code any more
    let (st, v, _) = agent
        .req_raw("POST", "/api/settings/confirm", Some(json!({})))
        .await;
    assert_eq!(st, 404, "{v}");
    // the agent's window is refused (a hint), and nothing in the body stands in for the person
    for extra in [
        json!({}),
        json!({"confirm_code": "123456"}),
        json!({"verify": {"id": "x", "code": "123456"}}),
    ] {
        let mut b = body.clone();
        for (k, v) in extra.as_object().unwrap() {
            b[k] = v.clone();
        }
        let (st, v, _) = agent.req_raw("PUT", "/api/settings", Some(b)).await;
        assert_eq!(
            (st, v["error"]["code"].as_str()),
            (403, Some("session_opened_by_agent")),
            "{v}"
        );
    }
    assert_eq!(off().await, json!("ask"));
    assert!(
        e.verifier.prompts().is_empty(),
        "the person was not even asked"
    );
    // the user's own window, the system says no: nothing changes
    e.verifier.set_outcome(Outcome::Denied);
    let (st, v, _) = user
        .req_raw("PUT", "/api/settings", Some(body.clone()))
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (403, Some("verification_denied")),
        "{v}"
    );
    assert_eq!(off().await, json!("ask"));
    // a window that nobody recognised as an agent's gets nothing from a body that carries a made-up proof either
    let mut b = body.clone();
    b["verify"] = json!({"id": "made-up", "code": "000000"});
    let (st, v, _) = user.req_raw("PUT", "/api/settings", Some(b)).await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (409, Some("verification_expired")),
        "{v}"
    );
    assert_eq!(off().await, json!("ask"));
    // the system says yes: the change
    e.verifier.set_outcome(Outcome::Granted);
    let (st, v, _) = user.req("PUT", "/api/settings", Some(body)).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(off().await, json!("allow_all"));
    assert!(
        e.verifier
            .prompts()
            .last()
            .unwrap()
            .contains("unattended mode")
    );
    // an agent's window may switch it off, as it may switch on any protection
    let (st, v, _) = agent
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"approval_mode": "ask"})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(off().await, json!("ask"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_longer_end_needs_the_system_to_ask_again_and_a_shorter_one_does_not() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    // the age of the window does not matter: the person is asked, whatever the session says
    e.clock.advance(Duration::from_secs(11 * 60));
    enable(&w, "7d").await;
    let asked = || e.verifier.prompts().len();
    assert_eq!(asked(), 1);
    // shortening needs nothing
    let (st, v, _) = w
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"approval_mode": "allow_all", "allow_all_for": "1h"})),
        )
        .await;
    assert_eq!(st, 200, "shorter: {v}");
    assert_eq!(asked(), 1);
    // lengthening it, or removing the end, is a new question
    for (how_long, what) in [("24h", "longer"), ("forever", "no end at all")] {
        e.verifier.set_outcome(Outcome::Denied);
        let b = json!({"approval_mode": "allow_all", "allow_all_for": how_long});
        let (st, v, _) = w.req_raw("PUT", "/api/settings", Some(b.clone())).await;
        assert_eq!(
            (st, v["error"]["code"].as_str()),
            (403, Some("verification_denied")),
            "{what}: {v}"
        );
        e.verifier.set_outcome(Outcome::Granted);
        let (st, v, _) = w.req_raw("PUT", "/api/settings", Some(b)).await;
        assert_eq!(st, 200, "{what}: {v}");
    }
    assert_eq!(asked(), 5);
    // other settings do not touch the mode or its end, and ask nothing
    let before = w.status().await["approval"].clone();
    let (st, _, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"idle_lock_minutes": 15})),
        )
        .await;
    assert_eq!(st, 200);
    assert_eq!(w.status().await["approval"], before);
    assert_eq!(asked(), 5);
    // wrong values are refused before the person is asked
    for (b, field) in [
        (json!({"approval_mode": "yes"}), "approval_mode"),
        (
            json!({"approval_mode": "allow_all", "allow_all_for": "2h"}),
            "allow_all_for",
        ),
    ] {
        let (st, v, _) = w.req("PUT", "/api/settings", Some(b)).await;
        assert_eq!(st, 400, "{v}");
        assert_eq!(v["error"]["field"], field);
    }
    assert_eq!(asked(), 5);
    // the end cannot be written on its own: a body that only names it changes nothing
    let (st, _, _) = w
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"allow_all_until": "2099-01-01T00:00:00Z"})),
        )
        .await;
    assert_eq!(st, 200);
    assert_ne!(
        e.app().settings.get().allow_all_until.as_deref(),
        Some("2099-01-01T00:00:00Z")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_terminal_needs_a_person_the_risk_read_the_system_asking_and_no_agent_among_the_parents()
 {
    let (e, c) = {
        let e = Env::new(Opts {
            skip_agent_check: false,
            ..Opts::default()
        })
        .await;
        let w = e.web_login().await;
        e.unlock(&w, 7).await;
        let c = e.client();
        (e, c)
    };
    let on = json!({"key": "approval_mode", "value": "allow_all", "for": "1h"});
    let is_ask = || e.app().settings.get().approval_mode.as_str() == "ask";
    let mut confirmed = on.clone();
    confirmed["confirm_risk"] = json!(true);
    // an agent among the parents: refused and journalled, nothing changes, the system is not asked
    e.app()
        .set_chain_override(Some(vec![proc("node.exe"), proc("claude.exe")]));
    let r = cli(&c, "cli_settings_set", on.clone()).await;
    assert_eq!(code_of(&r), "human_required", "{r:?}");
    let r = cli(&c, "cli_settings_set", confirmed.clone()).await;
    assert_eq!(
        code_of(&r),
        "human_required",
        "even with the risk confirmed: {r:?}"
    );
    assert!(is_ask());
    assert!(e.verifier.prompts().is_empty());
    assert!(
        journal(&e).iter().any(|v| v["tool"] == "cli"
            && v["status"] == "denied"
            && v["initiator"] == "claude-code"),
        "the attempt is journalled with the agent"
    );
    // no terminal (an agent's pipes): refused
    e.app().set_chain_override(Some(vec![proc("bash.exe")]));
    let r = c.call::<Value>("cli_settings_set", confirmed.clone()).await;
    assert_eq!(code_of(&r), "human_required", "{r:?}");
    assert!(is_ask());

    // a person at a terminal: the daemon names the risk first, and hands out no phrase
    let r = cli(&c, "cli_settings_set", on.clone()).await;
    assert_eq!(code_of(&r), "confirmation_required", "{r:?}");
    let d = data_of(&r);
    assert_eq!(d["kind"], "risk");
    assert_eq!(d["field"], "unattended");
    assert!(d["risk"].as_str().unwrap().contains("prompt injection"));
    assert!(d.get("phrase").is_none());
    assert!(is_ask());
    assert!(e.verifier.prompts().is_empty());
    // a wrong duration is refused before anything is asked
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "approval_mode", "value": "allow_all", "for": "3h", "confirm_risk": true}),
    )
    .await;
    assert_eq!(code_of(&r), "invalid_field");
    assert_eq!(data_of(&r)["field"], "for");
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "approval_mode", "value": "sometimes"}),
    )
    .await;
    assert_eq!(code_of(&r), "invalid_field");
    assert!(e.verifier.prompts().is_empty());
    // the risk is confirmed, the system asks, and says no
    e.verifier.set_outcome(Outcome::Denied);
    let r = cli(&c, "cli_settings_set", confirmed.clone()).await;
    assert_eq!(code_of(&r), "verification_denied", "{r:?}");
    assert!(is_ask());
    // and yes
    e.verifier.set_outcome(Outcome::Granted);
    let r = cli(&c, "cli_settings_set", confirmed.clone())
        .await
        .unwrap();
    assert_eq!(r["settings"]["approval_mode"], "allow_all");
    assert!(r["settings"]["allow_all_until"].is_string());
    assert_eq!(r["approval"]["mode"], "allow_all");
    assert!(
        journal(&e).iter().any(|v| v["tool"] == "settings"
            && v["initiator"] == "cli"
            && v["note"]
                .as_str()
                .is_some_and(|n| n.starts_with("approval_mode=allow_all until="))),
        "the switch is journalled"
    );
    // the status shows it
    let s = c.call::<Value>("cli_status", json!({})).await.unwrap();
    assert_eq!(s["approval"]["mode"], "allow_all");
    // turning it off needs nothing; an agent among the parents is still refused for the change
    e.app()
        .set_chain_override(Some(vec![proc("node.exe"), proc("claude.exe")]));
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "approval_mode", "value": "ask"}),
    )
    .await;
    assert_eq!(code_of(&r), "human_required");
    e.app().set_chain_override(Some(vec![proc("bash.exe")]));
    let asked = e.verifier.prompts().len();
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "approval_mode", "value": "ask"}),
    )
    .await
    .unwrap();
    assert_eq!(r["settings"]["approval_mode"], "ask");
    assert_eq!(r["settings"]["allow_all_until"], Value::Null);
    assert!(is_ask());
    assert_eq!(
        e.verifier.prompts().len(),
        asked,
        "turning it off asks nothing"
    );
    // lengthening a running mode asks for the confirmation again
    cli(&c, "cli_settings_set", confirmed).await.unwrap();
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "approval_mode", "value": "allow_all", "for": "7d"}),
    )
    .await;
    assert_eq!(code_of(&r), "confirmation_required");
    assert_eq!(data_of(&r)["kind"], "risk");
}

// ---------------------------------------------------------------- the files

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn removing_the_integrity_files_does_not_let_a_hand_edit_switch_it_on() {
    let (mut e, _w, _c) = setup(Opts::default()).await;
    e.stop().await;
    // without the checksum files a changed settings file looks like a first start; the mode is not believed then
    let mut v: Value = serde_json::from_slice(&std::fs::read(settings_path(&e)).unwrap()).unwrap();
    v["approval_mode"] = json!("allow_all");
    std::fs::write(settings_path(&e), serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    for f in ["integrity.key", "integrity.json"] {
        let p = e.data_dir().join(f);
        assert!(p.exists(), "{f}");
        std::fs::remove_file(p).unwrap();
    }
    e.start().await;
    let w = e.web_login().await;
    let s = w.status().await;
    assert_eq!(s["approval"], json!({"mode": "ask", "until": null}), "{s}");
    assert!(s["tamper_notice"].is_string(), "{s}");
    // a mode that a person switched on survives the first start after an upgrade only through the window
    e.unlock(&w, 7).await;
    enable(&w, "1h").await;
    e.restart().await;
    let w = e.web_login().await;
    assert_eq!(w.status().await["approval"]["mode"], "allow_all");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn settings_edited_by_hand_cannot_switch_it_on() {
    let (mut e, _w, c) = setup(Opts::default()).await;
    // a file edited while the daemon is off: the mode is off again after the start, and the window says so
    e.stop().await;
    let mut v: Value = serde_json::from_slice(&std::fs::read(settings_path(&e)).unwrap()).unwrap();
    v["approval_mode"] = json!("allow_all");
    std::fs::write(settings_path(&e), serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    e.start().await;
    let w2 = e.web_login().await;
    let s = w2.status().await;
    assert_eq!(s["approval"], json!({"mode": "ask", "until": null}), "{s}");
    // the reset also forgot the vault address: the person connects again
    e.unlock(&w2, 7).await;
    let notice = s["tamper_notice"].as_str().unwrap_or_default().to_string();
    assert!(notice.contains("changed outside the broker"), "{notice}");
    assert!(notice.contains("unattended mode off"), "{notice}");
    let (_, st, _) = w2.req("GET", "/api/settings", None).await;
    assert_eq!(st["settings"]["approval_mode"], "ask");
    let t = ask(&c, params("with-item-key", 1, "exec", "", ""));
    let p = wait_pending(&w2, 1).await;
    decide(&w2, p[0]["id"].as_str().unwrap(), "deny").await;
    assert!(t.await.unwrap().is_err(), "the agent is asked");

    // the same with a mode a person really switched on, and the end moved far out in the file
    enable(&w2, "1h").await;
    e.stop().await;
    let mut v: Value = serde_json::from_slice(&std::fs::read(settings_path(&e)).unwrap()).unwrap();
    assert_eq!(v["approval_mode"], "allow_all");
    v["allow_all_until"] = json!("2099-01-01T00:00:00Z");
    std::fs::write(settings_path(&e), serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    e.start().await;
    let w3 = e.web_login().await;
    let s = w3.status().await;
    assert_eq!(s["approval"], json!({"mode": "ask", "until": null}), "{s}");
    assert!(s["tamper_notice"].is_string());
    // an honest restart in between keeps a mode that a person switched on (checked above) and an edited file does not
    let integrity_event = journal(&e).into_iter().any(|v| v["tool"] == "integrity");
    assert!(integrity_event);
}
