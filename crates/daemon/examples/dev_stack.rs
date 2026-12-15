//! Development stack for the window interface (feature `testkit`): a daemon on a temporary data directory, a fake
//! Vaultwarden from the test kits, and a small control server, all on free loopback ports. It prints one JSON line
//! with the addresses and stops (removing everything) when stdin closes or a `quit` line arrives.
//!
//! ```text
//! cargo run -p daemon --example dev_stack --features testkit -- [--approval-timeout SECS] [--no-2fa] [--default-server URL] [--demo]
//! ```
//!
//! The control server stands in for what the tests cannot do from a browser: it makes the daemon print a fresh
//! sign-in URL (`POST /login`) and plays an agent that asks for a value (`POST /resolve`, which waits for the
//! user's answer in the window) and the engine that writes the audit trail (`POST /audit`). Nothing real is involved: the account, its password and the 2FA code are
//! made-up values printed in the first line.

#![allow(missing_docs, clippy::print_stdout, clippy::print_stderr)]

use std::convert::Infallible;
use std::io::BufRead;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use bytes::Bytes;
use daemon::proto::ResolveResult;
use daemon::window::NoBrowser;
use daemon::{ClientConfig, Daemon, DaemonClient, DaemonConfig, Paths};
use engine::testkit::tmp_dir;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::Notify;
use vwclient::testkit::{fake_demo, fake_with_data};

const TOTP: &str = "123456";

struct Ctl {
    daemon_app: Arc<daemon::app::App>,
    client: Arc<DaemonClient>,
    quit: Arc<Notify>,
}

fn reply(status: StatusCode, v: &Value) -> Response<Full<Bytes>> {
    let mut r = Response::new(Full::new(Bytes::from(v.to_string())));
    *r.status_mut() = status;
    r.headers_mut().insert(
        hyper::header::CONTENT_TYPE,
        hyper::header::HeaderValue::from_static("application/json"),
    );
    r
}

