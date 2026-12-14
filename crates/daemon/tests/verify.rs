//! The user verification (docs/user-verification.md) as the daemon applies it: what hands out the key of the vault, what
//! weakens the protection and what lets an agent in cannot be done by a caller that only speaks IPC, HTTP and the
//! shell. The real dialogs do not run in CI: `Scripted` stands for the screen and the person in front of it.
//!
//! The central claim, tested from several sides: an affirmative answer of the system is the only thing that opens
//! these paths. A terminal flag that the client reports, a process that no known agent is above, a made-up proof,
//! an old window session and a code that a person typed for another purpose do not.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Env, Opts};
use daemon::sys::ProcInfo;
use daemon::verify::{Mode, Outcome};
use daemon::{CallError, DaemonClient};
use serde_json::{Value, json};

fn proc(image: &str) -> ProcInfo {
    ProcInfo {
        pid: 4242,
        image: image.into(),
        args: String::new(),
    }
}

/// A call as a process that claims a terminal makes it: `tty` is whatever the caller says it is.
async fn cli(c: &DaemonClient, method: &str, mut p: Value) -> Result<Value, CallError> {
    p["tty"] = json!({"stdin": true, "stdout": true});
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

/// Everything an error of the IPC carries, as one string: the code, the text and the data.
fn wire_of<T>(r: &Result<T, CallError>) -> String {
    match r {
        Err(CallError::Detail {
            code,
            message,
            data,
        }) => format!("{code} {message} {data}"),
        Err(e) => format!("{e:?}"),
        Ok(_) => String::new(),
    }
}

async fn unlocked(opts: Opts) -> (Env, Arc<DaemonClient>) {
    let e = Env::new(opts).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    let c = e.client();
    (e, c)
}

fn audit_text(e: &Env) -> String {
    std::fs::read_dir(e.data_dir().join("audit"))
        .map(|rd| {
            rd.flatten()
                .map(|f| std::fs::read_to_string(f.path()).unwrap_or_default())
                .collect::<String>()
        })
        .unwrap_or_default()
}

fn pending_request(
    c: &Arc<DaemonClient>,
    call: u64,
) -> tokio::task::JoinHandle<Result<Value, CallError>> {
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

async fn first_pending(e: &Env) -> String {
    for _ in 0..200 {
        if let Some(a) = e.app().approvals.list().first() {
            return a.id.clone();
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("no pending approval");
}

// ---------------------------------------------------------------- nothing passes without a yes

/// The sensitive settings and what each sets, with parameters that pass their own checks. Each one weakens the
/// protection from the defaults of a fresh daemon whose vault is unlocked (the address one is tested on its own).
fn weakening_requests() -> Vec<(&'static str, Value)> {
    vec![
        (
            "ask_on_first_use",
            json!({"key": "ask_on_first_use", "value": "false"}),
        ),
        ("bind_host", json!({"key": "bind_host", "value": "false"})),
        (
            "approval_mode",
            json!({"key": "approval_mode", "value": "allow_all", "for": "1h"}),
        ),
        (
            "update_policy",
            json!({"key": "update_policy", "value": "auto"}),
        ),
        (
            "retention_days",
            json!({"key": "retention_days", "value": "14"}),
        ),
        ("headless", json!({"key": "headless", "value": "true"})),
    ]
}

fn state_of(e: &Env, what: &str) -> String {
    let s = e.app().settings.get();
    match what {
        "ask_on_first_use" => s.ask_on_first_use.to_string(),
        "bind_host" => s.bind_host.to_string(),
        "approval_mode" => s.approval_mode.as_str().to_string(),
        "update_policy" => s.update_policy.as_str().to_string(),
        "retention_days" => s.retention_days.to_string(),
        "headless" => s.headless.as_str().to_string(),
        _ => unreachable!(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_sensitive_operation_succeeds_without_an_affirmative_answer_of_the_system() {
    let (e, c) = unlocked(Opts::default()).await;
    let refusals = [
        (Outcome::Denied, Some(Mode::System), "verification_denied"),
        (
            Outcome::TimedOut,
            Some(Mode::System),
            "verification_timeout",
        ),
        (Outcome::Failed, Some(Mode::System), "verification_failed"),
        // nothing can ask: the answer would have been yes, but there is nobody to ask
        (Outcome::Granted, None, "verification_unavailable"),
    ];
    for (outcome, mode, code) in refusals {
        // the limit on prompts that nobody wants is a separate test; here the minutes go by between the rounds
        e.clock
            .advance(daemon::verify::PROMPT_WINDOW + Duration::from_secs(1));
        e.verifier.set_mode(mode);
        e.verifier.set_outcome(outcome);
        // the key of the vault does not leave
        let r = cli(&c, "cli_export", json!({})).await;
        assert_eq!(code_of(&r), code, "export, {outcome:?}");
        assert!(!wire_of(&r).contains("blob"), "{r:?}");
        // every setting that weakens the protection, with the risk read, stays as it was
        for (what, p) in weakening_requests() {
            let before = state_of(&e, what);
            let mut p = p;
            p["confirm_risk"] = json!(true);
            let r = cli(&c, "cli_settings_set", p).await;
            assert_eq!(code_of(&r), code, "{what}, {outcome:?}: {r:?}");
            assert_eq!(state_of(&e, what), before, "{what}, {outcome:?}");
        }
    }
    // the same with an affirmative answer: each one goes through
    e.verifier.set_mode(Some(Mode::System));
    e.verifier.set_outcome(Outcome::Granted);
    let r = cli(&c, "cli_export", json!({})).await.unwrap();
    assert!(r["blob"].is_string());
    for (what, p) in weakening_requests() {
        let before = state_of(&e, what);
        let mut p = p;
        p["confirm_risk"] = json!(true);
        cli(&c, "cli_settings_set", p).await.unwrap();
        assert_ne!(state_of(&e, what), before, "{what}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_address_of_the_vault_and_the_window_paths_are_covered_too() {
    let (e, c) = unlocked(Opts::default()).await;
    c.call::<Value>("lock", json!({})).await.unwrap();
    let w = e.web_login().await;
    e.verifier.set_outcome(Outcome::Denied);
    // the address: the vault password goes there from now on
    let (st, v, _) = w
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"server": "https://other.example.test", "confirm_server_change": true})),
        )
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (403, Some("verification_denied")),
        "{v}"
    );
    assert_ne!(e.app().settings.get().server, "https://other.example.test");
    // the window paths of the other weakenings: every one is refused while the system says no
    for body in [
        json!({"ask_on_first_use": false}),
        json!({"bind_host": false}),
        json!({"approval_mode": "allow_all", "allow_all_for": "forever"}),
        json!({"update_policy": "auto"}),
        json!({"update_policy": "off"}),
        json!({"retention_days": 30}),
        json!({"headless": "true"}),
    ] {
        let (st, v, _) = w.req_raw("PUT", "/api/settings", Some(body.clone())).await;
        assert_eq!(
            (st, v["error"]["code"].as_str()),
            (403, Some("verification_denied")),
            "{body}: {v}"
        );
    }
    // a longer idle time, or none (the default is none): a lock that comes later is a weakening too (the minutes go
    // by, so that the limit on refused prompts does not speak)
    e.clock
        .advance(daemon::verify::PROMPT_WINDOW + Duration::from_secs(1));
    e.verifier.set_outcome(Outcome::Granted);
    let (st, _, _) = w
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"idle_lock_minutes": 15})),
        )
        .await;
    assert_eq!(st, 200, "a shorter idle time is no weakening");
    e.verifier.set_outcome(Outcome::Denied);
    for minutes in [60, 0] {
        let (st, v, _) = w
            .req_raw(
                "PUT",
                "/api/settings",
                Some(json!({"idle_lock_minutes": minutes})),
            )
            .await;
        assert_eq!(
            (st, v["error"]["code"].as_str()),
            (403, Some("verification_denied")),
            "{minutes}: {v} {:?}",
            e.app()
                .audit
                .read(None, 1000)
                .into_iter()
                .filter(|a| a["tool"] == "verify")
                .collect::<Vec<_>>()
        );
    }
    assert_eq!(e.app().settings.get().idle_lock_minutes, 15);
    e.verifier.set_outcome(Outcome::Denied);
    let s = e.app().settings.get();
    assert!(s.ask_on_first_use && s.bind_host);
    assert_eq!(s.approval_mode.as_str(), "ask");
    assert_eq!(s.update_policy.as_str(), "notify");
    assert_eq!(s.retention_days, 7);
    // and what is not a weakening asks nothing
    let before = e.verifier.prompts().len();
    for body in [
        json!({"retention_days": 3}),
        json!({"retention_days": 7}),
        json!({"update_policy": "notify"}),
        json!({"idle_lock_minutes": 10}),
        json!({"ask_on_first_use": true}),
    ] {
        let (st, v, _) = w.req_raw("PUT", "/api/settings", Some(body.clone())).await;
        assert_eq!(st, 200, "{body}: {v}");
    }
    assert_eq!(e.verifier.prompts().len(), before);
}

