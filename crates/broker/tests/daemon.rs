//! `vaultwarden-mcp-broker mcp` and `wrap` against the daemon and a fake Vaultwarden: a value substituted at the target
//! and absent from the answer and the audit; approvals through the daemon; the locked vault; the client that
//! starts the daemon; the daemon killed and restored without a password; a foreign process refused.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{broker, fake};
use daemon::window::Opener;
use daemon::{Daemon, DaemonConfig, Paths};
use engine::Decision;
use engine::testkit::{
    RpcClient, T_LOGIN, T_NOURI_PW, T_NOURI_TOK, T_PASSWORD, T_SPECIAL, T_TOKEN, TestSrv, TmpDir,
    leak_check, require_no_leak, tmp_dir,
};
use serde_json::{Value, json};
use vwclient::KdfParams;
use vwclient::testkit::{Account, Fake, Item, field};
use zeroize::Zeroizing;

const EMAIL: &str = "Fake.User@example.test";
const MASTER: &str = "fake-master-pw";

#[derive(Default)]
struct RecOpener(Mutex<Vec<String>>);

impl Opener for RecOpener {
    fn open(&self, url: &str) {
        self.0.lock().unwrap().push(url.to_string());
    }
}

struct World {
    dir: TmpDir,
    fake: Fake,
    srv: TestSrv,
}

