//! A placeholder that does not resolve says why: the code, what happened and what to do, with the names that help
//! (the closest items, the fields the item has, the addresses it allows), never a value. And `find_items`, the
//! tool that gives the exact names and ids.

use engine::lookup::{id_placeholder, name_placeholder};
use engine::placeholder::parse_placeholders;
use engine::testkit::{T_LOCKED_TOK, T_NOURI_PW, T_PASSWORD, TEnv, require_no_leak};
use engine::{ErrorKind, Resolver};
use serde_json::{Value, json};

const LONG: &str = "ivolynkin sudo (Hetzner/corp servers)";

fn env() -> TEnv {
    let x = TEnv::new();
    x.resolver.add_item(
        LONG,
        &[
            ("username", "ivo"),
            ("password", "SUDO-pw-4455"),
            ("API key", "KEY-9988"),
        ],
    );
    x.resolver
        .set_id(LONG, "1f6b009f-aaaa-4bbb-8ccc-000000000001");
    x.resolver.add_item(
        "Tracker \u{2014} Example (prod)",
        &[("password", "TRK-pw-1122"), ("empty", "")],
    );
    x.resolver
        .add_item("tracker-example-staging", &[("password", "STG-pw-3344")]);
    x.resolver
        .add_item("Git: example.test", &[("password", "GIT-pw-5566")]);
    x
}

/// The `error` object of a failed call.
fn error_of(text: &str) -> Value {
    let v: Value = serde_json::from_str(text).unwrap_or_else(|_| panic!("not JSON: {text}"));
    v["error"].clone()
}

async fn exec_echo(x: &TEnv, placeholder: &str) -> (String, bool) {
    x.call(
        "exec",
        json!({"shell": "bash", "command": format!("echo {placeholder}")}),
    )
    .await
}

