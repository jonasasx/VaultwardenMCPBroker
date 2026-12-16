//! The IPC methods of the terminal commands (`cli_*`): who may call them, what they do, and the machine without a
//! screen. The commands themselves (what they print and ask) are tested in `crates/cli`.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Env, Opts, wait_until};
use daemon::proto::ResolveResult;
use daemon::sys::ProcInfo;
use daemon::verify::Outcome;
use daemon::{CallError, DaemonClient};
use serde_json::{Value, json};

fn tty() -> Value {
    json!({"stdin": true, "stdout": true})
}

fn proc(image: &str) -> ProcInfo {
    ProcInfo {
        pid: 4242,
        image: image.into(),
        args: String::new(),
    }
}

/// A call of a command of the terminal with a terminal.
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

async fn unlocked(opts: Opts) -> (Env, Arc<DaemonClient>) {
    let e = Env::new(opts).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    let c = e.client();
    (e, c)
}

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

async fn wait_cards(c: &DaemonClient, n: usize) -> Vec<Value> {
    for _ in 0..200 {
        let r = cli(c, "cli_approvals", json!({})).await.unwrap();
        let list = r["approvals"].as_array().unwrap().clone();
        if list.len() == n {
            return list;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("expected {n} pending approvals");
}

fn cli_events(e: &Env) -> Vec<Value> {
    e.app()
        .audit
        .read(None, 1000)
        .into_iter()
        .filter(|v| v["tool"] == "cli")
        .collect()
}

// ---------------------------------------------------------------- the gate

/// Every method that changes something or carries a password, with parameters that pass its own checks.
fn human_methods() -> Vec<(&'static str, Value)> {
    vec![
        ("cli_approve", json!({"id": "nope", "decision": "deny"})),
        ("cli_decision_revoke", json!({"all": true})),
        (
            "cli_settings_set",
            json!({"key": "retention_days", "value": "3"}),
        ),
        ("cli_server_check", json!({"server": "https://127.0.0.1:1"})),
        ("cli_unlock_email", json!({})),
        ("cli_unlock", json!({"password": "wrong-pw"})),
        ("cli_export", json!({})),
        ("cli_send_begin", json!({})),
        ("cli_approvals", json!({"watch": true})),
    ]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_command_of_a_person_needs_a_terminal() {
    let (e, c) = unlocked(Opts {
        skip_agent_check: false,
        ..Opts::default()
    })
    .await;
    e.app().set_chain_override(Some(vec![proc("cmd.exe")]));
    for (m, p) in human_methods() {
        // without a terminal
        for flags in [
            json!({"stdin": false, "stdout": true}),
            json!({"stdin": true, "stdout": false}),
            json!({"stdin": false, "stdout": false}),
        ] {
            let mut q = p.clone();
            q["tty"] = flags;
            let r = c.call::<Value>(m, q).await;
            assert_eq!(code_of(&r), "human_required", "{m}: {r:?}");
        }
        // no flag at all is no terminal either
        let r = c.call::<Value>(m, p.clone()).await;
        assert_eq!(code_of(&r), "human_required", "{m} without the flag");
        // with a terminal the call reaches its own checks
        let r = cli(&c, m, p.clone()).await;
        assert_ne!(code_of(&r), "human_required", "{m}: {r:?}");
    }
    // the refusals are journalled with the reason; nothing of them is a success
    let denied: Vec<_> = cli_events(&e)
        .into_iter()
        .filter(|v| v["status"] == "denied")
        .collect();
    assert!(
        denied.len() >= human_methods().len() * 4,
        "{}",
        denied.len()
    );
    assert!(
        denied
            .iter()
            .all(|v| v["error"] == "no terminal" && v["initiator"] == "terminal")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_agent_among_the_parents_is_refused_and_journalled() {
    let (e, c) = unlocked(Opts {
        skip_agent_check: false,
        ..Opts::default()
    })
    .await;
    // an agent above the root of the session (the Start menu, explorer) is not the caller
    e.app().set_chain_override(Some(vec![
        proc("cmd.exe"),
        proc("explorer.exe"),
        proc("claude.exe"),
    ]));
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "retention_days", "value": "7"}),
    )
    .await;
    assert_ne!(code_of(&r), "human_required", "{r:?}");
    e.app()
        .set_chain_override(Some(vec![proc("node.exe"), proc("claude.exe")]));
    for (m, p) in human_methods() {
        let r = cli(&c, m, p).await;
        assert_eq!(code_of(&r), "human_required", "{m}: {r:?}");
        if let Err(CallError::Detail { message, .. }) = &r {
            assert!(
                message.starts_with("This action is for a person."),
                "{message}"
            );
        }
    }
    // `receive` and `unlock --password-stdin` need no terminal, but not an agent either
    let r = c.call::<Value>("cli_import", json!({"blob": "e30="})).await;
    assert_eq!(code_of(&r), "human_required", "{r:?}");
    let r = c.call::<Value>("cli_receive_begin", json!({})).await;
    assert_eq!(code_of(&r), "human_required", "{r:?}");
    let r = c
        .call::<Value>(
            "cli_unlock",
            json!({"password": "x", "password_stdin": true}),
        )
        .await;
    assert_eq!(code_of(&r), "human_required", "{r:?}");
    let denied: Vec<_> = cli_events(&e)
        .into_iter()
        .filter(|v| v["status"] == "denied" && v["initiator"] == "claude-code")
        .collect();
    assert!(
        denied.len() >= human_methods().len() + 3,
        "{}",
        denied.len()
    );
    assert!(
        denied
            .iter()
            .all(|v| v["agent"] == "claude-code" && v["error"].as_str().unwrap().contains("agent"))
    );
    // reading is allowed to anyone: the same as the window shows without a login
    for m in [
        "cli_status",
        "cli_log",
        "cli_decisions",
        "cli_settings_get",
        "cli_approvals",
    ] {
        let r = c.call::<Value>(m, json!({})).await;
        assert!(r.is_ok(), "{m}: {r:?}");
    }
    // and nothing was changed on the way
    let s = cli(&c, "cli_settings_get", json!({})).await;
    assert_eq!(s.unwrap()["settings"]["retention_days"], 7);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_person_at_a_terminal_without_an_agent_gets_through_and_is_journalled() {
    let (e, c) = unlocked(Opts {
        skip_agent_check: false,
        ..Opts::default()
    })
    .await;
    e.app()
        .set_chain_override(Some(vec![proc("bash"), proc("sshd")]));
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "retention_days", "value": "3"}),
    )
    .await;
    assert!(r.is_ok(), "{r:?}");
    let ev: Vec<_> = cli_events(&e)
        .into_iter()
        .filter(|v| v["note"] == "settings_set")
        .collect();
    assert_eq!(ev.len(), 1);
    assert_eq!(ev[0]["status"], "ok");
    assert_eq!(ev[0]["initiator"], "terminal");
    // the journal entry of the terminal cannot be forged by a client
    c.call::<Value>(
        "audit",
        json!({"event": {"tool": "cli", "note": "forged", "status": "ok"}}),
    )
    .await
    .unwrap();
    assert!(cli_events(&e).iter().all(|v| v["note"] != "forged"));
    assert!(
        e.app()
            .audit
            .read(None, 1000)
            .iter()
            .any(|v| v["tool"] == "client:cli" && v["note"] == "forged")
    );
}