impl World {
    async fn new() -> World {
        let srv = TestSrv::new();
        let f = Fake::start(Account::new(EMAIL, MASTER, KdfParams::pbkdf2(5000))).await;
        f.add_item(&Item {
            name: "sample-item".into(),
            user: T_LOGIN.into(),
            pass: T_PASSWORD.into(),
            uris: vec![srv.a_url.clone(), srv.b_url.clone()],
            fields: vec![field("token", T_TOKEN, 1), field("special", T_SPECIAL, 1)],
            ..Item::default()
        });
        f.add_item(&Item {
            name: "nouri".into(),
            pass: T_NOURI_PW.into(),
            fields: vec![field("token", T_NOURI_TOK, 1)],
            ..Item::default()
        });
        let dir = tmp_dir();
        // the fake vault derives keys with 5000 passes: the administrator's policy allows that here
        std::fs::write(dir.join("policy.json"), r#"{"allow_weak_kdf": true}"#).unwrap();
        World { dir, fake: f, srv }
    }

    fn data(&self) -> PathBuf {
        self.dir.join("data")
    }

    fn env(&self) -> Vec<(String, String)> {
        vec![
            // the texts the tests look for are English, whatever the language of the machine
            ("VW_MCP_BROKER_LANG".into(), "en".into()),
            ("VW_MCP_BROKER_NO_BROWSER".into(), "1".into()),
            ("VW_MCP_BROKER_SESSION".into(), "screen".into()),
            // a daemon started by a client is a new process: its key must survive in a file of the test
            ("VW_MCP_BROKER_KEY_STORE".into(), "file".into()),
            // the tests run under an agent themselves; the refusal for an agent has a test of its own
            ("VW_MCP_BROKER_SKIP_AGENT_CHECK".into(), "1".into()),
            (
                "VW_MCP_BROKER_ALLOW_PRIVATE_HOSTS".into(),
                format!(
                    "{},{}",
                    engine::testkit::host_of(&self.srv.a_url),
                    engine::testkit::host_of(&self.srv.b_url)
                ),
            ),
            (
                "VW_MCP_BROKER_POLICY".into(),
                self.dir.join("policy.json").display().to_string(),
            ),
        ]
    }

    fn mcp(&self) -> RpcClient {
        let args = vec![
            "mcp".to_string(),
            "--data-dir".into(),
            self.data().display().to_string(),
            "--client".into(),
            "test-agent".into(),
        ];
        let c = RpcClient::start(&broker(), &args, &self.env(), false);
        c.initialize();
        c
    }

    fn cli(&self, args: &[&str]) -> std::process::Output {
        std::process::Command::new(broker())
            .args(args)
            .args(["--data-dir", &self.data().display().to_string()])
            .envs(self.env())
            .output()
            .unwrap()
    }

    fn daemon_cfg(&self, opener: Arc<RecOpener>) -> DaemonConfig {
        let mut c = DaemonConfig::new(Paths::new(self.data()));
        c.policy_path = self.dir.join("policy.json");
        c.allowed_image = Some(broker());
        // this daemon lives in the test process, whose environment is not the one given to the children: the
        // tests run under an agent themselves, the refusal for an agent has tests of its own
        c.skip_agent_check = true;
        c.screen = Some(true);
        c.opener = opener;
        c.http_port = 0;
        c.tick_every = None;
        c.approval_timeout = Duration::from_secs(30);
        c
    }

    async fn unlock(&self, d: &Daemon) {
        let r = d
            .app
            .vault
            .begin_unlock(daemon::vault::UnlockRequest {
                server: self.fake.srv.url.clone(),
                email: EMAIL.into(),
                password: Zeroizing::new(MASTER.to_string()),
                retention_days: 7,
            })
            .await;
        assert!(
            matches!(r, Ok(daemon::vault::UnlockOutcome::Unlocked { .. })),
            "{r:?}"
        );
    }
}

fn call(c: &RpcClient, tool: &str, args: Value) -> (String, bool) {
    tokio::task::block_in_place(|| c.call_tool(tool, &args))
}

fn bg_call(
    c: &Arc<RpcClient>,
    tool: &'static str,
    args: Value,
) -> tokio::task::JoinHandle<(String, bool)> {
    let c = Arc::clone(c);
    tokio::task::spawn_blocking(move || c.call_tool(tool, &args))
}

async fn wait_pending(d: &Daemon, n: usize) -> Vec<daemon::approvals::Pending> {
    for _ in 0..400 {
        let p = d.app.approvals.list();
        if p.len() == n {
            return p;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!(
        "expected {n} pending approvals, have {:?}",
        d.app.approvals.list()
    );
}

async fn wait_events(d: &Daemon, what: &str, f: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    for _ in 0..200 {
        let ev = d.app.audit.read(None, 1000);
        if f(&ev) {
            return ev;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("no audit event: {what}: {:?}", d.app.audit.read(None, 1000));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn mcp_over_the_daemon_end_to_end() {
    let w = World::new().await;
    let opener = Arc::new(RecOpener::default());
    let clock = Arc::new(daemon::clock::ManualClock::new());
    let mut cfg = w.daemon_cfg(opener.clone());
    cfg.clock = clock.clone();
    let d = Daemon::start(cfg).await.unwrap();
    w.unlock(&d).await;
    let c = Arc::new(w.mcp());
    let a = w.srv.a_url.clone();

    // 1. the value reaches the target and is absent from everything the agent sees
    let (text, is_err) = call(
        &c,
        "http_request",
        json!({"method": "GET", "url": format!("{a}/bearer"), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}),
    );
    assert!(!is_err && text.contains(r#""status": 200"#), "{text}");
    require_no_leak("bearer", &text);
    let (text, _) = call(
        &c,
        "http_request",
        json!({"method": "POST", "url": format!("{a}/echo"), "json": {"who": "{{vw:sample-item:username}}", "pw": "{{vw:sample-item}}"}}),
    );
    assert!(text.contains(T_LOGIN), "the login is not a secret");
    require_no_leak("echo", &text);
    assert!(
        w.srv
            .log()
            .iter()
            .any(|l| l.header("authorization") == Some(&format!("Bearer {T_TOKEN}"))),
        "the target really received the value"
    );
    assert_eq!(
        opener.0.lock().unwrap().len(),
        0,
        "an allowed call opens nothing"
    );

    // 2. the audit has the engine's fields and the decision, and no value
    let ev = wait_events(&d, "http_request uri_match", |ev| {
        ev.iter()
            .filter(|e| e["tool"] == "http_request" && e["decision"] == "uri_match")
            .count()
            >= 2
    })
    .await;
    let e0 = ev
        .iter()
        .find(|e| {
            e["tool"] == "http_request"
                && e["placeholders"].to_string().contains("sample-item:token")
        })
        .unwrap();
    assert_eq!(e0["client"], "test-agent");
    assert_eq!(e0["status"], "ok");
    assert!(e0["host"].as_str().unwrap().starts_with("127.0.0.1:"));
    assert!(e0["placeholders"].to_string().contains("sample-item:token"));
    assert!(
        e0["agent"].is_string(),
        "the daemon adds the agent it found"
    );
    let all = serde_json::to_string(&ev).unwrap();
    assert!(
        leak_check(&all).is_empty(),
        "audit leaks: {:?}",
        leak_check(&all)
    );
    for secret in [T_PASSWORD, T_TOKEN, T_SPECIAL, MASTER] {
        assert!(!all.contains(secret), "{secret} in the audit");
    }

    // 3. a host that is not the record's: refused by the daemon, nothing sent
    let before = w.srv.log().len();
    let port = a.rsplit(':').next().unwrap();
    let (text, is_err) = call(
        &c,
        "http_request",
        json!({"method": "GET", "url": format!("http://localhost:{port}/bearer"), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}),
    );
    assert!(
        is_err && text.contains("address is not allowed for this item"),
        "{text}"
    );
    assert_eq!(w.srv.log().len(), before, "nothing was sent");
    assert!(
        d.app.approvals.list().is_empty(),
        "the user is not asked about a foreign host"
    );

    // 4. exec: the first use asks; deny, then once, then always
    let marker = w.dir.join("ran.txt");
    let cmd = |tag: &str| json!({"shell": "bash", "command": format!("test -n \"{{{{vw:nouri:token}}}}\" && echo {tag} > '{}'", engine::testkit::fwd(&marker))});
    let t = bg_call(&c, "exec", cmd("denied"));
    let p = wait_pending(&d, 1).await;
    assert_eq!(p[0].client, "test-agent");
    assert_eq!(
        (
            p[0].item.as_str(),
            p[0].action.as_str(),
            p[0].scope.as_str()
        ),
        ("nouri", "exec", "exec")
    );
    assert!(d.app.approvals.decide(&p[0].id, Decision::Deny));
    let (text, is_err) = t.await.unwrap();
    assert!(is_err && text.contains("did not allow"), "{text}");
    assert!(!marker.exists(), "a refused command must not run");

    let t = bg_call(&c, "exec", cmd("once"));
    let p = wait_pending(&d, 1).await;
    assert!(d.app.approvals.decide(&p[0].id, Decision::AllowOnce));
    let (text, is_err) = t.await.unwrap();
    assert!(!is_err, "{text}");
    require_no_leak("exec", &text);
    assert_eq!(std::fs::read_to_string(&marker).unwrap().trim(), "once");
    let _ = std::fs::remove_file(&marker);

    // "always" is not offered for exec: the answer counts as "once", and the next call asks again
    let t = bg_call(&c, "exec", cmd("always1"));
    let p = wait_pending(&d, 1).await;
    assert!(
        !p[0].always_allowed,
        "the card of an exec must not offer \"always\""
    );
    assert!(d.app.approvals.decide(&p[0].id, Decision::AllowAlways));
    assert!(!t.await.unwrap().1);
    let _ = std::fs::remove_file(&marker);
    let t = bg_call(&c, "exec", cmd("always2"));
    let p = wait_pending(&d, 1).await;
    assert!(d.app.approvals.decide(&p[0].id, Decision::Deny));
    assert!(t.await.unwrap().1, "nothing was remembered");
    assert!(!marker.exists());
    assert!(
        d.app.decisions.list().is_empty(),
        "no decision for exec is stored"
    );
    // an HTTP request to a host may be answered "always": asked once, then from the store
    let http_req = json!({"method": "GET", "url": format!("{}/bearer", w.srv.a_url), "headers": {"Authorization": "Bearer {{vw:nouri:token}}"}});
    let t = bg_call(&c, "http_request", http_req.clone());
    let p = wait_pending(&d, 1).await;
    assert!(p[0].always_allowed);
    assert_eq!(p[0].method.as_deref(), Some("GET"));
    assert_eq!(p[0].path.as_deref(), Some("/bearer"));
    assert!(d.app.approvals.decide(&p[0].id, Decision::AllowAlways));
    assert!(!t.await.unwrap().1);
    let (text, is_err) = call(&c, "http_request", http_req);
    assert!(!is_err, "{text}");
    assert!(d.app.approvals.list().is_empty(), "stored: no question");
    let ev = wait_events(&d, "stored decision in the engine audit", |ev| {
        ev.iter()
            .any(|e| e["tool"] == "http_request" && e["decision"] == "allow_always_stored")
    })
    .await;
    for want in ["deny", "allow_once", "allow_always"] {
        assert!(
            ev.iter()
                .any(|e| e["tool"] == "approval" && e["decision"] == want),
            "approval event {want}"
        );
    }
    let all = serde_json::to_string(&ev).unwrap();
    for secret in [T_NOURI_PW, T_NOURI_TOK] {
        assert!(!all.contains(secret), "{secret} in the audit");
    }

    // 5. the CLI against this daemon
    let out = w.cli(&["status"]);
    let so = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && so.contains("Broker: running") && so.contains("unlocked until"),
        "{so}"
    );
    let out = w.cli(&["open", "--no-browser"]);
    let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert!(
        url.starts_with(&format!("http://127.0.0.1:{}/#token=", d.http_port)),
        "{url}"
    );
    let token = url
        .split("token=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap();
    let http = reqwest::Client::new();
    let origin = format!("http://127.0.0.1:{}", d.http_port);
    let r = http
        .post(format!("{origin}/api/session"))
        .header("origin", &origin)
        .json(&json!({"token": token}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let cookie = r.json::<Value>().await.unwrap()["session"]
        .as_str()
        .unwrap()
        .to_string();
    let st: Value = http
        .get(format!("{origin}/api/status"))
        .header("x-broker-session", &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(st["state"], "unlocked");
    let out = w.cli(&["lock"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("The vault is locked"));
    assert!(!d.app.vault.status().unlocked);
    assert!(!w.data().join("session.bin").exists());

    // 6. locked: a short Russian message for the agent, the window opens by itself (the question of step 4 opened
    // it once already, so the minute between two openings must pass first)
    let opened = opener.0.lock().unwrap().len();
    assert_eq!(
        opened, 1,
        "the pending question of step 4 opened the window once"
    );
    clock.advance(Duration::from_secs(61));
    let (text, is_err) = call(
        &c,
        "http_request",
        json!({"method": "GET", "url": format!("{a}/bearer"), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}),
    );
    assert!(is_err, "{text}");
    assert!(
        text.contains("the vault is locked") && text.contains("in the broker window"),
        "{text}"
    );
    require_no_leak("locked", &text);
    assert_eq!(opener.0.lock().unwrap().len(), 2);
    assert!(opener.0.lock().unwrap()[0].ends_with("view=approvals"));
    assert!(opener.0.lock().unwrap()[1].ends_with("view=unlock"));

    // 7. a stopped daemon is not brought back by an agent that ends (its audit flush must not start a daemon)
    d.stop().await;
    drop(c);
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert!(
        !w.data().join("daemon.json").exists(),
        "no daemon was started behind the user's back"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wrap_over_the_daemon() {
    let w = World::new().await;
    let d = Daemon::start(w.daemon_cfg(Arc::new(RecOpener::default())))
        .await
        .unwrap();
    w.unlock(&d).await;
    let args: Vec<String> = [
        "wrap",
        "--data-dir",
        &w.data().display().to_string(),
        "--client",
        "test-agent",
        "--",
        &fake().display().to_string(),
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    let c = Arc::new(RpcClient::start(&broker(), &args, &w.env(), true));
    c.initialize();
    let t = bg_call(&c, "args", json!({"token": "{{vw:nouri:token}}"}));
    let p = wait_pending(&d, 1).await;
    assert_eq!(p[0].action, "mcp_tool");
    assert!(p[0].scope.starts_with("mcp:"), "{}", p[0].scope);
    assert!(d.app.approvals.decide(&p[0].id, Decision::AllowOnce));
    let (text, is_err) = t.await.unwrap();
    assert!(!is_err, "{text}");
    require_no_leak("wrap", &text);
    assert!(
        text.contains("REDACTED"),
        "the child echoed the value, the shell masked it: {text}"
    );

    // locked: the same message as in the mcp mode
    d.app.vault.lock(daemon::vault::LockReason::Manual);
    let (text, is_err) = call(&c, "args", json!({"token": "{{vw:nouri:token}}"}));
    assert!(is_err || text.contains("locked"), "{text}");
    assert!(text.contains("locked"), "{text}");
    d.stop().await;
}

fn pid_of(dir: &Path) -> Option<u32> {
    let v: Value = serde_json::from_slice(&std::fs::read(dir.join("daemon.json")).ok()?).ok()?;
    u32::try_from(v["pid"].as_u64()?).ok()
}

fn kill(pid: u32) {
    #[cfg(windows)]
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/PID", &pid.to_string()])
        .output();
    #[cfg(unix)]
    let _ = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .output();
}

/// Kills the daemon the client started, whatever the test does.
struct DaemonGuard(PathBuf);

impl Drop for DaemonGuard {
    fn drop(&mut self) {
        if let Some(pid) = pid_of(&self.0) {
            kill(pid);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_client_starts_the_daemon_and_the_key_survives_its_death() {
    let w = World::new().await;
    let _guard = DaemonGuard(w.data());
    let a = w.srv.a_url.clone();
    let req = json!({"method": "GET", "url": format!("{a}/bearer"), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}});

    // no daemon runs: the client starts one; the vault is locked, the agent is told so
    let c = w.mcp();
    let (text, is_err) = call(&c, "http_request", req.clone());
    assert!(is_err && text.contains("the vault is locked"), "{text}");
    let pid1 = pid_of(&w.data()).expect("the daemon wrote its info");
    let out = w.cli(&["status"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("Vault: locked"));

    // unlock through the window the way a person does: `open` gives the URL, the page logs in and sends the form
    let out = w.cli(&["open", "--no-browser"]);
    let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let port: u16 = url
        .split(':')
        .nth(2)
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let token = url
        .split("token=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .to_string();
    let origin = format!("http://127.0.0.1:{port}");
    let http = reqwest::Client::new();
    let r = http
        .post(format!("{origin}/api/session"))
        .header("origin", &origin)
        .json(&json!({"token": token}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let cookie = r.json::<Value>().await.unwrap()["session"]
        .as_str()
        .unwrap()
        .to_string();
    let r = http
        .post(format!("{origin}/api/unlock"))
        .header("origin", &origin)
        .header("x-broker-session", &cookie)
        .json(&json!({"server": w.fake.srv.url, "email": EMAIL, "password": MASTER, "retention_days": 7, "confirm_server_change": true}))
        .send()
        .await
        .unwrap();
    let v: Value = r.json().await.unwrap();
    assert_eq!(v["result"], "unlocked", "{v}");
    let out = w.cli(&["status"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("unlocked until"));

    let (text, is_err) = call(&c, "http_request", req.clone());
    assert!(!is_err && text.contains(r#""status": 200"#), "{text}");
    require_no_leak("started-daemon", &text);

    // a process that is not vaultwarden-mcp-broker is refused by the real daemon
    let endpoint = Paths::new(w.data()).endpoint();
    let foreign = daemon::DaemonClient::new(daemon::ClientConfig {
        endpoint,
        client_hint: String::new(),
        args: vec![],
        spawn: None,
        start_wait: Duration::ZERO,
    });
    let r = foreign.status().await;
    assert!(
        matches!(&r, Err(daemon::CallError::Daemon(code)) if code == "forbidden"),
        "{:?}",
        r.err()
    );
    let (_, a, _) = {
        let st = http
            .get(format!("{origin}/api/audit"))
            .header("x-broker-session", &cookie)
            .send()
            .await
            .unwrap();
        ((), st.text().await.unwrap(), ())
    };
    assert!(a.contains("peer image mismatch"), "{a}");

    // the daemon dies hard; the stored key stays on disk
    kill(pid1);
    for _ in 0..100 {
        if w.cli(&["status"]).status.code() == Some(1) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let out = w.cli(&["status"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("The broker is not running"));
    assert!(w.data().join("session.bin").exists());

    // the same agent process asks again: the client starts a new daemon, which restores the key without a
    // password, and the call succeeds
    let tokens = w.fake.calls("/identity/connect/token");
    let prelogin = w.fake.calls("/identity/accounts/prelogin");
    let (text, is_err) = call(&c, "http_request", req);
    assert!(!is_err && text.contains(r#""status": 200"#), "{text}");
    require_no_leak("restored", &text);
    let pid2 = pid_of(&w.data()).unwrap();
    assert_ne!(pid1, pid2, "a new daemon process");
    assert_eq!(
        w.fake.calls("/identity/accounts/prelogin"),
        prelogin,
        "no password was used"
    );
    assert!(w.fake.calls("/identity/connect/token") > tokens);
    drop(c);
    kill(pid2);
}

// ---------------------------------------------------------------- the language of the command line

fn run_lang(args: &[&str]) -> std::process::Output {
    std::process::Command::new(broker())
        .args(args)
        .env("VW_MCP_BROKER_LANG", "en")
        .env("VW_MCP_BROKER_SESSION", "screen")
        .env("VW_MCP_BROKER_KEY_STORE", "file")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the program starts")
}

#[test]
fn lang_flag_changes_the_language_of_the_usage_text_before_or_after_the_command() {
    // an unknown command prints the usage and exits with 2; `--lang` may stand anywhere
    let en = run_lang(&["--lang", "en", "no-such-command"]);
    assert_eq!(en.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&en.stderr).contains("usage:"));

    for args in [
        ["--lang", "ru", "no-such-command"],
        ["--lang=ru", "no-such-command", "x"],
        ["no-such-command", "--lang", "ru"],
    ] {
        let ru = run_lang(&args);
        assert_eq!(ru.status.code(), Some(2), "{args:?}");
        let err = String::from_utf8_lossy(&ru.stderr);
        assert!(err.contains("использование:"), "{args:?}: {err}");
        assert!(!err.contains("usage:"), "{args:?}: {err}");
        // commands and flags stay literal
        assert!(err.contains("vaultwarden-mcp-broker daemon [--data-dir <dir>]"));
    }
}

#[test]
fn lang_flag_with_an_unknown_language_lists_the_valid_ones() {
    let o = run_lang(&["--lang", "klingon", "status"]);
    assert_eq!(o.status.code(), Some(2));
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("unknown language \"klingon\""), "{err}");
    assert!(
        err.contains("en, ru, zh-CN, es, pt-BR, de, fr, ja, ko, th"),
        "{err}"
    );
    let o = run_lang(&["--lang"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("--lang needs a value"));
}
