//! The window server: Host and Origin checks (DNS rebinding, CSRF), the one-time token and the session header, 401 without
//! a session, body limits, the rate limit of the unlock, security headers, the API contract.

mod common;

use std::time::Duration;

use common::{Env, Opts, Web};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn url(e: &Env, path: &str) -> String {
    format!("http://127.0.0.1:{}{path}", e.port())
}

async fn status_of(rb: reqwest::RequestBuilder) -> (u16, String, reqwest::header::HeaderMap) {
    let r = rb.send().await.unwrap();
    let st = r.status().as_u16();
    let h = r.headers().clone();
    (st, r.text().await.unwrap(), h)
}

const API_ROUTES: [(&str, &str); 19] = [
    ("GET", "/api/status"),
    ("POST", "/api/unlock"),
    ("POST", "/api/unlock/email"),
    ("POST", "/api/lock"),
    ("PUT", "/api/retention"),
    ("GET", "/api/approvals"),
    ("POST", "/api/approvals/abc"),
    ("GET", "/api/audit"),
    ("GET", "/api/settings"),
    ("PUT", "/api/settings"),
    ("GET", "/api/decisions"),
    ("DELETE", "/api/decisions/abc"),
    ("GET", "/api/connections"),
    ("GET", "/api/clients"),
    ("POST", "/api/clients/codex/connect"),
    ("POST", "/api/clients/codex/disconnect"),
    ("GET", "/api/wrap"),
    ("POST", "/api/wrap"),
    ("DELETE", "/api/session"),
];

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn api_without_a_session_is_401() {
    let e = Env::new(Opts::default()).await;
    let w = e.web();
    for (m, p) in API_ROUTES {
        let (st, v, _) = w.req(m, p, Some(json!({}))).await;
        assert_eq!(st, 401, "{m} {p}: {v}");
        assert_eq!(v["error"]["code"], "unauthorized", "{m} {p}");
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap()
                .contains("Vaultwarden MCP Broker")
        );
    }
    // a made-up session id is no better
    let mut w = e.web();
    w.session = Some("00000000000000000000000000000000".into());
    assert_eq!(w.req("GET", "/api/status", None).await.0, 401);
    // nor is a valid id sent as a cookie
    let w2 = e.web_login().await;
    let mut w3 = e.web();
    w3.session = None;
    let r = w3
        .http
        .get(url(&e, "/api/status"))
        .header(
            "cookie",
            format!("sb_session={}", w2.session.clone().unwrap()),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 401);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn token_is_single_use_expires_and_the_session_is_returned_in_the_body() {
    let e = Env::new(Opts::default()).await;
    let w = e.web();
    let take = || {
        let u = e.app().window.login_url("status");
        u.split("token=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap()
            .to_string()
    };
    let post = |t: String| {
        let rb = w
            .http
            .post(url(&e, "/api/session"))
            .header("origin", w.origin())
            .json(&json!({"token": t}));
        status_of(rb)
    };
    let t = take();
    let (st, _, h) = post(t.clone()).await;
    assert_eq!(st, 200);
    assert!(h.get("set-cookie").is_none(), "no cookie: {h:?}");
    let (st, body, _) = post(t).await;
    assert_eq!(st, 401, "single use");
    assert!(body.contains("bad_token"));
    // an expired token
    let t = take();
    e.clock.advance(Duration::from_secs(31));
    assert_eq!(post(t).await.0, 401, "a token lives 30 seconds");
    // garbage
    for g in ["", "x", "0000", "../../etc"] {
        assert_eq!(post(g.to_string()).await.0, 401, "{g:?}");
    }
    // the token is not accepted as a cookie, and sign-out ends the session
    let w = e.web_login().await;
    assert_eq!(w.req("GET", "/api/status", None).await.0, 200);
    assert_eq!(w.req("DELETE", "/api/session", None).await.0, 200);
    assert_eq!(w.req("GET", "/api/status", None).await.0, 401);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dns_rebinding_host_header_is_refused() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let port = e.port();
    for host in [
        "evil.example".to_string(),
        format!("evil.example:{port}"),
        "127.0.0.1".to_string(),
        format!("127.0.0.1.evil.example:{port}"),
        format!("localhost.evil.example:{port}"),
        format!("127.0.0.2:{port}"),
        "127.0.0.1:1".to_string(),
        String::new(),
    ] {
        for path in ["/", "/api/status", "/app.js"] {
            let mut rb = w.http.get(url(&e, path)).header("host", &host);
            rb = rb.header("x-broker-session", w.session.clone().unwrap());
            let (st, body, _) = status_of(rb).await;
            assert_eq!(st, 403, "host {host:?} {path}: {body}");
            assert!(body.contains("forbidden_host"), "{body}");
            assert!(
                !body.contains("Vaultwarden MCP Broker работает"),
                "no page for a foreign host"
            );
        }
    }
    // the two honest names work
    for host in [format!("127.0.0.1:{port}"), format!("localhost:{port}")] {
        let rb = w
            .http
            .get(url(&e, "/api/status"))
            .header("host", host)
            .header("x-broker-session", w.session.clone().unwrap());
        assert_eq!(status_of(rb).await.0, 200);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn csrf_cross_origin_requests_are_refused() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let cookie = w.session.clone().unwrap();
    let base = |m: reqwest::Method, p: &str| {
        w.http
            .request(m, url(&e, p))
            .header("x-broker-session", &cookie)
    };

    // a state-changing request with a foreign Origin, with none, or from a cross-site fetch
    for (name, rb) in [
        (
            "foreign origin",
            base(reqwest::Method::POST, "/api/lock")
                .header("origin", "http://evil.example")
                .json(&json!({})),
        ),
        (
            "null origin",
            base(reqwest::Method::POST, "/api/lock")
                .header("origin", "null")
                .json(&json!({})),
        ),
        (
            "https origin",
            base(reqwest::Method::POST, "/api/lock")
                .header("origin", format!("https://127.0.0.1:{}", e.port()))
                .json(&json!({})),
        ),
        (
            "no origin",
            base(reqwest::Method::POST, "/api/lock").json(&json!({})),
        ),
        (
            "cross-site fetch",
            base(reqwest::Method::POST, "/api/lock")
                .header("origin", w.origin())
                .header("sec-fetch-site", "cross-site")
                .json(&json!({})),
        ),
        (
            "same-site fetch",
            base(reqwest::Method::POST, "/api/lock")
                .header("origin", w.origin())
                .header("sec-fetch-site", "same-site")
                .json(&json!({})),
        ),
        (
            "put without origin",
            base(reqwest::Method::PUT, "/api/settings").json(&json!({"bind_host": false})),
        ),
        (
            "delete without origin",
            base(reqwest::Method::DELETE, "/api/decisions/x"),
        ),
        (
            "GET with foreign origin",
            base(reqwest::Method::GET, "/api/status").header("origin", "http://evil.example"),
        ),
    ] {
        let (st, body, _) = status_of(rb).await;
        assert_eq!(st, 403, "{name}: {body}");
        assert!(body.contains("forbidden_origin"), "{name}: {body}");
    }
    // nothing of that took effect
    let (_, s, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(s["settings"]["bind_host"], true);

    // a form post (the classic CSRF vehicle) is not JSON
    for ct in [
        "application/x-www-form-urlencoded",
        "text/plain",
        "multipart/form-data; boundary=x",
    ] {
        let rb = base(reqwest::Method::POST, "/api/lock")
            .header("origin", w.origin())
            .header("content-type", ct)
            .body("a=b");
        let (st, body, _) = status_of(rb).await;
        assert_eq!(st, 415, "{ct}: {body}");
    }
    // the same-origin page is fine, with and without Sec-Fetch-Site
    let rb = base(reqwest::Method::POST, "/api/lock")
        .header("origin", w.origin())
        .header("sec-fetch-site", "same-origin")
        .json(&json!({}));
    assert_eq!(status_of(rb).await.0, 200);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn request_bodies_are_limited() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let cookie = w.session.clone().unwrap();
    // declared length
    let big = vec![b'a'; 100 * 1024];
    let rb = w
        .http
        .post(url(&e, "/api/unlock"))
        .header("origin", w.origin())
        .header("x-broker-session", &cookie)
        .header("content-type", "application/json")
        .body(big);
    let (st, body, _) = status_of(rb).await;
    assert_eq!(st, 413, "{body}");
    assert!(body.contains("too_large"));
    // just under the limit is read (and rejected as malformed JSON, not as too large)
    let ok = format!("{{\"password\":\"{}\"}}", "a".repeat(60 * 1024));
    let rb = w
        .http
        .post(url(&e, "/api/unlock"))
        .header("origin", w.origin())
        .header("x-broker-session", &cookie)
        .header("content-type", "application/json")
        .body(ok);
    assert_ne!(status_of(rb).await.0, 413);

    // chunked, no Content-Length: the limit is enforced while reading
    let mut s = tokio::net::TcpStream::connect(("127.0.0.1", e.port()))
        .await
        .unwrap();
    let head = format!(
        "POST /api/unlock HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: {}\r\nX-Broker-Session: {cookie}\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n",
        e.port(),
        w.origin()
    );
    s.write_all(head.as_bytes()).await.unwrap();
    for _ in 0..3 {
        let chunk = vec![b'a'; 30 * 1024];
        let _ = s
            .write_all(format!("{:x}\r\n", chunk.len()).as_bytes())
            .await;
        let _ = s.write_all(&chunk).await;
        let _ = s.write_all(b"\r\n").await;
    }
    let _ = s.write_all(b"0\r\n\r\n").await;
    let mut out = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(3), s.read_to_end(&mut out)).await;
    let text = String::from_utf8_lossy(&out);
    assert!(text.contains("413"), "{text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlock_is_rate_limited() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let attempt = |pw: &'static str| {
        let w = &w;
        let body = json!({"server": e.fake.srv.url, "email": e.acct.email, "password": pw, "retention_days": 7});
        async move { w.req("POST", "/api/unlock", Some(body)).await }
    };
    for i in 0..5 {
        let (st, v, _) = attempt("wrong-password").await;
        assert_eq!(st, 422, "attempt {i}: {v}");
    }
    let (st, v, h) = attempt("wrong-password").await;
    assert_eq!(st, 429, "{v}");
    assert_eq!(v["error"]["code"], "rate_limited");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Подождите")
    );
    assert!(h.get("retry-after").is_some());
    // even the right password waits: this is what stops guessing
    let (st, _, _) = attempt(common::PASSWORD).await;
    assert_eq!(st, 429);
    assert_eq!(
        e.fake.calls("/identity/connect/token"),
        5,
        "the limited attempts never reached the server"
    );
    e.clock.advance(Duration::from_secs(61));
    let (st, v, _) = attempt(common::PASSWORD).await;
    assert_eq!(st, 200, "{v}");
    // the second step of a two-factor exchange is not a new password attempt
}

/// Every `<script` of the page has a `src`: no inline script.
fn assert_no_inline_script(body: &str) {
    for chunk in body.split("<script").skip(1) {
        let tag = chunk.split('>').next().unwrap_or("");
        assert!(tag.contains("src="), "inline script: <script{tag}>");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn security_headers_and_a_self_contained_page() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    // the stub page (no build of `ui/dist`) or the built interface with its client-side routes
    let bundle = daemon::assets::has_bundle();
    let mut pages = vec![("/", "text/html")];
    if bundle {
        pages.push(("/log", "text/html"));
        pages.push(("/settings", "text/html"));
    } else {
        pages.push(("/app.js", "text/javascript"));
        pages.push(("/style.css", "text/css"));
    }
    for (path, ctype) in pages {
        let (st, body, h) = status_of(w.http.get(url(&e, path))).await;
        assert_eq!(st, 200, "{path}");
        assert!(
            h.get("content-type")
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(ctype),
            "{path}"
        );
        let csp = h.get("content-security-policy").unwrap().to_str().unwrap();
        for d in [
            "default-src 'none'",
            "script-src 'self'",
            "style-src 'self'",
            "frame-ancestors 'none'",
            "form-action 'none'",
            "base-uri 'none'",
        ] {
            assert!(csp.contains(d), "{path}: {csp}");
        }
        assert!(
            !csp.contains("unsafe-inline") && !csp.contains("unsafe-eval"),
            "{csp}"
        );
        assert_eq!(h.get("x-content-type-options").unwrap(), "nosniff");
        assert_eq!(h.get("cache-control").unwrap(), "no-store");
        assert_eq!(h.get("referrer-policy").unwrap(), "no-referrer");
        assert_eq!(h.get("x-frame-options").unwrap(), "DENY");
        if ctype == "text/html" {
            if bundle {
                assert!(body.contains("<div id=\"root\">"), "{path}: the app root");
                assert!(
                    body.contains("type=\"module\""),
                    "{path}: the module script"
                );
            } else {
                assert!(body.contains("Vaultwarden MCP Broker работает"));
                assert!(body.contains("<form"), "the stub has the unlock form");
            }
            // no external resources and no inline script
            for ext in [
                "src=\"http",
                "href=\"http",
                "src=\"//",
                "href=\"//",
                "url(",
                "@import",
                "<link rel=\"preload",
            ] {
                assert!(!body.contains(ext), "external reference {ext} in the page");
            }
            assert_no_inline_script(&body);
        }
    }
    // API answers carry the headers as well, errors included
    let (_, _, h) = w.req("GET", "/api/status", None).await;
    assert!(h.get("content-security-policy").is_some());
    let (st, _, h) = w.req("GET", "/api/nope", None).await;
    assert_eq!(st, 404);
    assert!(h.get("content-security-policy").is_some());
    // the page is served without a session, but the API is not
    assert_eq!(e.web().req("GET", "/api/status", None).await.0, 401);
    // a missing file is a 404 with the same headers, not the page
    let (st, _, h) = status_of(w.http.get(url(&e, "/assets/no-such-file.js"))).await;
    assert_eq!(st, 404);
    assert!(h.get("content-security-policy").is_some());
    // nothing above the interface directory
    for bad in ["/../Cargo.toml", "/%2e%2e/Cargo.toml", "/..%5cCargo.toml"] {
        let (st, body, _) = status_of(w.http.get(url(&e, bad))).await;
        assert!(st == 404 || st == 400, "{bad}: {st}");
        assert!(!body.contains("[package]"), "{bad}");
    }
}

/// The built interface: every file the page references is served with the right type; client-side routes
/// (`/log`, `/settings`, …) fall back to the page for GET only. Runs only when `ui/dist` was built into the daemon.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn built_interface_is_served_with_spa_fallback() {
    if !daemon::assets::has_bundle() {
        eprintln!("skipped: no ui/dist at build time");
        return;
    }
    let e = Env::new(Opts::default()).await;
    let w = e.web();
    let (_, index, _) = status_of(w.http.get(url(&e, "/"))).await;
    let mut refs = Vec::new();
    for attr in ["src=\"", "href=\""] {
        for part in index.split(attr).skip(1) {
            let r = part.split('"').next().unwrap_or("");
            if r.starts_with('/') {
                refs.push(r.to_string());
            }
        }
    }
    assert!(
        refs.iter()
            .any(|r| r.starts_with("/assets/") && r.ends_with(".js")),
        "{refs:?}"
    );
    assert!(
        refs.iter()
            .any(|r| r.starts_with("/assets/") && r.ends_with(".css")),
        "{refs:?}"
    );
    for r in &refs {
        let (st, body, h) = status_of(w.http.get(url(&e, r))).await;
        assert_eq!(st, 200, "{r}");
        assert!(!body.is_empty(), "{r}");
        let ct = h.get("content-type").unwrap().to_str().unwrap();
        let want = if r.ends_with(".js") {
            "text/javascript"
        } else if r.ends_with(".css") {
            "text/css"
        } else if r.ends_with(".svg") {
            "image/svg+xml"
        } else {
            ""
        };
        assert!(ct.starts_with(want), "{r}: {ct}");
    }
    // a route of the interface answers with the page, a POST to it does not
    for route in ["/log", "/permissions", "/settings", "/setup"] {
        let (st, body, _) = status_of(w.http.get(url(&e, route))).await;
        assert_eq!(st, 200, "{route}");
        assert_eq!(body, index, "{route}");
        let (st, _, _) = status_of(w.http.post(url(&e, route)).header("origin", w.origin())).await;
        assert!(st == 404 || st == 415, "{route}: {st}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn api_contract_status_settings_audit() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let st = w.status().await;
    for k in [
        "state",
        "lock_reason",
        "expires_at",
        "retention_days",
        "memory_only",
        "restore_pending",
        "server",
        "email",
        "configured",
        "version",
        "pending_approvals",
        "clients",
        "agents",
        "policy",
        "window",
    ] {
        assert!(st.get(k).is_some(), "status.{k}: {st}");
    }
    assert_eq!(st["configured"], false);
    assert_eq!(st["window"]["port"], e.port());
    assert!(
        st["agents"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["id"].is_string() && a["found"].is_boolean())
    );

    // settings: defaults, a change, validation with a field name and a Russian message
    let (_, s, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(
        s["settings"],
        json!({"server": "", "email": "", "retention_days": 7, "ask_on_first_use": true, "bind_host": true, "idle_lock_minutes": 0, "headless": "auto", "update_policy": "auto"})
    );
    let (st, s, _) = w
        .req("PUT", "/api/settings", Some(json!({"server": "https://vw.example.test", "email": "me@example.test", "ask_on_first_use": false})))
        .await;
    assert_eq!(st, 200, "{s}");
    assert_eq!(s["settings"]["ask_on_first_use"], false);
    assert_eq!(
        s["settings"]["bind_host"], true,
        "fields not sent stay as they were"
    );
    assert_eq!(w.status().await["configured"], true);
    for (body, field) in [
        (json!({"server": "ftp://x"}), "server"),
        (json!({"server": "http://example.com"}), "server"),
        (json!({"email": "not-an-email"}), "email"),
        (json!({"retention_days": 2}), "retention_days"),
        (json!({"idle_lock_minutes": 100000}), "idle_lock_minutes"),
    ] {
        let (st, v, _) = w.req("PUT", "/api/settings", Some(body.clone())).await;
        assert_eq!(
            (st, v["error"]["field"].as_str()),
            (400, Some(field)),
            "{body}: {v}"
        );
        assert!(
            v["error"]["message"]
                .as_str()
                .unwrap()
                .chars()
                .any(|c| ('а'..='я').contains(&c.to_ascii_lowercase()) || c == 'А')
        );
    }
    let (st, v, _) = w
        .req("PUT", "/api/settings", Some(json!("not an object")))
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (400, Some("bad_request"))
    );
    // the server cannot be changed under an unlocked vault
    e.unlock(&w, 7).await;
    let (st, v, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"server": "https://other.example.test"})),
        )
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (409, Some("locked_required"))
    );

    // approvals: unknown id, bad decision
    let (st, v, _) = w
        .req(
            "POST",
            "/api/approvals/nope",
            Some(json!({"decision": "deny"})),
        )
        .await;
    assert_eq!((st, v["error"]["code"].as_str()), (404, Some("not_found")));
    let (st, v, _) = w
        .req(
            "POST",
            "/api/approvals/nope",
            Some(json!({"decision": "maybe"})),
        )
        .await;
    assert_eq!((st, v["error"]["field"].as_str()), (400, Some("decision")));

    // audit: newest first, since and limit
    let (st, a, _) = w.req("GET", "/api/audit?limit=2", None).await;
    assert_eq!(st, 200);
    let ev = a["events"].as_array().unwrap();
    assert_eq!(ev.len(), 2);
    assert!(
        ev.iter()
            .all(|x| x["t"].is_string() && x["tool"].is_string())
    );
    assert!(ev[0]["t"].as_str().unwrap() >= ev[1]["t"].as_str().unwrap());
    let newest = ev[0]["t"].as_str().unwrap().replace(':', "%3A");
    let (_, a, _) = w
        .req("GET", &format!("/api/audit?since={newest}"), None)
        .await;
    assert_eq!(
        a["events"].as_array().unwrap().len(),
        0,
        "since is exclusive"
    );
    for q in ["since=yesterday", "limit=0", "limit=abc"] {
        let (st, v, _) = w.req("GET", &format!("/api/audit?{q}"), None).await;
        assert_eq!(st, 400, "{q}: {v}");
    }
    let (_, a, _) = w.req("GET", "/api/audit?limit=100000", None).await;
    assert!(a["events"].as_array().unwrap().len() <= 1000);
    let notes = a["events"].to_string();
    assert!(
        notes.contains("unlock retention_days=7"),
        "the unlock is in the journal: {notes}"
    );
    assert!(!notes.contains(common::PASSWORD));

    // wrong verbs and paths
    let (st, _, _) = w.req("PATCH", "/api/status", Some(json!({}))).await;
    assert_eq!(st, 404);
    let (st, _, _) = w.req("GET", "/nope.txt", None).await;
    assert_eq!(st, 404);
    // a path without an extension is a route of the interface: the page when it is built in, else nothing
    let (st, _, _) = w.req("GET", "/nope", None).await;
    assert_eq!(
        st,
        if daemon::assets::has_bundle() {
            200
        } else {
            404
        }
    );
    let _: Web = w;
    let _: Value = Value::Null;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn window_port_falls_back_and_is_written_next_to_the_data() {
    let e = Env::new(Opts::default()).await;
    let info: Value =
        serde_json::from_slice(&std::fs::read(e.data_dir().join("daemon.json")).unwrap()).unwrap();
    assert_eq!(info["http_port"], e.port());
    assert_eq!(info["pid"], std::process::id());
    // the preferred port is taken: a free one is chosen
    let taken = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let p = taken.local_addr().unwrap().port();
    let l = daemon::http::bind(p).await.unwrap();
    assert_ne!(l.local_addr().unwrap().port(), p);
    assert!(l.local_addr().unwrap().ip().is_loopback());
}