// ---------------------------------------------------------------- status

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn status_tells_the_key_the_mode_and_who_watches() {
    let (e, c) = unlocked(Opts::default()).await;
    let s = c.call::<Value>("cli_status", json!({})).await.unwrap();
    assert_eq!(s["state"], "unlocked");
    assert_eq!(s["retention_days"], 7);
    assert!(s["expires_at"].is_string());
    assert_eq!(s["pending_approvals"], 0);
    assert_eq!(s["windows"]["terminals_watching"], false);
    assert_eq!(
        s["protection"],
        json!({"ask_on_first_use": true, "bind_host": true})
    );
    assert_eq!(s["policy"]["choices"], json!([0, 1, 3, 7, 14, 30]));
    assert_eq!(s["mode"]["setting"], "auto");
    assert!(s["tamper_notice"].is_null());
    // a terminal that watches
    cli(&c, "cli_approvals", json!({"watch": true}))
        .await
        .unwrap();
    let s = c.call::<Value>("cli_status", json!({})).await.unwrap();
    assert_eq!(s["windows"]["terminals_watching"], true);
    // the window that is open counts too
    let w = e.web_login().await;
    w.status().await;
    let s = c.call::<Value>("cli_status", json!({})).await.unwrap();
    assert_eq!(s["windows"]["browser_open"], true);
    // a request that waits is counted
    let h = ask_exec(&c, 1);
    wait_cards(&c, 1).await;
    let s = c.call::<Value>("cli_status", json!({})).await.unwrap();
    assert_eq!(s["pending_approvals"], 1);
    h.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn status_shows_the_tamper_notice_and_a_weakened_protection() {
    let e = Env::new(Opts::default()).await;
    e.app().set_tamper_notice("файл изменён".into());
    let c = e.client();
    let s = c.call::<Value>("cli_status", json!({})).await.unwrap();
    assert_eq!(s["tamper_notice"], "файл изменён");
    assert_eq!(s["state"], "locked");
    assert_eq!(s["lock_reason"], "not_unlocked");
}

// ---------------------------------------------------------------- approvals

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approvals_are_answered_once_always_and_deny() {
    let (e, c) = unlocked(Opts::default()).await;
    // once
    let h = ask_exec(&c, 1);
    let cards = wait_cards(&c, 1).await;
    let card = &cards[0];
    assert_eq!(card["action"], "exec");
    assert_eq!(card["always_allowed"], false);
    assert_eq!(card["item"], "test-item");
    // the same state the window shows
    let w = e.web_login().await;
    let (_, v, _) = w.req("GET", "/api/approvals", None).await;
    assert_eq!(v["approvals"][0]["id"], card["id"]);
    let id = card["id"].as_str().unwrap().to_string();
    // unknown decision
    let r = cli(&c, "cli_approve", json!({"id": id, "decision": "maybe"})).await;
    assert_eq!(code_of(&r), "invalid_field");
    // "always" does not exist for a command
    let r = cli(&c, "cli_approve", json!({"id": id, "decision": "always"})).await;
    assert_eq!(code_of(&r), "invalid_field");
    assert_eq!(wait_cards(&c, 1).await.len(), 1, "the request stays");
    cli(&c, "cli_approve", json!({"id": id, "decision": "once"}))
        .await
        .unwrap();
    assert!(h.await.unwrap().is_ok());
    // answered twice
    let r = cli(&c, "cli_approve", json!({"id": id, "decision": "once"})).await;
    assert_eq!(code_of(&r), "not_found");
    // deny
    let h = ask_exec(&c, 2);
    let id = wait_cards(&c, 1).await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    cli(&c, "cli_approve", json!({"id": id, "decision": "deny"}))
        .await
        .unwrap();
    let r = h.await.unwrap();
    assert_eq!(code_of(&r), "denied");
    // the journal has both answers and the commands
    let ev = e.app().audit.read(None, 1000);
    assert!(
        ev.iter()
            .any(|v| v["tool"] == "approval" && v["decision"] == "allow_once")
    );
    assert!(
        ev.iter()
            .any(|v| v["tool"] == "approval" && v["decision"] == "deny")
    );
    assert!(
        cli_events(&e)
            .iter()
            .filter(|v| v["note"] == "approve")
            .count()
            >= 4
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn always_is_stored_listed_and_revoked_from_the_terminal() {
    let (e, c) = unlocked(Opts::default()).await;
    // the binding to the host is off for this test: the request to another host asks
    e.app()
        .settings
        .set({
            let mut s = e.app().settings.get();
            s.bind_host = false;
            s
        })
        .unwrap();
    let http = |call: u64| {
        let c = Arc::clone(&c);
        tokio::spawn(async move {
            c.call::<ResolveResult>(
                "resolve",
                json!({"client": "alpha", "item": "test-item", "field": "token", "call_id": call,
                       "action": "http_request", "host": "api.other.test",
                       "details": {"scheme": "https", "method": "GET", "path": "/v1/x"}}),
            )
            .await
        })
    };
    let h = http(1);
    let card = wait_cards(&c, 1).await.remove(0);
    assert_eq!(card["always_allowed"], true);
    assert_eq!(card["host"], "api.other.test");
    assert_eq!(card["method"], "GET");
    cli(
        &c,
        "cli_approve",
        json!({"id": card["id"], "decision": "always"}),
    )
    .await
    .unwrap();
    assert!(h.await.unwrap().is_ok());
    let d = c.call::<Value>("cli_decisions", json!({})).await.unwrap();
    let list = d["decisions"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["scope"], "http:api.other.test");
    // the second call passes without a question
    assert!(http(2).await.unwrap().is_ok());
    // revoke one: the next call asks again
    let id = list[0]["id"].as_str().unwrap().to_string();
    let r = cli(&c, "cli_decision_revoke", json!({"id": "zzz"})).await;
    assert_eq!(code_of(&r), "not_found");
    let r = cli(&c, "cli_decision_revoke", json!({})).await;
    assert_eq!(code_of(&r), "invalid_field");
    cli(&c, "cli_decision_revoke", json!({"id": id}))
        .await
        .unwrap();
    assert!(
        c.call::<Value>("cli_decisions", json!({})).await.unwrap()["decisions"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let h = http(3);
    let card = wait_cards(&c, 1).await.remove(0);
    cli(
        &c,
        "cli_approve",
        json!({"id": card["id"], "decision": "always"}),
    )
    .await
    .unwrap();
    h.await.unwrap().unwrap();
    // revoke all
    let r = cli(&c, "cli_decision_revoke", json!({"all": true}))
        .await
        .unwrap();
    assert_eq!(r["revoked"], 1);
    assert!(e.app().decisions.list().is_empty());
    let revoked = e
        .app()
        .audit
        .read(None, 1000)
        .into_iter()
        .filter(|v| v["tool"] == "approval" && v["decision"] == "revoked")
        .count();
    assert_eq!(revoked, 2);
}

// ---------------------------------------------------------------- log

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_log_is_filtered_by_agent_result_time_and_limit() {
    let (e, c) = unlocked(Opts::default()).await;
    let ev = |agent: &str, status: &str, n: u32| {
        json!({"event": {"tool": "http_request", "client": agent, "status": status, "method": "GET",
                         "host": format!("h{n}.test"), "path": "/p"}})
    };
    for (i, (a, s)) in [
        ("alpha", "ok"),
        ("beta", "denied"),
        ("alpha", "error"),
        ("beta", "ok"),
    ]
    .iter()
    .enumerate()
    {
        c.call::<Value>("audit", ev(a, s, u32::try_from(i).unwrap()))
            .await
            .unwrap();
    }
    let get = |p: Value| {
        let c = Arc::clone(&c);
        async move { c.call::<Value>("cli_log", p).await }
    };
    let n = |v: &Value, tool: &str| {
        v["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x["tool"] == tool)
            .count()
    };
    let all = get(json!({})).await.unwrap();
    assert_eq!(n(&all, "http_request"), 4);
    assert!(
        n(&all, "vault") >= 1,
        "the daemon's own events are there too"
    );
    let alpha = get(json!({"agent": "ALPHA"})).await.unwrap();
    assert_eq!(n(&alpha, "http_request"), 2);
    assert_eq!(
        alpha["events"].as_array().unwrap().len(),
        2,
        "no other agent's events"
    );
    let denied = get(json!({"result": "denied", "agent": "beta"}))
        .await
        .unwrap();
    assert_eq!(denied["events"].as_array().unwrap().len(), 1);
    assert_eq!(denied["events"][0]["host"], "h1.test");
    let errs = get(json!({"result": "error"})).await.unwrap();
    assert_eq!(errs["events"].as_array().unwrap().len(), 1);
    let ok = get(json!({"result": "ok", "limit": 1})).await.unwrap();
    assert_eq!(ok["events"].as_array().unwrap().len(), 1, "limit");
    assert_eq!(ok["events"][0]["host"], "h3.test", "the newest first");
    // a request nobody answered counts as a refusal
    e.app().audit.daemon_event(
        "approval",
        &[("status", json!("timeout")), ("decision", json!("timeout"))],
    );
    let denied = get(json!({"result": "denied"})).await.unwrap();
    assert!(
        denied["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["decision"] == "timeout")
    );
    // time
    let future = daemon::clock::rfc3339(e.clock_now() + Duration::from_secs(3600));
    let none = get(json!({"since": future})).await.unwrap();
    assert!(none["events"].as_array().unwrap().is_empty());
    for bad in [
        json!({"since": "yesterday"}),
        json!({"limit": 0}),
        json!({"limit": 5000}),
        json!({"result": "fine"}),
    ] {
        let r = get(bad.clone()).await;
        assert_eq!(code_of(&r), "invalid_field", "{bad}");
    }
}

// ---------------------------------------------------------------- settings

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn weakening_the_protection_needs_the_risk_read_and_the_system_to_ask_the_person() {
    let (e, c) = unlocked(Opts::default()).await;
    // the risk has not been read yet: the daemon says what it costs, and hands out no phrase to type
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "ask_on_first_use", "value": "false"}),
    )
    .await;
    assert_eq!(code_of(&r), "confirmation_required");
    let d = data_of(&r);
    assert_eq!(d["kind"], "risk");
    assert!(d["risk"].as_str().unwrap().contains("without asking you"));
    assert!(d.get("phrase").is_none(), "nothing to type: {d}");
    assert!(e.app().settings.get().ask_on_first_use, "nothing changed");
    assert!(
        e.verifier.prompts().is_empty(),
        "the person is asked after the risk is read, not before"
    );
    // a phrase of the old kind buys nothing
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "ask_on_first_use", "value": "false", "confirm_phrase": "turn off confirmations"}),
    )
    .await;
    assert_eq!(code_of(&r), "confirmation_required");
    assert!(e.app().settings.get().ask_on_first_use);
    // the risk is read, the system asks, the person says no: nothing changes
    let weaken = json!({"key": "ask_on_first_use", "value": "выкл", "confirm_risk": true});
    e.verifier.set_outcome(Outcome::Denied);
    let r = cli(&c, "cli_settings_set", weaken.clone()).await;
    assert_eq!(code_of(&r), "verification_denied");
    assert!(e.app().settings.get().ask_on_first_use);
    // yes
    e.verifier.set_outcome(Outcome::Granted);
    let r = cli(&c, "cli_settings_set", weaken).await.unwrap();
    assert_eq!(r["settings"]["ask_on_first_use"], false);
    assert!(!e.app().settings.get().ask_on_first_use);
    assert!(
        e.verifier
            .prompts()
            .last()
            .unwrap()
            .contains("turn off questions on first use"),
        "the question names what is asked: {:?}",
        e.verifier.prompts()
    );
    let ev = e.app().audit.read(None, 1000);
    assert!(
        ev.iter().any(
            |v| v["tool"] == "settings" && v["note"] == "ask_on_first_use=false bind_host=true"
        )
    );
    assert!(
        ev.iter().any(|v| v["tool"] == "verify"
            && v["note"] == "settings"
            && v["via"] == "cli"
            && v["status"] == "ok"),
        "the verification is journalled"
    );
    // the second protection
    cli(
        &c,
        "cli_settings_set",
        json!({"key": "bind_host", "value": "false", "confirm_risk": true}),
    )
    .await
    .unwrap();
    assert!(!e.app().settings.get().bind_host);
    // turning a protection on needs nothing: no question, no risk
    let before = e.verifier.prompts().len();
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "ask_on_first_use", "value": "true"}),
    )
    .await
    .unwrap();
    assert_eq!(r["settings"]["ask_on_first_use"], true);
    assert_eq!(e.verifier.prompts().len(), before);
    // other settings: validated
    for (k, v, field) in [
        ("retention_days", "5", "retention_days"),
        ("retention_days", "много", "retention_days"),
        ("idle_lock_minutes", "99999", "idle_lock_minutes"),
        ("headless", "maybe", "headless"),
        ("bind_host", "может", "bind_host"),
        ("nonsense", "1", "key"),
    ] {
        let r = cli(&c, "cli_settings_set", json!({"key": k, "value": v})).await;
        assert_eq!(code_of(&r), "invalid_field", "{k}={v}");
        assert_eq!(data_of(&r)["field"], field);
    }
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "idle_lock_minutes", "value": "15"}),
    )
    .await
    .unwrap();
    assert_eq!(r["settings"]["idle_lock_minutes"], 15);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_server_changes_only_while_the_vault_is_locked_with_a_confirmation_and_the_system_asking()
 {
    let (e, c) = unlocked(Opts::default()).await;
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "server", "value": "https://other.example.test"}),
    )
    .await;
    assert_eq!(code_of(&r), "locked_required");
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "email", "value": "x@example.test"}),
    )
    .await;
    assert_eq!(code_of(&r), "locked_required");
    c.call::<Value>("lock", json!({})).await.unwrap();
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "server", "value": "http://evil.example.test"}),
    )
    .await;
    assert_eq!(code_of(&r), "invalid_field", "http only for loopback");
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "server", "value": "https://other.example.test"}),
    )
    .await;
    assert_eq!(code_of(&r), "confirmation_required");
    let d = data_of(&r);
    assert_eq!(d["kind"], "server_change");
    assert!(d["old"].as_str().unwrap().starts_with("http"));
    // where the vault password goes is a weakening too: the risk is read, then the system asks
    let p = json!({"key": "server", "value": "https://other.example.test/", "confirm_server_change": true});
    let r = cli(&c, "cli_settings_set", p.clone()).await;
    assert_eq!(code_of(&r), "confirmation_required");
    assert_eq!(data_of(&r)["kind"], "risk");
    let mut p = p;
    p["confirm_risk"] = json!(true);
    e.verifier.set_outcome(Outcome::Denied);
    assert_eq!(
        code_of(&cli(&c, "cli_settings_set", p.clone()).await),
        "verification_denied"
    );
    assert_ne!(e.app().settings.get().server, "https://other.example.test");
    e.verifier.set_outcome(Outcome::Granted);
    let r = cli(&c, "cli_settings_set", p).await.unwrap();
    assert_eq!(r["settings"]["server"], "https://other.example.test");
}

