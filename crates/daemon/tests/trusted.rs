//! The default model, `user_verification = off` (docs/trusted-user.md): nothing is asked, nobody is refused for who they
//! are, and every action is journalled with its caller. The strict mode, which asks, has the tests of
//! `tests/verify.rs`, `tests/cli.rs` and `tests/allow_all.rs`; the switch between the two is tested here.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Env, Opts};
use daemon::proto::ResolveResult;
use daemon::sys::ProcInfo;
use daemon::verify::Outcome;
use daemon::{CallError, DaemonClient};
use serde_json::{Value, json};

fn proc(image: &str) -> ProcInfo {
    ProcInfo {
        pid: 4242,
        image: image.into(),
        args: String::new(),
    }
}

/// What the daemon sees for a caller that an agent started: the agent is among its parents.
fn agent_chain() -> Vec<ProcInfo> {
    vec![proc("bash"), proc("claude.exe")]
}

fn code_of<T>(r: &Result<T, CallError>) -> String {
    match r {
        Err(CallError::Detail { code, .. } | CallError::Daemon(code)) => code.clone(),
        _ => String::new(),
    }
}

/// A command of a script, a service or an agent: no terminal, an agent among the parents.
async fn headless_call(c: &DaemonClient, method: &str, p: Value) -> Result<Value, CallError> {
    let mut p = p;
    p["tty"] = json!({"stdin": false, "stdout": false});
    c.call(method, p).await
}

/// A daemon in the default mode that checks the agent chain (the harness default skips it), unlocked, and whose
/// caller is an agent.
async fn trusted() -> (Env, Arc<DaemonClient>) {
    let e = Env::new(Opts {
        skip_agent_check: false,
        ..Opts::trusted()
    })
    .await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    e.app().set_chain_override(Some(agent_chain()));
    let c = e.client();
    (e, c)
}

