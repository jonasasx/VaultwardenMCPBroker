//! `destination_item` against a scripted name server: the name is looked up once, the answer is checked, and the
//! connection goes to the checked address; a wildcard URI never opens a private address.

use std::net::IpAddr;

use serde_json::json;

use crate::netguard::scripted_dns;
use crate::testkit::{T_TOKEN, TEnv, TOpt};

fn strict() -> TEnv {
    TEnv::with(&TOpt {
        strict_net: true,
        ..TOpt::default()
    })
}

fn port_of(url: &str) -> String {
    url.rsplit(':').next().unwrap_or("0").to_string()
}

fn ip(s: &str) -> IpAddr {
    s.parse().expect("address")
}

async fn token_call(x: &TEnv, url: String) -> (String, bool) {
    x.call(
        "http_request",
        json!({"method": "GET", "url": url, "destination_item": "sample-item",
               "headers": {"Authorization": format!("Bearer {T_TOKEN}")}}),
    )
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_connection_goes_to_the_address_that_was_checked() {
    let x = strict();
    let port = port_of(&x.srv.a_url);
    let name = "pin.corp.example";
    x.resolver
        .set_uris("sample-item", &[format!("http://{name}:{port}").as_str()]);
    // the name answers with the address of the test server when it is checked, and with another private address
    // if it were asked again: a second lookup would send the request there
    scripted_dns::script(name, vec![vec![ip("127.0.0.1")], vec![ip("10.255.255.1")]]);
    let (text, is_err) = token_call(&x, format!("http://{name}:{port}/bearer")).await;
    assert!(!is_err && text.contains("\"status\": 200"), "{text}");
    assert_eq!(x.srv.log_for("A"), 1, "the checked address got the request");
    assert_eq!(scripted_dns::lookups(name), 1, "the name is looked up once");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_name_that_changes_to_a_private_address_is_refused_before_a_connection() {
    let x = strict();
    let port = port_of(&x.srv.a_url);
    let name = "rebind.corp.example";
    // the wildcard admits the name; it does not name the endpoint, so a private answer stays closed
    x.resolver.set_uris(
        "sample-item",
        &[format!("http://*.corp.example:{port}").as_str()],
    );
    scripted_dns::script(name, vec![vec![ip("127.0.0.1")], vec![ip("93.184.216.34")]]);
    let (text, is_err) = token_call(&x, format!("http://{name}:{port}/bearer")).await;
    assert!(
        is_err && text.contains("the destination address is closed"),
        "{text}"
    );
    assert!(
        x.srv.log().is_empty(),
        "nothing may reach the loopback server"
    );
    assert_eq!(
        scripted_dns::lookups(name),
        1,
        "the later answer is never consulted"
    );
    // an exact URI names the endpoint: the same answer is allowed
    x.resolver
        .set_uris("sample-item", &[format!("http://{name}:{port}").as_str()]);
    scripted_dns::script(name, vec![vec![ip("127.0.0.1")]]);
    let (text, is_err) = token_call(&x, format!("http://{name}:{port}/bearer")).await;
    assert!(!is_err, "{text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_metadata_address_behind_an_admitted_name_stays_closed() {
    let x = strict();
    let name = "meta.corp.example";
    x.resolver
        .set_uris("sample-item", &["http://*.corp.example:80"]);
    for answer in ["169.254.169.254", "100.100.100.200", "10.0.0.1"] {
        scripted_dns::script(name, vec![vec![ip(answer)]]);
        let (text, is_err) = token_call(&x, format!("http://{name}/latest/meta-data/")).await;
        assert!(
            is_err && text.contains("the destination address is closed"),
            "{answer}: {text}"
        );
    }
}