fn last_event(x: &TEnv) -> engine::Event {
    x.auditor.events().pop().expect("an audit event")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_truncated_name_gets_the_closest_item_and_the_id_form() {
    let x = env();
    let id = x.resolver.id_of(LONG);
    let (text, is_err) = exec_echo(&x, "{{vw:ivolynkin sudo (Hetzner\u{2026}}}").await;
    assert!(is_err, "{text}");
    let e = error_of(&text);
    assert_eq!(e["code"], "item_not_found");
    assert!(
        e["message"]
            .as_str()
            .unwrap()
            .contains("ivolynkin sudo (Hetzner\u{2026}"),
        "{e}"
    );
    assert_eq!(e["closest"][0]["name"], LONG);
    assert_eq!(e["closest"][0]["id"], id.as_str());
    assert!(e["hint"].as_str().unwrap().contains(&id), "{e}");
    assert!(e["hint"].as_str().unwrap().contains("find_items"), "{e}");
    assert_eq!(e["at"], "command");
    // the generic wording is gone
    assert!(!text.contains("or the address is not allowed"), "{text}");
    require_no_leak("error", &text);
    // the audit trail names the code, the reference as typed and the advice
    let ev = last_event(&x);
    assert_eq!(ev.code, "item_not_found");
    assert_eq!(ev.reference, "ivolynkin sudo (Hetzner\u{2026}:password");
    assert_eq!(ev.options, vec![LONG.to_string()]);
    assert!(ev.hint.contains(&id), "{}", ev.hint);
    assert_eq!(ev.tool, "exec");
    assert_eq!(ev.error, "secret item_not_found");
    require_no_leak("audit", &x.audit_text());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_shortened_id_says_so_and_gives_the_full_one() {
    let x = env();
    let id = x.resolver.id_of(LONG);
    let short = format!("{}\u{2026}", &id[..13]);
    let (text, is_err) = exec_echo(&x, &format!("{{{{vw:{short}}}}}")).await;
    assert!(is_err, "{text}");
    let e = error_of(&text);
    assert_eq!(e["code"], "item_not_found");
    assert!(
        e["message"].as_str().unwrap().contains("shortened id"),
        "{e}"
    );
    assert_eq!(e["closest"].as_array().unwrap().len(), 1);
    assert_eq!(e["closest"][0]["id"], id.as_str());
    let hint = e["hint"].as_str().unwrap();
    assert!(hint.contains(&id_placeholder(&id)), "{hint}");
    // nothing has that id: the same diagnosis without a guess
    let (text, _) = exec_echo(&x, "{{vw:deadbeef\u{2026}}}").await;
    let e = error_of(&text);
    assert!(
        e["message"].as_str().unwrap().contains("shortened id"),
        "{e}"
    );
    assert!(e.get("closest").is_none(), "{e}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unknown_id_is_not_found_and_is_not_guessed() {
    let x = env();
    let (text, is_err) = exec_echo(&x, "{{vw:id:99999999-aaaa-4bbb-8ccc-000000000009}}").await;
    assert!(is_err, "{text}");
    let e = error_of(&text);
    assert_eq!(e["code"], "item_not_found");
    assert!(
        e["message"]
            .as_str()
            .unwrap()
            .contains("no item has the id"),
        "{e}"
    );
    assert!(e.get("closest").is_none(), "{e}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wrong_field_lists_the_fields_the_item_has() {
    let x = env();
    let (text, is_err) = exec_echo(&x, &format!("{{{{vw:{LONG}:token}}}}")).await;
    assert!(is_err, "{text}");
    let e = error_of(&text);
    assert_eq!(e["code"], "field_not_found");
    assert_eq!(e["item"]["name"], LONG);
    let fields: Vec<&str> = e["available_fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(fields, ["username", "password", "API key"]);
    assert!(e["hint"].as_str().unwrap().contains("API key"), "{e}");
    let ev = last_event(&x);
    assert_eq!(ev.code, "field_not_found");
    assert_eq!(ev.options, ["username", "password", "API key"]);
    assert_eq!(ev.reference, format!("{LONG}:token"));
    require_no_leak("error", &text);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_empty_field_is_not_a_missing_one() {
    let x = env();
    let (text, is_err) = exec_echo(&x, "{{vw:Tracker \u{2014} Example (prod):empty}}").await;
    assert!(is_err, "{text}");
    let e = error_of(&text);
    assert_eq!(e["code"], "field_empty");
    assert!(e["message"].as_str().unwrap().contains("is empty"), "{e}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_items_that_fold_to_the_same_name_are_ambiguous_with_their_ids() {
    let x = env();
    x.resolver
        .add_item("TRACKER-EXAMPLE-STAGING", &[("password", "UP-pw-7788")]);
    let a = x.resolver.id_of("tracker-example-staging");
    let b = x.resolver.id_of("TRACKER-EXAMPLE-STAGING");
    // the exact name still wins
    let (text, is_err) = exec_echo(&x, "{{vw:tracker-example-staging}}").await;
    assert!(!is_err, "{text}");
    assert!(text.contains("[REDACTED"), "{text}");
    // a spelling that matches both after folding does not pick one
    let (text, is_err) = exec_echo(&x, "{{vw:Tracker-Example-Staging}}").await;
    assert!(is_err, "{text}");
    let e = error_of(&text);
    assert_eq!(e["code"], "item_ambiguous");
    let ids: Vec<&str> = e["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert!(
        ids.contains(&a.as_str()) && ids.contains(&b.as_str()),
        "{e}"
    );
    assert!(e["hint"].as_str().unwrap().contains("{{vw:id:"), "{e}");
    assert_eq!(last_event(&x).code, "item_ambiguous");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lenient_names_resolve_only_when_one_item_matches() {
    let x = env();
    // case, the hyphen for the dash, white space
    let (text, is_err) = exec_echo(&x, "{{vw:  tracker - example (PROD)  }}").await;
    assert!(!is_err, "{text}");
    assert!(text.contains("[REDACTED"), "{text}");
    require_no_leak("output", &text);
    // it is that item and not another: the value is the one of the tracker
    let s = x
        .resolver
        .resolve(&engine::Ref::new(
            "  tracker - example (PROD)  ",
            "password",
        ))
        .await
        .expect("resolves");
    assert_eq!(s.value.expose(), b"TRK-pw-1122");
    // the audit trail keeps the name as typed
    assert!(
        x.auditor
            .events()
            .iter()
            .any(|e| e.placeholders == ["tracker - example (PROD):password"]),
        "{}",
        x.audit_text()
    );
    // a missing word is a miss with suggestions, never a match
    let (text, is_err) = exec_echo(&x, "{{vw:tracker example}}").await;
    assert!(is_err, "{text}");
    let e = error_of(&text);
    assert_eq!(e["code"], "item_not_found");
    let names: Vec<&str> = e["closest"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"Tracker \u{2014} Example (prod)"),
        "{names:?}"
    );
    assert!(names.len() <= 3, "{names:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_id_form_and_the_bare_id_resolve() {
    let x = env();
    let id = x.resolver.id_of("Git: example.test");
    // a name with a colon can only be written by id
    for ph in [
        format!("{{{{vw:id:{id}}}}}"),
        format!("{{{{vw:id:{}}}}}", id.to_uppercase()),
        format!("{{{{vw:{id}}}}}"),
    ] {
        let (text, is_err) = exec_echo(&x, &ph).await;
        assert!(!is_err, "{ph}: {text}");
        assert!(text.contains("[REDACTED"), "{ph}: {text}");
        require_no_leak("output", &text);
    }
    // the id form with a field
    let sid = x.resolver.id_of(LONG);
    let (text, is_err) = exec_echo(&x, &format!("{{{{vw:id:{sid}:username}}}}")).await;
    assert!(!is_err, "{text}");
    assert!(text.contains("ivo"), "{text}");
    // `id` with something else after it is still an item called `id`
    let (text, is_err) = exec_echo(&x, "{{vw:id:backup}}").await;
    assert!(is_err, "{text}");
    assert_eq!(error_of(&text)["code"], "item_not_found");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_address_lists_the_addresses_of_the_item() {
    let x = TEnv::new();
    // `locked` has the URI https://example.invalid/; the call goes to a test server
    let a = x.srv.a_url.clone();
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{a}/bearer"),
                   "headers": {"Authorization": "Bearer {{vw:locked:token}}"}}),
        )
        .await;
    assert!(is_err, "{text}");
    let e = error_of(&text);
    assert_eq!(e["code"], "host_not_allowed");
    assert_eq!(e["allowed_addresses"], json!(["https://example.invalid"]));
    assert!(e["message"].as_str().unwrap().contains("locked"), "{e}");
    assert!(
        e["message"].as_str().unwrap().contains("http://127.0.0.1"),
        "{e}"
    );
    assert!(
        e["hint"]
            .as_str()
            .unwrap()
            .contains("https://example.invalid"),
        "{e}"
    );
    assert_eq!(x.srv.log_for("a"), 0, "nothing may be sent");
    require_no_leak("error", &text);
    require_no_leak("audit", &x.audit_text());
    let ev = x
        .auditor
        .events()
        .into_iter()
        .rfind(|e| e.code == "host_not_allowed")
        .expect("audit event");
    assert_eq!(ev.options, ["https://example.invalid"]);
    assert_eq!(ev.reference, "locked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_locked_vault_has_its_own_code() {
    let x = env();
    x.resolver.set_error(Some(ErrorKind::Locked));
    let (text, is_err) = exec_echo(&x, "{{vw:sample-item}}").await;
    assert!(is_err, "{text}");
    let e = error_of(&text);
    assert_eq!(e["code"], "vault_locked");
    assert!(e["hint"].as_str().unwrap().contains("unlock"), "{e}");
    assert_eq!(last_event(&x).code, "vault_locked");
    assert_eq!(last_event(&x).error, "secret vault_locked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_same_codes_in_exec_write_file_and_http() {
    let x = env();
    let dir = engine::testkit::tmp_dir();
    let path = dir.join("f.env");
    let (text, is_err) = x
        .call(
            "write_file",
            json!({"path": path, "template": "K={{vw:sample-item:nope}}"}),
        )
        .await;
    assert!(is_err, "{text}");
    let e = error_of(&text);
    assert_eq!(e["code"], "field_not_found");
    assert_eq!(e["at"], "template");
    assert!(!path.exists());
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/bearer", x.srv.a_url),
                   "headers": {"Authorization": "Bearer {{vw:sampl-item:token}}"}}),
        )
        .await;
    assert!(is_err, "{text}");
    let e = error_of(&text);
    assert_eq!(e["code"], "item_not_found");
    assert_eq!(e["at"], "headers.Authorization");
    assert_eq!(e["closest"][0]["name"], "sample-item");
    assert_eq!(x.srv.log().len(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_codes_are_stable() {
    // the codes are the contract with the agent and with the audit trail
    let all = [
        (ErrorKind::ItemNotFound, "item_not_found"),
        (ErrorKind::FieldNotFound, "field_not_found"),
        (ErrorKind::FieldEmpty, "field_empty"),
        (ErrorKind::ItemAmbiguous, "item_ambiguous"),
        (ErrorKind::FieldAmbiguous, "field_ambiguous"),
        (ErrorKind::Locked, "vault_locked"),
        (ErrorKind::HostDenied, "host_not_allowed"),
        (ErrorKind::NotLoggedIn, "not_logged_in"),
        (ErrorKind::Unavailable, "unavailable"),
        (ErrorKind::BadResponse, "bad_response"),
        (ErrorKind::Denied, "denied"),
        (ErrorKind::ApprovalTimeout, "approval_timeout"),
        (ErrorKind::LockedHeadless, "locked_headless"),
        (ErrorKind::ApprovalHeadless, "approval_headless"),
    ];
    for (k, code) in all {
        assert_eq!(k.as_str(), code);
        assert_eq!(ErrorKind::from_code(code), Some(k));
    }
    assert_eq!(ErrorKind::from_code("no_such"), None);
}

// ---------------------------------------------------------------- find_items

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn find_items_gives_names_ids_fields_addresses_and_the_placeholders_to_copy() {
    let x = env();
    x.resolver
        .set_uris(LONG, &["https://sudo.example.test:8443/login"]);
    let (text, is_err) = x.call("find_items", json!({"query": "sudo"})).await;
    assert!(!is_err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["count"], 1);
    assert_eq!(v["matched"], 1);
    let it = &v["items"][0];
    assert_eq!(it["name"], LONG);
    assert_eq!(it["id"], x.resolver.id_of(LONG).as_str());
    assert_eq!(it["type"], "login");
    assert_eq!(it["fields"], json!(["username", "password", "API key"]));
    assert_eq!(it["uri_hosts"], json!(["https://sudo.example.test:8443"]));
    assert_eq!(it["placeholders"]["by_name"], format!("{{{{vw:{LONG}}}}}"));
    assert_eq!(
        it["placeholders"]["by_id"],
        id_placeholder(&x.resolver.id_of(LONG))
    );
    // no value, not even of the field names
    require_no_leak("find_items", &text);
    for secret in ["SUDO-pw-4455", "KEY-9988", T_NOURI_PW, T_LOCKED_TOK] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_placeholders_of_find_items_resolve_to_the_item() {
    let x = env();
    let (text, _) = x.call("find_items", json!({"limit": 100})).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    let items = v["items"].as_array().unwrap();
    assert!(items.len() >= 7, "{text}");
    for it in items {
        let name = it["name"].as_str().unwrap();
        let id = it["id"].as_str().unwrap();
        let by_id = it["placeholders"]["by_id"].as_str().unwrap();
        let p = parse_placeholders(by_id);
        assert_eq!(p.len(), 1, "{by_id}");
        let r = x.resolver.resolve(&p[0].reference).await;
        // an item without a password (the test items with only a token) answers field_not_found, not item_not_found
        match r {
            Ok(_) => {}
            Err(e) => assert_eq!(e.kind, ErrorKind::FieldNotFound, "{name} {id}"),
        }
        match it["placeholders"].get("by_name") {
            Some(n) => {
                let n = n.as_str().unwrap();
                let p = parse_placeholders(n);
                assert_eq!(p.len(), 1, "{n}");
                assert_eq!(p[0].reference.item, name);
                match x.resolver.resolve(&p[0].reference).await {
                    Ok(_) => {}
                    Err(e) => assert_eq!(e.kind, ErrorKind::FieldNotFound, "{n}"),
                }
            }
            // the grammar cannot carry this name: only the id form is offered
            None => assert!(name_placeholder(name).is_none(), "{name}"),
        }
    }
    let colon = items
        .iter()
        .find(|i| i["name"] == "Git: example.test")
        .expect("the item with a colon");
    assert!(colon["placeholders"].get("by_name").is_none());
    let r = parse_placeholders(colon["placeholders"]["by_id"].as_str().unwrap());
    let s = x.resolver.resolve(&r[0].reference).await.expect("by id");
    assert_eq!(s.value.expose(), b"GIT-pw-5566");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn find_items_query_limit_and_defaults() {
    let x = env();
    // a word of a name, any case
    let (text, _) = x.call("find_items", json!({"query": "TRACKER"})).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["matched"], 2);
    // the limit cuts the list, not the count of what matched
    let (text, _) = x
        .call("find_items", json!({"query": "tracker", "limit": 1}))
        .await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (v["count"].as_u64(), v["matched"].as_u64()),
        (Some(1), Some(2))
    );
    // no query: the items by name; the default limit is 20, the largest 100
    let (text, _) = x.call("find_items", json!({})).await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["count"], v["matched"]);
    let (text, _) = x.call("find_items", json!({"limit": 0})).await;
    assert!(serde_json::from_str::<Value>(&text).is_ok(), "{text}");
    // a miss falls back to the closest names
    let (text, _) = x
        .call("find_items", json!({"query": "trackre example"}))
        .await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert!(v["count"].as_u64().unwrap() >= 1, "{text}");
    // nothing close: an empty list, not an error
    let (text, is_err) = x.call("find_items", json!({"query": "zzzzzzzz"})).await;
    assert!(!is_err, "{text}");
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap()["count"], 0);
    // a wrong type is an argument error
    let (text, is_err) = x.call("find_items", json!({"query": {"a": 1}})).await;
    assert!(is_err && text.contains("query"), "{text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn find_items_with_a_locked_vault_is_an_error() {
    let x = env();
    x.resolver.set_error(Some(ErrorKind::Locked));
    let (text, is_err) = x.call("find_items", json!({"query": "sudo"})).await;
    assert!(is_err, "{text}");
    assert_eq!(error_of(&text)["code"], "vault_locked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn find_items_is_audited_with_its_query_and_never_asks() {
    let x = env();
    let asked = x.approver.count();
    let (_, is_err) = x.call("find_items", json!({"query": "sudo"})).await;
    assert!(!is_err);
    assert_eq!(x.approver.count(), asked, "metadata is not asked about");
    let ev = last_event(&x);
    assert_eq!(ev.tool, "find_items");
    assert_eq!(ev.query, "sudo");
    assert_eq!(ev.status, "ok");
    assert_eq!(ev.client, "test-agent");
    // the audit trail does not hold the results
    let audit = x.audit_text();
    for part in [LONG, &x.resolver.id_of(LONG), "API key"] {
        assert!(!audit.contains(part), "{part} in the audit trail: {audit}");
    }
    require_no_leak("audit", &audit);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_that_is_a_secret_is_not_kept_in_the_audit_trail() {
    // the agent put a value where an item name goes: the scrubber knows the value of this session
    let x = env();
    let (_, is_err) = exec_echo(&x, "{{vw:sample-item}}").await;
    assert!(!is_err);
    let (text, is_err) = exec_echo(&x, &format!("{{{{vw:{T_PASSWORD}}}}}")).await;
    assert!(is_err);
    assert!(!text.contains(T_PASSWORD), "{text}");
    assert!(!x.audit_text().contains(T_PASSWORD), "{}", x.audit_text());
}
