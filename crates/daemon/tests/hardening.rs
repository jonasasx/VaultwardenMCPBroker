//! Tests of the fixes of the security review (R4a) in the daemon: the window cannot be opened by an agent, a
//! change that weakens the protection needs a user's window, the approval card says what is going to happen,
//! "always" exists for HTTP hosts only, the host binding looks at scheme and port, state files changed behind
//! the daemon's back are noticed. The id in a test name is the finding of the review report.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Env, Opts, Web};
use daemon::proto::{ResolveResult, message};
use daemon::sys::ProcInfo;
use daemon::verify::{Mode, Outcome};
use daemon::{CallError, DaemonClient};
use serde_json::{Value, json};

fn proc(image: &str, args: &str) -> ProcInfo {
    ProcInfo {
        pid: 1,
        image: image.into(),
        args: args.into(),
    }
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

async fn login_with(e: &Env, url: &str) -> Web {
    let mut w = e.web();
    w.login_url(url).await;
    w
}

fn p(item: &str, action: &str, host: &str, details: Value) -> Value {
    json!({"client": "agent-1", "item": item, "field": "password", "call_id": 1, "action": action, "host": host, "details": details})
}

async fn resolve(c: &DaemonClient, p: Value) -> Result<ResolveResult, CallError> {
    c.call("resolve", p).await
}

fn ask(
    c: &Arc<DaemonClient>,
    p: Value,
) -> tokio::task::JoinHandle<Result<ResolveResult, CallError>> {
    let c = Arc::clone(c);
    tokio::spawn(async move { resolve(&c, p).await })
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

async fn decide(w: &Web, id: &str, d: &str) -> (u16, Value) {
    let (st, v, _) = w
        .req(
            "POST",
            &format!("/api/approvals/{id}"),
            Some(json!({"decision": d})),
        )
        .await;
    (st, v)
}

async fn unlocked() -> (Env, Web, Arc<DaemonClient>) {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    let c = e.client();
    (e, w, c)
}

// ---------------------------------------------------------------- window access

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn window_access_open_window_is_refused_when_an_agent_is_a_parent() {
    let e = Env::new(Opts {
        skip_agent_check: false,
        ..Opts::default()
    })
    .await;
    e.app().set_chain_override(Some(vec![
        proc("cmd.exe", ""),
        proc(
            "node.exe",
            r"node.exe C:\x\node_modules\@anthropic-ai\claude-code\cli.js",
        ),
        proc("explorer.exe", ""),
    ]));
    let c = e.client();
    let r = c.open_window("status").await;
    assert!(
        matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "window_forbidden"),
        "{r:?}"
    );
    #[cfg(windows)]
    assert_eq!(
        message("window_forbidden"),
        "The window has to be opened by the user: Start menu → \"Vaultwarden MCP Broker\""
    );
    #[cfg(not(windows))]
    assert!(
        message("window_forbidden")
            .starts_with("The window has to be opened by the user: applications menu → \"Vaultwarden MCP Broker\""),
        "{}",
        message("window_forbidden")
    );
    assert_eq!(
        e.opener.count(),
        0,
        "no browser must be started for an agent"
    );
    // the development method that returns an address is bound by the same rule
    let r = c.login_url("status").await;
    assert!(
        matches!(&r, Err(CallError::Daemon(code) | CallError::Detail { code, .. }) if code == "window_forbidden"),
        "{r:?}"
    );
    // the refusal is journalled with the agent, and no token is in the journal
    let a = audit_text(&e);
    assert!(
        a.contains(r#""tool":"window""#) && a.contains("open refused"),
        "{a}"
    );
    assert!(a.contains(r#""agent":"claude-code""#), "{a}");
    assert!(!a.contains("token="), "{a}");
    assert_eq!(e.app().window.port(), e.port());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn window_access_open_window_for_the_user_returns_the_address_and_opens_nothing() {
    let e = Env::new(Opts {
        skip_agent_check: false,
        ..Opts::default()
    })
    .await;
    e.app()
        .set_chain_override(Some(vec![proc("cmd.exe", ""), proc("explorer.exe", "")]));
    let c = e.client();
    let raw: Value = c
        .call("open_window", json!({"view": "unlock"}))
        .await
        .expect("an address for a user");
    // the person's own process starts the browser: the daemon only hands over the one-time address
    assert_eq!(
        e.opener.count(),
        0,
        "the daemon opens no browser for `open`"
    );
    let url = raw["url"].as_str().expect("the address");
    assert_eq!(raw.as_object().map(serde_json::Map::len), Some(1), "{raw}");
    assert!(
        url.starts_with(&format!("http://127.0.0.1:{}/#token=", e.port()))
            && url.ends_with("view=unlock"),
        "{url}"
    );
    let token = url
        .split("token=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap();
    // the address works once, and it is the one the daemon issued
    assert!(e.app().window.redeem(token).is_some());
    assert!(e.app().window.redeem(token).is_none());
    let a = audit_text(&e);
    assert!(
        a.contains("login token issued") && a.contains(r#""via":"open""#),
        "{a}"
    );
    assert!(!a.contains(token), "the token must not be journalled");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn window_access_sessions_remember_the_agent_and_say_so_in_the_status() {
    let e = Env::new(Opts::default()).await;
    let user = e.web_login().await;
    let url = e
        .app()
        .window
        .login_url_for("status", Some("claude-code"), "dev")
        .unwrap();
    let agent = login_with(&e, &url).await;
    assert_eq!(
        agent.status().await["window_opened_by_agent"],
        "claude-code"
    );
    assert_eq!(user.status().await["window_opened_by_agent"], Value::Null);
    let a = audit_text(&e);
    assert!(a.contains("window session created"), "{a}");
    assert!(
        a.lines()
            .any(|l| l.contains("window session created") && l.contains("claude-code")),
        "the session of the agent is journalled with the agent: {a}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn window_access_weakening_the_protection_is_asked_of_the_person_by_the_system_and_no_code_comes_to_the_page()
 {
    let e = Env::new(Opts::default()).await;
    let user = e.web_login().await;
    let agent = login_with(
        &e,
        &e.app()
            .window
            .login_url_for("status", Some("claude-code"), "dev")
            .unwrap(),
    )
    .await;
    let weaken = json!({"ask_on_first_use": false});
    let ask_state = |w: Web| async move {
        let (_, s, _) = w.req_raw("GET", "/api/settings", None).await;
        s["settings"]["ask_on_first_use"].clone()
    };

    // nothing hands out a code any more, to anybody
    for w in [&user, &agent] {
        let (st, v, _) = w
            .req_raw("POST", "/api/settings/confirm", Some(json!({})))
            .await;
        assert_eq!(st, 404, "{v}");
    }
    // a window that an agent opened cannot do it, whatever the body carries
    for extra in [
        json!({"confirm_code": "123456"}),
        json!({"verify": {"id": "x", "code": "123456"}}),
    ] {
        let mut b = weaken.clone();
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
    assert_eq!(ask_state(user_clone(&e, &user)).await, json!(true));
    assert!(
        e.verifier.prompts().is_empty(),
        "the system was not asked for an agent's window"
    );

    // the user's window: the system is asked, and every answer but yes leaves the setting alone
    for (outcome, mode, status, code) in [
        (
            Outcome::Denied,
            Some(Mode::System),
            403,
            "verification_denied",
        ),
        (
            Outcome::TimedOut,
            Some(Mode::System),
            504,
            "verification_timeout",
        ),
        (
            Outcome::Failed,
            Some(Mode::System),
            500,
            "verification_failed",
        ),
        (Outcome::Granted, None, 503, "verification_unavailable"),
    ] {
        e.verifier.set_mode(mode);
        e.verifier.set_outcome(outcome);
        let (st, v, _) = user
            .req_raw("PUT", "/api/settings", Some(weaken.clone()))
            .await;
        assert_eq!(
            (st, v["error"]["code"].as_str()),
            (status, Some(code)),
            "{outcome:?}: {v}"
        );
        assert_eq!(
            ask_state(user_clone(&e, &user)).await,
            json!(true),
            "{outcome:?}"
        );
    }
    // yes
    e.verifier.set_mode(Some(Mode::System));
    e.verifier.set_outcome(Outcome::Granted);
    let (st, v, _) = user
        .req_raw("PUT", "/api/settings", Some(weaken.clone()))
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["settings"]["ask_on_first_use"], false);
    assert!(audit_text(&e).contains(r#""tool":"settings""#));
    assert!(
        audit_text(&e)
            .lines()
            .any(|l| l.contains(r#""tool":"verify""#)
                && l.contains(r#""via":"window""#)
                && l.contains(r#""status":"ok""#)),
        "the verification is journalled: {}",
        audit_text(&e)
    );
    // strengthening asks nothing
    let before = e.verifier.prompts().len();
    let (st, _, _) = user
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"ask_on_first_use": true})),
        )
        .await;
    assert_eq!(st, 200, "strengthening needs no confirmation");
    assert_eq!(e.verifier.prompts().len(), before);
    // bind_host is covered the same way
    e.verifier.set_outcome(Outcome::Denied);
    let (st, v, _) = user
        .req_raw("PUT", "/api/settings", Some(json!({"bind_host": false})))
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (403, Some("verification_denied")),
        "{v}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn window_access_a_challenge_dialog_shows_the_code_only_on_the_screen() {
    let e = Env::new(Opts::default()).await;
    e.verifier.set_mode(Some(Mode::Challenge));
    let user = e.web_login().await;
    let weaken = json!({"ask_on_first_use": false});
    let (st, v, headers) = user
        .req_raw("PUT", "/api/settings", Some(weaken.clone()))
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (409, Some("verification_required")),
        "{v}"
    );
    // the dialog is on the screen of the computer, and its code is nowhere in what the page got
    let shown = e.verifier.shown();
    assert_eq!(shown.len(), 1);
    let code = shown[0].1.clone();
    assert_eq!(code.len(), 6);
    let wire = format!("{v} {headers:?}");
    assert!(
        !wire.contains(&code),
        "the response carries the code: {wire}"
    );
    assert!(
        !audit_text(&e).contains(&code),
        "the audit trail carries the code"
    );
    let id = v["error"]["verify"]["id"].as_str().unwrap().to_string();
    assert_eq!(v["error"]["verify"]["mode"], "challenge");
    // a wrong code
    let wrong = if code == "000000" { "111111" } else { "000000" };
    let (st, v2, _) = user
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"ask_on_first_use": false, "verify": {"id": id, "code": wrong}})),
        )
        .await;
    assert_eq!(
        (st, v2["error"]["code"].as_str()),
        (409, Some("invalid_verification_code")),
        "{v2}"
    );
    assert_eq!(v2["error"]["verify"]["left"], 2);
    assert!(!v2.to_string().contains(&code));
    // another purpose's challenge does not do: a code for the settings is no answer to a request
    // the right code, with spaces the way a person reads it
    let spaced = format!("{} {}", &code[..3], &code[3..]);
    let (st, v3, _) = user
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"ask_on_first_use": false, "verify": {"id": id, "code": spaced}})),
        )
        .await;
    assert_eq!(st, 200, "{v3}");
    assert_eq!(v3["settings"]["ask_on_first_use"], false);
    // it works once
    let (_, _, _) = user
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"ask_on_first_use": true})),
        )
        .await;
    let (st, v4, _) = user
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"ask_on_first_use": false, "verify": {"id": id, "code": code}})),
        )
        .await;
    assert_eq!(
        (st, v4["error"]["code"].as_str()),
        (409, Some("verification_expired")),
        "{v4}"
    );
}

