//! The lookup of items through the daemon: an inexact name, an id, a shortened id, an ambiguous name, a wrong field
//! and a refused address each get their own reason and the names that help (never a value); `find_items`; the audit
//! trail; and the engine on top of it, end to end.

mod common;

use std::sync::Arc;

use common::{Env, Opts, Web};
use daemon::proto::{FindItemsResult, ResolveResult};
use daemon::{
    CallError, DaemonApprover, DaemonAuditor, DaemonClient, DaemonDecisions, DaemonResolver,
    DaemonSettings,
};
use engine::{Config, Engine};
use serde_json::{Value, json};
use vwclient::testkit::{Item, field};

const V: [&str; 6] = [
    "pw-VALUE-1",
    "tok-VALUE",
    "custom-pw-VALUE",
    "note-VALUE",
    "alice",
    "org-pw",
];

async fn setup() -> (Env, Web, Arc<DaemonClient>) {
    let e = Env::new(Opts::trusted()).await;
    // names the lookup has to tell apart
    e.fake.add_item(&Item {
        fields: vec![field("blank", "", 0), field("key", "KEY-VALUE", 1)],
        ..Item::login("Tracker \u{2014} Example (prod)", "TRK-VALUE")
    });
    e.fake
        .add_item(&Item::login("tracker-example-staging", "STG-VALUE"));
    e.fake
        .add_item(&Item::login("Git: example.test", "GIT-VALUE"));
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    // nothing is asked: the lookup is what is tested
    let (st, v, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"ask_on_first_use": false})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    let c = e.client();
    (e, w, c)
}

fn resolve_params(item: &str, field: &str, host: &str) -> Value {
    json!({"client": "agent-x", "item": item, "field": field, "call_id": 1,
           "action": if host.is_empty() { "exec" } else { "http_request" }, "host": host,
           "details": {"scheme": "https", "method": "GET", "path": "/x"}})
}

async fn resolve(c: &DaemonClient, item: &str, field: &str) -> Result<ResolveResult, CallError> {
    c.call("resolve", resolve_params(item, field, "")).await
}

/// The refusal: the IPC code (the class) and what the answer says in `data`.
fn refusal<T: std::fmt::Debug>(r: Result<T, CallError>) -> (String, Value) {
    match r {
        Err(CallError::Detail { code, data, .. }) => (code, data),
        Err(CallError::Daemon(code)) => (code, Value::Null),
        other => panic!("not a refusal: {other:?}"),
    }
}

