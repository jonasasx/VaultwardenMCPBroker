//! Fake Vaultwarden alone (feature `testkit`), for unlocking a real, installed daemon with made-up data during
//! live checks in agent sessions. No daemon and no control server: only the fake server from the test kit on
//! a loopback port. It prints one JSON line and runs until stdin closes or a `quit` line arrives.
//!
//! ```text
//! cargo run -p daemon --example fake_vault --features testkit -- [--port N] [--no-2fa]
//! ```
//!
//! The line: `{"url", "email", "password", "twofactor": {"provider", "code"} | null, "items": [{"name",
//! "fields"}]}`, where `items` lists names and field names without values. Sign in with `POST /api/unlock` of the
//! daemon window using `url`, `email` and `password` (and the code when asked). The first item is bound to
//! `http://127.0.0.1:60277/`, so a test server on that port matches the host binding. Every value is made up.

#![allow(missing_docs, clippy::print_stdout, clippy::print_stderr)]

use std::io::BufRead;

use serde_json::{Value, json};
use tokio::sync::Notify;
use vwclient::KdfParams;
use vwclient::testkit::{Account, Fake, Item, field};

const EMAIL: &str = "fake.user@example.test";
const MASTER_PASSWORD: &str = "SPIKE-master-pw-5566";
const TOTP: &str = "123456";

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let no_2fa = args.iter().any(|a| a == "--no-2fa");
    let port = match args.iter().position(|a| a == "--port") {
        None => 0,
        Some(i) => match args.get(i + 1).and_then(|v| v.parse::<u16>().ok()) {
            Some(p) => p,
            None => {
                eprintln!("--port needs a number 0-65535");
                std::process::exit(2);
            }
        },
    };

    let acct = Account::new(EMAIL, MASTER_PASSWORD, KdfParams::pbkdf2(5000));
    let fake = Fake::start_on(acct, port).await;
    if !no_2fa {
        fake.st().totp_code = Some(TOTP.to_string());
    }
    fake.add_item(&Item {
        name: "spike-broker-test".into(),
        notes: "SPIKE-vw-note-99".into(),
        user: "spike-user".into(),
        pass: "SPIKE-vw-pw-7788".into(),
        uris: vec!["http://127.0.0.1:60277/".into()],
        fields: vec![field("token", "SPIKE-vw-tok-4455", 1)],
        ..Item::default()
    });
    fake.add_item(&Item {
        uris: vec!["https://example.invalid/".into()],
        ..Item::login("other-service", "SPIKE-other-1122")
    });

    let items: Vec<Value> = vec![
        json!({"name": "spike-broker-test", "fields": ["username", "password", "token", "notes", "uri"]}),
        json!({"name": "other-service", "fields": ["password", "uri"]}),
    ];
    println!(
        "{}",
        json!({
            "url": fake.srv.url,
            "email": EMAIL,
            "password": MASTER_PASSWORD,
            "twofactor": if no_2fa { Value::Null } else { json!({"provider": "authenticator", "code": TOTP}) },
            "items": items,
        })
    );

    // stdin: EOF or a `quit` line stops the server
    let quit = std::sync::Arc::new(Notify::new());
    let q = std::sync::Arc::clone(&quit);
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            match line {
                Ok(l) if l.trim() == "quit" => break,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        q.notify_one();
    });
    tokio::select! {
        () = quit.notified() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}