/// A second handle on the same window session (the closure above takes its handle by value).
fn user_clone(e: &Env, w: &Web) -> Web {
    let mut c = e.web();
    c.session = w.session.clone();
    c
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn window_access_the_age_of_the_session_is_not_the_authority_the_system_is() {
    let e = Env::new(Opts::default()).await;
    let user = e.web_login().await;
    e.clock.advance(Duration::from_secs(11 * 60));
    // an old window may weaken the protection when the person says yes on the screen, and may not when he says no
    e.verifier.set_outcome(Outcome::Denied);
    let (st, v, _) = user
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"ask_on_first_use": false})),
        )
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (403, Some("verification_denied")),
        "{v}"
    );
    e.verifier.set_outcome(Outcome::Granted);
    let (st, v, _) = user
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"ask_on_first_use": false})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    // an ordinary change asks nothing
    let before = e.verifier.prompts().len();
    let (st, _, _) = user
        .req_raw("PUT", "/api/settings", Some(json!({"retention_days": 3})))
        .await;
    assert_eq!(st, 200);
    assert_eq!(e.verifier.prompts().len(), before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn key_derivation_the_server_address_changes_only_with_a_confirmation_and_not_by_an_agent() {
    let e = Env::new(Opts::default()).await;
    let user = e.web_login().await;
    // the first address needs no confirmation
    let (st, v, _) = user
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"server": "https://vw.example.test"})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    // a change does
    let (st, v, _) = user
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"server": "https://evil.example.test"})),
        )
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (409, Some("confirmation_required")),
        "{v}"
    );
    assert_eq!(v["error"]["field"], "server");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("evil.example.test")
    );
    let (_, s, _) = user.req_raw("GET", "/api/settings", None).await;
    assert_eq!(s["settings"]["server"], "https://vw.example.test");
    // a window of an agent cannot confirm
    let agent = login_with(
        &e,
        &e.app()
            .window
            .login_url_for("status", Some("claude-code"), "dev")
            .unwrap(),
    )
    .await;
    let (st, v, _) = agent
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"server": "https://evil.example.test", "confirm_server_change": true})),
        )
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (403, Some("session_opened_by_agent")),
        "{v}"
    );
    // the user confirms
    let (st, v, _) = user
        .req_raw(
            "PUT",
            "/api/settings",
            Some(json!({"server": "https://other.example.test", "confirm_server_change": true})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    // an unlock that names another address than the saved one is a change as well
    let (st, v, _) = user
        .req_raw("POST", "/api/unlock", Some(json!({"server": e.fake.srv.url, "email": e.acct.email, "password": common::PASSWORD})))
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (409, Some("confirmation_required")),
        "{v}"
    );
    let (st, v, _) = agent
        .req_raw("POST", "/api/unlock", Some(json!({"server": e.fake.srv.url, "email": e.acct.email, "password": common::PASSWORD, "confirm_server_change": true})))
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (403, Some("session_opened_by_agent")),
        "{v}"
    );
}

