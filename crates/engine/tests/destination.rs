//! `http_request` with `destination_item`: an item whose URIs admit the address of a call that carries none of its
//! placeholders (log in with the placeholders, then use the token the server gave). The URIs are the only
//! authority; nothing of the item is substituted; everything else of the address checks stays as it is.

use engine::testkit::{T_LOGIN, T_PASSWORD, T_TOKEN, TEnv, TOpt, host_of, require_no_leak, trunc};
use engine::{Decision, ErrorKind, Settings};
use serde_json::{Value, json};

/// The two test servers are loopback and NOT on the engine's allow-list: only a URI can open them.
fn strict() -> TEnv {
    TEnv::with(&TOpt {
        strict_net: true,
        ..TOpt::default()
    })
}

fn strict_with(s: Settings) -> TEnv {
    TEnv::with(&TOpt {
        strict_net: true,
        settings: Some(s),
        ..TOpt::default()
    })
}

fn settings(ask: bool, bind: bool, all: bool) -> Settings {
    Settings {
        ask_on_first_use: ask,
        bind_host: bind,
        allow_all: all,
    }
}

/// The token the "server" gave: typed by hand, not a placeholder.
fn token_headers() -> Value {
    json!({"Authorization": format!("Bearer {T_TOKEN}")})
}

async fn get(x: &TEnv, url: String, dest: Option<&str>, headers: Value) -> (String, bool) {
    let mut a = json!({"method": "GET", "url": url, "headers": headers});
    if let Some(d) = dest {
        a["destination_item"] = json!(d);
    }
    x.call("http_request", a).await
}

const CLOSED: &str = "the destination address is closed";
const NOT_ALLOWED: &str = "the address is not allowed for this item";

// ---------------------------------------------------------------- the scenario

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn log_in_with_placeholders_then_use_the_token_on_an_internal_host() {
    let x = strict();
    x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
    let a = x.srv.a_url.clone();

    // 1. the login: placeholders, the URI of the item names the endpoint (as before)
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{a}/basic"), "basic_auth": {
                "username": "{{vw:sample-item:username}}", "password": "{{vw:sample-item}}"}}),
        )
        .await;
    assert!(!is_err && text.contains("\"status\": 200"), "{text}");

    // 2. the token request has no placeholder: the loopback destination is closed (the problem)
    let before = x.srv.log().len();
    let (text, is_err) = get(&x, format!("{a}/bearer"), None, token_headers()).await;
    assert!(is_err && text.contains(CLOSED), "{text}");
    assert_eq!(x.srv.log().len(), before, "nothing may be sent");

    // 3. the same call with destination_item: the URIs of the item admit the address
    let (text, is_err) = get(
        &x,
        format!("{a}/bearer"),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(!is_err && text.contains("\"status\": 200"), "{text}");
    let last = x.srv.log().pop().expect("the server saw the request");
    assert_eq!(last.url, "/bearer");
    assert_eq!(
        last.header("authorization"),
        Some(format!("Bearer {T_TOKEN}").as_str()),
        "the header the agent typed goes out as it is"
    );
    // no value of the item was read for the second call
    assert_eq!(x.resolver.destination_calls(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nothing_of_the_item_is_substituted_by_destination_item() {
    let x = strict();
    x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "POST", "url": format!("{}/n?i=1", x.srv.a_url),
                   "destination_item": "sample-item", "body": "plain"}),
        )
        .await;
    assert!(!is_err, "{text}");
    assert_eq!(x.resolver.calls(), 0, "no value is read");
    let last = x.srv.log().pop().expect("request");
    assert!(last.header("authorization").is_none());
    require_no_leak("the log of the server", &format!("{last:?}"));
}