// ---------------------------------------------------------------- the agent-shaped caller

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_agent_shaped_caller_is_refused_unless_the_system_says_yes() {
    // a detached process: nobody known is above it, it reports a terminal, it holds a window address and an IPC
    // connection of the right image. That is all that the hints can look at, and it passes them.
    let (e, c) = unlocked(Opts {
        skip_agent_check: false,
        ..Opts::default()
    })
    .await;
    e.app()
        .set_chain_override(Some(vec![proc("setsid"), proc("launchd")]));
    e.verifier.set_outcome(Outcome::Denied);

    // the hints let it in: it is asked the same question as a person, and the system is the one that answers
    let r = cli(&c, "cli_export", json!({})).await;
    assert_eq!(code_of(&r), "verification_denied", "{r:?}");
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "approval_mode", "value": "allow_all", "confirm_risk": true}),
    )
    .await;
    assert_eq!(code_of(&r), "verification_denied", "{r:?}");
    assert_eq!(e.app().settings.get().approval_mode.as_str(), "ask");
    // a window session that it obtained over IPC does not help either
    let url = c.open_window("status").await.expect("the address");
    let mut w = e.web();
    w.login_url(&url).await;
    let (st, v, _) = w
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"approval_mode": "allow_all", "allow_all_for": "forever"})),
        )
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (403, Some("verification_denied")),
        "{v}"
    );
    assert_eq!(e.app().settings.get().approval_mode.as_str(), "ask");
    // it cannot answer the request of an agent for itself either
    let h = pending_request(&c, 1);
    let id = first_pending(&e).await;
    let (st, v, _) = w
        .req_raw(
            "POST",
            &format!("/api/approvals/{id}"),
            Some(json!({"decision": "allow_once"})),
        )
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (403, Some("verification_denied")),
        "{v}"
    );
    assert_eq!(
        e.app().approvals.list().len(),
        1,
        "the request is still waiting"
    );
    let r = cli(
        &c,
        "cli_approve",
        json!({"id": id, "decision": "allow_once"}),
    )
    .await;
    assert_eq!(code_of(&r), "verification_denied", "{r:?}");
    assert_eq!(e.app().approvals.list().len(), 1);
    // a refusal asks nothing
    let before = e.verifier.prompts().len();
    cli(&c, "cli_approve", json!({"id": id, "decision": "deny"}))
        .await
        .unwrap();
    assert_eq!(e.verifier.prompts().len(), before);
    let _ = h.await;
}

