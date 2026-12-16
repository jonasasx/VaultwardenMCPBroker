//! The wrap shell against the fake MCP server (port of `wrap_test.go`).

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{broker, direct_fake, fake, s, wrap_client};
use engine::testkit::{
    RpcClient, T_LOGIN, T_TOKEN, TestSrv, parse_tool_result, require_no_leak, sha_hex, tmp_dir,
    trunc, write_secrets_file,
};
use serde_json::{Value, json};

fn tok() -> Value {
    json!("{{vw:sample-item:token}}")
}

#[test]
fn initialize_instructions() {
    let srv = TestSrv::new();
    let long = "и".repeat(4050);
    type Case<'a> = (
        Vec<&'a str>,
        Vec<(&'a str, String)>,
        Box<dyn Fn(&str) -> bool>,
    );
    let cases: Vec<Case> = vec![
        (
            vec![],
            vec![],
            Box::new(|s| s.starts_with("ORIGINAL INSTRUCTIONS\n\n") && s.contains("{{vw:item}}")),
        ),
        (
            vec!["--instructions", "prepend"],
            vec![],
            Box::new(|s| {
                s.starts_with("vaultwarden-mcp-broker:") && s.ends_with("\n\nORIGINAL INSTRUCTIONS")
            }),
        ),
        (
            vec!["--instructions", "off"],
            vec![],
            Box::new(|s| s == "ORIGINAL INSTRUCTIONS"),
        ),
        // 4050 original characters: the added part would not fit the limit of 4096, it goes first
        (vec![], vec![("VW_MCP_BROKER_FAKE_INSTR", long.clone())], {
            let long = long.clone();
            Box::new(move |s| s.starts_with("vaultwarden-mcp-broker:") && s.ends_with(&long))
        }),
        (
            vec!["--instructions-limit", "100000"],
            vec![("VW_MCP_BROKER_FAKE_INSTR", long.clone())],
            {
                let long = long.clone();
                Box::new(move |s| s.starts_with(&long) && s.contains("vaultwarden-mcp-broker:"))
            },
        ),
        (
            vec![],
            vec![("VW_MCP_BROKER_FAKE_INSTR", String::new())],
            Box::new(|s| s.starts_with("ORIGINAL")),
        ),
    ];
    for (i, (flags, env, check)) in cases.into_iter().enumerate() {
        let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let w = wrap_client(&srv, &env, &flags, &[]);
        let res = w.client.initialize();
        let text = res["instructions"].as_str().unwrap_or("");
        assert!(check(text), "case {i}: instructions {:?}", trunc(text, 150));
        assert_eq!(res["serverInfo"]["name"], "fake-raw", "serverInfo changed");
    }
}