fn names(d: &Value) -> Vec<String> {
    d["detail"]["candidates"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| c["name"].as_str().unwrap().to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_misspelled_name_gets_the_closest_items_and_their_ids() {
    let (_e, _w, c) = setup().await;
    let (code, data) = refusal(resolve(&c, "tracker example", "password").await);
    // the class is what an older client reads; the reason and the names are in `data`
    assert_eq!(code, "not_found");
    assert_eq!(data["reason"], "item_not_found");
    let n = names(&data);
    assert!(
        n.contains(&"Tracker \u{2014} Example (prod)".to_string()),
        "{n:?}"
    );
    assert!(n.contains(&"tracker-example-staging".to_string()), "{n:?}");
    assert!(n.len() <= 3, "{n:?}");
    let first = &data["detail"]["candidates"][0];
    assert_eq!(first["id"].as_str().unwrap().len(), 36);
    // names, ids and nothing else
    let text = data.to_string();
    for v in V
        .iter()
        .chain(["TRK-VALUE", "STG-VALUE", "KEY-VALUE"].iter())
    {
        assert!(!text.contains(v), "{v} in {text}");
    }
    // nothing close: no guess
    let (code, data) = refusal(resolve(&c, "zzzzzz yyyyyy", "password").await);
    // nothing to add to the class: no `data`
    assert_eq!(code, "not_found");
    assert!(data.is_null(), "{data}");
    assert!(names(&data).is_empty(), "{data}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_name_that_differs_in_case_dashes_or_spaces_resolves_when_one_item_matches() {
    let (_e, _w, c) = setup().await;
    for (typed, value) in [
        ("TEST-ITEM", "pw-VALUE-1"),
        (" test-item ", "pw-VALUE-1"),
        ("test\u{2010}item", "pw-VALUE-1"),
        ("tracker \u{2013} example (PROD)", "TRK-VALUE"),
    ] {
        let r = resolve(&c, typed, "password")
            .await
            .unwrap_or_else(|e| panic!("{typed}: {e:?}"));
        assert_eq!(base64_value(&r), value, "{typed} is another item");
    }
    // a spelling that is a prefix of a name is not that name: `test-item` exists next to `test-item-2`
    let (_, data) = refusal(resolve(&c, "test-ite", "password").await);
    assert_eq!(data["reason"], "item_not_found");
    assert!(names(&data).contains(&"test-item".to_string()), "{data}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_exact_name_wins_and_two_exact_names_are_ambiguous() {
    let (e, _w, c) = setup().await;
    // `Spike-Broker-Test` also exists in another case
    e.fake
        .add_item(&Item::login("spike-broker-test", "lower-VALUE"));
    // a resync is allowed after the clock moves
    e.clock.advance(std::time::Duration::from_secs(120));
    // a miss reads the vault again (the lenient match above would have hidden the new item for a while)
    let _ = resolve(&c, "no such item at all", "password").await;
    let r = resolve(&c, "spike-broker-test", "password").await.unwrap();
    assert_eq!(base64_value(&r), "lower-VALUE", "the exact name wins");
    // the lenient spelling matches both: ambiguous, with the ids
    let (code, data) = refusal(resolve(&c, "SPIKE-BROKER-TEST", "password").await);
    assert_eq!(code, "ambiguous");
    assert_eq!(data["reason"], "item_ambiguous");
    assert_eq!(names(&data).len(), 2, "{data}");
    // two items with the same exact name
    let (code, data) = refusal(resolve(&c, "dup-name", "password").await);
    assert_eq!(code, "ambiguous");
    assert_eq!(data["reason"], "item_ambiguous");
    let ids: Vec<&str> = data["detail"]["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    // and each of them is reachable by id
    for id in ids {
        let r = resolve(&c, &format!("id:{id}"), "password").await;
        assert!(r.is_ok(), "{id}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_id_form_the_bare_id_and_a_shortened_id() {
    let (_e, _w, c) = setup().await;
    let id = "00000000-0000-4000-8000-000000000001";
    for form in [
        format!("id:{id}"),
        id.to_string(),
        format!("id:{}", id.to_uppercase()),
    ] {
        let r = resolve(&c, &form, "password").await.unwrap();
        // the value of the first item of the fake vault
        let v = base64_value(&r);
        assert_eq!(v, "pw-VALUE-1", "{form}");
    }
    // an id nobody has
    let (_, data) =
        refusal(resolve(&c, "id:99999999-aaaa-4bbb-8ccc-000000000009", "password").await);
    assert_eq!(data["reason"], "item_not_found");
    assert_eq!(data["detail"]["unknown_id"], true);
    // a shortened id: it says so and lists the items whose id starts that way, picks none
    let (_, data) = refusal(
        resolve(
            &c,
            "00000000-0000-4000-8000-00000000000\u{2026}",
            "password",
        )
        .await,
    );
    assert_eq!(data["reason"], "item_not_found");
    assert_eq!(data["detail"]["shortened_id"], true);
    assert_eq!(names(&data).len(), 3, "at most three: {data}");
    let (_, data) = refusal(resolve(&c, "00000000-0000-4000-8000-000000000002", "nope").await);
    assert_eq!(
        data["reason"], "field_not_found",
        "a full id resolves; the field is what fails"
    );
}

fn base64_value(r: &ResolveResult) -> String {
    use base64::Engine as _;
    String::from_utf8(
        base64::engine::general_purpose::STANDARD
            .decode(r.value_b64.as_bytes())
            .unwrap(),
    )
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_wrong_field_lists_the_fields_of_the_item() {
    let (_e, _w, c) = setup().await;
    let (code, data) = refusal(resolve(&c, "test-item", "nope").await);
    assert_eq!(code, "not_found");
    assert_eq!(data["reason"], "field_not_found");
    let fields: Vec<&str> = data["detail"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap())
        .collect();
    // the built-ins that hold a value, the custom fields (the one named like a built-in with `field:`), no
    // linked field
    for f in [
        "username",
        "password",
        "notes",
        "uri",
        "token",
        "field:password",
        "flag",
        "dup",
    ] {
        assert!(fields.contains(&f), "{f} in {fields:?}");
    }
    assert!(
        !fields.contains(&"linked") && !fields.contains(&"totp"),
        "{fields:?}"
    );
    assert_eq!(data["detail"]["item"]["name"], "test-item");
    // a field that exists and is empty
    let (_, data) = refusal(resolve(&c, "Tracker \u{2014} Example (prod)", "blank").await);
    assert_eq!(data["reason"], "field_empty");
    // the same field of an item that has none of it
    let (_, data) = refusal(resolve(&c, "a-note", "password").await);
    assert_eq!(data["reason"], "field_not_found");
    let notes: Vec<&str> = data["detail"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap())
        .collect();
    assert_eq!(notes, ["notes"]);
    // two custom fields with one name
    let (code, data) = refusal(resolve(&c, "test-item", "dup").await);
    assert_eq!(code, "ambiguous");
    assert_eq!(data["reason"], "field_ambiguous");
    // the values of the item are not in any answer
    let text = data.to_string();
    for v in V {
        assert!(!text.contains(v), "{v}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_address_lists_the_addresses_of_the_item() {
    let (e, _w, c) = setup().await;
    let r = c
        .call::<ResolveResult>(
            "resolve",
            resolve_params("test-item", "password", "evil.example.test"),
        )
        .await;
    let (code, data) = refusal(r);
    assert_eq!(code, "host_denied");
    assert_eq!(data["reason"], "host_not_allowed");
    assert_eq!(
        data["detail"]["hosts"],
        json!([
            "https://app.example.test:8443",
            "https://other.example.test"
        ])
    );
    assert_eq!(data["detail"]["item"]["name"], "test-item");
    // the other way to the same address: `destination`
    let r = c
        .call::<Value>(
            "destination",
            json!({"client": "agent-x", "item": "test-item", "call_id": 2, "host": "evil.example.test",
                   "details": {"scheme": "https"}}),
        )
        .await;
    let (code, data) = refusal(r);
    assert_eq!(code, "host_denied");
    assert_eq!(data["detail"]["hosts"].as_array().unwrap().len(), 2);
    let _ = e;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_locked_vault_answers_locked_for_a_lookup_and_for_find_items() {
    let e = Env::new(Opts::trusted()).await;
    let c = e.client();
    let (code, _) = refusal(resolve(&c, "test-item", "password").await);
    assert_eq!(code, "locked");
    let r = c
        .call::<FindItemsResult>(
            "find_items",
            json!({"client": "a", "query": "x", "limit": 5}),
        )
        .await;
    let (code, _) = refusal(r);
    assert_eq!(code, "locked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn find_items_answers_from_the_vault_without_a_question() {
    let (e, _w, c) = setup().await;
    let r: FindItemsResult = c
        .call(
            "find_items",
            json!({"client": "agent-x", "query": "test-item", "limit": 10}),
        )
        .await
        .unwrap();
    assert_eq!(r.matched, 2, "test-item and test-item-2");
    let t = &r.items[0];
    assert_eq!(t.name, "test-item");
    assert_eq!(t.id, "00000000-0000-4000-8000-000000000001");
    assert_eq!(t.kind, "login");
    assert_eq!(t.uris.len(), 2);
    assert!(t.fields.iter().any(|f| f == "token"));
    // the whole vault, by name; the limit applies to the list only
    let all: FindItemsResult = c
        .call(
            "find_items",
            json!({"client": "agent-x", "query": "", "limit": 3}),
        )
        .await
        .unwrap();
    assert_eq!(all.items.len(), 3);
    assert!(all.matched >= 10, "{}", all.matched);
    // an address
    let by_host: FindItemsResult = c
        .call(
            "find_items",
            json!({"client": "agent-x", "query": "app.example.test", "limit": 10}),
        )
        .await
        .unwrap();
    assert_eq!(by_host.items.len(), 1);
    // nothing in the answer is a value, and nothing was asked
    let text =
        serde_json::to_string(&all.items).unwrap() + &serde_json::to_string(&r.items).unwrap();
    for v in V {
        assert!(!text.contains(v), "{v} in {text}");
    }
    assert_eq!(e.app().approvals.count(), 0);
}

/// The engine on top of the daemon: the way an agent meets it.
fn engine_over(c: &Arc<DaemonClient>) -> (Arc<Engine>, Arc<DaemonAuditor>) {
    let auditor = Arc::new(DaemonAuditor::new(Arc::clone(c)));
    let engine = Engine::new(Config {
        resolver: Some(Arc::new(DaemonResolver(Arc::clone(c)))),
        approver: Some(Arc::new(DaemonApprover(Arc::clone(c)))),
        auditor: Some(auditor.clone()),
        decisions: Some(Arc::new(DaemonDecisions(Arc::clone(c)))),
        settings: Some(Arc::new(DaemonSettings(Arc::clone(c)))),
        client: "agent-x".into(),
        ..Config::default()
    });
    (engine, auditor)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_agent_gets_a_structured_error_and_the_journal_and_the_window_say_it_in_words() {
    let (e, w, c) = setup().await;
    let (engine, auditor) = engine_over(&c);
    let (text, is_err) = engine
        .call_tool(
            "exec",
            json!({"shell": "bash", "command": "echo {{vw:tracker example}}"})
                .to_string()
                .as_bytes(),
        )
        .await;
    assert!(is_err, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["error"]["code"], "item_not_found");
    assert!(
        v["error"]["closest"].as_array().unwrap().len() >= 2,
        "{text}"
    );
    assert!(
        v["error"]["hint"].as_str().unwrap().contains("{{vw:id:"),
        "{text}"
    );
    assert!(!text.contains("or the address is not allowed"), "{text}");
    for val in V {
        assert!(!text.contains(val), "{val}");
    }
    // a wrong field
    let (text, _) = engine
        .call_tool(
            "exec",
            json!({"shell": "bash", "command": "echo {{vw:test-item:tokn}}"})
                .to_string()
                .as_bytes(),
        )
        .await;
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap()["error"]["code"],
        "field_not_found"
    );
    // an address
    let (text, _) = engine
        .call_tool(
            "http_request",
            json!({"method": "GET", "url": "https://evil.example.test/x",
                   "headers": {"Authorization": "Bearer {{vw:test-item:token}}"}})
            .to_string()
            .as_bytes(),
        )
        .await;
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["error"]["code"], "host_not_allowed", "{text}");
    assert_eq!(
        v["error"]["allowed_addresses"].as_array().unwrap().len(),
        2,
        "{text}"
    );
    // the search
    let (text, is_err) = engine
        .call_tool(
            "find_items",
            json!({"query": "tracker"}).to_string().as_bytes(),
        )
        .await;
    assert!(!is_err, "{text}");
    let found: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(found["matched"], 2);
    auditor.flush().await;

    // the journal of the daemon carries the code, the reference as typed and the advice
    let events = e.app().audit.read(None, 200);
    let miss = events
        .iter()
        .find(|v| v["code"] == "item_not_found")
        .expect("the miss is in the journal");
    assert_eq!(miss["ref"], "tracker example:password");
    assert_eq!(miss["tool"], "exec");
    assert!(
        miss["hint"].as_str().unwrap().contains("Closest items"),
        "{miss}"
    );
    assert!(miss["options"].as_array().unwrap().len() >= 2);
    assert!(
        events
            .iter()
            .any(|v| v["code"] == "field_not_found" && v["ref"] == "test-item:tokn")
    );
    assert!(
        events
            .iter()
            .any(|v| v["code"] == "host_not_allowed" && v["ref"] == "test-item")
    );
    let search = events
        .iter()
        .find(|v| v["tool"] == "find_items")
        .expect("the search is in the journal");
    assert_eq!(search["query"], "tracker");
    let journal = serde_json::to_string(&events).unwrap();
    for val in V {
        assert!(!journal.contains(val), "{val} in the journal");
    }
    // the results of the search are not in it: the entry has the query and the counts, no item
    assert!(
        search.get("options").is_none() && search.get("ref").is_none(),
        "{search}"
    );
    assert_eq!(search["note"], "2 of 2");

    // the window API hands the same entries over
    let (st, body, _) = w.req("GET", "/api/audit?limit=200", None).await;
    assert_eq!(st, 200, "{body}");
    let listed = body["events"].as_array().unwrap();
    assert!(
        listed
            .iter()
            .any(|v| v["code"] == "item_not_found" && v["ref"] == "tracker example:password"),
        "{body}"
    );
}

// ---------------------------------------------------------------- decisions, fields before questions, stale vault

async fn asking() -> (Env, Web, Arc<DaemonClient>) {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    let c = e.client();
    (e, w, c)
}

async fn wait_pending(w: &Web, n: usize) -> Vec<Value> {
    for _ in 0..200 {
        let (st, v, _) = w.req("GET", "/api/approvals", None).await;
        assert_eq!(st, 200, "{v}");
        let p = v["approvals"].as_array().unwrap().clone();
        if p.len() == n {
            return p;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("expected {n} pending approvals");
}

async fn answer(w: &Web, id: &str, decision: &str) {
    let (st, v, _) = w
        .req(
            "POST",
            &format!("/api/approvals/{id}"),
            Some(json!({"decision": decision})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
}

fn http_params(item: &str, call: u64) -> Value {
    resolve_params(item, "password", "x.example.test")
        .as_object()
        .map(|o| {
            let mut o = o.clone();
            o.insert("call_id".into(), json!(call));
            Value::Object(o)
        })
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_always_answer_is_kept_for_the_exact_name_and_the_id_but_not_for_a_folded_name() {
    let (_e, w, c) = asking().await;
    // the exact name: "always" is stored, the next call is not asked
    let c1 = Arc::clone(&c);
    let t = tokio::spawn(async move {
        c1.call::<ResolveResult>("resolve", http_params("with-item-key", 1))
            .await
    });
    let p = wait_pending(&w, 1).await;
    // the card names the item as the vault does
    assert_eq!(p[0]["item"], "with-item-key");
    answer(&w, p[0]["id"].as_str().unwrap(), "allow_always").await;
    assert_eq!(t.await.unwrap().unwrap().note, "allow_always");
    let r: ResolveResult = c
        .call("resolve", http_params("with-item-key", 2))
        .await
        .unwrap();
    assert_eq!(r.note, "allow_always_stored");

    // a folded name does not read that decision and does not store one: the card says which item it is
    let c2 = Arc::clone(&c);
    let t = tokio::spawn(async move {
        c2.call::<ResolveResult>("resolve", http_params("WITH-ITEM-KEY", 3))
            .await
    });
    let p = wait_pending(&w, 1).await;
    assert_eq!(
        p[0]["item"], "with-item-key",
        "the card shows the name in the vault, not the text typed"
    );
    answer(&w, p[0]["id"].as_str().unwrap(), "allow_always").await;
    let r = t.await.unwrap().unwrap();
    assert_eq!(
        r.note, "allow_once",
        "an always answer for a folded name counts as once"
    );
    let (_, d, _) = w.req("GET", "/api/decisions", None).await;
    assert_eq!(d["decisions"].as_array().unwrap().len(), 1, "{d}");
    // and the next call with it asks again
    let c3 = Arc::clone(&c);
    let t = tokio::spawn(async move {
        c3.call::<ResolveResult>("resolve", http_params("WITH-ITEM-KEY", 4))
            .await
    });
    let p = wait_pending(&w, 1).await;
    answer(&w, p[0]["id"].as_str().unwrap(), "deny").await;
    assert!(t.await.unwrap().is_err());

    // the id form is the item exactly: a stored decision is read and written for it
    let id = "00000000-0000-4000-8000-000000000002";
    let c4 = Arc::clone(&c);
    let t = tokio::spawn(async move {
        c4.call::<ResolveResult>("resolve", http_params(&format!("id:{id}"), 5))
            .await
    });
    let p = wait_pending(&w, 1).await;
    assert_eq!(p[0]["item"], "with-item-key");
    answer(&w, p[0]["id"].as_str().unwrap(), "allow_always").await;
    assert_eq!(t.await.unwrap().unwrap().note, "allow_always");
    let r: ResolveResult = c
        .call("resolve", http_params(&format!("id:{id}"), 6))
        .await
        .unwrap();
    assert_eq!(r.note, "allow_always_stored");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_field_the_item_does_not_have_is_refused_before_anyone_is_asked() {
    let (e, w, c) = asking().await;
    let r = c
        .call::<ResolveResult>("resolve", {
            let mut p = http_params("with-item-key", 1);
            p["field"] = json!("passwrd");
            p
        })
        .await;
    let (_, data) = refusal(r);
    assert_eq!(data["reason"], "field_not_found");
    assert_eq!(e.app().approvals.count(), 0, "nothing was asked");
    let (_, d, _) = w.req("GET", "/api/decisions", None).await;
    assert_eq!(d["decisions"].as_array().unwrap().len(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_exact_name_added_since_the_vault_was_read_wins_over_a_folded_match() {
    let (e, _w, c) = setup().await;
    // `TEST-ITEM` folds to `test-item`; an item with exactly that name is added to the server
    e.fake.add_item(&Item::login("TEST-ITEM", "NEWEXACT-VALUE"));
    // inside the minute the folded match stands; after it the vault is read again before it is accepted
    e.clock.advance(std::time::Duration::from_secs(120));
    let r = resolve(&c, "TEST-ITEM", "password").await.unwrap();
    assert_eq!(base64_value(&r), "NEWEXACT-VALUE");
    // a folded name that is still unique stays resolved
    let r = resolve(&c, "tracker \u{2013} example (prod)", "password")
        .await
        .unwrap();
    assert_eq!(base64_value(&r), "TRK-VALUE");
}