// ---------------------------------------------------------------- the URIs are the authority

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_address_the_uris_do_not_admit_is_refused() {
    let x = strict();
    // only A is named; B is another loopback endpoint
    x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
    let (text, is_err) = get(
        &x,
        format!("{}/bearer", x.srv.b_url),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(is_err && text.contains(NOT_ALLOWED), "{text}");
    assert!(x.srv.log().is_empty(), "the server must not be contacted");
    // the item whose URI is somewhere else altogether
    let (text, is_err) = get(
        &x,
        format!("{}/bearer", x.srv.a_url),
        Some("locked"),
        token_headers(),
    )
    .await;
    assert!(is_err && text.contains(NOT_ALLOWED), "{text}");
    // another name for the same loopback address is another host
    let port = x.srv.a_url.rsplit(':').next().unwrap_or("0").to_string();
    let (text, is_err) = get(
        &x,
        format!("http://localhost:{port}/bearer"),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(is_err && text.contains(NOT_ALLOWED), "{text}");
    assert!(x.srv.log().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_port_the_uri_does_not_name_is_refused() {
    let x = strict();
    let port: u16 = x
        .srv
        .a_url
        .rsplit(':')
        .next()
        .and_then(|p| p.parse().ok())
        .expect("port");
    let other = if port == u16::MAX { port - 1 } else { port + 1 };
    x.resolver.set_uris(
        "sample-item",
        &[format!("http://127.0.0.1:{other}").as_str()],
    );
    let (text, is_err) = get(
        &x,
        format!("{}/bearer", x.srv.a_url),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(is_err && text.contains(NOT_ALLOWED), "{text}");
    assert!(x.srv.log().is_empty());
    // the scheme is part of the address too: the URI says https, the request is http
    x.resolver.set_uris(
        "sample-item",
        &[format!("https://127.0.0.1:{port}").as_str()],
    );
    let (text, is_err) = get(
        &x,
        format!("{}/bearer", x.srv.a_url),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(is_err && text.contains(NOT_ALLOWED), "{text}");
    assert!(x.srv.log().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_ip_spelling_of_the_named_address_is_the_same_address_and_userinfo_is_never_admitted() {
    let x = strict();
    x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
    let port = x.srv.a_url.rsplit(':').next().unwrap_or("0").to_string();
    // 127.0.0.1 written in decimal is the endpoint the URI names
    let (text, is_err) = get(
        &x,
        format!("http://2130706433:{port}/bearer"),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(!is_err, "{text}");
    // credentials in the URL are refused before anything else
    let (text, is_err) = get(
        &x,
        format!("http://user:pw@127.0.0.1:{port}/bearer"),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(is_err && text.contains("credentials in the URL"), "{text}");
    // a backslash ends the authority (as a URL parser reads it): the host stays the admitted one, the rest is path
    let (text, is_err) = get(
        &x,
        format!("http://127.0.0.1:{port}\\@10.0.0.1/bearer"),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(!is_err, "{text}");
    assert_eq!(
        x.srv.log_for("A"),
        2,
        "the request went to the admitted address"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_metadata_address_is_never_reached_through_an_item_that_does_not_name_it() {
    let x = strict();
    x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
    for url in [
        "http://169.254.169.254/latest/meta-data/",
        "http://[fd00:ec2::254]/latest/meta-data/",
        "http://[::ffff:169.254.169.254]/",
        "http://100.100.100.200/",
    ] {
        let t0 = std::time::Instant::now();
        let (text, is_err) = get(&x, url.to_string(), Some("sample-item"), json!({})).await;
        assert!(is_err && text.contains(NOT_ALLOWED), "{url}: {text}");
        assert!(t0.elapsed().as_secs() < 5, "{url} was not refused at once");
    }
    assert!(x.srv.log().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_redirect_to_an_address_the_uris_do_not_admit_is_not_followed() {
    let x = strict();
    x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
    // to the other server
    let (text, is_err) = get(
        &x,
        format!("{}/redirect-other", x.srv.a_url),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(
        !is_err && text.contains("\"status\": 302") && text.contains("not followed"),
        "{text}"
    );
    assert_eq!(
        x.srv.log_for("B"),
        0,
        "the second server must not be contacted"
    );
    // to the metadata address
    let (text, is_err) = get(
        &x,
        format!("{}/redirect-meta", x.srv.a_url),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(
        !is_err && text.contains("\"status\": 302") && text.contains("not followed"),
        "{text}"
    );
    // a redirect inside the admitted address is followed
    let (text, is_err) = get(
        &x,
        format!("{}/redirect-same", x.srv.a_url),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(
        !is_err && text.contains("\"status\": 200") && text.contains("bearer"),
        "{text}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_redirect_to_another_admitted_address_is_followed_without_authorization() {
    let x = strict();
    // both servers are named by the item
    let (text, is_err) = get(
        &x,
        format!("{}/redirect-other", x.srv.a_url),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(
        !is_err && text.contains("\"status\": 200") && text.contains("\"has_authorization\":false"),
        "{text}"
    );
    assert_eq!(x.srv.log_for("B"), 1);
    // a header typed by hand is not tracked as a secret: it does not follow a redirect to another origin
    let (_, is_err) = get(
        &x,
        format!("{}/redirect-other", x.srv.a_url),
        Some("sample-item"),
        json!({"X-Session-Token": T_TOKEN, "Accept": "*/*"}),
    )
    .await;
    assert!(!is_err);
    let last = x
        .srv
        .log()
        .into_iter()
        .rfind(|l| l.who == "B")
        .expect("B request");
    assert!(last.header("x-session-token").is_none());
}

// ---------------------------------------------------------------- what the source must answer

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_item_without_uris_is_refused_with_a_clear_message() {
    let x = strict();
    let (text, is_err) = get(
        &x,
        format!("{}/bearer", x.srv.a_url),
        Some("nouri"),
        token_headers(),
    )
    .await;
    assert!(
        is_err && text.contains("has no URI") && text.contains("nothing was sent"),
        "{text}"
    );
    assert!(x.srv.log().is_empty());
    assert_eq!(x.resolver.calls(), 0);
    // a blank URI is no URI
    x.resolver.set_uris("nouri", &["  "]);
    let (text, is_err) = get(
        &x,
        format!("{}/bearer", x.srv.a_url),
        Some("nouri"),
        token_headers(),
    )
    .await;
    assert!(is_err && text.contains("has no URI"), "{text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_locked_vault_an_unknown_item_and_an_ambiguous_item_are_refused() {
    let x = strict();
    let url = format!("{}/bearer", x.srv.a_url);
    // unknown: the same words as a host the item does not admit (the agent cannot list the vault by trial)
    let (unknown, e1) = get(&x, url.clone(), Some("no-such-item"), token_headers()).await;
    let (mismatch, e2) = get(&x, url.clone(), Some("locked"), token_headers()).await;
    assert!(e1 && e2);
    assert_eq!(unknown, mismatch);
    // ambiguous
    x.resolver.set_ambiguous("sample-item");
    let (text, is_err) = get(&x, url.clone(), Some("sample-item"), token_headers()).await;
    assert!(is_err && text.contains("ambiguous"), "{text}");
    // locked
    let y = strict();
    y.resolver.set_error(Some(ErrorKind::Locked));
    let (text, is_err) = get(
        &y,
        format!("{}/bearer", y.srv.a_url),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(is_err && text.contains("the vault is locked"), "{text}");
    assert!(x.srv.log().is_empty() && y.srv.log().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_empty_name_means_none_and_a_non_string_is_an_error() {
    let x = strict();
    let url = format!("{}/bearer", x.srv.a_url);
    let (text, is_err) = get(&x, url.clone(), Some("  "), token_headers()).await;
    assert!(is_err && text.contains(CLOSED), "{text}");
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": url, "destination_item": 5}),
        )
        .await;
    assert!(
        is_err && text.contains("destination_item must be a string"),
        "{text}"
    );
    assert!(x.srv.log().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn placeholders_of_other_items_keep_their_own_checks() {
    let x = strict();
    x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
    // the placeholder is of an item whose URI does not admit A: refused although `sample-item` admits it
    let (text, is_err) = get(
        &x,
        format!("{}/bearer", x.srv.a_url),
        Some("sample-item"),
        json!({"Authorization": "Bearer {{vw:locked:token}}"}),
    )
    .await;
    assert!(is_err && text.contains(NOT_ALLOWED), "{text}");
    assert!(x.srv.log().is_empty());
    // a placeholder of the item itself is fine: it goes out, and only to its own address
    let (text, is_err) = get(
        &x,
        format!("{}/bearer", x.srv.a_url),
        Some("sample-item"),
        json!({"Authorization": "Bearer {{vw:sample-item:token}}"}),
    )
    .await;
    assert!(!is_err && text.contains("\"status\": 200"), "{text}");
}

// ---------------------------------------------------------------- scrubbing and audit

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn output_is_still_scrubbed_of_every_value_the_session_knows() {
    let x = strict();
    x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
    let a = x.srv.a_url.clone();
    // the session learns two values of the item by an ordinary call
    let (_, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{a}/echo"), "headers": {
                "X-A": "{{vw:sample-item:token}}", "X-B": "{{vw:sample-item}}"}}),
        )
        .await;
    assert!(!is_err);
    let reads = x.resolver.calls();
    // the page that echoes them comes back scrubbed when it is fetched through destination_item
    let (text, is_err) = get(&x, format!("{a}/echo"), Some("sample-item"), json!({})).await;
    assert!(!is_err, "{text}");
    require_no_leak("destination_item response", &text);
    assert!(
        text.contains("[REDACTED:sample-item:"),
        "{}",
        trunc(&text, 400)
    );
    assert_eq!(x.resolver.calls(), reads, "the second call read no value");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_audit_records_the_item_the_decision_and_that_nothing_was_substituted() {
    let x = strict();
    x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
    let (_, is_err) = get(
        &x,
        format!("{}/bearer", x.srv.a_url),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(!is_err);
    let ev = x
        .auditor
        .events()
        .into_iter()
        .find(|e| e.tool == "http_request" && e.status == "ok")
        .expect("audit event");
    assert_eq!(ev.decision, "uri_match");
    assert_eq!(ev.destination_item, "sample-item");
    assert!(ev.placeholders.is_empty());
    assert!(ev.note.contains("no secret substituted"), "{}", ev.note);
    assert_eq!(ev.host, host_of(&x.srv.a_url));
    assert_eq!(ev.path, "/bearer");
    assert_eq!(ev.http_status, 200);
    require_no_leak("audit", &x.audit_text());

    // a refusal is recorded with the item as well
    let (_, is_err) = get(
        &x,
        format!("{}/bearer", x.srv.b_url),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(is_err);
    let denied = x
        .auditor
        .events()
        .into_iter()
        .find(|e| e.status == "denied")
        .expect("denial");
    assert_eq!(denied.decision, "deny");
    assert_eq!(denied.destination_item, "sample-item");
    assert!(denied.placeholders.is_empty());

    // with a placeholder too, the note does not claim that nothing was substituted
    let (_, is_err) = get(
        &x,
        format!("{}/bearer", x.srv.a_url),
        Some("sample-item"),
        json!({"Authorization": "Bearer {{vw:sample-item:token}}"}),
    )
    .await;
    assert!(!is_err);
    let both = x
        .auditor
        .events()
        .into_iter()
        .rfind(|e| e.tool == "http_request" && e.status == "ok")
        .expect("event");
    assert_eq!(both.placeholders, vec!["sample-item:token".to_string()]);
    assert_eq!(both.note, "destination_item");
    require_no_leak("audit", &x.audit_text());
}

// ---------------------------------------------------------------- approvals: as for a placeholder

/// Runs one placeholder call and one destination_item call to the address of `sample-item` under `s` and
/// returns (questions of the placeholder call, questions of the destination call, both succeeded).
async fn questions(s: Settings) -> (usize, usize, bool) {
    let x = strict_with(s);
    x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
    let (t1, e1) = get(
        &x,
        format!("{}/bearer", x.srv.a_url),
        None,
        json!({"Authorization": "Bearer {{vw:sample-item:token}}"}),
    )
    .await;
    let asked_placeholder = x.approver.count();
    // a fresh engine for the second call: the "always" memory of the first must not answer it
    let y = strict_with(s);
    y.resolver.set_uris("sample-item", &[y.srv.a_url.as_str()]);
    let (t2, e2) = get(
        &y,
        format!("{}/bearer", y.srv.a_url),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    let asked_destination = y.approver.count();
    let _ = (t1, t2);
    (asked_placeholder, asked_destination, !e1 && !e2)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_questions_asked_are_those_of_a_placeholder_in_every_mode() {
    for (name, s) in [
        (
            "binding on, asking on (default)",
            settings(true, true, false),
        ),
        ("binding on, asking off", settings(false, true, false)),
        ("binding off, asking on", settings(true, false, false)),
        ("binding off, asking off", settings(false, false, false)),
        ("unattended mode", settings(true, true, true)),
        ("unattended mode, binding off", settings(true, false, true)),
    ] {
        let (p, d, ok) = questions(s).await;
        assert!(ok, "{name}: a call failed");
        assert_eq!(
            p, d,
            "{name}: placeholder asked {p}, destination_item asked {d}"
        );
    }
    // and the default mode asks nothing at all (uri_match), like a placeholder
    let (p, d, _) = questions(settings(true, true, false)).await;
    assert_eq!((p, d), (0, 0));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn with_the_binding_off_the_first_use_is_asked_and_remembered_like_a_value() {
    let x = strict_with(settings(true, false, false));
    x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
    x.approver.set_decision(Decision::AllowAlways);
    let url = format!("{}/bearer", x.srv.a_url);
    let (text, is_err) = get(&x, url.clone(), Some("sample-item"), token_headers()).await;
    assert!(!is_err, "{text}");
    let reqs = x.approver.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].item, "sample-item");
    assert!(reqs[0].fields.is_empty(), "no field of the item is used");
    assert_eq!(reqs[0].action, "http_request");
    assert_eq!(reqs[0].scope, format!("http:{}", host_of(&x.srv.a_url)));
    assert!(!reqs[0].host_mismatch);
    // "always" is not kept for an address-only use: the second call asks again
    let (_, is_err) = get(&x, url.clone(), Some("sample-item"), token_headers()).await;
    assert!(!is_err);
    assert_eq!(x.approver.count(), 2);
    assert!(
        !x.auditor
            .events()
            .iter()
            .any(|e| e.decision == "allow_always_stored")
    );
    // and it never releases a value of the item to the same host without a question
    x.approver.clear();
    let (_, is_err) = get(
        &x,
        url.clone(),
        None,
        json!({"Authorization": "Bearer {{vw:sample-item:token}}"}),
    )
    .await;
    assert!(!is_err);
    assert_eq!(
        x.approver.count(),
        1,
        "a placeholder of the same item and host still asks"
    );

    // a refusal by the user refuses the call
    let y = strict_with(settings(true, false, false));
    y.resolver.set_uris("sample-item", &[y.srv.a_url.as_str()]);
    y.approver.set_decision(Decision::Deny);
    let (text, is_err) = get(
        &y,
        format!("{}/bearer", y.srv.a_url),
        Some("sample-item"),
        token_headers(),
    )
    .await;
    assert!(is_err && text.contains("did not allow"), "{text}");
    assert!(y.srv.log().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_mode_lets_a_user_answer_open_an_address_the_uris_do_not_admit() {
    // a placeholder to such an address is a question when the binding is off; destination_item is not: the URIs are
    // the only authority, so there is nothing to ask
    for s in [
        settings(true, false, false),
        settings(false, false, false),
        settings(true, true, true),
        settings(true, true, false),
    ] {
        let x = strict_with(s);
        x.approver.set_decision(Decision::AllowAlways);
        x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
        let (text, is_err) = get(
            &x,
            format!("{}/bearer", x.srv.b_url),
            Some("sample-item"),
            token_headers(),
        )
        .await;
        assert!(is_err && text.contains(NOT_ALLOWED), "{s:?}: {text}");
        assert_eq!(x.approver.count(), 0, "{s:?}");
        assert!(x.srv.log().is_empty(), "{s:?}");
    }
}

// ---------------------------------------------------------------- the credentials stay out of reach

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn destination_item_does_not_send_a_value_of_the_item_anywhere() {
    let x = strict();
    x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
    // the placeholder syntax in the name is a name, not a substitution
    let (text, is_err) = get(
        &x,
        format!("{}/echo", x.srv.a_url),
        Some("{{vw:sample-item:token}}"),
        json!({}),
    )
    .await;
    assert!(is_err, "{text}");
    assert_eq!(x.resolver.calls(), 0);
    assert!(x.srv.log().is_empty());
    // the login placeholders and the token call in one session never mix the item into the token call
    let (_, is_err) = get(
        &x,
        format!("{}/echo", x.srv.a_url),
        Some("sample-item"),
        json!({}),
    )
    .await;
    assert!(!is_err);
    let seen = x.srv.log().pop().expect("request");
    assert!(seen.header("authorization").is_none());
    assert!(!format!("{seen:?}").contains(T_PASSWORD));
    assert!(!format!("{seen:?}").contains(T_LOGIN));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_wildcard_uri_admits_the_name_but_does_not_open_a_private_address() {
    let x = strict();
    x.resolver
        .set_uris("sample-item", &["http://*.localhost:9"]);
    let (text, is_err) = get(
        &x,
        "http://a.localhost:9/".to_string(),
        Some("sample-item"),
        json!({}),
    )
    .await;
    assert!(is_err && text.contains(CLOSED), "{text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn spellings_of_the_admitted_host_are_the_same_address_others_are_not() {
    let x = strict();
    let port = x.srv.a_url.rsplit(':').next().unwrap_or("0").to_string();
    x.resolver.set_uris(
        "sample-item",
        &[format!("http://127.0.0.1:{port}/login").as_str()],
    );
    // look-alike hosts and another loopback spelling are other addresses
    for url in [
        format!("http://127.0.0.1.evil.example:{port}/"),
        format!("http://[::1]:{port}/"),
    ] {
        let (text, is_err) = get(&x, url.clone(), Some("sample-item"), json!({})).await;
        assert!(is_err, "{url}: {text}");
    }
    assert!(x.srv.log().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_item_that_admits_the_address_is_all_a_caller_learns() {
    // the same words for "no such item" and "the item does not admit this address": the agent can test whether an
    // item admits a host it names (documented), but cannot list items
    let x = strict();
    let url = format!("{}/bearer", x.srv.b_url);
    x.resolver.set_uris("sample-item", &[x.srv.a_url.as_str()]);
    let (a, _) = get(&x, url.clone(), Some("sample-item"), json!({})).await;
    let (b, _) = get(&x, url, Some("no-such"), json!({})).await;
    assert_eq!(a, b);
}
