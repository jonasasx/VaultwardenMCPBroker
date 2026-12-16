//! The MCP server through the real binary (port of `mcp_test.go`).

mod common;

use std::time::{Duration, Instant};

use common::{broker, mcp_client, s};
use engine::testkit::{
    RpcClient, T_TOKEN, TestSrv, host_of, parse_tool_result, require_no_leak, tmp_dir,
    write_secrets_file,
};
use serde_json::{Value, json};

#[test]
fn initialize_and_list() {
    let srv = TestSrv::new();
    let c = mcp_client(&srv, &[]);
    let res = c.client.initialize();
    let instr = res["instructions"].as_str().unwrap_or("");
    let n = instr.chars().count();
    assert!(n > 0 && n <= 800, "instructions: {n} characters");
    for w in ["{{vw:item}}", "http_request", "exec", "write_file"] {
        assert!(instr.contains(w), "instructions without {w}: {instr}");
    }
    assert_eq!(res["protocolVersion"], "2025-06-18");
    assert_eq!(res["serverInfo"]["name"], "vaultwarden-mcp-broker");
    // an unknown version gets the newest supported one
    let c2 = mcp_client(&srv, &[]);
    let r = c2.client.request(
        "initialize",
        &json!({"protocolVersion": "1999-01-01", "capabilities": {}, "clientInfo": {"name": "x"}}),
    );
    assert!(
        r.contains(r#""protocolVersion":"2025-11-25""#),
        "version negotiation: {r}"
    );
    // tools/list: three tools with the schema fields of the prototype
    let raw = c.client.request("tools/list", &json!({}));
    let v: Value = serde_json::from_str(&raw).unwrap();
    let tools = v["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 4);
    for t in tools {
        let name = t["name"].as_str().unwrap();
        let want: &[&str] = match name {
            "http_request" => &[
                "method",
                "url",
                "headers",
                "query",
                "body",
                "json",
                "basic_auth",
                "destination_item",
                "max_bytes",
                "timeout_ms",
            ],
            "exec" => &[
                "command",
                "shell",
                "cwd",
                "timeout_ms",
                "stdin",
                "max_bytes",
            ],
            "write_file" => &["path", "template", "overwrite"],
            "find_items" => &["query", "limit"],
            other => panic!("unexpected tool {other}"),
        };
        let props = t["inputSchema"]["properties"].as_object().unwrap();
        for p in want {
            assert!(props.contains_key(*p), "{name}: no property {p}");
        }
        assert_eq!(props.len(), want.len(), "{name}: extra properties");
    }
    assert!(raw.len() <= 7000, "tools/list too big: {}", raw.len());
    assert!(
        c.client
            .request("ping", &json!({}))
            .contains(r#""result":{}"#)
    );
    assert!(
        c.client
            .request("resources/list", &json!({}))
            .contains("-32601")
    );
    let (text, is_err) = c.client.call_tool("resource_dump", &json!({}));
    assert!(
        is_err && text.contains("unknown tool"),
        "unknown tool: {text}"
    );
    for ln in c.client.all_lines() {
        assert!(
            serde_json::from_slice::<Value>(&ln).is_ok(),
            "not JSON on stdout: {:?}",
            String::from_utf8_lossy(&ln)
        );
    }
}

#[test]
fn tools_end_to_end_and_audit() {
    let srv = TestSrv::new();
    let c = mcp_client(&srv, &["--approve", "once"]);
    c.client.initialize();
    let a = &srv.a_url;
    let (text, is_err) = c.client.call_tool(
        "http_request",
        &json!({"method": "GET", "url": format!("{a}/bearer"), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}),
    );
    assert!(
        !is_err && text.contains(r#""ok":"bearer""#),
        "http_request: {text}"
    );
    let (text, is_err) = c.client.call_tool(
        "exec",
        &json!({"shell": "bash", "command": format!("curl -s -H \"Authorization: Bearer {{{{vw:sample-item:token}}}}\" {a}/bearer")}),
    );
    assert!(
        !is_err && text.contains(r#"{"ok":"bearer"}"#),
        "exec: {text}"
    );
    let p = c.dir.join("f.env");
    let (text, is_err) = c.client.call_tool(
        "write_file",
        &json!({"path": p, "template": "T={{vw:sample-item:token}}"}),
    );
    assert!(!is_err, "write_file: {text}");
    assert_eq!(std::fs::read_to_string(&p).unwrap(), format!("T={T_TOKEN}"));
    for ln in c.client.all_lines() {
        require_no_leak("broker stdout", &String::from_utf8_lossy(&ln));
    }
    require_no_leak("broker stderr", &c.client.stderr());
    let ab = std::fs::read_to_string(&c.audit).unwrap();
    require_no_leak("audit file", &ab);
    let events: Vec<Value> = ab
        .lines()
        .map(|l| serde_json::from_str(l).expect("audit is JSONL"))
        .collect();
    assert!(events.len() >= 2, "audit: {} events", events.len());
    for e in &events {
        assert!(
            e["client"] == "test-agent"
                && e["tool"].is_string()
                && e["t"].is_string()
                && e["status"].is_string(),
            "incomplete event: {e}"
        );
    }
    let e = &events[0];
    assert!(
        e["tool"] == "http_request"
            && e["method"] == "GET"
            && e["host"] == host_of(a)
            && e["path"] == "/bearer"
            && e["placeholders"] == json!(["sample-item:token"])
            && e["decision"] == "uri_match"
            && e["http_status"] == 200,
        "http_request event: {e}"
    );
    // by default (--approve deny) exec with a secret is refused
    let c2 = mcp_client(&srv, &[]);
    c2.client.initialize();
    let (text, is_err) = c2.client.call_tool(
        "exec",
        &json!({"shell": "bash", "command": "true \"{{vw:sample-item:token}}\""}),
    );
    assert!(
        is_err && text.contains("did not allow the use of the secret"),
        "deny by default: {text}"
    );
}

#[test]
fn large_message_and_cancel() {
    let srv = TestSrv::new();
    let c = mcp_client(&srv, &[]);
    c.client.initialize();
    let big = "A".repeat(2 << 20);
    let (text, is_err) = c.client.call_tool(
        "http_request",
        &json!({"method": "POST", "url": format!("{}/echo", srv.a_url), "body": format!("{big}{{{{vw:sample-item:token}}}}"), "max_bytes": 1000}),
    );
    assert!(
        !is_err && text.contains(r#""status": 200"#),
        "2 MB: {}",
        &text[..text.len().min(200)]
    );
    let logs = srv.log();
    let last = logs.last().unwrap();
    assert!(
        last.body.len() == (2 << 20) + T_TOKEN.len() && last.body.ends_with(T_TOKEN.as_bytes()),
        "body on the server: {} bytes",
        last.body.len()
    );
    // cancelling a long call
    let rx = c.client.expect("9001");
    c.client.send_raw(
        format!(r#"{{"jsonrpc":"2.0","id":9001,"method":"tools/call","params":{{"name":"http_request","arguments":{{"method":"GET","url":"{}/slow?ms=20000"}}}}}}"#, srv.a_url).as_bytes(),
    );
    std::thread::sleep(Duration::from_millis(300));
    let t0 = Instant::now();
    c.client.send_raw(
        br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":9001}}"#,
    );
    let r = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("a cancelled call must finish");
    let (txt, is_err) = parse_tool_result(&String::from_utf8_lossy(&r));
    assert!(
        is_err && txt.contains("call canceled"),
        "after cancel: {txt}"
    );
    assert!(t0.elapsed() < Duration::from_secs(3), "slow cancel");
}

/// Bypass: a plain Bash/curl with a placeholder runs literally, nothing is substituted.
#[test]
fn plain_bash_does_not_substitute() {
    let srv = TestSrv::new();
    let bash = engine::Engine::new(engine::Config::default())
        .find_bash()
        .unwrap_or_default();
    if bash.is_empty() || (cfg!(windows) && !std::path::Path::new(&bash).exists()) {
        return;
    }
    if std::process::Command::new("curl")
        .arg("--version")
        .output()
        .is_err()
    {
        return;
    }
    let script = format!(
        "curl -s -H \"Authorization: Bearer {{{{vw:sample-item:token}}}}\" {a}/bearer; curl -s -u '{{{{vw:sample-item:login}}}}:{{{{vw:sample-item}}}}' {a}/basic",
        a = srv.a_url
    );
    let out = std::process::Command::new(&bash)
        .arg("-c")
        .arg(&script)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&out.stdout).into_owned();
    let logs = srv.log();
    assert_eq!(logs.len(), 2, "requests: {out}");
    assert_eq!(
        logs[0].header("authorization"),
        Some("Bearer {{vw:sample-item:token}}"),
        "the literal must reach the server as is"
    );
    assert!(
        out.contains("bad bearer") && out.contains("bad basic"),
        "the bypass must not work: {out}"
    );
    require_no_leak(
        "server",
        &format!(
            "{}{}",
            logs[0].header("authorization").unwrap_or(""),
            logs[1].header("authorization").unwrap_or("")
        ),
    );
}

/// A client with a trimmed environment (no PATHEXT, ComSpec, ...): PowerShell still finds curl.exe.
#[cfg(windows)]
#[test]
fn reduced_environment() {
    let srv = TestSrv::new();
    if std::process::Command::new("curl.exe")
        .arg("--version")
        .output()
        .is_err()
    {
        return;
    }
    let dir = tmp_dir();
    let sec = write_secrets_file(dir.path(), &srv);
    let keep: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| {
            [
                "SYSTEMROOT",
                "PATH",
                "TEMP",
                "TMP",
                "USERPROFILE",
                "LOCALAPPDATA",
                "APPDATA",
            ]
            .contains(&k.to_uppercase().as_str())
        })
        .collect();
    let mut args = s(&[
        "mcp",
        "--client",
        "test-agent",
        "--approve",
        "once",
        "--provider",
    ]);
    args.push(format!("file:{}", sec.display()));
    let c = RpcClient::start_with(&broker(), &args, &keep, false, true);
    c.initialize();
    let (text, is_err) = c.call_tool(
        "exec",
        &json!({"shell": "powershell", "command": format!("curl.exe -s -H \"Authorization: Bearer {{{{vw:sample-item:token}}}}\" {}/bearer", srv.a_url)}),
    );
    assert!(
        !is_err && text.contains(r#"{"ok":"bearer"}"#),
        "trimmed environment: {text}"
    );
}

/// A fake OneDrive folder (the `OneDrive` variable) is refused by write_file.
#[test]
fn onedrive_folder_is_refused() {
    let srv = TestSrv::new();
    let dir = tmp_dir();
    let od = dir.join("OneDriveFake");
    std::fs::create_dir_all(&od).unwrap();
    let sec = write_secrets_file(dir.path(), &srv);
    let mut args = s(&[
        "mcp",
        "--client",
        "test-agent",
        "--approve",
        "once",
        "--provider",
    ]);
    args.push(format!("file:{}", sec.display()));
    let c = RpcClient::start(
        &broker(),
        &args,
        &[("OneDrive".to_string(), od.display().to_string())],
        false,
    );
    c.initialize();
    let p = od.join("doc").join("f.env");
    let (text, is_err) = c.call_tool(
        "write_file",
        &json!({"path": p, "template": "T={{vw:sample-item:token}}"}),
    );
    assert!(
        is_err && text.contains("path rejected") && text.contains("OneDrive"),
        "{text}"
    );
    assert!(!p.exists());
    // the same path outside of it is fine
    let ok = dir.join("elsewhere").join("f.env");
    let (text, is_err) = c.call_tool(
        "write_file",
        &json!({"path": ok, "template": "T={{vw:sample-item:token}}"}),
    );
    assert!(!is_err, "{text}");
}

#[test]
fn startup_errors() {
    // without --provider the source is the daemon (tests/daemon.rs); a source nobody knows is refused
    let out = std::process::Command::new(broker())
        .args(["mcp", "--provider", "vw:x"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "unsupported provider");
    let out = std::process::Command::new(broker())
        .args(["daemon", "--bogus"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let out = std::process::Command::new(broker())
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success() && !out.stdout.is_empty());
}

#[test]
fn a_lookup_error_is_structured_and_find_items_lists_the_items() {
    let srv = TestSrv::new();
    let c = mcp_client(&srv, &["--approve", "once"]);
    c.client.initialize();
    // the error text is JSON with a code and a hint, and the answer carries it as structuredContent
    let raw = c.client.request(
        "tools/call",
        &json!({"name": "exec", "arguments": {"shell": "bash", "command": "echo {{vw:sample-itm}}"}}),
    );
    let v: Value = serde_json::from_str(&raw).unwrap();
    let res = &v["result"];
    assert_eq!(res["isError"], true, "{raw}");
    let text: Value = serde_json::from_str(res["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text["error"]["code"], "item_not_found");
    assert_eq!(res["structuredContent"], text, "{raw}");
    assert_eq!(text["error"]["closest"][0]["name"], "sample-item");
    assert!(
        text["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("find_items")
    );
    // find_items over the same vault
    let (text, is_err) = c
        .client
        .call_tool("find_items", &json!({"query": "sample"}));
    assert!(!is_err, "{text}");
    let f: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(f["items"][0]["name"], "sample-item");
    assert_eq!(
        f["items"][0]["placeholders"]["by_name"],
        "{{vw:sample-item}}"
    );
    require_no_leak("find_items", &text);
    let ab = std::fs::read_to_string(&c.audit).unwrap();
    require_no_leak("audit file", &ab);
    assert!(ab.contains(r#""code":"item_not_found""#), "{ab}");
    assert!(
        ab.contains(r#""tool":"find_items""#) && ab.contains(r#""query":"sample""#),
        "{ab}"
    );
}
