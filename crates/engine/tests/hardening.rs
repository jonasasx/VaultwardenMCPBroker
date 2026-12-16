//! Tests of the fixes of the security review (R4a): each one fails on the behaviour it replaced.
//! The id in a test name is the finding of `tools.report.ревью-безопасности-брокера-2026-12-12.md`.

use std::sync::Arc;
use std::time::Duration;

use engine::testkit::{
    T_NOURI_TOK, T_TOKEN, TEnv, TOpt, TestSrv, host_of, require_no_leak, sha_hex, tmp_dir,
};
use engine::{
    ACTION_EXEC, ACTION_HTTP, ACTION_WRITE, Config, Decision, DecisionStore, Engine, FakeApprover,
    FakeResolver, MemAuditor, MemDecisions,
};
use serde_json::{Value, json};

/// An engine with one record `k` (token) whose URIs are given, and the two test servers.
struct Bound {
    engine: Arc<Engine>,
    auditor: Arc<MemAuditor>,
    srv: TestSrv,
}

fn bound(uris_for: impl Fn(&TestSrv) -> Vec<String>) -> Bound {
    let srv = TestSrv::new();
    let uris = uris_for(&srv);
    let uri_refs: Vec<&str> = uris.iter().map(String::as_str).collect();
    let resolver = Arc::new(
        FakeResolver::new()
            .with_item("k", &[("token", T_TOKEN)])
            .with_uris("k", &uri_refs),
    );
    let approver = Arc::new(FakeApprover::new(Decision::AllowOnce));
    let auditor = Arc::new(MemAuditor::new());
    let engine = Engine::new(Config {
        resolver: Some(resolver),
        approver: Some(approver),
        auditor: Some(auditor.clone()),
        decisions: Some(Arc::new(MemDecisions::new())),
        client: "test-agent".into(),
        approval_timeout: Some(Duration::from_secs(3)),
        allow_private_hosts: vec![host_of(&srv.a_url), host_of(&srv.b_url)],
        ..Config::default()
    });
    Bound {
        engine,
        auditor,
        srv,
    }
}

impl Bound {
    async fn call(&self, tool: &str, args: Value) -> (String, bool) {
        self.engine
            .call_tool(tool, args.to_string().as_bytes())
            .await
    }
}

// ---------------------------------------------------------------- audit path redaction

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn audit_path_redaction_placeholder_in_the_url_path_never_reaches_the_journal() {
    let x = TEnv::new();
    let a = x.srv.a_url.clone();
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{a}/seen/{{{{vw:sample-item:token}}}}/tail?q=1")}),
        )
        .await;
    assert!(!is_err, "{text}");
    // the server really got the value in the path
    assert!(
        x.srv.log().iter().any(|l| l.url.contains(T_TOKEN)),
        "the request must carry the value"
    );
    // the journal holds the path as typed: placeholder, no value, no query
    let ev = x
        .auditor
        .events()
        .into_iter()
        .find(|e| e.tool == ACTION_HTTP && e.status == "ok")
        .expect("audit event");
    assert_eq!(ev.path, "/seen/{{vw:sample-item:token}}/tail", "{ev:?}");
    require_no_leak("audit", &x.audit_text());
    // and so does the answer
    assert!(
        text.contains("/seen/{{vw:sample-item:token}}/tail"),
        "final_url must show the path as typed: {text}"
    );
    require_no_leak("answer", &text);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn audit_path_redaction_denied_and_failed_calls_keep_the_path_as_typed_too() {
    // a record whose URI is not the server: denied, and the denial event has the typed path
    let x = TEnv::new();
    let (_, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/p/{{{{vw:locked:token}}}}", x.srv.a_url)}),
        )
        .await;
    assert!(is_err);
    let ev = x
        .auditor
        .events()
        .into_iter()
        .find(|e| e.status == "denied")
        .expect("denied event");
    assert_eq!(ev.path, "/p/{{vw:locked:token}}", "{ev:?}");
    require_no_leak("audit", &x.audit_text());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn audit_path_redaction_question_mark_inside_a_placeholder_does_not_cut_the_path() {
    let x = TEnv::new();
    let (_, _) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/a/{{{{vw:sample-item:token}}}}/b?z=1#f", x.srv.a_url)}),
        )
        .await;
    let ev = x
        .auditor
        .events()
        .into_iter()
        .find(|e| e.tool == ACTION_HTTP)
        .expect("event");
    assert_eq!(ev.path, "/a/{{vw:sample-item:token}}/b");
}