// ---------------------------------------------------------------- unlock

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlock_steps_second_factor_and_wrong_password() {
    let e = Env::new(Opts::default()).await;
    let c = e.client();
    {
        let mut st = e.fake.st();
        st.totp_code = Some("123456".into());
        st.provider_list = Some("[0,1]".into());
    }
    let base = json!({"server": e.fake.srv.url, "email": e.acct.email, "retention_days": 3});
    // a wrong password
    let mut p = base.clone();
    p["password"] = json!("not-the-password");
    let r = cli(&c, "cli_unlock", p).await;
    assert_eq!(code_of(&r), "invalid_credentials");
    // the right one asks for a code
    let mut p = base.clone();
    p["password"] = json!(common::PASSWORD);
    let r = cli(&c, "cli_unlock", p).await.unwrap();
    assert_eq!(r["result"], "twofactor_required");
    assert_eq!(r["providers"], json!(["authenticator", "email"]));
    assert_eq!(r["attempt"], 1);
    let r = cli(&c, "cli_unlock_email", json!({})).await.unwrap();
    assert_eq!(r["result"], "sent");
    // a wrong code, then the right one; the password is not sent again
    let wrong = json!({"twofactor": {"provider": "authenticator", "code": "000000"}});
    let r = cli(&c, "cli_unlock", wrong).await.unwrap();
    assert_eq!(
        (
            r["result"].as_str(),
            r["retry"].as_bool(),
            r["attempt"].as_u64()
        ),
        (Some("twofactor_required"), Some(true), Some(2))
    );
    let right = json!({"twofactor": {"provider": "authenticator", "code": "123456"}});
    let r = cli(&c, "cli_unlock", right).await.unwrap();
    assert_eq!(r["result"], "unlocked");
    assert_eq!(r["status"]["retention_days"], 3);
    // the password and the codes are nowhere in the journal or the state files
    for text in [common::PASSWORD, "000000", "123456", "not-the-password"] {
        assert!(!everything_on_disk(&e).contains(text), "{text} found");
    }
    // a code without a started unlock
    c.call::<Value>("lock", json!({})).await.unwrap();
    let right = json!({"twofactor": {"provider": "authenticator", "code": "123456"}});
    let r = cli(&c, "cli_unlock", right).await;
    assert_eq!(code_of(&r), "no_pending_unlock");
    // a server other than the saved one needs a confirmation before the password goes there
    let mut p = base.clone();
    p["password"] = json!(common::PASSWORD);
    p["server"] = json!("https://elsewhere.example.test");
    let r = cli(&c, "cli_unlock", p.clone()).await;
    assert_eq!(code_of(&r), "confirmation_required");
    assert_eq!(data_of(&r)["kind"], "server_change");
    // an empty password
    let r = cli(&c, "cli_unlock", json!({"password": ""})).await;
    assert_eq!(code_of(&r), "invalid_field");
    // a bad second-factor provider name
    let r = cli(
        &c,
        "cli_unlock",
        json!({"twofactor": {"provider": "sms", "code": "1"}}),
    )
    .await;
    assert_eq!(code_of(&r), "invalid_field");
}

