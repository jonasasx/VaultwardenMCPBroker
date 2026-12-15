//! The MCP server in this process (port of `TestServeInProcessSetClient`).

use std::sync::Arc;

use engine::testkit::TEnv;
use engine::{Config, Decision, Engine, FakeApprover, Server};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn client_name_comes_from_client_info() {
    let x = TEnv::new();
    let approver = Arc::new(FakeApprover::new(Decision::AllowOnce));
    // no fixed client: the name is taken from `initialize`
    let e = Engine::new(Config {
        resolver: Some(x.resolver.clone()),
        approver: Some(approver.clone()),
        auditor: Some(x.auditor.clone()),
        ..Config::default()
    });
    let (mut cin, sin) = tokio::io::duplex(1 << 20);
    let (sout, mut cout) = tokio::io::duplex(1 << 20);
    let srv = Server::new(Arc::clone(&e));
    let run = tokio::spawn(async move { srv.serve(sin, sout).await });
    cin.write_all(br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"claude-code"}}}"#).await.unwrap();
    cin.write_all(b"\n").await.unwrap();
    cin.write_all(br#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"exec","arguments":{"shell":"bash","command":"true \"{{vw:sample-item:token}}\""}}}"#).await.unwrap();
    cin.write_all(b"\n").await.unwrap();
    drop(cin);
    run.await.unwrap().unwrap();
    let mut out = String::new();
    cout.read_to_string(&mut out).await.unwrap();
    assert_eq!(e.client(), "claude-code");
    let rq = approver.requests();
    assert_eq!(rq.len(), 1, "{out}");
    assert_eq!(rq[0].client, "claude-code");
    assert!(
        out.lines().count() == 2 && out.contains(r#""id":2"#),
        "{out}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn invalid_requests() {
    let x = TEnv::new();
    let (mut cin, sin) = tokio::io::duplex(1 << 20);
    let (sout, mut cout) = tokio::io::duplex(1 << 20);
    let srv = Server::new(Arc::clone(&x.engine));
    let run = tokio::spawn(async move { srv.serve(sin, sout).await });
    for line in [
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":"nope"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"nope"}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"nothing/here"}"#,
        r#"{"jsonrpc":"2.0","method":"nothing/here"}"#,
        "garbage",
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"exec","arguments":{"shell":"zsh","command":"x"}}}"#,
    ] {
        cin.write_all(line.as_bytes()).await.unwrap();
        cin.write_all(b"\n").await.unwrap();
    }
    drop(cin);
    run.await.unwrap().unwrap();
    let mut out = String::new();
    cout.read_to_string(&mut out).await.unwrap();
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 4, "{out}");
    assert!(out.contains(r#""id":1,"error":{"code":-32602,"message":"invalid params"}"#));
    assert!(out.contains(r#""id":2,"error":{"code":-32602,"message":"unknown tool"}"#));
    assert!(out.contains(r#""id":3,"error":{"code":-32601,"message":"method not found"}"#));
    assert!(out.contains(r#""isError":true"#));
}