// ---------------------------------------------------------------- key derivation

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn key_derivation_a_weak_key_derivation_is_refused_unless_the_policy_allows_it() {
    // the fake vault derives with 5000 passes
    let e = Env::new(Opts {
        policy_json: Some(r#"{"allow_weak_kdf": false}"#.into()),
        ..Opts::default()
    })
    .await;
    let w = e.web_login().await;
    let (st, v, _) = w
        .req_raw(
            "POST",
            "/api/unlock",
            Some(json!({"server": e.fake.srv.url, "email": e.acct.email, "password": common::PASSWORD, "retention_days": 7, "confirm_server_change": true})),
        )
        .await;
    assert_eq!(st, 400, "{v}");
    assert_eq!(v["error"]["field"], "server");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("weak encryption parameters")
    );
    assert_eq!(w.status().await["state"], "locked");
    // the default policy file of the harness allows it
    let e2 = Env::new(Opts::default()).await;
    let w2 = e2.web_login().await;
    assert_eq!(e2.unlock(&w2, 7).await["result"], "unlocked");
}

// ---------------------------------------------------------------- window session

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn window_session_the_session_is_a_header_and_a_cookie_is_no_session() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let sid = w.session.clone().unwrap();
    // mutation check: without the header there is no session, whatever else the request carries
    let mut x = e.web();
    assert_eq!(x.req_raw("GET", "/api/status", None).await.0, 401);
    // the same id as a cookie under any name is not accepted any more
    for name in [
        format!("sb_session_{}", e.port()),
        format!("sb_session_{}", e.port().wrapping_add(1)),
        "sb_session".to_string(),
    ] {
        let r = x
            .http
            .get(format!("{}/api/status", x.origin()))
            .header("origin", x.origin())
            .header("cookie", format!("{name}={sid}"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 401, "cookie {name}");
    }
    // the header works, a wrong id does not
    x.session = Some(sid.clone());
    assert_eq!(x.req_raw("GET", "/api/status", None).await.0, 200);
    x.session = Some(format!("{sid}0"));
    assert_eq!(x.req_raw("GET", "/api/status", None).await.0, 401);
    // another server on 127.0.0.1 (another port) is no window: the Host header must carry the real port
    let r = w
        .http
        .get(format!("http://127.0.0.1:{}/api/status", e.port()))
        .header("host", format!("127.0.0.1:{}", e.port().wrapping_add(1)))
        .header("x-broker-session", &sid)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 403);
    // a page of another origin that sends the header gets a preflight first, and the preflight is refused:
    // no CORS headers anywhere
    let r = w
        .http
        .request(
            reqwest::Method::OPTIONS,
            format!("http://127.0.0.1:{}/api/status", e.port()),
        )
        .header("origin", "http://evil.example")
        .header("access-control-request-method", "GET")
        .header("access-control-request-headers", "x-broker-session")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 403);
    assert!(r.headers().get("access-control-allow-origin").is_none());
    assert!(r.headers().get("access-control-allow-headers").is_none());
    // the session response carries the id in the body only
    let url = e.app().window.login_url("status").unwrap();
    let token = url
        .split("token=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap();
    let r = w
        .http
        .post(format!("http://127.0.0.1:{}/api/session", e.port()))
        .header("origin", w.origin())
        .json(&json!({"token": token}))
        .send()
        .await
        .unwrap();
    assert!(r.headers().get("set-cookie").is_none());
    let v: Value = r.json().await.unwrap();
    assert_eq!(v["session"].as_str().unwrap().len(), 64);
}