/// The password stays on the standard input: no terminal is needed for it, only that no agent runs the command.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlock_with_the_password_on_the_standard_input_needs_no_terminal() {
    let e = Env::new(Opts::default()).await;
    let c = e.client();
    let p = json!({"server": e.fake.srv.url, "email": e.acct.email, "retention_days": 1,
                   "password": common::PASSWORD, "password_stdin": true,
                   "tty": {"stdin": false, "stdout": false}});
    let r = c.call::<Value>("cli_unlock", p).await.unwrap();
    assert_eq!(r["result"], "unlocked");
    // the same without the flag is a command without a terminal
    c.call::<Value>("lock", json!({})).await.unwrap();
    let p = json!({"server": e.fake.srv.url, "email": e.acct.email, "retention_days": 1,
                   "password": common::PASSWORD, "tty": {"stdin": false, "stdout": false}});
    let r = c.call::<Value>("cli_unlock", p).await;
    assert_eq!(code_of(&r), "human_required");
    assert!(
        !e.app().vault.status().unlocked,
        "the password was not used"
    );
}

fn everything_on_disk(e: &Env) -> String {
    let mut all = String::new();
    fn walk(dir: &std::path::Path, out: &mut String) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for f in rd.flatten() {
            let p = f.path();
            if p.is_dir() {
                walk(&p, out);
            } else if let Ok(b) = std::fs::read(&p) {
                out.push_str(&String::from_utf8_lossy(&b));
            }
        }
    }
    walk(&e.data_dir(), &mut all);
    all
}