// ---------------------------------------------------------------- the code of a dialog

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_code_of_a_dialog_is_in_no_ipc_answer_no_status_and_no_journal() {
    let (e, c) = unlocked(Opts::default()).await;
    e.verifier.set_mode(Some(Mode::Challenge));
    let r = cli(&c, "cli_export", json!({"days": 3})).await;
    assert_eq!(code_of(&r), "verification_required", "{r:?}");
    let shown = e.verifier.shown();
    assert_eq!(shown.len(), 1, "one dialog on the screen");
    let code = shown[0].1.clone();
    assert_eq!(code.len(), 6);
    assert!(code.chars().all(|ch| ch.is_ascii_digit()));
    let id = data_of(&r)["id"].as_str().unwrap().to_string();
    assert_eq!(data_of(&r)["mode"], "challenge");
    // the reasons and the code are not in what the caller got
    assert!(!wire_of(&r).contains(&code), "{}", wire_of(&r));
    // a second ask of the same purpose keeps the same challenge, and still does not say the code
    let r2 = cli(&c, "cli_export", json!({"days": 3})).await;
    assert_eq!(data_of(&r2)["id"], json!(id));
    assert!(!wire_of(&r2).contains(&code));
    // the status of the terminal says how the person is asked, not what to type
    let st = cli(&c, "cli_status", json!({})).await.unwrap();
    assert_eq!(st["verification"]["mode"], "challenge");
    assert!(!st.to_string().contains(&code));
    // a guess
    let wrong = if code == "000000" { "111111" } else { "000000" };
    let r = cli(
        &c,
        "cli_export",
        json!({"days": 3, "verify": {"id": id, "code": wrong}}),
    )
    .await;
    assert_eq!(code_of(&r), "invalid_verification_code", "{r:?}");
    assert_eq!(data_of(&r)["left"], 2);
    // a proof for another purpose is no good: the code of the export is not an answer to the settings
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "bind_host", "value": "false", "confirm_risk": true, "verify": {"id": id, "code": code}}),
    )
    .await;
    assert!(
        matches!(
            code_of(&r).as_str(),
            "verification_expired" | "verification_required"
        ),
        "{r:?}"
    );
    assert!(e.app().settings.get().bind_host);
    // the code, typed by the person, with spaces
    let spaced = format!("{} {}", &code[..3], &code[3..]);
    let r = cli(
        &c,
        "cli_export",
        json!({"days": 3, "verify": {"id": id, "code": spaced}}),
    )
    .await;
    // the proof for the settings burned the challenge of the export (a wrong use voids it): ask again for a new one
    if code_of(&r) == "verification_expired" {
        let r = cli(&c, "cli_export", json!({"days": 3})).await;
        assert_eq!(code_of(&r), "verification_required");
        let (_, code2) = e.verifier.shown().last().cloned().unwrap();
        let id2 = data_of(&r)["id"].as_str().unwrap().to_string();
        let ok = cli(
            &c,
            "cli_export",
            json!({"days": 3, "verify": {"id": id2, "code": code2}}),
        )
        .await
        .unwrap();
        assert!(ok["blob"].is_string());
    } else {
        assert!(r.unwrap()["blob"].is_string());
    }
    // the journal knows that a verification happened, never the code
    let a = audit_text(&e);
    assert!(a.contains(r#""tool":"verify""#));
    for (_, c) in e.verifier.shown() {
        assert!(!a.contains(&c), "a code is in the audit trail");
    }
    let log = std::fs::read_to_string(e.data_dir().join("daemon.log")).unwrap_or_default();
    for (_, c) in e.verifier.shown() {
        assert!(!log.contains(&c));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn three_wrong_codes_void_the_challenge_and_a_late_right_one_is_too_late() {
    let (e, c) = unlocked(Opts::default()).await;
    e.verifier.set_mode(Some(Mode::Challenge));
    let r = cli(&c, "cli_export", json!({})).await;
    let id = data_of(&r)["id"].as_str().unwrap().to_string();
    let code = e.verifier.shown()[0].1.clone();
    let wrong = if code == "000000" { "111111" } else { "000000" };
    for (left, expect) in [
        (2, "invalid_verification_code"),
        (1, "invalid_verification_code"),
        (0, "verification_expired"),
    ] {
        let r = cli(
            &c,
            "cli_export",
            json!({"verify": {"id": id, "code": wrong}}),
        )
        .await;
        assert_eq!(code_of(&r), expect, "left {left}: {r:?}");
    }
    let r = cli(
        &c,
        "cli_export",
        json!({"verify": {"id": id, "code": code}}),
    )
    .await;
    assert_eq!(code_of(&r), "verification_expired", "{r:?}");
    // a code that was never given: nothing
    let r = cli(
        &c,
        "cli_export",
        json!({"verify": {"id": "0123", "code": "123456"}}),
    )
    .await;
    assert_eq!(code_of(&r), "verification_expired");
    // and the lifetime
    let r = cli(&c, "cli_export", json!({})).await;
    let id = data_of(&r)["id"].as_str().unwrap().to_string();
    let code = e.verifier.shown().last().unwrap().1.clone();
    e.clock
        .advance(daemon::verify::CHALLENGE_TTL + Duration::from_secs(1));
    let r = cli(
        &c,
        "cli_export",
        json!({"verify": {"id": id, "code": code}}),
    )
    .await;
    assert_eq!(code_of(&r), "verification_expired", "{r:?}");
}

// ---------------------------------------------------------------- where nothing can ask

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_daemon_that_is_not_in_the_session_of_the_user_cannot_ask_and_fails_closed() {
    // the fake would say yes, but the screen is not the user's: the daemon shows nothing and refuses
    let (e, c) = unlocked(Opts {
        console: Some(false),
        ..Opts::default()
    })
    .await;
    assert_eq!(
        cli(&c, "cli_status", json!({})).await.unwrap()["verification"]["mode"],
        "unavailable"
    );
    let r = cli(&c, "cli_export", json!({})).await;
    assert_eq!(code_of(&r), "verification_unavailable", "{r:?}");
    assert!(wire_of(&r).contains("policy.json"), "{}", wire_of(&r));
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "ask_on_first_use", "value": "false", "confirm_risk": true}),
    )
    .await;
    assert_eq!(code_of(&r), "verification_unavailable");
    assert!(e.app().settings.get().ask_on_first_use);
    assert!(e.verifier.prompts().is_empty());
    // the answers to requests are refused as well: if they kept working on the hints, an agent could make the machine
    // unable to ask (start the daemon in another session) and answer its own requests
    let h = pending_request(&c, 7);
    let id = first_pending(&e).await;
    let r = cli(
        &c,
        "cli_approve",
        json!({"id": id, "decision": "allow_once"}),
    )
    .await;
    assert_eq!(code_of(&r), "verification_unavailable", "{r:?}");
    let w = e.web_login().await;
    let (st, v, _) = w
        .req_raw(
            "POST",
            &format!("/api/approvals/{id}"),
            Some(json!({"decision": "allow_once"})),
        )
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (503, Some("verification_unavailable")),
        "{v}"
    );
    assert_eq!(e.app().approvals.list().len(), 1, "still waiting");
    // "Deny" asks nothing and works
    cli(&c, "cli_approve", json!({"id": id, "decision": "deny"}))
        .await
        .unwrap();
    let _ = h.await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_administrators_policy_turns_the_check_off_and_a_damaged_policy_does_not() {
    let (e, c) = unlocked(Opts {
        policy_json: Some(r#"{"user_verification": "off"}"#.into()),
        ..Opts::default()
    })
    .await;
    e.verifier.set_mode(None);
    assert_eq!(
        cli(&c, "cli_status", json!({})).await.unwrap()["verification"]["mode"],
        "off"
    );
    // the hints are all that is left: the key leaves, the setting changes
    assert!(cli(&c, "cli_export", json!({})).await.unwrap()["blob"].is_string());
    cli(
        &c,
        "cli_settings_set",
        json!({"key": "bind_host", "value": "false", "confirm_risk": true}),
    )
    .await
    .unwrap();
    assert!(!e.app().settings.get().bind_host);
    assert!(e.verifier.prompts().is_empty());
    drop(e);
    // anything but the word `off` leaves the check on, and so does a file that cannot be read
    for policy in [
        r#"{"user_verification": "on"}"#,
        r#"{"user_verification": true}"#,
        "{ not json",
    ] {
        let e = Env::new(Opts {
            policy_json: Some(policy.into()),
            ..Opts::default()
        })
        .await;
        e.verifier.set_mode(None);
        let w = e.web_login().await;
        let st = w.status().await;
        assert_eq!(st["verification"]["mode"], "unavailable", "{policy}: {st}");
    }
}

// ---------------------------------------------------------------- the answers to requests

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_window_session_verified_for_the_answers_stays_so_for_five_minutes_and_deny_asks_nothing()
{
    let (e, c) = unlocked(Opts::default()).await;
    let w = e.web_login().await;
    let answer = |id: String, d: &'static str| {
        let w = &w;
        async move {
            w.req_raw(
                "POST",
                &format!("/api/approvals/{id}"),
                Some(json!({"decision": d})),
            )
            .await
        }
    };
    let h1 = pending_request(&c, 1);
    let id1 = first_pending(&e).await;
    // the system says no: the request waits
    e.verifier.set_outcome(Outcome::Denied);
    let (st, _, _) = answer(id1.clone(), "allow_once").await;
    assert_eq!(st, 403);
    assert_eq!(e.app().approvals.list().len(), 1);
    // yes: answered, and the window is verified for a while
    e.verifier.set_outcome(Outcome::Granted);
    let (st, v, _) = answer(id1, "allow_once").await;
    assert_eq!(st, 200, "{v}");
    let _ = h1.await;
    assert_eq!(e.verifier.prompts().len(), 2);
    let h2 = pending_request(&c, 2);
    let id2 = loop {
        if let Some(a) = e.app().approvals.list().first() {
            break a.id.clone();
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    };
    let (st, _, _) = answer(id2, "allow_once").await;
    assert_eq!(st, 200);
    let _ = h2.await;
    assert_eq!(
        e.verifier.prompts().len(),
        2,
        "within five minutes: no second question"
    );
    // after five minutes it is asked again
    e.clock
        .advance(daemon::verify::SESSION_VERIFIED_FOR + Duration::from_secs(1));
    let h3 = pending_request(&c, 3);
    let id3 = first_pending(&e).await;
    let (st, _, _) = answer(id3, "allow_once").await;
    assert_eq!(st, 200);
    let _ = h3.await;
    assert_eq!(e.verifier.prompts().len(), 3);
    // a refusal never asks, and a session that was verified is another session's business
    let h4 = pending_request(&c, 4);
    let id4 = first_pending(&e).await;
    let other = e.web_login().await;
    e.verifier.set_outcome(Outcome::Denied);
    let (st, _, _) = other
        .req_raw(
            "POST",
            &format!("/api/approvals/{id4}"),
            Some(json!({"decision": "allow_once"})),
        )
        .await;
    assert_eq!(st, 403, "a second window starts unverified");
    let n = e.verifier.prompts().len();
    let (st, _, _) = answer(id4, "deny").await;
    assert_eq!(st, 200);
    assert_eq!(e.verifier.prompts().len(), n);
    let _ = h4.await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_answers_of_the_window_take_a_code_when_the_dialog_is_all_the_system_has() {
    let (e, c) = unlocked(Opts::default()).await;
    e.verifier.set_mode(Some(Mode::Challenge));
    let w = e.web_login().await;
    let h = pending_request(&c, 1);
    let id = first_pending(&e).await;
    let (st, v, _) = w
        .req_raw(
            "POST",
            &format!("/api/approvals/{id}"),
            Some(json!({"decision": "allow_once"})),
        )
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (409, Some("verification_required")),
        "{v}"
    );
    let code = e.verifier.shown()[0].1.clone();
    assert!(!v.to_string().contains(&code));
    let ch = v["error"]["verify"]["id"].as_str().unwrap().to_string();
    let (st, v, _) = w
        .req_raw(
            "POST",
            &format!("/api/approvals/{id}"),
            Some(json!({"decision": "allow_once", "verify": {"id": ch, "code": code}})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    let _ = h.await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_challenge_of_one_window_cannot_be_answered_or_burnt_from_another() {
    let e = Env::new(Opts::default()).await;
    e.verifier.set_mode(Some(Mode::Challenge));
    let human = e.web_login().await;
    let other = e.web_login().await;
    let body = json!({"bind_host": false});
    let (st, v, _) = human
        .req_raw("PUT", "/api/settings", Some(body.clone()))
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (409, Some("verification_required")),
        "{v}"
    );
    let id = v["error"]["verify"]["id"].as_str().unwrap().to_string();
    let code = e.verifier.shown()[0].1.clone();
    // another window is told that a question is open, and with the id and the right code it still gets nothing
    let (st, v2, _) = other
        .req_raw("PUT", "/api/settings", Some(body.clone()))
        .await;
    assert_eq!(
        (st, v2["error"]["code"].as_str()),
        (429, Some("verification_busy")),
        "{v2}"
    );
    assert!(!v2.to_string().contains(&id));
    let mut stolen = body.clone();
    stolen["verify"] = json!({"id": id, "code": code});
    let (st, v3, _) = other.req_raw("PUT", "/api/settings", Some(stolen)).await;
    assert_eq!(
        (st, v3["error"]["code"].as_str()),
        (409, Some("verification_expired")),
        "{v3}"
    );
    assert!(e.app().settings.get().bind_host);
    // the first window is untouched by it and still has its tries
    let mut mine = body;
    mine["verify"] = json!({"id": id, "code": code});
    let (st, v4, _) = human.req_raw("PUT", "/api/settings", Some(mine)).await;
    assert_eq!(st, 200, "{v4}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_question_names_what_is_asked_in_words_no_language_changes() {
    let (e, c) = unlocked(Opts::default()).await;
    let w = e.web_login().await;
    let (st, v, _) = w
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"retention_days": 14, "update_policy": "auto"})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    let q = e.verifier.prompts().last().cloned().unwrap();
    assert!(
        q.contains("retention_days=14") && q.contains("update_policy=auto"),
        "{q}"
    );
    // an agent in a request: who and what it asks for
    let h = pending_request(&c, 1);
    let id = first_pending(&e).await;
    let (st, _, _) = w
        .req_raw(
            "POST",
            &format!("/api/approvals/{id}"),
            Some(json!({"decision": "allow_once"})),
        )
        .await;
    assert_eq!(st, 200);
    let _ = h.await;
    let q = e.verifier.prompts().last().cloned().unwrap();
    assert!(q.contains("test-item") && q.contains("exec"), "{q}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn always_allow_asks_every_time_even_in_a_verified_window() {
    let (e, c) = unlocked(Opts::default()).await;
    let w = e.web_login().await;
    // the binding to the host is off: a request to another host asks
    let mut st = e.app().settings.get();
    st.bind_host = false;
    e.app().settings.set(st).unwrap();
    // an HTTP request to a host: "always" exists for it
    let ask = |call: u64| {
        let c = Arc::clone(&c);
        tokio::spawn(async move {
            c.call::<Value>(
                "resolve",
                json!({"client": "alpha", "item": "test-item", "field": "token", "call_id": call,
                       "action": "http_request", "host": "api.other.test",
                       "details": {"scheme": "https", "method": "GET", "path": "/x"}}),
            )
            .await
        })
    };
    let h1 = ask(1);
    let id1 = first_pending(&e).await;
    let (st, v, _) = w
        .req_raw(
            "POST",
            &format!("/api/approvals/{id1}"),
            Some(json!({"decision": "allow_once"})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    let _ = h1.await;
    assert_eq!(e.verifier.prompts().len(), 1);
    let h2 = ask(2);
    let id2 = first_pending(&e).await;
    let (st, v, _) = w
        .req_raw(
            "POST",
            &format!("/api/approvals/{id2}"),
            Some(json!({"decision": "allow_always"})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    let _ = h2.await;
    assert_eq!(
        e.verifier.prompts().len(),
        2,
        "the window was verified, and \"always\" asked again"
    );
}