async fn control(
    ctl: Arc<Ctl>,
    req: Request<Incoming>,
) -> Result<Response<Full<Bytes>>, Infallible> {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let body: Value = req
        .into_body()
        .collect()
        .await
        .ok()
        .and_then(|b| serde_json::from_slice(&b.to_bytes()).ok())
        .unwrap_or(Value::Null);
    let out = match (&method, path.as_str()) {
        (&Method::POST, "/login") => {
            let view = body.get("view").and_then(Value::as_str).unwrap_or("status");
            reply(
                StatusCode::OK,
                &json!({"url": ctl.daemon_app.window.login_url(view).unwrap_or_default()}),
            )
        }
        (&Method::GET, "/state") => {
            let s = ctl.daemon_app.vault.status();
            reply(
                StatusCode::OK,
                &json!({"unlocked": s.unlocked, "pending_approvals": ctl.daemon_app.approvals.count()}),
            )
        }
        (&Method::POST, "/resolve") => {
            let p = json!({
                "client": body.get("client").and_then(Value::as_str).unwrap_or("claude-code"),
                "item": body.get("item").and_then(Value::as_str).unwrap_or("test-item"),
                "field": body.get("field").and_then(Value::as_str).unwrap_or("password"),
                "call_id": body.get("call_id").and_then(Value::as_u64).unwrap_or(1),
                "action": body.get("action").and_then(Value::as_str).unwrap_or("exec"),
                "host": body.get("host").and_then(Value::as_str).unwrap_or(""),
                // what the approval card shows: scheme, method, path, command_preview, file_path, template_preview
                "details": body.get("details").cloned().unwrap_or_else(|| json!({})),
            });
            match ctl.client.call::<ResolveResult>("resolve", p).await {
                Ok(r) => {
                    let value = base64::engine::general_purpose::STANDARD
                        .decode(r.value_b64.as_bytes())
                        .map(|b| String::from_utf8_lossy(&b).into_owned())
                        .unwrap_or_default();
                    reply(
                        StatusCode::OK,
                        &json!({"ok": true, "value": value, "note": r.note}),
                    )
                }
                Err(e) => reply(
                    StatusCode::OK,
                    &json!({"ok": false, "error": format!("{e:?}")}),
                ),
            }
        }
        // plays the engine of the broker: writes an event into the audit trail as the engine does after a tool call
        (&Method::POST, "/audit") => match ctl
            .client
            .call::<Value>("audit", json!({"event": body}))
            .await
        {
            Ok(_) => reply(StatusCode::OK, &json!({"ok": true})),
            Err(e) => reply(
                StatusCode::OK,
                &json!({"ok": false, "error": format!("{e:?}")}),
            ),
        },
        (&Method::POST, "/quit") => {
            ctl.quit.notify_one();
            reply(StatusCode::OK, &json!({"result": "ok"}))
        }
        _ => reply(StatusCode::NOT_FOUND, &json!({"error": "not found"})),
    };
    Ok(out)
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| args.iter().any(|a| a == name);
    let approval_timeout = args
        .iter()
        .position(|a| a == "--approval-timeout")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(120);

    let (fake, acct) = if flag("--demo") {
        fake_demo().await
    } else {
        fake_with_data().await
    };
    if !flag("--no-2fa") {
        fake.st().totp_code = Some(TOTP.to_string());
    }
    let dir = tmp_dir();
    let endpoint = if cfg!(windows) {
        format!(r"\\.\pipe\sb-devstack-{}", std::process::id())
    } else {
        dir.join("t.sock").to_string_lossy().into_owned()
    };
    // the fake vault derives keys with 5000 passes: the administrator's policy allows that here
    let default_server = args
        .iter()
        .position(|a| a == "--default-server")
        .and_then(|i| args.get(i + 1))
        .cloned();
    let mut policy = json!({"allow_weak_kdf": true});
    if let Some(u) = &default_server {
        policy["default_server"] = json!(u);
    }
    std::fs::write(dir.join("policy.json"), policy.to_string()).expect("policy");
    let mut cfg = DaemonConfig::new(Paths::new(dir.join("data")));
    cfg.policy_path = dir.join("policy.json");
    cfg.endpoint = Some(endpoint.clone());
    cfg.opener = Arc::new(NoBrowser);
    cfg.http_port = 0;
    cfg.approval_timeout = Duration::from_secs(approval_timeout);
    let daemon = Daemon::start(cfg).await.expect("daemon starts");

    // the daemon takes the agent of a connection from the client hint: the clients below pose as Claude Code, so a
    // card for client `claude-code` is verified (no yellow note, "always" offered) and other client names differ
    // from it. `--no-agent` sends no hint (the daemon then looks at the process tree and finds nobody).
    let hint = if args.iter().any(|a| a == "--no-agent") {
        ""
    } else {
        "claude-code"
    };
    let client = DaemonClient::new(ClientConfig {
        endpoint,
        client_hint: hint.into(),
        args: vec!["mcp".into()],
        spawn: None,
        start_wait: Duration::ZERO,
    });
    let quit = Arc::new(Notify::new());
    let ctl = Arc::new(Ctl {
        daemon_app: Arc::clone(&daemon.app),
        client,
        quit: Arc::clone(&quit),
    });

    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("control port");
    let control_port = listener.local_addr().expect("addr").port();
    let c2 = Arc::clone(&ctl);
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            let c = Arc::clone(&c2);
            tokio::spawn(async move {
                let svc = service_fn(move |r| control(Arc::clone(&c), r));
                let _ = http1::Builder::new()
                    .serve_connection(TokioIo::new(stream), svc)
                    .await;
            });
        }
    });

    // stdin: EOF or a `quit` line stops the stack
    let q = Arc::clone(&quit);
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines() {
            match line {
                Ok(l) if l.trim() == "quit" => break,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        q.notify_one();
    });

    let first_login = daemon.app.window.login_url("status").unwrap_or_default();
    println!(
        "{}",
        json!({
            "window": format!("http://127.0.0.1:{}", daemon.http_port),
            "login_url": first_login,
            "control": format!("http://127.0.0.1:{control_port}"),
            "vault_url": fake.srv.url,
            "email": acct.email,
            "password": String::from_utf8_lossy(&acct.password),
            "totp": if flag("--no-2fa") { Value::Null } else { json!(TOTP) },
            "data_dir": dir.join("data").to_string_lossy(),
            "pid": std::process::id(),
        })
    );

    tokio::select! {
        () = quit.notified() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    daemon.stop().await;
    drop(dir);
}