// ---------------------------------------------------------------- approval scope

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approval_scope_the_approval_names_the_method_the_path_the_command_and_the_file() {
    let x = TEnv::with(&TOpt {
        no_uri: true,
        ..TOpt::default()
    });
    // http_request
    let (_, _) = x
        .call(
            "http_request",
            json!({"method": "delete", "url": format!("{}/seen/{{{{vw:nouri:token}}}}?secret=1", x.srv.a_url)}),
        )
        .await;
    let rq = x.approver.requests().remove(0);
    assert_eq!(rq.action, ACTION_HTTP);
    assert_eq!(rq.details.method, "DELETE");
    assert_eq!(rq.details.path, "/seen/{{vw:nouri:token}}");
    assert_eq!(rq.details.scheme, "http");
    assert!(!format!("{rq:?}").contains(T_NOURI_TOK));
    // exec: the command as typed, cut at 300 characters
    x.approver.clear();
    let long = "x".repeat(400);
    let cmd = format!("echo \"{{{{vw:nouri:token}}}}\" {long}");
    let (_, _) = x
        .call("exec", json!({"shell": "bash", "command": cmd}))
        .await;
    if let Some(rq) = x.approver.requests().first() {
        assert_eq!(rq.action, ACTION_EXEC);
        assert!(
            rq.details
                .command_preview
                .starts_with("echo \"{{vw:nouri:token}}\" xxx"),
            "{:?}",
            rq.details.command_preview
        );
        assert_eq!(
            rq.details.command_preview.chars().count(),
            301,
            "300 and the ellipsis"
        );
        assert!(rq.details.command_preview.ends_with('…'));
    }
    // write_file: the path and the template as typed
    x.approver.clear();
    let dir = tmp_dir();
    let p = dir.join("a.env");
    let (_, is_err) = x
        .call(
            "write_file",
            json!({"path": p, "template": "TOKEN={{vw:nouri:token}}\n"}),
        )
        .await;
    assert!(!is_err);
    let rq = x.approver.requests().remove(0);
    assert_eq!(rq.action, ACTION_WRITE);
    assert_eq!(rq.details.file_path, p.to_string_lossy());
    assert_eq!(rq.details.template_preview, "TOKEN={{vw:nouri:token}}\n");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approval_scope_always_is_not_remembered_for_write_file_and_asks_again() {
    let x = TEnv::with(&TOpt {
        no_uri: true,
        ..TOpt::default()
    });
    x.approver.set_decision(Decision::AllowAlways);
    let dir = tmp_dir();
    for i in 0..3 {
        let (text, is_err) = x
            .call(
                "write_file",
                json!({"path": dir.join(format!("f{i}.env")), "template": "T={{vw:nouri:token}}"}),
            )
            .await;
        assert!(!is_err, "{text}");
    }
    assert_eq!(x.approver.count(), 3, "write_file asks every time");
    assert_eq!(x.decisions.get("test-agent", "nouri", "write_file"), None);
    // a decision left in the store by an older version is not honoured either
    x.decisions
        .put("test-agent", "nouri", "write_file", Decision::AllowAlways);
    x.approver.clear();
    let (_, is_err) = x
        .call(
            "write_file",
            json!({"path": dir.join("g.env"), "template": "T={{vw:nouri:token}}"}),
        )
        .await;
    assert!(!is_err);
    assert_eq!(
        x.approver.count(),
        1,
        "a stored write_file decision is ignored"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approval_scope_always_still_works_for_http_hosts() {
    let x = TEnv::with(&TOpt {
        no_uri: true,
        ..TOpt::default()
    });
    x.approver.set_decision(Decision::AllowAlways);
    let args = json!({"method": "GET", "url": format!("{}/bearer", x.srv.a_url), "headers": {"Authorization": "Bearer {{vw:nouri:token}}"}});
    for _ in 0..3 {
        x.call("http_request", args.clone()).await;
    }
    assert_eq!(x.approver.count(), 1, "http: remembered");
}

// ---------------------------------------------------------------- file hash

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn file_hash_the_hash_of_a_file_is_given_only_without_placeholders() {
    let x = TEnv::new();
    let dir = tmp_dir();
    let (text, _) = x
        .call(
            "write_file",
            json!({"path": dir.join("secret.env"), "template": "{{vw:sample-item:token}}"}),
        )
        .await;
    let r: Value = serde_json::from_str(&text).unwrap();
    assert!(r.get("sha256").is_none(), "{text}");
    let (text, _) = x
        .call(
            "write_file",
            json!({"path": dir.join("plain.txt"), "template": "plain text\n"}),
        )
        .await;
    let r: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(r["sha256"], json!(sha_hex(b"plain text\n")));
    for e in x.auditor.events() {
        if e.tool == ACTION_WRITE && e.placeholders.is_empty() {
            assert_eq!(e.sha256, sha_hex(b"plain text\n"));
        } else if e.tool == ACTION_WRITE {
            assert!(e.sha256.is_empty(), "{e:?}");
        }
    }
}

// ---------------------------------------------------------------- host binding

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_binding_the_scheme_must_match_the_record() {
    // the record names the server over https; the agent asks for it over plain http
    let b = bound(|s| vec![s.a_url.replace("http://", "https://")]);
    let (text, is_err) = b
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/bearer", b.srv.a_url), "headers": {"Authorization": "Bearer {{vw:k:token}}"}}),
        )
        .await;
    assert!(is_err, "{text}");
    assert!(b.srv.log().is_empty(), "the server must not be contacted");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_binding_the_port_must_match_the_record() {
    let b = bound(|s| vec![s.a_url.clone()]);
    // the same host, the other test server's port
    let (text, is_err) = b
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/bearer", b.srv.b_url), "headers": {"Authorization": "Bearer {{vw:k:token}}"}}),
        )
        .await;
    assert!(is_err, "{text}");
    assert!(b.srv.log().is_empty());
    // a record without a port admits the default port of its scheme only
    let b2 = bound(|_| vec!["http://127.0.0.1".to_string()]);
    let (text, is_err) = b2
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/bearer", b2.srv.a_url), "headers": {"Authorization": "Bearer {{vw:k:token}}"}}),
        )
        .await;
    assert!(is_err, "{text}");
    assert!(b2.srv.log().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_binding_user_information_in_the_request_url_is_refused() {
    let b = bound(|s| vec![s.a_url.clone()]);
    let host = host_of(&b.srv.a_url);
    for url in [
        format!("http://user:pw@{host}/bearer"),
        format!("http://{host}@evil.example/bearer"),
        format!("http://{host}:80@evil.example/bearer"),
    ] {
        let (text, is_err) = b
            .call(
                "http_request",
                json!({"method": "GET", "url": url, "headers": {"Authorization": "Bearer {{vw:k:token}}"}}),
            )
            .await;
        assert!(is_err, "{url}: {text}");
        require_no_leak("answer", &text);
    }
    assert!(b.srv.log().is_empty(), "nothing may be sent");
    // a backslash is read as a slash: the host is evil.example, which the record does not name
    let (text, is_err) = b
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("http://evil.example\\@{host}/bearer"), "headers": {"Authorization": "Bearer {{vw:k:token}}"}}),
        )
        .await;
    assert!(is_err, "{text}");
    assert!(b.srv.log().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_binding_the_host_header_cannot_be_set() {
    let b = bound(|s| vec![s.a_url.clone()]);
    for name in ["Host", "host", "HOST", " Host "] {
        let (text, is_err) = b
            .call(
                "http_request",
                json!({"method": "GET", "url": format!("{}/bearer", b.srv.a_url),
                       "headers": {name: "evil.example", "Authorization": "Bearer {{vw:k:token}}"}}),
            )
            .await;
        assert!(is_err && text.contains("Host"), "{name}: {text}");
    }
    assert!(b.srv.log().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn host_binding_a_matching_record_still_works() {
    let b = bound(|s| vec![s.a_url.clone()]);
    let (text, is_err) = b
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/bearer", b.srv.a_url), "headers": {"Authorization": "Bearer {{vw:k:token}}"}}),
        )
        .await;
    assert!(!is_err, "{text}");
    assert!(b.srv.log().iter().any(|l| l.who == "A"));
    let ev = b
        .auditor
        .events()
        .into_iter()
        .find(|e| e.status == "ok")
        .unwrap();
    assert_eq!(ev.decision, "uri_match");
}

// ---------------------------------------------------------------- network guard

fn strict() -> TEnv {
    TEnv::with(&TOpt {
        no_uri: true,
        strict_net: true,
        ..TOpt::default()
    })
}

fn strict_with_uris() -> TEnv {
    TEnv::with(&TOpt {
        strict_net: true,
        ..TOpt::default()
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn network_guard_loopback_is_refused_when_the_record_does_not_name_it() {
    let x = strict();
    // `nouri` has no URI: the user would be asked, but the destination is closed before anything is sent
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/bearer", x.srv.a_url), "headers": {"Authorization": "Bearer {{vw:nouri:token}}"}}),
        )
        .await;
    assert!(
        is_err && text.contains("the destination address is closed"),
        "{text}"
    );
    assert!(x.srv.log().is_empty(), "the server must not be contacted");
    // also without any placeholder: the broker is not a way out of the agent's network sandbox
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/bearer", x.srv.a_url)}),
        )
        .await;
    assert!(
        is_err && text.contains("the destination address is closed"),
        "{text}"
    );
    assert!(x.srv.log().is_empty());
    let ev = x
        .auditor
        .events()
        .into_iter()
        .find(|e| e.error == "denied destination")
        .expect("audit event of the refusal");
    assert_eq!(ev.status, "denied");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn network_guard_metadata_private_and_link_local_addresses_are_refused() {
    let x = strict();
    for url in [
        "http://169.254.169.254/latest/meta-data/",
        "http://[fd00:ec2::254]/latest/meta-data/",
        "http://[::ffff:169.254.169.254]/",
        "http://10.0.0.1/",
        "http://192.168.0.1/admin",
        "http://172.16.5.5/",
        "http://100.100.100.200/",
        "http://0.0.0.0:47821/",
        "http://2130706433/",
        "http://localhost:47821/api/status",
    ] {
        let t0 = std::time::Instant::now();
        let (text, is_err) = x
            .call("http_request", json!({"method": "GET", "url": url}))
            .await;
        assert!(
            is_err && text.contains("the destination address is closed"),
            "{url}: {text}"
        );
        assert!(
            t0.elapsed() < Duration::from_secs(5),
            "{url} was not refused at once"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn network_guard_the_endpoint_named_by_the_record_is_allowed() {
    // `sample-item` names both test servers in its URIs: loopback works for exactly these endpoints
    let x = strict_with_uris();
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/bearer", x.srv.a_url), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}),
        )
        .await;
    assert!(!is_err, "{text}");
    // a placeholder-free call is not covered by a record
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/bearer", x.srv.a_url)}),
        )
        .await;
    assert!(is_err, "{text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn network_guard_a_redirect_to_a_private_address_is_refused() {
    let x = strict_with_uris();
    let (text, is_err) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/redirect-meta", x.srv.a_url), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}),
        )
        .await;
    assert!(
        is_err && text.contains("the destination address is closed"),
        "{text}"
    );
    // the first hop was made (the record names it), the second was not
    assert_eq!(x.srv.log_for("A"), 1);
}

// ---------------------------------------------------------------- host oracle

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_missing_record_and_a_denied_host_have_their_own_codes_and_no_value() {
    let x = TEnv::new();
    let (missing, e1) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/bearer", x.srv.a_url), "headers": {"Authorization": "Bearer {{vw:нет-такой:token}}"}}),
        )
        .await;
    let (denied, e2) = x
        .call(
            "http_request",
            json!({"method": "GET", "url": format!("{}/bearer", x.srv.a_url), "headers": {"Authorization": "Bearer {{vw:locked:token}}"}}),
        )
        .await;
    assert!(e1 && e2);
    // told apart on purpose (docs/trusted-user.md): the names are metadata; a value is never in either text
    assert!(missing.contains("\"code\":\"item_not_found\""), "{missing}");
    assert!(denied.contains("\"code\":\"host_not_allowed\""), "{denied}");
    require_no_leak("missing", &missing);
    require_no_leak("denied", &denied);
    assert_eq!(x.srv.log().len(), 0, "nothing may be sent");
}

// ---------------------------------------------------------------- file permissions

async fn refused_write(x: &TEnv, path: std::path::PathBuf, why: &str) {
    let (text, is_err) = x
        .call(
            "write_file",
            json!({"path": path, "template": "K={{vw:sample-item:token}}"}),
        )
        .await;
    assert!(
        is_err && text.contains("path rejected"),
        "{why}: {path:?}: {text}"
    );
    // nothing was created, not even a file with another spelling of the name
    if let Some(dir) = path.parent()
        && let Ok(rd) = std::fs::read_dir(dir)
    {
        assert_eq!(rd.count(), 0, "{why}: the folder must stay empty");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn file_permissions_windows_name_tricks_are_refused() {
    if !cfg!(windows) {
        return;
    }
    let x = TEnv::new();
    let dir = tmp_dir();
    // the OS drops the trailing dot or space and would write CLAUDE.md or .mcp.json
    for name in ["CLAUDE.md.", ".mcp.json ", "agents.md. .", "notes.txt."] {
        let one = tmp_dir();
        refused_write(
            &x,
            std::path::PathBuf::from(format!("{}/{name}", one.path().display())),
            "trailing dot or space",
        )
        .await;
    }
    for name in ["NUL", "nul.txt", "CON", "COM1.log", "lpt9", "AUX.env"] {
        let one = tmp_dir();
        refused_write(&x, one.join(name), "device name").await;
    }
    for name in ["CLAUDE~1.MD", "PROGRA~1", "AGENTS~1.MD"] {
        let one = tmp_dir();
        refused_write(&x, one.join(name), "8.3 name").await;
    }
    for name in ["a|b.env", "what?.env", "star*.env"] {
        let one = tmp_dir();
        refused_write(&x, one.join(name), "invalid character").await;
    }
    // the expanded lists
    for rel in [
        ".cursor/mcp.json",
        ".vscode/tasks.json",
        ".github/workflows/ci.yml",
        ".envrc",
        ".zshenv",
        ".gitconfig",
    ] {
        let one = tmp_dir();
        let p = one.join(rel);
        let (text, is_err) = x
            .call(
                "write_file",
                json!({"path": p, "template": "K={{vw:sample-item:token}}"}),
            )
            .await;
        assert!(is_err && text.contains("path rejected"), "{rel}: {text}");
        assert!(!p.exists(), "{rel} was created");
    }
    // the broker's own data and program folders
    if let Some(la) = std::env::var_os("LOCALAPPDATA") {
        for rel in [
            "vaultwarden-mcp-broker/settings.json",
            "Programs/vaultwarden-mcp-broker/vaultwarden-mcp-broker.exe",
        ] {
            let p = std::path::Path::new(&la).join(rel);
            let existed = p.exists();
            let (text, is_err) = x
                .call(
                    "write_file",
                    json!({"path": p, "template": "K={{vw:sample-item:token}}", "overwrite": true}),
                )
                .await;
            assert!(is_err && text.contains("path rejected"), "{rel}: {text}");
            assert_eq!(p.exists(), existed, "{rel}");
        }
    }
    // and an ordinary name still works
    let (text, is_err) = x
        .call(
            "write_file",
            json!({"path": dir.join("ok.env"), "template": "K={{vw:sample-item:token}}"}),
        )
        .await;
    assert!(!is_err, "{text}");
}

#[cfg(windows)]
fn icacls(p: &std::path::Path) -> String {
    let o = std::process::Command::new("icacls")
        .arg(p)
        .output()
        .expect("icacls");
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn file_permissions_the_file_is_readable_by_its_owner_only_also_after_an_overwrite() {
    if !cfg!(windows) {
        return;
    }
    #[cfg(windows)]
    {
        let x = TEnv::new();
        let dir = tmp_dir();
        let p = dir.join("secret.env");
        let (text, is_err) = x
            .call(
                "write_file",
                json!({"path": p, "template": "K={{vw:sample-item:token}}"}),
            )
            .await;
        assert!(!is_err, "{text}");
        let acl = icacls(&p);
        // an inherited ACL would list the system, the administrators and the group of users as well
        assert_eq!(acl.matches(":(").count(), 1, "{acl}");
        assert!(
            !acl.contains("BUILTIN") && !acl.contains("NT AUTHORITY"),
            "{acl}"
        );
        // an overwrite replaces the file through a temporary file and keeps the rights
        let (text, is_err) = x
            .call(
                "write_file",
                json!({"path": p, "template": "K2={{vw:sample-item:token}}", "overwrite": true}),
            )
            .await;
        assert!(!is_err, "{text}");
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            format!("K2={T_TOKEN}")
        );
        let acl = icacls(&p);
        assert_eq!(acl.matches(":(").count(), 1, "after overwrite: {acl}");
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            left,
            vec!["secret.env".to_string()],
            "no temporary file may stay: {left:?}"
        );
    }
}