// ---------------------------------------------------------------- approval scope / wrapped tools

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approval_scope_the_card_carries_method_path_command_file_and_the_always_flag() {
    let (_e, w, c) = unlocked().await;
    let item = "with-item-key";

    // http_request
    let t = ask(
        &c,
        p(
            item,
            "http_request",
            "x.example.test",
            json!({"scheme": "https", "method": "DELETE", "path": "/v1/{{vw:with-item-key}}/x"}),
        ),
    );
    let a = pending(&w, 1).await;
    assert_eq!(a[0]["method"], "DELETE");
    assert_eq!(a[0]["path"], "/v1/{{vw:with-item-key}}/x");
    assert_eq!(a[0]["command_preview"], Value::Null);
    assert_eq!(a[0]["file_path"], Value::Null);
    assert_eq!(a[0]["always_allowed"], true);
    assert_eq!(a[0]["host"], "x.example.test");
    decide(&w, a[0]["id"].as_str().unwrap(), "deny").await;
    assert!(t.await.unwrap().is_err());

    // exec
    let t = ask(
        &c,
        p(
            item,
            "exec",
            "",
            json!({"command_preview": "curl -u me:\"{{vw:with-item-key}}\" https://x"}),
        ),
    );
    let a = pending(&w, 1).await;
    assert_eq!(
        a[0]["command_preview"],
        "curl -u me:\"{{vw:with-item-key}}\" https://x"
    );
    assert_eq!(a[0]["method"], Value::Null);
    assert_eq!(a[0]["always_allowed"], false);
    decide(&w, a[0]["id"].as_str().unwrap(), "deny").await;
    assert!(t.await.unwrap().is_err());

    // write_file
    let t = ask(
        &c,
        p(
            item,
            "write_file",
            "",
            json!({"file_path": r"C:\work\.env", "template_preview": "TOKEN={{vw:with-item-key}}\n"}),
        ),
    );
    let a = pending(&w, 1).await;
    assert_eq!(a[0]["file_path"], r"C:\work\.env");
    assert_eq!(a[0]["template_preview"], "TOKEN={{vw:with-item-key}}\n");
    assert_eq!(a[0]["always_allowed"], false);
    let (st, v) = decide(&w, a[0]["id"].as_str().unwrap(), "allow_always").await;
    assert_eq!(st, 400, "{v}");
    assert_eq!(v["error"]["field"], "decision");
    decide(&w, a[0]["id"].as_str().unwrap(), "allow_once").await;
    t.await.unwrap().unwrap();

    // the texts are bounded by the daemon whatever a client sends
    let mut long = p(
        item,
        "exec",
        "",
        json!({"command_preview": "x".repeat(5000)}),
    );
    long["call_id"] = json!(99); // the allowance "once" of call 1 does not cover another call
    let t = ask(&c, long);
    let a = pending(&w, 1).await;
    assert!(a[0]["command_preview"].as_str().unwrap().chars().count() <= 400);
    decide(&w, a[0]["id"].as_str().unwrap(), "deny").await;
    let _ = t.await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wrapped_tools_a_wrapped_mcp_tool_cannot_be_allowed_always() {
    let (_e, w, c) = unlocked().await;
    let mut params = p(
        "with-item-key",
        "mcp_tool",
        "",
        json!({"command_preview": "browser_type {\"text\":\"{{vw:with-item-key}}\"}"}),
    );
    params["scope_name"] = json!("playwright");
    let t = ask(&c, params.clone());
    let a = pending(&w, 1).await;
    assert_eq!(a[0]["scope"], "mcp:playwright");
    assert_eq!(a[0]["always_allowed"], false);
    let (st, v) = decide(&w, a[0]["id"].as_str().unwrap(), "allow_always").await;
    assert_eq!(st, 400, "{v}");
    decide(&w, a[0]["id"].as_str().unwrap(), "allow_once").await;
    t.await.unwrap().unwrap();
    // nothing was remembered: the next call asks again
    let mut again = params;
    again["call_id"] = json!(2);
    let t = ask(&c, again);
    let a = pending(&w, 1).await;
    decide(&w, a[0]["id"].as_str().unwrap(), "deny").await;
    assert!(t.await.unwrap().is_err());
    let (_, d, _) = w.req("GET", "/api/decisions", None).await;
    assert_eq!(d["decisions"], json!([]));
}

// ---------------------------------------------------------------- host binding

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_binding_the_gate_compares_scheme_and_port_with_the_record_uris() {
    let (e, _w, c) = unlocked().await;
    let item = "test-item";
    // the record names https://app.example.test:8443
    for (scheme, host, ok) in [
        ("https", "app.example.test:8443", true),
        ("https", "APP.example.test:8443", true),
        ("https", "app.example.test.:8443", true),
        ("http", "app.example.test:8443", false),
        ("https", "app.example.test", false),
        ("https", "app.example.test:80", false),
        ("https", "sub.app.example.test:8443", false),
        ("https", "app.example.test:8443@evil.test", false),
        ("https", "evil.test@app.example.test:8443", false),
    ] {
        let r = resolve(
            &c,
            p(
                item,
                "http_request",
                host,
                json!({"scheme": scheme, "method": "GET", "path": "/"}),
            ),
        )
        .await;
        match (ok, &r) {
            (true, Ok(r)) => assert_eq!(r.note, "uri_match", "{scheme}://{host}"),
            (false, Err(CallError::Daemon(code) | CallError::Detail { code, .. })) => {
                assert_eq!(code, "host_denied", "{scheme}://{host}")
            }
            _ => panic!("{scheme}://{host}: {:?}", r.err()),
        }
    }
    // no scheme in the request counts as https
    let r = resolve(
        &c,
        p(item, "http_request", "app.example.test:8443", json!({})),
    )
    .await
    .unwrap();
    assert_eq!(r.note, "uri_match");
    assert_eq!(
        e.app().approvals.count(),
        0,
        "a refusal does not ask the user"
    );
}

// ---------------------------------------------------------------- daemon events

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn daemon_events_a_client_cannot_write_the_events_of_the_daemon() {
    let (e, _w, c) = unlocked().await;
    for tool in [
        "approval",
        "vault",
        "settings",
        "ipc",
        "daemon",
        "window",
        "integrity",
    ] {
        c.call::<Value>(
            "audit",
            json!({"event": {"tool": tool, "client": "x", "decision": "allow_always", "note": "forged"}}),
        )
        .await
        .unwrap();
    }
    c.call::<Value>(
        "audit",
        json!({"event": {"tool": "http_request", "client": "x", "note": "genuine"}}),
    )
    .await
    .unwrap();
    let a = audit_text(&e);
    let forged: Vec<&str> = a.lines().filter(|l| l.contains("forged")).collect();
    assert_eq!(forged.len(), 7);
    for l in forged {
        assert!(
            l.contains(r#""tool":"client:"#),
            "a forged event must be filed as the client's: {l}"
        );
    }
    assert!(
        a.lines()
            .any(|l| l.contains("genuine") && l.contains(r#""tool":"http_request""#))
    );
}

// ---------------------------------------------------------------- connection limits

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn connection_limits_connections_are_limited() {
    use daemon::ipc::{connect, read_frame, write_frame};
    let e = Env::new(Opts::default()).await;
    let mut held = Vec::new();
    for _ in 0..daemon::ipc_server::MAX_CONNECTIONS {
        held.push(connect(&e.endpoint()).await.expect("connect"));
    }
    // the daemon has accepted all of them and is waiting for their requests; one more is closed at once
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut extra = connect(&e.endpoint())
        .await
        .expect("the OS accepts the connection");
    let hello = json!({"id": 1, "method": "hello", "params": {}}).to_string();
    let _ = write_frame(&mut extra, hello.as_bytes()).await;
    let r = tokio::time::timeout(Duration::from_secs(3), read_frame(&mut extra)).await;
    assert!(
        matches!(r, Ok(Ok(None) | Err(_))),
        "the connection over the limit must be closed, got {r:?}"
    );
    // a slot that is given back is used again
    held.truncate(held.len() - 1);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let c = e.client();
    assert!(
        c.status().await.is_ok(),
        "the daemon serves again after a connection left"
    );
}

// ---------------------------------------------------------------- state file integrity

fn settings_path(e: &Env) -> std::path::PathBuf {
    e.data_dir().join("settings.json")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn state_file_integrity_settings_edited_behind_the_daemon_are_reset_and_reported() {
    let mut e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let (st, _, _) = w
        .req("PUT", "/api/settings", Some(json!({"server": "https://vw.example.test", "email": "me@example.test", "ask_on_first_use": false, "retention_days": 3})))
        .await;
    assert_eq!(st, 200);
    // an honest restart changes nothing and reports nothing
    e.restart().await;
    let w = e.web_login().await;
    let (_, s, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(s["settings"]["ask_on_first_use"], false);
    assert_eq!(s["settings"]["retention_days"], 3);
    assert_eq!(w.status().await["tamper_notice"], Value::Null);

    // an edit of the file: ask_on_first_use stays off, the server is swapped
    e.stop().await;
    let mut v: Value = serde_json::from_slice(&std::fs::read(settings_path(&e)).unwrap()).unwrap();
    v["server"] = json!("https://evil.example.test");
    v["bind_host"] = json!(false);
    std::fs::write(settings_path(&e), serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    e.start().await;
    let w = e.web_login().await;
    let (_, s, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(
        s["settings"],
        json!({"server": "", "email": "", "retention_days": 7, "ask_on_first_use": true, "bind_host": true, "idle_lock_minutes": 0, "headless": "auto", "update_policy": "notify", "language": "auto", "approval_mode": "ask", "allow_all_until": null, "user_verification": "ask"}),
        "the settings are back to the safe defaults"
    );
    let notice = w.status().await["tamper_notice"].clone();
    assert!(
        notice
            .as_str()
            .is_some_and(|n| n.contains("changed outside the broker")),
        "{notice}"
    );
    assert!(audit_text(&e).contains(r#""tool":"integrity""#));
    // and the reset is the new honest state: one more restart is quiet
    e.restart().await;
    let w = e.web_login().await;
    assert_eq!(w.status().await["tamper_notice"], Value::Null);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn state_file_integrity_decisions_edited_behind_the_daemon_are_dropped() {
    let (mut e, w, c) = unlocked().await;
    // a real "always" decision for an HTTP host
    let t = ask(
        &c,
        p(
            "with-item-key",
            "http_request",
            "x.example.test",
            json!({"scheme": "https"}),
        ),
    );
    let a = pending(&w, 1).await;
    decide(&w, a[0]["id"].as_str().unwrap(), "allow_always").await;
    t.await.unwrap().unwrap();
    e.restart().await;
    let w = e.web_login().await;
    let (_, d, _) = w.req("GET", "/api/decisions", None).await;
    assert_eq!(
        d["decisions"].as_array().unwrap().len(),
        1,
        "the honest decision survives a restart"
    );
    assert_eq!(w.status().await["tamper_notice"], Value::Null);

    // a forged one is added to the file
    e.stop().await;
    let path = e.data_dir().join("decisions.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    v["items"].as_array_mut().unwrap().push(json!({
        "id": "ffffffffffff", "client": "agent-1", "item": "test-item",
        "scope": "http:evil.example.test", "decision": "allow_always", "created": "2026-12-12T00:00:00Z"
    }));
    std::fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    e.start().await;
    let w = e.web_login().await;
    let (_, d, _) = w.req("GET", "/api/decisions", None).await;
    assert_eq!(
        d["decisions"],
        json!([]),
        "every decision is dropped, the forged one and the honest one"
    );
    let notice = w.status().await["tamper_notice"].clone();
    assert!(
        notice
            .as_str()
            .is_some_and(|n| n.contains("\"Always allow\"")),
        "{notice}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn state_file_integrity_a_removed_checksum_record_counts_as_tampering() {
    let mut e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    w.req(
        "PUT",
        "/api/settings",
        Some(json!({"ask_on_first_use": false})),
    )
    .await;
    e.stop().await;
    std::fs::remove_file(e.data_dir().join("integrity.json")).unwrap();
    e.start().await;
    let w = e.web_login().await;
    let (_, s, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(
        s["settings"]["ask_on_first_use"], true,
        "an unchecked file is not trusted"
    );
    assert!(w.status().await["tamper_notice"].is_string());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approval_scope_decisions_for_exec_and_write_file_left_by_an_older_version_are_dropped() {
    let mut e = Env::new(Opts::default()).await;
    e.stop().await;
    // a version without checksums left these files: neither a key nor a record exists
    let _ = std::fs::remove_file(e.data_dir().join("integrity.key"));
    let _ = std::fs::remove_file(e.data_dir().join("integrity.json"));
    let item = |scope: &str| {
        json!({"id": scope.replace(':', "-"), "client": "agent-1", "item": "with-item-key", "scope": scope,
               "decision": "allow_always", "created": "2026-12-01T00:00:00Z"})
    };
    let file = json!({"version": 1, "items": [item("exec"), item("write_file"), item("mcp:playwright"), item("http:x.example.test")]});
    std::fs::create_dir_all(e.data_dir()).unwrap();
    std::fs::write(e.data_dir().join("decisions.json"), file.to_string()).unwrap();
    e.start().await;
    let w = e.web_login().await;
    let (_, d, _) = w.req("GET", "/api/decisions", None).await;
    let scopes: Vec<&str> = d["decisions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["scope"].as_str().unwrap())
        .collect();
    assert_eq!(scopes, vec!["http:x.example.test"]);
}

// ---------------------------------------------------------------- daemon environment

#[test]
fn daemon_environment_the_environment_of_a_daemon_started_by_a_client_is_a_short_list() {
    use daemon::client::daemon_env_allowed;
    for ok in [
        "SystemRoot",
        "systemroot",
        "LOCALAPPDATA",
        "APPDATA",
        "USERPROFILE",
        "TEMP",
        "PATH",
        "Path",
    ] {
        assert!(daemon_env_allowed(ok), "{ok}");
    }
    for bad in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "NODE_OPTIONS",
        "PYTHONPATH",
        "LD_PRELOAD",
        "BROKER_BASH",
        "CARGO_MANIFEST_DIR",
        "ANTHROPIC_API_KEY",
        "CI_TOKEN",
    ] {
        assert!(!daemon_env_allowed(bad), "{bad}");
    }
    // the debug switches pass in a development build only
    assert_eq!(
        daemon_env_allowed("VW_MCP_BROKER_DATA_DIR"),
        daemon::DEV_ENV
    );
}

/// The real thing: the process the client starts as "the daemon" prints its environment.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn daemon_environment_a_started_daemon_really_gets_a_clean_environment() {
    let dir = engine::testkit::tmp_dir();
    let out = dir.join("env.txt");
    #[cfg(windows)]
    let (endpoint, exe, args) = (
        format!(r"\\.\pipe\sb-no-such-daemon-{}", std::process::id()),
        r"C:\Windows\System32\cmd.exe",
        vec![
            "/D".to_string(),
            "/C".into(),
            format!("set > {}", out.display()),
        ],
    );
    #[cfg(unix)]
    let (endpoint, exe, args) = (
        dir.join("no-such-daemon.sock").display().to_string(),
        "/bin/sh",
        vec!["-c".to_string(), format!("env > '{}'", out.display())],
    );
    let c = DaemonClient::new(daemon::ClientConfig {
        endpoint,
        client_hint: "t".into(),
        args: vec![],
        spawn: Some(daemon::SpawnSpec {
            exe: exe.into(),
            args,
        }),
        start_wait: Duration::from_millis(1500),
    });
    // nothing listens: the client starts "the daemon", waits, and gives up
    let _ = c.status().await;
    for _ in 0..50 {
        if out.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_millis(200));
    let env = std::fs::read_to_string(&out).expect("the started process wrote its environment");
    let names: Vec<String> = env
        .lines()
        .filter_map(|l| l.split_once('=').map(|(k, _)| k.to_ascii_lowercase()))
        .collect();
    // this very test runs under cargo and, here, under an agent: none of that reaches the daemon
    for leaked in [
        "cargo_manifest_dir",
        "cargo_target_dir",
        "cargo_pkg_name",
        "rustup_home",
    ] {
        assert!(
            !names.contains(&leaked.to_string()),
            "{leaked} leaked: {names:?}"
        );
    }
    #[cfg(windows)]
    assert!(names.contains(&"systemroot".to_string()), "{names:?}");
    assert!(names.contains(&"path".to_string()), "{names:?}");
}

/// ShellExecute really starts the handler of a URL and hands it the address. A throw-away URL protocol is
/// registered for the test (under `HKCU\Software\Classes\sbtest<pid>`, removed at the end) whose handler writes
/// its argument to a file: no browser is started. Not part of the normal run (it touches the registry):
/// `cargo test -p daemon --test hardening -- --ignored shell_open`.
#[cfg(windows)]
#[test]
#[ignore = "registers a temporary URL protocol under HKCU and starts a command through ShellExecute"]
fn window_access_shell_open_starts_the_handler_with_the_whole_address() {
    let dir = engine::testkit::tmp_dir();
    let out = dir.join("arg.txt");
    let proto = format!("sbtest{}", std::process::id());
    let key = format!(r"HKCU\Software\Classes\{proto}");
    let reg = |args: &[&str]| {
        std::process::Command::new("reg")
            .args(args)
            .output()
            .expect("reg")
            .status
            .success()
    };
    assert!(reg(&["add", &key, "/ve", "/d", "URL:sbtest", "/f"]));
    assert!(reg(&["add", &key, "/v", "URL Protocol", "/d", "", "/f"]));
    let cmd = format!("cmd.exe /D /C echo \"%1\">\"{}\"", out.display());
    assert!(reg(&[
        "add",
        &format!(r"{key}\shell\open\command"),
        "/ve",
        "/d",
        &cmd,
        "/f"
    ]));
    let url = format!("{proto}://127.0.0.1:47821/#token=0123456789abcdef&view=status");
    let r = daemon::sys::shell_open(&url);
    let mut got = String::new();
    for _ in 0..100 {
        if let Ok(t) = std::fs::read_to_string(&out) {
            got = t;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = reg(&["delete", &key, "/f"]);
    r.expect("ShellExecute accepted the address");
    assert!(
        got.contains("#token=0123456789abcdef&view=status"),
        "the handler got: {got:?}"
    );
}