fn events(e: &Env, tool: &str) -> Vec<Value> {
    e.app()
        .audit
        .read(None, 1000)
        .into_iter()
        .filter(|v| v["tool"] == tool)
        .collect()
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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_caller_with_no_terminal_and_an_agent_among_its_parents_changes_every_setting() {
    let (e, c) = trusted().await;
    assert!(!e.app().strict());
    for (key, value, extra) in [
        ("bind_host", "false", None),
        ("ask_on_first_use", "false", None),
        ("retention_days", "14", None),
        ("idle_lock_minutes", "30", None),
        ("update_policy", "auto", None),
        ("update_policy", "off", None),
        ("headless", "true", None),
        ("approval_mode", "allow_all", Some("1h")),
        ("approval_mode", "allow_all", Some("forever")),
        ("approval_mode", "ask", None),
        ("approval_mode", "allow_all", None),
    ] {
        let mut p = json!({"key": key, "value": value});
        if let Some(d) = extra {
            p["for"] = json!(d);
        }
        // no `confirm_risk`, no `verify`: nothing is demanded
        let r = headless_call(&c, "cli_settings_set", p).await;
        assert!(r.is_ok(), "{key}={value} {extra:?}: {r:?}");
    }
    let s = e.app().settings.get();
    assert!(!s.bind_host && !s.ask_on_first_use);
    assert_eq!(s.approval_mode.as_str(), "allow_all");
    assert_eq!(s.allow_all_until, None, "no `--for` is no end");
    // nothing was asked of the person
    assert!(e.verifier.prompts().is_empty() && e.verifier.shown().is_empty());
    // the trail has the action and its caller
    let verify = events(&e, "verify");
    assert!(
        verify.iter().any(|v| v["note"] == "settings"
            && v["status"] == "ok"
            && v["mode"] == "off"
            && v["via"] == "cli"
            && v["agent"] == "claude-code"),
        "{verify:?}"
    );
    let settings = events(&e, "settings");
    assert!(
        settings.iter().any(|v| v["initiator"] == "cli"
            && v["agent"] == "claude-code"
            && v["note"]
                .as_str()
                .is_some_and(|n| n.contains("approval_mode=allow_all"))),
        "{settings:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_key_leaves_and_requests_are_answered_without_a_question() {
    let (e, c) = trusted().await;
    // the saved sign-in goes out: no terminal, an agent among the parents, no verification
    let r = headless_call(&c, "cli_export", json!({"days": 1})).await;
    assert!(r.as_ref().is_ok_and(|v| v["blob"].is_string()), "{r:?}");
    // a request of an agent is answered from a terminal-less caller
    let pending = ask_exec(&c, 1);
    let mut id = String::new();
    for _ in 0..200 {
        let r = headless_call(&c, "cli_approvals", json!({})).await.unwrap();
        if let Some(a) = r["approvals"].as_array().and_then(|a| a.first()) {
            id = a["id"].as_str().unwrap().to_string();
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(!id.is_empty(), "the request did not arrive");
    let r = headless_call(
        &c,
        "cli_approve",
        json!({"id": id, "decision": "allow_once"}),
    )
    .await;
    assert!(r.is_ok(), "{r:?}");
    assert!(pending.await.unwrap().is_ok());
    assert!(e.verifier.prompts().is_empty() && e.verifier.shown().is_empty());
    // both are in the trail with their caller and their kind
    let verify = events(&e, "verify");
    for purpose in ["export", "approve"] {
        assert!(
            verify.iter().any(|v| v["note"] == purpose
                && v["status"] == "ok"
                && v["mode"] == "off"
                && v["agent"] == "claude-code"),
            "{purpose}: {verify:?}"
        );
    }
    let cli = events(&e, "cli");
    for method in ["send", "approve"] {
        assert!(
            cli.iter().any(|v| v["note"] == method
                && v["status"] == "ok"
                && v["initiator"] == "claude-code"),
            "{method}: {cli:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_window_that_an_agent_opened_changes_settings_and_answers_requests() {
    let (e, c) = trusted().await;
    // `open_window` itself is not refused for the agent either
    let url = c.open_window("status").await;
    assert!(url.is_ok(), "{url:?}");
    let mut w = e.web();
    let agent_url = e
        .app()
        .window
        .login_url_for("status", Some("claude-code"), "open")
        .unwrap();
    w.login_url(&agent_url).await;
    let st = w.status().await;
    // the page has nothing to warn about: the journal names the agent, nothing refuses
    assert!(st["window_opened_by_agent"].is_null(), "{st}");
    assert_eq!(st["verification"]["mode"], "off", "{st}");
    assert_eq!(st["verification"]["strict"], false, "{st}");
    let (code, v, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"approval_mode": "allow_all", "allow_all_for": "forever", "bind_host": false})),
        )
        .await;
    assert_eq!(code, 200, "{v}");
    assert_eq!(v["settings"]["approval_mode"], "allow_all");
    assert!(v["settings"]["allow_all_until"].is_null());
    // a request answered through this window
    let (code, _, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"approval_mode": "ask", "allow_all_for": "1h"})),
        )
        .await;
    assert_eq!(code, 200);
    let pending = ask_exec(&c, 2);
    let mut id = String::new();
    for _ in 0..200 {
        let (_, v, _) = w.req("GET", "/api/approvals", None).await;
        if let Some(a) = v["approvals"].as_array().and_then(|a| a.first()) {
            id = a["id"].as_str().unwrap().to_string();
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(!id.is_empty());
    let (code, v, _) = w
        .req(
            "POST",
            &format!("/api/approvals/{id}"),
            Some(json!({"decision": "allow_once"})),
        )
        .await;
    assert_eq!(code, 200, "{v}");
    assert!(pending.await.unwrap().is_ok());
    assert!(e.verifier.prompts().is_empty() && e.verifier.shown().is_empty());
    // the agent that opened the window is in the trail, on the answer too
    let verify = events(&e, "verify");
    assert!(
        verify.iter().any(|v| v["note"] == "approve"
            && v["via"] == "window"
            && v["agent"] == "claude-code"
            && v["mode"] == "off"),
        "{verify:?}"
    );
    let settings = events(&e, "settings");
    assert!(
        settings
            .iter()
            .any(|v| v["initiator"] == "window" && v["agent"] == "claude-code"),
        "{settings:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn forever_has_no_ceiling() {
    let (e, c) = trusted().await;
    let r = headless_call(
        &c,
        "cli_settings_set",
        json!({"key": "approval_mode", "value": "allow_all", "for": "forever"}),
    )
    .await;
    assert!(r.is_ok(), "{r:?}");
    assert!(e.app().allow_all.is_on());
    // far beyond the seven days that a set end may not pass
    e.clock.advance(Duration::from_secs(400 * 86_400));
    assert!(e.app().allow_all.is_on(), "a mode with no end ended");
    assert_eq!(e.app().settings.get().approval_mode.as_str(), "allow_all");
    // a set end still obeys it
    let r = headless_call(
        &c,
        "cli_settings_set",
        json!({"key": "approval_mode", "value": "allow_all", "for": "1h"}),
    )
    .await;
    assert!(r.is_ok(), "{r:?}");
    e.clock.advance(Duration::from_secs(3_601));
    assert!(!e.app().allow_all.is_on());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_strict_mode_is_opt_in_and_turning_it_off_is_verified() {
    let e = Env::new(Opts {
        skip_agent_check: false,
        ..Opts::trusted()
    })
    .await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    e.app().set_chain_override(Some(vec![proc("cmd.exe")]));
    let c = e.client();
    let tty = json!({"stdin": true, "stdout": true});
    let set = |value: &str| {
        let mut p = json!({"key": "user_verification", "value": value});
        p["tty"] = tty.clone();
        p
    };
    assert_eq!(e.app().verification_json()["setting"], "off");
    // turning it on strengthens: nothing is asked
    let r = c.call::<Value>("cli_settings_set", set("ask")).await;
    assert!(r.is_ok(), "{r:?}");
    assert!(e.app().strict());
    assert!(e.verifier.prompts().is_empty());
    let st = e.app().verification_json();
    assert_eq!(
        (st["mode"].as_str(), st["strict"].clone()),
        (Some("system"), json!(true))
    );
    // now it asks: the key leaves only after the system said yes
    let r = c.call::<Value>("cli_export", json!({"tty": tty})).await;
    assert!(r.is_ok(), "{r:?}");
    assert_eq!(e.verifier.prompts().len(), 1);
    // and a caller with no terminal is refused again
    let r = headless_call(&c, "cli_export", json!({})).await;
    assert_eq!(code_of(&r), "human_required");
    // turning it off is a weakening: the risk is named, then the system must say yes
    let r = c.call::<Value>("cli_settings_set", set("off")).await;
    assert_eq!(code_of(&r), "confirmation_required");
    let mut p = set("off");
    p["confirm_risk"] = json!(true);
    e.verifier.set_outcome(Outcome::Denied);
    let r = c.call::<Value>("cli_settings_set", p.clone()).await;
    assert_eq!(code_of(&r), "verification_denied", "{r:?}");
    assert!(e.app().strict(), "a refused change must not take effect");
    e.verifier.set_outcome(Outcome::Granted);
    let r = c.call::<Value>("cli_settings_set", p).await;
    assert!(r.is_ok(), "{r:?}");
    assert!(!e.app().strict());
    // the trail has both changes with their caller
    let settings = events(&e, "settings");
    assert!(
        settings
            .iter()
            .filter(|v| v["note"]
                .as_str()
                .is_some_and(|n| n.contains("user_verification=")))
            .count()
            == 2,
        "{settings:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_policy_pins_the_strict_mode() {
    let e = Env::new(Opts {
        policy_json: Some(json!({"user_verification": "ask"}).to_string()),
        ..Opts::trusted()
    })
    .await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    e.app().set_chain_override(Some(vec![proc("cmd.exe")]));
    let c = e.client();
    assert!(e.app().strict());
    let v = e.app().verification_json();
    assert_eq!(
        (v["pinned"].clone(), v["setting"].clone()),
        (json!(true), json!("ask"))
    );
    let tty = json!({"stdin": true, "stdout": true});
    let mut p = json!({"key": "user_verification", "value": "off", "confirm_risk": true});
    p["tty"] = tty;
    e.verifier.set_outcome(Outcome::Granted);
    let r = c.call::<Value>("cli_settings_set", p).await;
    assert_eq!(code_of(&r), "invalid_field", "{r:?}");
    assert!(e.app().strict());
    // the window cannot either
    let (code, v, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"user_verification": "off"})),
        )
        .await;
    assert_eq!(code, 400, "{v}");
    assert_eq!(v["error"]["field"], "user_verification", "{v}");
    assert!(e.app().strict());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_old_off_in_the_policy_changes_nothing_and_an_ask_is_believed_from_any_file() {
    // `off` was the administrator's switch in 0.2.2; it is the default now and the word is ignored
    let e = Env::new(Opts {
        policy_json: Some(json!({"user_verification": "off"}).to_string()),
        ..Opts::trusted()
    })
    .await;
    assert!(!e.app().strict());
    let w = e.web_login().await;
    let (code, v, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"user_verification": "ask"})),
        )
        .await;
    assert_eq!(code, 200, "{v}");
    assert!(e.app().strict());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_given_while_nothing_was_asked_does_not_stand_for_a_question_after_the_switch() {
    let (e, c) = trusted().await;
    let w = e.web_login().await;
    let answer_next = |n: u64| {
        let c = Arc::clone(&c);
        let w = &w;
        let e = &e;
        async move {
            let pending = ask_exec(&c, n);
            let mut id = String::new();
            for _ in 0..200 {
                if let Some(a) = e.app().approvals.list().first() {
                    id = a.id.clone();
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            assert!(!id.is_empty());
            let (code, v, _) = w
                .req(
                    "POST",
                    &format!("/api/approvals/{id}"),
                    Some(json!({"decision": "allow_once"})),
                )
                .await;
            assert_eq!(code, 200, "{v}");
            assert!(pending.await.unwrap().is_ok());
        }
    };
    // nothing is asked, the answer is journalled
    answer_next(1).await;
    assert!(e.verifier.prompts().is_empty());
    // the strict mode comes on; the next answer must ask, whatever happened a moment ago
    let (code, _, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"user_verification": "ask"})),
        )
        .await;
    assert_eq!(code, 200);
    answer_next(2).await;
    assert_eq!(
        e.verifier.prompts().len(),
        1,
        "the answer after the switch was not asked"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_strict_mode_survives_an_edit_of_the_settings_file_and_a_damaged_policy_pin() {
    let mut e = Env::new(Opts::trusted()).await;
    let w = e.web_login().await;
    let (code, _, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"user_verification": "ask"})),
        )
        .await;
    assert_eq!(code, 200);
    assert!(e.app().strict());
    // the file is edited back to `off` behind the daemon, then the daemon starts again
    e.stop().await;
    let path = e.data_dir().join("settings.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    v["user_verification"] = json!("off");
    std::fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    e.start().await;
    assert!(
        e.app().strict(),
        "an edit of the file turned the strict mode off"
    );
    assert!(e.app().tamper_notice().is_some());
    // a file that cannot be parsed but plainly pins `ask` still pins it
    let damaged = Env::new(Opts {
        policy_json: Some(r#"{ "user_verification": "ask", "max_retention_days": }"#.into()),
        ..Opts::trusted()
    })
    .await;
    assert!(damaged.app().strict());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_script_that_lists_the_requests_counts_as_watching_and_the_trail_names_the_server_change()
{
    let (e, c) = trusted().await;
    assert!(!e.app().window.terminal_open());
    let r = headless_call(&c, "cli_approvals", json!({})).await;
    assert!(r.is_ok(), "{r:?}");
    assert!(
        e.app().window.terminal_open(),
        "a script that lists requests is the observer"
    );
    // the unlock of the fixture saved the server and the e-mail: the trail has it with the sign-in
    let settings = events(&e, "settings");
    assert!(
        settings.iter().any(|v| v["initiator"] == "unlock"
            && v["note"]
                .as_str()
                .is_some_and(|n| n.contains("server=") && n.contains("email="))),
        "{settings:?}"
    );
    // the rate limit of the strict mode does not stop a script of the default mode
    for _ in 0..80 {
        let r = headless_call(&c, "cli_approvals", json!({})).await;
        assert!(r.is_ok(), "{r:?}");
    }
    for _ in 0..70 {
        let r = headless_call(&c, "cli_decision_revoke", json!({"all": true})).await;
        assert!(r.is_ok(), "{}", code_of(&r));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_installer_action_is_in_the_trail_with_its_caller() {
    let e = Env::new(Opts::trusted()).await;
    daemon::daemon::journal_installer_action(
        &daemon::Paths::new(e.data_dir()),
        "program replaced from a file (update --from)",
        true,
        &[("source", json!("x.bin")), ("hash_typed", json!(true))],
    );
    let upd = events(&e, "update");
    assert!(
        upd.iter().any(|v| v["initiator"] == "installer"
            && v["status"] == "ok"
            && v["hash_typed"] == true
            && v["source"] == "x.bin"),
        "{upd:?}"
    );
}