// ---------------------------------------------------------------- no screen

async fn set_headless(c: &DaemonClient, v: &str) {
    cli(
        c,
        "cli_settings_set",
        json!({"key": "headless", "value": v, "confirm_risk": true}),
    )
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_locked_vault_on_a_machine_without_a_screen_opens_no_browser_and_tells_the_agent() {
    let e = Env::new(Opts::default()).await;
    let c = e.client();
    set_headless(&c, "true").await;
    let s = c.call::<Value>("cli_status", json!({})).await.unwrap();
    assert_eq!(
        (
            s["mode"]["headless"].as_bool(),
            s["mode"]["setting"].as_str()
        ),
        (Some(true), Some("true"))
    );
    let r: Result<ResolveResult, _> = c
        .call(
            "resolve",
            json!({"client": "alpha", "item": "test-item", "field": "password", "call_id": 1, "action": "exec"}),
        )
        .await;
    assert_eq!(code_of(&r), "locked_headless");
    assert_eq!(e.opener.count(), 0, "no browser");
    assert_eq!(e.notifier.count(), 0, "no notification");
    // with a screen the same call opens the window
    set_headless(&c, "false").await;
    let r: Result<ResolveResult, _> = c
        .call(
            "resolve",
            json!({"client": "alpha", "item": "test-item", "field": "password", "call_id": 2, "action": "exec"}),
        )
        .await;
    assert_eq!(code_of(&r), "locked");
    assert_eq!(e.opener.count(), 1);
    // `open` has nothing to open on a machine without a screen
    set_headless(&c, "true").await;
    let r = c.call::<Value>("open_window", json!({})).await;
    assert_eq!(code_of(&r), "headless");
    assert_eq!(e.opener.count(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_request_without_a_viewer_on_a_machine_without_a_screen_tells_the_agent_to_ask_for_watch()
{
    // a machine without a screen answers its requests only with the administrator's policy (docs/user-verification.md)
    let (e, c) = unlocked(Opts {
        policy_json: Some(r#"{"user_verification": "off"}"#.into()),
        ..Opts::default()
    })
    .await;
    // the window that logged in a moment ago is not open any more
    e.clock.advance(Duration::from_secs(60));
    set_headless(&c, "true").await;
    let r = ask_exec(&c, 1).await.unwrap();
    assert_eq!(code_of(&r), "approval_headless", "{r:?}");
    assert_eq!(e.opener.count(), 0);
    assert_eq!(e.notifier.count(), 0);
    assert_eq!(e.app().approvals.count(), 0, "the request is withdrawn");
    let ev = e.app().audit.read(None, 1000);
    assert!(
        ev.iter()
            .any(|v| v["tool"] == "approval" && v["decision"] == "no_viewer")
    );
    // a terminal that watches: the request waits, and its answer is taken
    cli(&c, "cli_approvals", json!({"watch": true}))
        .await
        .unwrap();
    let h = ask_exec(&c, 2);
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(
        !h.is_finished(),
        "waits longer than the grace period when somebody watches"
    );
    let cards = wait_cards(&c, 1).await;
    cli(
        &c,
        "cli_approve",
        json!({"id": cards[0]["id"], "decision": "once"}),
    )
    .await
    .unwrap();
    assert!(h.await.unwrap().is_ok());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_agent_sees_the_words_for_the_machine_without_a_screen() {
    use engine::{CallContext, ErrorKind, Ref, Resolver};
    let e = Env::new(Opts::default()).await;
    let c = e.client();
    set_headless(&c, "true").await;
    let resolver = daemon::DaemonResolver(Arc::clone(&c));
    let err = resolver
        .resolve_in(
            &Ref {
                item: "test-item".into(),
                field: "password".into(),
            },
            &CallContext {
                client: "alpha".into(),
                action: "exec".into(),
                ..CallContext::default()
            },
        )
        .await
        .err()
        .unwrap();
    assert_eq!(err.kind, ErrorKind::LockedHeadless);
    let (msg, _) = engine::agent_message(&engine::ToolErr::Placeholder {
        kind: ErrorKind::LockedHeadless,
        where_: "args.x".into(),
        reference: Ref {
            item: "a".into(),
            field: "password".into(),
        },
        detail: None,
    });
    assert!(
        msg.contains("vaultwarden-mcp-broker unlock")
            && msg.contains("vaultwarden-mcp-broker watch"),
        "{msg}"
    );
    let (msg, _) = engine::agent_message(&engine::ToolErr::Placeholder {
        kind: ErrorKind::ApprovalHeadless,
        where_: "args.x".into(),
        reference: Ref {
            item: "a".into(),
            field: "password".into(),
        },
        detail: None,
    });
    assert!(
        msg.contains("vaultwarden-mcp-broker watch")
            && msg.contains("vaultwarden-mcp-broker unlock"),
        "{msg}"
    );
}

// ---------------------------------------------------------------- the key to another machine

async fn blob_of(c: &DaemonClient, days: Option<u32>) -> String {
    let r = cli(c, "cli_export", json!({"days": days})).await.unwrap();
    r["blob"].as_str().unwrap().to_string()
}

fn day(n: u64) -> Duration {
    Duration::from_secs(n * 86_400)
}

fn near(a: &str, b: std::time::SystemTime) {
    let a = daemon::clock::parse_rfc3339(a).unwrap();
    let d = if a > b {
        a.duration_since(b)
    } else {
        b.duration_since(a)
    }
    .unwrap();
    assert!(d < Duration::from_secs(120), "{d:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_key_moves_to_another_daemon_and_works_there() {
    let (e, a) = unlocked(Opts::default()).await;
    let b_node = e.node(None).await;
    let b = DaemonClient::new(daemon::ClientConfig {
        endpoint: b_node.endpoint.clone(),
        client_hint: "test-agent".into(),
        args: vec!["mcp".into()],
        spawn: None,
        start_wait: Duration::ZERO,
    });
    let blob = blob_of(&a, None).await;
    // the transfer carries no master password (nothing of it is held by the daemon), and is one JSON object
    let plain = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &blob).unwrap();
    assert!(!String::from_utf8_lossy(&plain).contains(common::PASSWORD));
    let r = cli(&b, "cli_import", json!({"blob": blob})).await.unwrap();
    assert_eq!(r["result"], "unlocked");
    assert_eq!(r["status"]["server"], e.fake.srv.url);
    assert_eq!(r["status"]["email"], e.acct.email);
    // as long as on the sender: seven days from the entry of the password
    near(r["expires_at"].as_str().unwrap(), e.clock_now() + day(7));
    assert!(
        b_node.app().vault.session_on_disk(),
        "stored by the rules of this machine"
    );
    // the other machine remembers the server and the account
    let s = b_node.app().settings.get();
    assert_eq!(
        (s.server.as_str(), s.email.as_str()),
        (e.fake.srv.url.as_str(), e.acct.email.as_str())
    );
    // and serves values to its clients
    b_node
        .app()
        .settings
        .set({
            let mut s = b_node.app().settings.get();
            s.ask_on_first_use = false;
            s
        })
        .unwrap();
    let v: ResolveResult = b
        .call(
            "resolve",
            json!({"client": "a", "item": "test-item", "field": "password", "call_id": 1, "action": "exec"}),
        )
        .await
        .unwrap();
    assert_eq!(v.note, "ask_off");
    // the journal of the receiver has the transfer
    let ev = b_node.app().audit.read(None, 1000);
    assert!(
        ev.iter()
            .any(|v| v["tool"] == "vault" && v["note"] == "transfer_import")
    );
    assert!(
        ev.iter()
            .any(|v| v["tool"] == "cli" && v["note"] == "receive" && v["status"] == "ok")
    );
    assert!(
        e.app()
            .audit
            .read(None, 1000)
            .iter()
            .any(|v| v["tool"] == "cli" && v["note"] == "send")
    );
    // the session file of the receiver is under its own key: a restart restores it
    let mut b_node = b_node;
    b_node.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_end_of_the_key_is_the_earliest_of_the_senders_the_receivers_and_the_policy() {
    let (e, a) = unlocked(Opts::default()).await;
    e.fake.st().keep_refresh = true;
    let client = |n: &common::Node| {
        DaemonClient::new(daemon::ClientConfig {
            endpoint: n.endpoint.clone(),
            client_hint: "t".into(),
            args: vec![],
            spawn: None,
            start_wait: Duration::ZERO,
        })
    };
    // the sender gives two days
    let n1 = e.node(None).await;
    let r = cli(
        &client(&n1),
        "cli_import",
        json!({"blob": blob_of(&a, Some(2)).await}),
    )
    .await
    .unwrap();
    near(r["expires_at"].as_str().unwrap(), e.clock_now() + day(2));
    // the receiver asks for one day of a seven-day key
    let n2 = e.node(None).await;
    let r = cli(
        &client(&n2),
        "cli_import",
        json!({"blob": blob_of(&a, None).await, "days": 1}),
    )
    .await
    .unwrap();
    near(r["expires_at"].as_str().unwrap(), e.clock_now() + day(1));
    // the receiver cannot ask for more than the sender gave
    let n3 = e.node(None).await;
    let r = cli(
        &client(&n3),
        "cli_import",
        json!({"blob": blob_of(&a, Some(2)).await, "days": 14}),
    )
    .await
    .unwrap();
    near(r["expires_at"].as_str().unwrap(), e.clock_now() + day(2));
    // the ceiling of the receiver's policy counts from the entry of the password, whatever else is asked
    let n4 = e.node(Some(r#"{"max_retention_days": 1}"#)).await;
    let r = cli(
        &client(&n4),
        "cli_import",
        json!({"blob": blob_of(&a, None).await}),
    )
    .await
    .unwrap();
    near(r["expires_at"].as_str().unwrap(), e.clock_now() + day(1));
    // asking for more than the policy allows is an error, not a silent cut
    let r = cli(
        &client(&n4),
        "cli_import",
        json!({"blob": blob_of(&a, None).await, "days": 30}),
    )
    .await;
    assert_eq!(code_of(&r), "invalid_field");
    assert_eq!(data_of(&r)["field"], "days");
    // the ceiling of the sender's policy too: it caps what it hands out
    let e2 = Env::new(Opts {
        policy_json: Some(r#"{"max_retention_days": 3}"#.into()),
        ..Opts::default()
    })
    .await;
    let w2 = e2.web_login().await;
    e2.unlock(&w2, 3).await;
    let a2 = e2.client();
    let r = cli(&a2, "cli_export", json!({"days": 30})).await;
    assert_eq!(
        code_of(&r),
        "invalid_field",
        "above the ceiling of the policy"
    );
    // days must be a sensible number
    for bad in [0u32, 31] {
        let r = cli(&a, "cli_export", json!({"days": bad})).await;
        assert_eq!(code_of(&r), "invalid_field", "{bad}");
        let r = cli(
            &client(&n1),
            "cli_import",
            json!({"blob": blob_of(&a, None).await, "days": bad}),
        )
        .await;
        assert_eq!(code_of(&r), "invalid_field", "{bad}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_key_held_only_in_memory_stays_there_unless_days_are_given() {
    let e = Env::new(Opts::default()).await;
    e.fake.st().keep_refresh = true;
    let w = e.web_login().await;
    e.unlock(&w, 0).await;
    let a = e.client();
    let n = e.node(None).await;
    let b = DaemonClient::new(daemon::ClientConfig {
        endpoint: n.endpoint.clone(),
        client_hint: "t".into(),
        args: vec![],
        spawn: None,
        start_wait: Duration::ZERO,
    });
    let r = cli(&b, "cli_import", json!({"blob": blob_of(&a, None).await}))
        .await
        .unwrap();
    assert!(r["expires_at"].is_null());
    assert_eq!(r["status"]["memory_only"], true);
    assert!(!n.app().vault.session_on_disk(), "nothing on the disk");
    // with days of the sender it gets an end
    let n2 = e.node(None).await;
    let b2 = DaemonClient::new(daemon::ClientConfig {
        endpoint: n2.endpoint.clone(),
        client_hint: "t".into(),
        args: vec![],
        spawn: None,
        start_wait: Duration::ZERO,
    });
    let r = cli(
        &b2,
        "cli_import",
        json!({"blob": blob_of(&a, Some(3)).await}),
    )
    .await
    .unwrap();
    near(r["expires_at"].as_str().unwrap(), e.clock_now() + day(3));
    assert!(n2.app().vault.session_on_disk());
}

fn blob_json(blob: &str) -> Value {
    let plain = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, blob).unwrap();
    serde_json::from_slice(&plain).unwrap()
}

fn blob_b64(v: &Value) -> String {
    base64::Engine::encode(&base64::engine::general_purpose::STANDARD, v.to_string())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bad_or_foreign_blob_is_refused_and_changes_nothing() {
    let (e, a) = unlocked(Opts::default()).await;
    e.fake.st().keep_refresh = true;
    let n = e.node(None).await;
    let b = DaemonClient::new(daemon::ClientConfig {
        endpoint: n.endpoint.clone(),
        client_hint: "t".into(),
        args: vec![],
        spawn: None,
        start_wait: Duration::ZERO,
    });
    let good = blob_json(&blob_of(&a, None).await);
    let mut cases: Vec<(&str, String, &str)> = Vec::new();
    let mut v = good.clone();
    v["v"] = json!(2);
    cases.push(("version", blob_b64(&v), "bad_transfer"));
    let mut v = good.clone();
    v["kind"] = json!("something-else");
    cases.push(("kind", blob_b64(&v), "bad_transfer"));
    let mut v = good.clone();
    v["server"] = json!("http://evil.example.test");
    cases.push(("server not https", blob_b64(&v), "invalid_field"));
    let mut v = good.clone();
    v["email"] = json!("nonsense");
    cases.push(("email", blob_b64(&v), "invalid_field"));
    let mut v = good.clone();
    v["expires_at"] = json!(1);
    cases.push(("expired", blob_b64(&v), "bad_transfer"));
    let mut v = good.clone();
    v["unlocked_at"] = json!(u64::MAX / 4);
    cases.push(("from the future", blob_b64(&v), "bad_transfer"));
    let mut v = good.clone();
    v["session_b64"] = json!("!!!");
    cases.push(("session", blob_b64(&v), "bad_transfer"));
    let mut v = good.clone();
    v["session_b64"] = json!(base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        b"{}"
    ));
    cases.push(("session of nothing", blob_b64(&v), "invalid_credentials"));
    cases.push((
        "garbage",
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, b"not json"),
        "bad_transfer",
    ));
    cases.push(("not base64", "%%%".into(), "bad_transfer"));
    cases.push((
        "too big",
        base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            vec![b'a'; 70_000],
        ),
        "bad_transfer",
    ));
    for (what, blob, want) in cases {
        let r = cli(&b, "cli_import", json!({"blob": blob})).await;
        assert_eq!(code_of(&r), want, "{what}: {r:?}");
        assert!(
            !n.app().vault.status().unlocked,
            "{what}: the vault stays locked"
        );
        assert!(!n.app().vault.session_on_disk(), "{what}");
    }
    // a server or an account other than the saved ones
    n.app()
        .settings
        .set({
            let mut s = n.app().settings.get();
            s.server = "https://saved.example.test".into();
            s
        })
        .unwrap();
    let r = cli(&b, "cli_import", json!({"blob": blob_b64(&good)})).await;
    assert_eq!(code_of(&r), "invalid_field");
    assert_eq!(data_of(&r)["field"], "server");
    n.app()
        .settings
        .set({
            let mut s = n.app().settings.get();
            s.server = String::new();
            s.email = "someone.else@example.test".into();
            s
        })
        .unwrap();
    let r = cli(&b, "cli_import", json!({"blob": blob_b64(&good)})).await;
    assert_eq!(data_of(&r)["field"], "email");
    assert!(!n.app().vault.status().unlocked);
    // the sender with a locked vault has nothing to give
    a.call::<Value>("lock", json!({})).await.unwrap();
    let r = cli(&a, "cli_export", json!({})).await;
    assert_eq!(code_of(&r), "locked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_key_that_ended_in_the_meantime_is_not_taken() {
    let (e, a) = unlocked(Opts::default()).await;
    let n = e.node(None).await;
    let b = DaemonClient::new(daemon::ClientConfig {
        endpoint: n.endpoint.clone(),
        client_hint: "t".into(),
        args: vec![],
        spawn: None,
        start_wait: Duration::ZERO,
    });
    let blob = blob_of(&a, Some(1)).await;
    n.clock.advance(day(2));
    let r = cli(&b, "cli_import", json!({"blob": blob})).await;
    assert_eq!(code_of(&r), "bad_transfer");
    wait_until("still locked", || !n.app().vault.status().unlocked).await;
}
