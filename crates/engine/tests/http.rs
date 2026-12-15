//! `http_request` against the scripted test server (port of `http_test.go`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use engine::testkit::{
    T_LOGIN, T_PASSWORD, T_TOKEN, TEnv, TOpt, encs, host_of, require_no_leak, trunc,
};
use engine::{ACTION_HTTP, Decision, Settings};
use serde_json::json;

fn squash(s: &str) -> String {
    s.replace(' ', "")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bearer_basic_query_json() {
    let x = TEnv::new();
    let a = x.srv.a_url.clone();
    let cases = [
        (
            "bearer",
            json!({"method": "GET", "url": format!("{a}/bearer"), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}),
            r#""ok":"bearer""#,
        ),
        (
            "basic",
            json!({"method": "GET", "url": format!("{a}/basic"), "basic_auth": {"username": "{{vw:sample-item:login}}", "password": "{{vw:sample-item}}"}}),
            r#""ok":"basic""#,
        ),
        (
            "query-in-url",
            json!({"method": "GET", "url": format!("{a}/query?token={{{{vw:sample-item:token}}}}")}),
            r#""ok":"query""#,
        ),
        (
            "query-arg",
            json!({"method": "GET", "url": format!("{a}/query"), "query": {"token": "{{vw:sample-item:token}}"}}),
            r#""ok":"query""#,
        ),
        (
            "json",
            json!({"method": "POST", "url": format!("{a}/json"), "json": {"user": "{{vw:sample-item:login}}", "nested": [{"password": "{{vw:sample-item}}"}], "password": "{{vw:sample-item}}"}}),
            r#""ok":"json""#,
        ),
        (
            "special-header",
            json!({"method": "GET", "url": format!("{a}/special"), "headers": {"X-V": "{{vw:sample-item:special}}"}}),
            r#""ok":"special""#,
        ),
    ];
    for (name, args, want) in cases {
        let (text, is_err) = x.call("http_request", args).await;
        assert!(
            !is_err && text.contains(r#""status": 200"#) && squash(&text).contains(want),
            "{name}: {is_err} {}",
            trunc(&text, 300)
        );
        require_no_leak(name, &text);
    }
    // the login is not a secret and stays visible; the password is hidden
    let (text, _) = x
        .call("http_request", json!({"method": "POST", "url": format!("{a}/echo"), "json": {"who": "{{vw:sample-item:login}}", "pw": "{{vw:sample-item}}"}}))
        .await;
    assert!(
        text.contains(T_LOGIN),
        "login must stay visible: {}",
        trunc(&text, 300)
    );
    require_no_leak("echo-body", &text);
    require_no_leak("audit", &x.audit_text());
    // the server really received the values
    let log = x.srv.log();
    assert!(
        log.iter()
            .any(|l| l.header("authorization") == Some(&format!("Bearer {T_TOKEN}"))),
        "server did not get the token"
    );
    for l in &log {
        let all = format!("{}{}", l.url, String::from_utf8_lossy(&l.body));
        assert!(
            !all.contains("{{vw:"),
            "placeholder literal reached the server: {all}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn echo_in_nine_encodings() {
    let x = TEnv::new();
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/echo", x.srv.a_url), "query": {"token": "{{vw:sample-item:token}}"},
                   "headers": {"Authorization": "Bearer {{vw:sample-item:token}}", "X-P": "{{vw:sample-item}}"}}),
        )
        .await;
    assert!(!is_err, "{text}");
    for v in [T_TOKEN, T_PASSWORD] {
        for (k, e) in encs(v) {
            assert!(
                !text.contains(&e),
                "encoding {k} of {} stayed in the answer",
                &v[..6]
            );
        }
    }
    assert!(
        text.contains("[REDACTED:sample-item:token]"),
        "no mask: {}",
        trunc(&text, 200)
    );
    assert!(
        text.contains("sid=<hidden>") && !text.contains("other=plain1"),
        "Set-Cookie: {}",
        trunc(&text, 600)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn redirects() {
    let x = TEnv::new();
    let a = x.srv.a_url.clone();
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{a}/redirect-other"),
                   "headers": {"Authorization": "Bearer {{vw:sample-item:token}}", "X-Api-Key": "{{vw:sample-item:token}}", "Cookie": "a=b", "X-Custom": "{{vw:sample-item:token}}"}}),
        )
        .await;
    assert!(!is_err, "{text}");
    let t = squash(&text);
    for want in [
        r#""has_authorization":false"#,
        r#""has_x_api_key":false"#,
        r#""has_cookie":false"#,
        r#""leaked":false"#,
    ] {
        assert!(
            t.contains(want),
            "secret headers went to another origin ({want}): {text}"
        );
    }
    for l in x.srv.log().iter().filter(|l| l.who == "B") {
        assert!(
            l.header("x-custom").is_none(),
            "substituted header reached the other origin"
        );
    }
    // the same origin keeps the header
    let (text, _) = x
        .call("http_request", json!({"method": "GET", "url": format!("{a}/redirect-same"), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}))
        .await;
    assert!(
        squash(&text).contains(r#""ok":"bearer""#),
        "redirect-same: {text}"
    );
    // a 307 to another origin with a secret body is not followed
    let before = x.srv.log_for("B");
    let (text, _) = x
        .call("http_request", json!({"method": "POST", "url": format!("{a}/redirect-other-307"), "json": {"password": "{{vw:sample-item}}"}}))
        .await;
    assert_eq!(
        x.srv.log_for("B"),
        before,
        "307 with a secret body reached the other origin"
    );
    assert!(text.contains("not followed"), "no note: {text}");
    require_no_leak("redirects", &text);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn limits_and_errors() {
    let x = TEnv::new();
    let a = x.srv.a_url.clone();
    // big answer: the token at the start is scrubbed, the body is cut
    let (text, is_err) = x
        .call("http_request", json!({"method": "GET", "url": format!("{a}/big?kb=5120"), "headers": {"X-T": "{{vw:sample-item:token}}"}, "max_bytes": 50000}))
        .await;
    assert!(
        !is_err
            && text.contains(r#""truncated": true"#)
            && text.contains("[REDACTED:sample-item:token]")
            && !text.contains(T_TOKEN),
        "big: {is_err} {}",
        trunc(&text, 200)
    );
    assert!(text.len() <= 60_000, "answer not limited: {}", text.len());
    // binary
    let (text, _) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{a}/bin")}),
        )
        .await;
    assert!(
        text.contains("sha256") && text.contains("non-text content"),
        "bin: {text}"
    );
    // timeout
    let t0 = Instant::now();
    let (text, is_err) = x
        .call("http_request", json!({"method": "GET", "url": format!("{a}/slow?ms=5000"), "timeout_ms": 700, "headers": {"X-T": "{{vw:sample-item:token}}"}}))
        .await;
    assert!(
        is_err && text.contains("timeout") && t0.elapsed() < Duration::from_secs(3),
        "timeout: {is_err} {text} {:?}",
        t0.elapsed()
    );
    // unknown record and field: the same text without names, no request goes out
    let n = x.srv.log().len();
    let (t1, e1) = x.call("http_request", json!({"method": "GET", "url": format!("{a}/bearer"), "headers": {"Authorization": "Bearer {{vw:нет-такой-записи}}"}})).await;
    let (t2, e2) = x.call("http_request", json!({"method": "GET", "url": format!("{a}/bearer"), "headers": {"Authorization": "Bearer {{vw:sample-item:нет-поля}}"}})).await;
    assert!(
        e1 && e2
            && !t1.contains("нет-такой-записи")
            && !t2.contains("нет-поля")
            && !t2.contains("sample-item"),
        "unknown: {t1:?} {t2:?}"
    );
    assert_eq!(
        t1.replace("headers.Authorization", ""),
        t2.replace("headers.Authorization", ""),
        "record and field texts differ"
    );
    assert_eq!(
        x.srv.log().len(),
        n,
        "a request with an unknown placeholder went out"
    );
    // a placeholder in the host is refused
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": "http://{{vw:sample-item:token}}.evil.example/"}),
        )
        .await;
    assert!(
        is_err && text.contains("scheme or host"),
        "host placeholder: {text}"
    );
    // a connection error carries no query
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": "http://127.0.0.1:1/q?token={{vw:sample-item:token}}"}),
        )
        .await;
    require_no_leak("bound host", &text);
    assert!(is_err, "{text}");
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": "http://127.0.0.1:1/q?token={{vw:nouri:token}}"}),
        )
        .await;
    require_no_leak("conn error", &text);
    assert!(
        is_err && text.contains("request failed"),
        "connection refused must be a clean error: {text}"
    );
    // bad arguments
    for (name, args) in [
        ("TRACE", json!({"method": "TRACE", "url": a})),
        ("ftp", json!({"method": "GET", "url": "ftp://x/"})),
        (
            "Authorization + basic_auth",
            json!({"method": "GET", "url": a, "headers": {"Authorization": "x"}, "basic_auth": {"username": "a", "password": "b"}}),
        ),
        (
            "body + json",
            json!({"method": "POST", "url": a, "body": "x", "json": {}}),
        ),
        (
            "object body",
            json!({"method": "POST", "url": a, "body": {"a": 1}}),
        ),
    ] {
        assert!(
            x.call("http_request", args).await.1,
            "{name} must be refused"
        );
    }
    require_no_leak("audit", &x.audit_text());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn parallel_20() {
    let x = Arc::new(TEnv::new());
    let mut set = tokio::task::JoinSet::new();
    for i in 0..20 {
        let x = Arc::clone(&x);
        set.spawn(async move {
            let (text, is_err) = x
                .call("http_request", json!({"method": "GET", "url": format!("{}/n?i={i}", x.srv.a_url), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}))
                .await;
            let body = text.split("--- body ---\n").nth(1).unwrap_or("");
            let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
            assert!(!is_err && v["n"] == json!(i.to_string()), "{i}: {is_err} {}", trunc(&text, 200));
            require_no_leak("parallel", &text);
        });
    }
    while let Some(r) = set.join_next().await {
        r.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_binding() {
    let x = TEnv::new();
    // a record with a URI of another host: nothing goes out, nobody is asked
    let n = x.srv.log().len();
    let (text, is_err) = x
        .call("http_request", json!({"method": "GET", "url": format!("{}/bearer", x.srv.a_url), "headers": {"Authorization": "Bearer {{vw:locked:token}}"}}))
        .await;
    assert!(
        is_err
            && text.contains("the address is not allowed for this item")
            && x.srv.log().len() == n
            && x.approver.count() == 0,
        "locked: {is_err} {text} asked={}",
        x.approver.count()
    );
    require_no_leak("audit", &x.audit_text());
    assert!(
        x.auditor
            .events()
            .iter()
            .any(|e| e.status == "denied" && e.error == "denied host"),
        "denial is not in the audit"
    );
    // a matching URI: no question
    let (text, is_err) = x
        .call("http_request", json!({"method": "GET", "url": format!("{}/seen", x.srv.b_url), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}))
        .await;
    assert!(
        !is_err && x.approver.count() == 0,
        "uri match: {is_err} {} asked={}",
        trunc(&text, 200),
        x.approver.count()
    );
    // the binding can be switched off
    let y = TEnv::with(&TOpt {
        settings: Some(Settings {
            ask_on_first_use: false,
            bind_host: false,
            allow_all: false,
        }),
        no_uri: false,
        ..TOpt::default()
    });
    let (text, is_err) = y
        .call("http_request", json!({"method": "GET", "url": format!("{}/bearer", y.srv.a_url), "headers": {"Authorization": "Bearer {{vw:locked:token}}"}}))
        .await;
    assert!(!is_err, "bind off: {text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unattended_mode_asks_nobody_and_keeps_the_host_binding() {
    // the daemon says the mode is on, and the person had also switched the binding off: a record that has URIs
    // is still released only to its own hosts, with no question either way
    let x = TEnv::with(&TOpt {
        settings: Some(Settings {
            ask_on_first_use: true,
            bind_host: false,
            allow_all: true,
        }),
        no_uri: false,
        ..TOpt::default()
    });
    x.approver.set_decision(Decision::Deny);
    let n = x.srv.log().len();
    let (text, is_err) = x
        .call("http_request", json!({"method": "GET", "url": format!("{}/bearer", x.srv.a_url), "headers": {"Authorization": "Bearer {{vw:locked:token}}"}}))
        .await;
    assert!(
        is_err
            && text.contains("the address is not allowed for this item")
            && x.srv.log().len() == n
            && x.approver.count() == 0,
        "mismatch: {is_err} {text} asked={}",
        x.approver.count()
    );
    assert!(
        x.auditor
            .events()
            .iter()
            .any(|e| e.status == "denied" && e.error == "denied host")
    );
    // the matching host goes out as before
    let (text, is_err) = x
        .call("http_request", json!({"method": "GET", "url": format!("{}/seen", x.srv.b_url), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}))
        .await;
    assert!(
        !is_err && x.approver.count() == 0,
        "match: {is_err} {}",
        trunc(&text, 200)
    );
    // a record without URIs: nobody is asked (the approver here would refuse), the audit says why
    let z = TEnv::with(&TOpt {
        settings: Some(Settings {
            ask_on_first_use: true,
            bind_host: true,
            allow_all: true,
        }),
        no_uri: true,
        ..TOpt::default()
    });
    z.approver.set_decision(Decision::Deny);
    let (text, is_err) = z
        .call("http_request", json!({"method": "GET", "url": format!("{}/bearer", z.srv.a_url), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}))
        .await;
    assert!(
        !is_err && z.approver.count() == 0,
        "no uri: {is_err} {text}"
    );
    assert!(
        z.auditor
            .events()
            .iter()
            .any(|e| e.decision == "allowed_auto"),
        "{:?}",
        z.auditor.events()
    );
    // and with the mode off the same call asks (and is refused here)
    let w = TEnv::with(&TOpt {
        settings: None,
        no_uri: true,
        ..TOpt::default()
    });
    w.approver.set_decision(Decision::Deny);
    let (_, is_err) = w
        .call("http_request", json!({"method": "GET", "url": format!("{}/bearer", w.srv.a_url), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}))
        .await;
    assert!(is_err && w.approver.count() == 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_uri_asks_the_approver() {
    let x = TEnv::with(&TOpt {
        settings: None,
        no_uri: true,
        ..TOpt::default()
    });
    let args = json!({"method": "GET", "url": format!("{}/bearer", x.srv.a_url), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}});
    // allow_once: asked every time
    x.approver.set_decision(Decision::AllowOnce);
    for _ in 0..2 {
        let (text, is_err) = x.call("http_request", args.clone()).await;
        assert!(!is_err, "{text}");
    }
    assert_eq!(x.approver.count(), 2, "allow_once");
    let rq = &x.approver.requests()[0];
    let host = host_of(&x.srv.a_url);
    assert!(
        rq.client == "test-agent"
            && rq.item == "sample-item"
            && rq.action == ACTION_HTTP
            && rq.host == host
            && rq.scope == format!("http:{host}"),
        "{rq:?}"
    );
    // allow_always: one question, then from the store; another host is asked again
    x.approver.clear();
    x.approver.set_decision(Decision::AllowAlways);
    for _ in 0..3 {
        x.call("http_request", args.clone()).await;
    }
    assert_eq!(x.approver.count(), 1, "allow_always");
    x.call("http_request", json!({"method": "GET", "url": format!("{}/seen", x.srv.b_url), "headers": {"X-T": "{{vw:sample-item:token}}"}})).await;
    assert_eq!(x.approver.count(), 2, "another host must be asked");
    // deny: nothing goes out
    let z = TEnv::with(&TOpt {
        settings: None,
        no_uri: true,
        ..TOpt::default()
    });
    z.approver.set_decision(Decision::Deny);
    let args = json!({"method": "GET", "url": format!("{}/bearer", z.srv.a_url), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}});
    let (text, is_err) = z.call("http_request", args.clone()).await;
    assert!(
        is_err && text.contains("did not allow the use of the secret") && z.srv.log().is_empty(),
        "deny: {text} log={}",
        z.srv.log().len()
    );
    // no approver: refused
    z.engine.set_approver(None);
    let (text, is_err) = z.call("http_request", args).await;
    assert!(is_err && z.srv.log().is_empty(), "no approver: {text}");
}