/// Transparency: apart from the `initialize` answer, lines are byte for byte equal and in the same order, and so
/// are stderr and the exit code.
#[test]
fn byte_transparency() {
    let srv = TestSrv::new();
    let big_text = "я".repeat(300_000);
    let script: Vec<(String, usize)> = vec![
        (r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#.into(), 1),
        (r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.into(), 0),
        (r#"{"jsonrpc":"2.0",  "id": 2 , "method":"ping"}"#.into(), 1),
        (r#"{"jsonrpc":"2.0","id":3,"method":"no/such/method","params":{}}"#.into(), 1),
        (r#"{"jsonrpc":"2.0","id":4,"method":"tools/list"}"#.into(), 1),
        (r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"echo","arguments":{"b":1,"a":[1.0,12345678901234567890,1e3,"éé😀","<&>"],"z":null}}}"#.into(), 1),
        (r#"{"jsonrpc":"2.0","id":"str-6","method":"tools/call","params":{"name":"chunks","arguments":{"value":"hello world value"}}}"#.into(), 1),
        (r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"notify","arguments":{"value":"v"},"_meta":{"progressToken":"p1"}}}"#.into(), 7),
        (r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"img","arguments":{"value":"v"}}}"#.into(), 1),
        (r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"ask","arguments":{"value":"v"}}}"#.into(), 3),
        ("not json at all".into(), 0),
        (format!(r#"{{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{{"name":"echo","arguments":{{"text":"{big_text}"}}}}}}"#), 1),
        (r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"big","arguments":{"mb":3,"tail":"end"}}}"#.into(), 1),
    ];
    let run = |mut c: RpcClient| {
        let mut total = 0;
        for (line, resp) in &script {
            c.send_raw(line.as_bytes());
            total += resp;
            c.wait_lines(total);
        }
        let code = c.exit_code();
        (c.all_lines(), c.stderr(), code)
    };
    let (dl, de, dc) = run(direct_fake(&[], &[]));
    let (wl, we, wc) = run(wrap_client(&srv, &[], &[], &[]).client);
    assert_eq!(
        dl.len(),
        wl.len(),
        "number of lines: direct {}, wrapped {}",
        dl.len(),
        wl.len()
    );
    for i in 0..dl.len() {
        if i == 0 {
            assert_ne!(
                dl[0], wl[0],
                "the initialize answer must differ (instructions)"
            );
            continue;
        }
        assert!(
            dl[i] == wl[i],
            "line {i} differs:\n direct:  {}\n wrapped: {}",
            trunc(&String::from_utf8_lossy(&dl[i]), 200),
            trunc(&String::from_utf8_lossy(&wl[i]), 200)
        );
    }
    assert_eq!(de, we, "stderr differs");
    assert_eq!(dc, wc, "exit code");
}

#[test]
fn substitution_and_scrub() {
    let srv = TestSrv::new();
    let w = wrap_client(&srv, &[], &[], &[]);
    let c = &w.client;
    c.initialize();
    // the server got the real value
    let (text, is_err) = c.call_tool("hash", &json!({"value": tok()}));
    assert!(
        !is_err && text == sha_hex(T_TOKEN.as_bytes()),
        "hash: {is_err} {text}"
    );
    let (text, _) = c.call_tool(
        "len",
        &json!({"value": "Bearer {{vw:sample-item:token}} tail"}),
    );
    assert_eq!(
        text,
        format!("Bearer {T_TOKEN} tail").len().to_string(),
        "len"
    );
    // the answer is scrubbed; the login is not
    let (text, _) = c.call_tool(
        "echo",
        &json!({"v": tok(), "u": "{{vw:sample-item:login}}", "arr": [tok(), {"x": "{{vw:sample-item:special}}"}], "n": 5}),
    );
    require_no_leak("echo", &text);
    assert!(
        text.contains("[REDACTED:sample-item:token]")
            && text.contains(T_LOGIN)
            && text.contains("[REDACTED:sample-item:special]")
            && text.contains(r#""n":5"#),
        "echo: {text}"
    );
    // a value split between adjacent text items of one result
    let (text, _) = c.call_tool("chunks", &json!({"value": tok()}));
    require_no_leak("chunks", &text);
    assert!(
        !text.contains(&T_TOKEN[..9]) && !text.contains(&T_TOKEN[10..]),
        "half of the value stayed: {text}"
    );
    // notifications: a value inside one message is cut out
    let (text, _) = c.call_tool("notify", &json!({"value": tok()}));
    assert_eq!(text, "notified");
    let notes: Vec<_> = c
        .all_lines()
        .into_iter()
        .filter(|l| String::from_utf8_lossy(l).contains("notifications/"))
        .collect();
    assert!(notes.len() >= 3, "notifications: {}", notes.len());
    for n in &notes {
        assert!(
            !String::from_utf8_lossy(n).contains(T_TOKEN),
            "notification with the value"
        );
    }
    // a placeholder in the tool name is not substituted
    let r = c.request(
        "tools/call",
        &json!({"name": "{{vw:sample-item:token}}", "arguments": {}}),
    );
    let (txt, is_err) = parse_tool_result(&r);
    assert!(is_err && !txt.contains(T_TOKEN), "name: {txt}");
    // stderr of the server: the value cut by two writes is removed
    c.call_tool("stderr", &json!({"value": tok()}));
    std::thread::sleep(Duration::from_millis(300));
    let se = c.stderr();
    assert!(
        !se.contains("SPIKE-tok")
            && !se.contains("987xyz")
            && se.contains("E:[REDACTED:sample-item:token]:E"),
        "stderr: {se:?}"
    );
    // the audit has no values but has names
    let ab = std::fs::read_to_string(&w.audit).unwrap();
    require_no_leak("audit", &ab);
    assert!(
        ab.contains(r#""sample-item:token""#),
        "audit without placeholder names: {ab}"
    );
    for ln in c.all_lines() {
        require_no_leak("shell line", &String::from_utf8_lossy(&ln));
    }
}

#[test]
fn string_ids() {
    let srv = TestSrv::new();
    let w = wrap_client(&srv, &[], &[], &[]);
    w.client.initialize();
    w.client.send_raw(br#"{"jsonrpc":"2.0","id":"abc","method":"tools/call","params":{"name":"hash","arguments":{"value":"{{vw:sample-item:token}}"}}}"#);
    w.client.wait_lines(2);
    let ls = w.client.all_lines();
    let last = String::from_utf8_lossy(ls.last().unwrap()).into_owned();
    assert!(
        last.contains(r#""id":"abc""#) && last.contains(&sha_hex(T_TOKEN.as_bytes())),
        "string id: {last}"
    );
}

fn call_count(c: &RpcClient) -> u64 {
    c.call_tool("count", &json!({})).0.parse().unwrap_or(0)
}

#[test]
fn unknown_placeholder_is_not_sent() {
    let srv = TestSrv::new();
    let w = wrap_client(&srv, &[], &[], &[]);
    let c = &w.client;
    c.initialize();
    let before = call_count(c);
    let (text, is_err) = c.call_tool("echo", &json!({"v": "{{vw:нет-такой}}"}));
    assert!(
        is_err && text.contains("no item named") && text.contains("find_items"),
        "{is_err} {text}"
    );
    let (text, is_err) = c.call_tool("echo", &json!({"v": "{{vw:sample-item:нет-поля}}"}));
    assert!(
        is_err && text.contains("has no field") && text.contains("password"),
        "{is_err} {text}"
    );
    assert_eq!(call_count(c), before, "the call reached the server");
    let ab = std::fs::read_to_string(&w.audit).unwrap();
    assert!(
        ab.contains("not_found") || ab.contains("unknown"),
        "audit: {ab}"
    );
    // the session lives on
    let (text, is_err) = c.call_tool("len", &json!({"value": tok()}));
    assert!(
        !is_err && text == T_TOKEN.len().to_string(),
        "after the error: {text}"
    );
}

#[test]
fn deny_args_and_tools() {
    let srv = TestSrv::new();
    let w = wrap_client(
        &srv,
        &[],
        &["--deny-args", "filename,out", "--deny-tools", "img"],
        &[],
    );
    let c = &w.client;
    c.initialize();
    // before the first substitution the shell has hidden nothing: allowed
    assert!(!c.call_tool("echo", &json!({"filename": "a.txt"})).1);
    assert!(!c.call_tool("img", &json!({"value": "x"})).1);
    c.call_tool("len", &json!({"value": tok()}));
    let before = call_count(c);
    let (text, is_err) = c.call_tool("echo", &json!({"nested": {"filename": "a.txt"}}));
    assert!(
        is_err && text.contains("filename"),
        "deny-args: {is_err} {text}"
    );
    let (text, is_err) = c.call_tool("img", &json!({"value": "x"}));
    assert!(
        is_err && text.contains("img"),
        "deny-tools: {is_err} {text}"
    );
    assert_eq!(call_count(c), before, "a refused call reached the server");
    assert!(
        !c.call_tool("echo", &json!({"ok": 1})).1,
        "an allowed call after a refusal"
    );
}

#[test]
fn images_modes() {
    let srv = TestSrv::new();
    for mode in ["mark", "drop", "pass"] {
        let w = wrap_client(&srv, &[], &["--images", mode], &[]);
        let c = &w.client;
        c.initialize();
        let r = c.request(
            "tools/call",
            &json!({"name": "img", "arguments": {"value": "plain"}}),
        );
        assert!(
            r.contains(r#""type":"image""#),
            "{mode}: before a substitution the picture goes as is: {r}"
        );
        c.call_tool("len", &json!({"value": tok()}));
        let r = c.request(
            "tools/call",
            &json!({"name": "img", "arguments": {"value": tok()}}),
        );
        let (has_img, has_mark) = (
            r.contains(r#""type":"image""#),
            r.contains("hidden by the broker"),
        );
        match mode {
            "mark" => assert!(!has_img && has_mark, "mark: {r}"),
            "drop" => assert!(!has_img && !has_mark, "drop: {r}"),
            _ => assert!(has_img && !has_mark, "pass: {r}"),
        }
        require_no_leak(mode, &r);
    }
}

#[test]
fn big_messages() {
    let srv = TestSrv::new();
    let w = wrap_client(&srv, &[], &[], &[]);
    let c = &w.client;
    c.initialize();
    // a 2 MB request with the placeholder at the end
    let big = "я".repeat(1 << 20);
    let (text, is_err) = c.call_tool(
        "hash",
        &json!({"value": format!("{big}{{{{vw:sample-item:token}}}}")}),
    );
    assert!(
        !is_err && text == sha_hex(format!("{big}{T_TOKEN}").as_bytes()),
        "2 MB request: {is_err} {}",
        trunc(&text, 100)
    );
    // a 3 MB answer with the value at the end
    let (text, is_err) = c.call_tool("big", &json!({"mb": 3, "tail": tok()}));
    assert!(
        !is_err
            && text.len() >= 3 << 20
            && !text.contains(T_TOKEN)
            && text.ends_with("[REDACTED:sample-item:token]"),
        "3 MB answer: {is_err} len={} tail={:?}",
        text.len(),
        &text[text.len().saturating_sub(40)..]
    );
}

#[test]
fn parallel_20() {
    let srv = TestSrv::new();
    let w = wrap_client(&srv, &[], &[], &[]);
    let c = Arc::new(w.client);
    c.initialize();
    let mut hs = Vec::new();
    for i in 0..20 {
        let c = Arc::clone(&c);
        hs.push(std::thread::spawn(move || {
            let (text, is_err) = c.call_tool(
                "slow",
                &json!({"i": i, "ms": 20 + (i * 37) % 90, "value": "{{vw:sample-item:token}}"}),
            );
            assert!(
                !is_err && text == format!("done {i} [REDACTED:sample-item:token]"),
                "{i}: {is_err} {text:?}"
            );
        }));
    }
    for h in hs {
        h.join().unwrap();
    }
}

#[test]
fn reverse_requests_and_notifications() {
    let srv = TestSrv::new();
    let w = wrap_client(&srv, &[], &[], &[]);
    let c = &w.client;
    c.initialize();
    let (text, is_err) = c.call_tool("ask", &json!({"value": "plain"}));
    assert!(
        !is_err && text.contains(r#""roots":{"roots":[]}"#),
        "reverse requests: {is_err} {text}"
    );
    c.call_tool("len", &json!({"value": tok()}));
    let (text, is_err) = c.call_tool("ask", &json!({"value": tok()}));
    assert!(!is_err, "ask after a substitution: {text}");
    for ln in c.all_lines() {
        require_no_leak("ask", &String::from_utf8_lossy(&ln));
    }
}

#[test]
fn exit_code_and_stderr() {
    let srv = TestSrv::new();
    let mut w = wrap_client(&srv, &[], &[], &[]);
    w.client.initialize();
    w.client.send_raw(br#"{"jsonrpc":"2.0","id":77,"method":"tools/call","params":{"name":"exit","arguments":{}}}"#);
    assert_eq!(w.client.exit_code(), 3, "exit code of the server");
    let se = w.client.stderr();
    assert!(
        se.contains("fake-raw: started banner") && se.contains("fake-raw: exiting with 3"),
        "stderr is not transparent: {se:?}"
    );
    // no such command
    let dir = tmp_dir();
    let sec = write_secrets_file(dir.path(), &srv);
    let mut c2 = RpcClient::start(
        &broker(),
        &[
            s(&["wrap", "--provider"]),
            vec![format!("file:{}", sec.display())],
            s(&["--", "no-such-command-sb"]),
        ]
        .concat(),
        &[],
        false,
    );
    assert_eq!(c2.exit_code(), 127, "no such command");
}

#[cfg(windows)]
fn pid_alive(pid: u32) -> bool {
    let out = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).contains(&pid.to_string())
}

/// A process that is gone or only a zombie (waiting for its parent to collect it) is not alive.
#[cfg(unix)]
fn pid_alive(pid: u32) -> bool {
    let out = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    let stat = stat.trim();
    !stat.is_empty() && !stat.starts_with('Z')
}

fn read_pid(f: &std::path::Path) -> u32 {
    for _ in 0..100 {
        if let Ok(b) = std::fs::read_to_string(f)
            && let Ok(n) = b.trim().parse()
        {
            return n;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("pid file did not appear");
}

/// No orphans: EOF, a server that ignores EOF (killed after --grace), and a shell killed hard (Windows: the job).
#[test]
fn lifecycle_without_orphans() {
    let srv = TestSrv::new();
    let dir = tmp_dir();
    // 1) stdin closes: the server exits by itself, code 0
    let pf = dir.join("p1");
    let mut w = wrap_client(
        &srv,
        &[("VW_MCP_BROKER_FAKE_PIDFILE", pf.to_str().unwrap())],
        &[],
        &[],
    );
    w.client.initialize();
    let pid = read_pid(&pf);
    assert_eq!(w.client.exit_code(), 0, "EOF");
    assert!(!pid_alive(pid), "server {pid} alive after EOF");
    // 2) the server ignores EOF: after --grace the tree is killed
    let pf2 = dir.join("p2");
    let mut w = wrap_client(
        &srv,
        &[("VW_MCP_BROKER_FAKE_PIDFILE", pf2.to_str().unwrap())],
        &["--grace", "500ms"],
        &["--ignore-eof"],
    );
    w.client.initialize();
    let pid = read_pid(&pf2);
    let t0 = Instant::now();
    let code = w.client.exit_code();
    assert!(
        !pid_alive(pid) && t0.elapsed() < Duration::from_secs(5),
        "server ignoring EOF: alive={} after {:?}",
        pid_alive(pid),
        t0.elapsed()
    );
    assert_ne!(code, 0, "killed after grace: the code must not be 0");
    // 3) the shell is killed hard (no /T): the server goes with the job
    #[cfg(windows)]
    {
        let pf3 = dir.join("p3");
        let mut w = wrap_client(
            &srv,
            &[("VW_MCP_BROKER_FAKE_PIDFILE", pf3.to_str().unwrap())],
            &[],
            &["--ignore-eof"],
        );
        w.client.initialize();
        let pid = read_pid(&pf3);
        w.client.kill();
        let dl = Instant::now() + Duration::from_secs(5);
        while pid_alive(pid) && Instant::now() < dl {
            std::thread::sleep(Duration::from_millis(100));
        }
        if pid_alive(pid) {
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/F"])
                .output();
            panic!("orphan: server {pid} outlived the shell");
        }
    }
}

/// `.cmd` shims (npx.cmd): arguments arrive unchanged.
#[cfg(windows)]
#[test]
fn cmd_shim() {
    let srv = TestSrv::new();
    let dir = tmp_dir();
    let shim = dir.join("shim.cmd");
    std::fs::write(
        &shim,
        format!("@echo off\r\n\"{}\" %*\r\n", fake().display()),
    )
    .unwrap();
    let argsfile = dir.join("args.txt");
    let sec = write_secrets_file(dir.path(), &srv);
    let child_args = [
        "plain",
        "with space",
        "amp&pipe|x",
        "q\"uote",
        "100%",
        "(par)",
        "back\\slash\\",
    ];
    let mut args = s(&["wrap", "--approve", "once", "--provider"]);
    args.push(format!("file:{}", sec.display()));
    args.push("--".into());
    args.push(shim.display().to_string());
    args.extend(child_args.iter().map(ToString::to_string));
    let mut c = RpcClient::start(
        &broker(),
        &args,
        &[(
            "VW_MCP_BROKER_FAKE_ARGSFILE".to_string(),
            argsfile.display().to_string(),
        )],
        true,
    );
    c.initialize();
    let (text, is_err) = c.call_tool("hash", &json!({"value": tok()}));
    assert!(
        !is_err && text == sha_hex(T_TOKEN.as_bytes()),
        "through the shim: {is_err} {text}"
    );
    assert_eq!(
        std::fs::read_to_string(&argsfile).unwrap(),
        child_args.join("\n"),
        "arguments through .cmd were altered"
    );
    assert_eq!(c.exit_code(), 0);
}

#[test]
fn approvals() {
    let srv = TestSrv::new();
    let w = wrap_client(&srv, &[], &["--approve", "deny"], &[]);
    let c = &w.client;
    c.initialize();
    let before = call_count(c);
    let (text, is_err) = c.call_tool("len", &json!({"value": tok()}));
    assert!(
        is_err && text.contains("did not allow the use of the secret") && call_count(c) == before,
        "deny: {is_err} {text}"
    );
    let w2 = wrap_client(&srv, &[], &["--ask=false", "--approve", "deny"], &[]);
    w2.client.initialize();
    let (text, is_err) = w2.client.call_tool("len", &json!({"value": tok()}));
    assert!(!is_err, "ask=false: {text}");
}

/// The shell in this process (no binary): an "always" decision is asked once per server.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn in_process_one_question_per_server() {
    use engine::testkit::TEnv;
    use engine::wrap::{WrapConfig, run_wrap};
    use tokio::io::AsyncReadExt;

    let x = TEnv::new();
    x.approver.set_decision(engine::Decision::AllowAlways);
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"len","arguments":{"value":"{{vw:sample-item:token}}"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"len","arguments":{"value":"{{vw:sample-item:token}}"}}}"#,
        "\n"
    );
    let (out_w, mut out_r) = tokio::io::duplex(1 << 20);
    let (err_w, _err_r) = tokio::io::duplex(1 << 20);
    let mut cfg = WrapConfig::new(vec![fake().display().to_string()]);
    cfg.name = "fake".into();
    cfg.stdin = Box::new(std::io::Cursor::new(input.as_bytes().to_vec()));
    cfg.stdout = Box::new(out_w);
    cfg.stderr = Box::new(err_w);
    let reader = tokio::spawn(async move {
        let mut v = Vec::new();
        let _ = out_r.read_to_end(&mut v).await;
        v
    });
    let code = run_wrap(Arc::clone(&x.engine), cfg).await;
    assert_eq!(code, 0);
    let out = String::from_utf8(reader.await.unwrap()).unwrap();
    // "always" is not offered for a wrapped MCP tool: the answer counts as "once", each call asks
    assert_eq!(
        x.approver.count(),
        2,
        "questions: {:?}",
        x.approver.requests()
    );
    let rq = &x.approver.requests()[0];
    assert!(
        rq.action == engine::ACTION_MCP && rq.scope == "mcp:fake",
        "{rq:?}"
    );
    assert_eq!(
        out.matches(&T_TOKEN.len().to_string()).count(),
        2,
        "answers: {out}"
    );
}
