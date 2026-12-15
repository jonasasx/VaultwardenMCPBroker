//! The installer end to end with the real binary: `setup`, the window API for agents, `update` over a running
//! daemon, `uninstall` with and without `--purge`. Everything lives in a temporary directory: the program
//! directory, the data directory, the profile with the fake CLIs of the agents, and a registry subtree under
//! `HKCU\Software\vaultwarden-mcp-broker-test` (on Linux and macOS: the directories of the sandbox, no `systemctl`,
//! no `launchctl`). The real `Run`, `Uninstall`, autostart and the agents' configuration are not touched.

mod common;

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use common::broker;
#[cfg(windows)]
use installer::registry;
use serde_json::{Value, json};

/// Suffix of the program files.
#[cfg(windows)]
const EXE: &str = ".exe";
#[cfg(not(windows))]
const EXE: &str = "";

/// What the setup and the removal report about the shortcut.
#[cfg(windows)]
const SHORTCUT_TITLE: &str = "Start menu shortcut";
#[cfg(not(windows))]
#[cfg_attr(target_os = "macos", allow(dead_code))]
const SHORTCUT_TITLE: &str = "Application menu shortcut";

static N: AtomicU32 = AtomicU32::new(0);
/// Windows hands every inheritable handle to every child: two tests that spawn at once would give one test's
/// output pipe to the other's long-lived daemon. Commands run one at a time.
static SPAWN: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Sb {
    root: PathBuf,
    install: PathBuf,
    data: PathBuf,
    home: PathBuf,
    bin: PathBuf,
    reg_root: String,
}

fn fakecli() -> PathBuf {
    let p = std::env::current_exe()
        .unwrap()
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("examples")
        .join(format!("fakecli{EXE}"));
    assert!(
        p.exists(),
        "{} is missing: run `cargo test --workspace` (it builds the examples of every crate)",
        p.display()
    );
    p
}

impl Sb {
    fn new(agents: &[&str]) -> Sb {
        let n = N.fetch_add(1, Ordering::SeqCst);
        let base = std::env::var_os("VW_MCP_BROKER_TMP")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let root = base.join(format!("ins-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(root.join("home")).unwrap();
        for a in agents {
            std::fs::copy(fakecli(), bin.join(format!("{a}{EXE}"))).unwrap();
        }
        Sb {
            install: root.join("install"),
            data: root.join("data"),
            home: root.join("home"),
            bin,
            reg_root: format!(
                r"Software\vaultwarden-mcp-broker-test\b{}-{n}",
                std::process::id()
            ),
            root,
        }
    }

    /// The "Start" menu folder of the sandbox: the real one of the user is never written.
    fn start_menu(&self) -> PathBuf {
        self.root.join("start-menu")
    }

    #[cfg_attr(target_os = "macos", allow(dead_code))]
    fn shortcut(&self) -> PathBuf {
        self.start_menu().join(if cfg!(windows) {
            "Vaultwarden MCP Broker.lnk"
        } else {
            "vaultwarden-mcp-broker.desktop"
        })
    }

    fn cmd(&self, exe: &Path) -> Command {
        let mut c = Command::new(exe);
        c.env("VW_MCP_BROKER_INSTALL_DIR", &self.install)
            .env("VW_MCP_BROKER_DATA_DIR", &self.data)
            .env("VW_MCP_BROKER_HOME", &self.home)
            .env("VW_MCP_BROKER_HUB_DIR", self.home.join(".agent-hub"))
            .env("VW_MCP_BROKER_CLI_PATH", &self.bin)
            .env("VW_MCP_BROKER_REGISTRY_ROOT", &self.reg_root)
            .env("VW_MCP_BROKER_START_MENU_DIR", self.start_menu())
            .env("VW_MCP_BROKER_NO_BROWSER", "1")
            .env("VW_MCP_BROKER_SESSION", "screen")
            // the person at the screen says yes to every question of the system (the real dialogs never run in tests)
            .env("VW_MCP_BROKER_VERIFIER", "approve")
            .env("VW_MCP_BROKER_KEY_STORE", "file")
            // the texts the tests read are English, whatever the language of the machine is
            .env("VW_MCP_BROKER_LANG", "en")
            // the tests run under an agent themselves; the refusal for an agent has a test of its own
            .env("VW_MCP_BROKER_SKIP_AGENT_CHECK", "1")
            .env(
                "VW_MCP_BROKER_POLICY",
                if self.strict_policy().exists() {
                    self.strict_policy()
                } else {
                    self.root.join("no-policy.json")
                },
            )
            .stdin(Stdio::null());
        c
    }

    /// The administrator's policy that pins the strict mode (`user_verification = ask`): the tests of the checks that
    /// only the strict mode has call `make_strict` first. The default of the product is off.
    fn strict_policy(&self) -> PathBuf {
        self.root.join("strict-policy.json")
    }

    fn make_strict(&self) {
        std::fs::write(self.strict_policy(), r#"{"user_verification": "ask"}"#).unwrap();
    }

    fn run(&self, exe: &Path, args: &[&str]) -> Output {
        let _g = SPAWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.cmd(exe).args(args).output().unwrap()
    }

    fn installed(&self) -> PathBuf {
        self.install.join(format!("vaultwarden-mcp-broker{EXE}"))
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn cfg(&self) -> installer::Config {
        installer::Config {
            install_dir: self.install.clone(),
            data: daemon::paths::Paths::new(&self.data),
            data_dir_overridden: true,
            home: self.home.clone(),
            appdata: if cfg!(windows) {
                self.home.join("AppData").join("Roaming")
            } else {
                self.home.join(".config")
            },
            local_appdata: if cfg!(windows) {
                self.home.join("AppData").join("Local")
            } else {
                self.home.join(".local").join("share")
            },
            start_menu: self.start_menu(),
            cli_dirs: Some(vec![self.bin.clone()]),
            registry_root: self.reg_root.clone(),
            hub_dir: Some(self.home.join(".agent-hub")),
            cli_timeout: Duration::from_secs(30),
            self_exe: broker(),
        }
    }

    fn calls(&self) -> Vec<Vec<String>> {
        std::fs::read_to_string(self.root.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .filter(|c: &Vec<String>| c.first().map(String::as_str) == Some("mcp"))
            .collect()
    }

    fn claude_json(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.home.join(".claude.json")).unwrap()).unwrap()
    }

    fn daemon_pid(&self) -> Option<u32> {
        let v: Value =
            serde_json::from_slice(&std::fs::read(self.data.join("daemon.json")).ok()?).ok()?;
        u32::try_from(v["pid"].as_u64()?).ok()
    }

    fn daemon_up(&self, exe: &Path) -> bool {
        let o = self.run(exe, &["status"]);
        o.status.success() && String::from_utf8_lossy(&o.stdout).contains("running")
    }
}

impl Drop for Sb {
    fn drop(&mut self) {
        if let Some(pid) = self.daemon_pid() {
            kill_pid(pid);
        }
        #[cfg(windows)]
        let _ = registry::remove_test_root(&self.reg_root);
        std::thread::sleep(Duration::from_millis(300));
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn wait(what: &str, secs: u64, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(secs) {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("timed out waiting for {what}");
}

fn sha_hex(p: &Path) -> String {
    sha(p).iter().map(|b| format!("{b:02x}")).collect()
}

fn sha(p: &Path) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    Sha256::digest(std::fs::read(p).unwrap()).to_vec()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn registry_cfg(sb: &Sb) -> installer::Config {
    sb.cfg()
}

/// Ends a process hard: what `taskkill /F` and `kill -9` do.
fn kill_pid(pid: u32) {
    #[cfg(windows)]
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .output();
    #[cfg(unix)]
    let _ = Command::new("kill").args(["-9", &pid.to_string()]).output();
}

/// The autostart of the sandbox as the installer wrote it: the value of `Run` on Windows, the unit file on Linux, the
/// LaunchAgent on macOS. `None`: not set.
fn autostart_value(sb: &Sb) -> Option<String> {
    #[cfg(windows)]
    {
        registry::get_run(&registry_cfg(sb))
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string(
            sb.home
                .join(".config")
                .join("systemd")
                .join("user")
                .join("vaultwarden-mcp-broker.service"),
        )
        .ok()
    }
    #[cfg(target_os = "macos")]
    {
        std::fs::read_to_string(
            sb.home
                .join("Library")
                .join("LaunchAgents")
                .join("io.github.jonasasx.vaultwarden-mcp-broker.plist"),
        )
        .ok()
    }
}

// ---------- the window API ----------

struct Win {
    http: reqwest::Client,
    base: String,
    cookie: String,
}

impl Win {
    async fn open(sb: &Sb, exe: &Path) -> Win {
        let o = sb.run(exe, &["open", "--no-browser"]);
        assert!(o.status.success(), "{}", text(&o));
        let url = String::from_utf8_lossy(&o.stdout).trim().to_string();
        let (base, frag) = url.split_once("/#").unwrap();
        let token = frag
            .split('&')
            .find_map(|p| p.strip_prefix("token="))
            .unwrap();
        let http = reqwest::Client::new();
        let r = http
            .post(format!("{base}/api/session"))
            .header("origin", base)
            .json(&json!({"token": token}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let cookie = r.json::<Value>().await.unwrap()["session"]
            .as_str()
            .unwrap()
            .to_string();
        Win {
            http,
            base: base.to_string(),
            cookie,
        }
    }

    async fn req(&self, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
        let m = reqwest::Method::from_bytes(method.as_bytes()).unwrap();
        let mut rb = self
            .http
            .request(m, format!("{}{path}", self.base))
            .header("origin", &self.base)
            .header("x-broker-session", &self.cookie);
        if let Some(b) = body {
            rb = rb.json(&b);
        }
        let r = rb.send().await.unwrap();
        let st = r.status().as_u16();
        (st, r.json().await.unwrap_or(Value::Null))
    }
}

// ---------- tests ----------

/// Agent Hub from a terminal: the state comes from a fake registry cache in the sandbox, nothing is written there
/// and no agent CLI is called.
#[test]
fn agent_hub_commands_read_the_cache_and_change_nothing() {
    let sb = Sb::new(&["claude"]);
    let exe = broker();
    let hub = sb.home.join(".agent-hub");
    let installed = sb.installed();

    // not installed: nothing to do
    let o = sb.run(&exe, &["agents", "connect", "agent-hub"]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("not found"), "{}", text(&o));
    let o = sb.run(&exe, &["agents", "status"]);
    assert!(
        text(&o).contains("Agent Hub") && text(&o).contains("not installed"),
        "{}",
        text(&o)
    );

    // present, no cache: a manual step, the entry for this installation, exit code 3
    std::fs::create_dir_all(&hub).unwrap();
    let o = sb.run(&exe, &["agents", "connect", "agent-hub"]);
    let out = text(&o);
    assert_eq!(o.status.code(), Some(3), "{out}");
    assert!(
        out.contains("a manual step is needed") && out.contains("mcp_add"),
        "{out}"
    );
    let json_start = out.find('{').expect("the entry");
    let v: Value = serde_json::from_str(&out[json_start..]).unwrap();
    assert_eq!(v["server"]["name"], "vaultwarden-mcp-broker");
    assert_eq!(v["server"]["mode"], "per-session");
    assert_eq!(v["server"]["args"], json!(["mcp"]));
    assert_eq!(
        v["server"]["command"],
        installed.to_string_lossy().as_ref(),
        "the entry points to the installed program of this machine"
    );
    let o = sb.run(&exe, &["agents", "disconnect", "agent-hub"]);
    assert!(o.status.success(), "nothing to remove: {}", text(&o));

    // listed: connected, connect is a no-op, disconnect is left to the hub
    let cache = json!({"protocol": "1.13", "revision": 1, "generatedAt": 1, "registryEnabled": true, "servers": [{
        "id": "6f1c2d5e-3b0a-4c7e-9d11-0a1b2c3d4e5f", "name": "vaultwarden-mcp-broker", "enabled": true,
        "transport": "stdio", "mode": "per-session", "command": installed.to_string_lossy(), "args": ["mcp"],
        "secrets": [], "machineScope": {"allMachines": false, "machineIds": ["m-1"]}, "projectIds": [], "revision": 1
    }]});
    std::fs::write(hub.join("mcp-registry.json"), cache.to_string()).unwrap();
    let before = std::fs::read(hub.join("mcp-registry.json")).unwrap();
    let o = sb.run(&exe, &["agents", "status"]);
    assert!(
        text(&o).contains("connected (from the hub registry cache)"),
        "{}",
        text(&o)
    );
    let o = sb.run(&exe, &["agents", "connect", "agent-hub"]);
    assert!(o.status.success(), "{}", text(&o));
    let o = sb.run(&exe, &["agents", "disconnect", "agent-hub"]);
    assert_eq!(o.status.code(), Some(3), "{}", text(&o));
    assert_eq!(
        std::fs::read(hub.join("mcp-registry.json")).unwrap(),
        before
    );
    assert_eq!(
        std::fs::read_dir(&hub).unwrap().count(),
        1,
        "nothing else appeared in the hub's directory"
    );
    assert!(sb.calls().is_empty(), "no agent CLI was called");

    // `all` is the agents with a CLI: the hub is not in it, and a missing CLI is skipped
    let o = sb.run(&exe, &["agents", "connect", "all", "--dry-run"]);
    assert!(!text(&o).contains("Agent Hub"), "{}", text(&o));
}

#[test]
fn dry_run_shows_the_plan_and_changes_nothing() {
    let sb = Sb::new(&["claude", "codex"]);
    sb.run(&broker(), &["version"]);
    let o = sb.run(&broker(), &["setup", "--dry-run"]);
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    assert!(out.contains("[plan]"), "{out}");
    assert!(
        out.contains("claude mcp add --scope user vaultwarden-mcp-broker --"),
        "{out}"
    );
    assert!(out.contains("This is a plan: nothing was changed"), "{out}");
    assert!(!sb.install.exists(), "no files");
    assert!(!sb.data.exists(), "no data directory, no daemon");
    assert!(autostart_value(&sb).is_none());
    #[cfg(windows)]
    assert!(registry::get_uninstall(&registry_cfg(&sb)).is_none());
    assert!(sb.calls().is_empty(), "no CLI call");
    assert!(!sb.home.join(".claude.json").exists());

    let o = sb.run(&broker(), &["uninstall", "--dry-run"]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(!sb.install.exists());
}

#[test]
fn setup_approval_mode_allow_all_needs_a_person_and_ask_is_written() {
    let sb = Sb::new(&["claude"]);
    sb.make_strict();
    sb.run(&broker(), &["version"]);
    // the unattended mode from a process without a terminal (an agent's pipes, a script): refused before anything
    // is installed or written
    let o = sb.run(
        &broker(),
        &[
            "setup",
            "--no-open",
            "--approval-mode",
            "allow_all",
            "--for",
            "1h",
        ],
    );
    let out = text(&o);
    assert_eq!(o.status.code(), Some(3), "{out}");
    assert!(out.contains("This action is for a person"), "{out}");
    assert!(!sb.install.exists(), "nothing installed: {out}");
    assert!(!sb.data.join("settings.json").exists(), "nothing written");
    // wrong values and a stray --for
    for args in [
        ["setup", "--approval-mode", "sometimes"].as_slice(),
        ["setup", "--approval-mode", "allow_all", "--for", "3h"].as_slice(),
    ] {
        let o = sb.run(&broker(), args);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", text(&o));
    }
    let o = sb.run(&broker(), &["setup", "--for", "1h", "--dry-run"]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    // `ask` is the strong choice: no terminal needed; the daemon that setup starts reads it as its own
    let o = sb.run(&broker(), &["setup", "--no-open", "--approval-mode", "ask"]);
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    assert!(out.contains("Approval mode: ask"), "{out}");
    let settings = std::fs::read_to_string(sb.data.join("settings.json")).unwrap();
    assert!(
        settings.contains("\"approval_mode\": \"ask\""),
        "{settings}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn setup_installs_connects_agents_and_is_idempotent() {
    let sb = Sb::new(&["claude", "codex"]);
    let o = sb.run(&broker(), &["setup", "--no-open"]);
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    let exe = sb.installed();

    // files, daemon, autostart, uninstall entry
    assert!(exe.exists());
    assert_eq!(sha(&exe), sha(&broker()));
    assert!(sb.daemon_up(&exe), "the daemon runs");
    let run = autostart_value(&sb).unwrap();
    #[cfg(windows)]
    assert!(
        run.starts_with(&format!("\"{}\" daemon", exe.display())),
        "{run}"
    );
    #[cfg(not(windows))]
    assert!(
        run.contains(&exe.display().to_string()) && run.contains("daemon"),
        "{run}"
    );
    #[cfg(windows)]
    {
        let u = registry::get_uninstall(&registry_cfg(&sb)).unwrap();
        assert_eq!(u.location, sb.install.display().to_string());
        assert_eq!(u.uninstall, format!("\"{}\" uninstall", exe.display()));
    }
    // agents, through their CLIs
    let j = sb.claude_json();
    assert_eq!(
        j["mcpServers"]["vaultwarden-mcp-broker"]["command"],
        exe.to_string_lossy().as_ref()
    );
    let codex: toml::Table = std::fs::read_to_string(sb.home.join(".codex").join("config.toml"))
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        codex["mcp_servers"]
            .as_table()
            .unwrap()
            .contains_key("vaultwarden-mcp-broker")
    );
    assert!(out.contains("Qwen Code: not installed"), "{out}");
    assert!(out.contains("Agent Hub"), "{out}");
    #[cfg(not(target_os = "macos"))]
    {
        assert!(out.contains(&format!("{SHORTCUT_TITLE}: created")), "{out}");
        assert!(
            sb.shortcut().is_file(),
            "the shortcut is in the sandbox menu"
        );
    }
    let adds = sb.calls().len();
    assert_eq!(adds, 2);
    let pid = sb.daemon_pid().unwrap();

    // a second run changes nothing: no [done], no CLI call, the same daemon
    let o = sb.run(&exe, &["setup", "--no-open"]);
    let out2 = text(&o);
    assert!(o.status.success(), "{out2}");
    assert!(!out2.contains("[done]"), "{out2}");
    assert_eq!(sb.calls().len(), adds);
    assert_eq!(sb.daemon_pid(), Some(pid));

    // `agents status` reads the configuration only
    let o = sb.run(&exe, &["agents", "status"]);
    let st = text(&o);
    assert!(
        st.contains("Claude Code") && st.contains("connected"),
        "{st}"
    );
    assert!(
        st.contains("Qwen Code") && st.contains("not installed"),
        "{st}"
    );
    assert_eq!(sb.calls().len(), adds);

    // the window: agents list, disconnect, connect
    let w = Win::open(&sb, &exe).await;
    let (code, v) = w.req("GET", "/api/status", None).await;
    assert_eq!(code, 200);
    assert_eq!(
        v["capabilities"],
        json!({"clients": true, "wrap": true, "updates": false})
    );
    let (code, v) = w.req("GET", "/api/clients", None).await;
    assert_eq!(code, 200);
    let by = |id: &str| {
        v["clients"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .cloned()
            .unwrap()
    };
    assert_eq!(by("claude-code")["connected"], true);
    assert_eq!(by("claude-code")["version"], "2.1.99");
    assert_eq!(by("codex")["version"], "0.200.0");
    assert_eq!(by("qwen-code")["installed"], false);
    assert_eq!(by("qwen-code")["state"], "not_installed");
    // Agent Hub is listed after the agents with a CLI; its state comes from a registry cache that is absent here
    assert_eq!(by("agent-hub")["state"], "not_installed");
    assert_eq!(by("agent-hub")["connected"], false);
    assert!(by("agent-hub")["manual"].is_null());
    assert!(
        by("qwen-code")["reason"]
            .as_str()
            .unwrap()
            .contains("not installed on this computer")
    );

    let (code, v) = w
        .req(
            "POST",
            "/api/clients/claude-code/disconnect",
            Some(json!({})),
        )
        .await;
    assert_eq!((code, v["result"].as_str()), (200, Some("disconnected")));
    assert!(
        sb.claude_json()["mcpServers"]
            .get("vaultwarden-mcp-broker")
            .is_none()
    );
    let (code, v) = w
        .req("POST", "/api/clients/claude-code/connect", Some(json!({})))
        .await;
    assert_eq!((code, v["result"].as_str()), (200, Some("connected")));
    assert_eq!(v["client"]["connected"], true);
    let (code, v) = w
        .req("POST", "/api/clients/claude-code/connect", Some(json!({})))
        .await;
    assert_eq!(
        (code, v["result"].as_str()),
        (200, Some("already_connected"))
    );
    let (code, v) = w
        .req("POST", "/api/clients/qwen-code/connect", Some(json!({})))
        .await;
    assert_eq!(
        (code, v["error"]["code"].as_str()),
        (409, Some("not_installed"))
    );
    let (code, v) = w
        .req("POST", "/api/clients/nobody/connect", Some(json!({})))
        .await;
    assert_eq!(
        (code, v["error"]["code"].as_str()),
        (404, Some("unknown_client"))
    );
    // a failing CLI: a clean 502
    std::fs::write(sb.bin.join("FAIL"), b"").unwrap();
    let (code, v) = w
        .req(
            "POST",
            "/api/clients/claude-code/disconnect",
            Some(json!({})),
        )
        .await;
    assert_eq!(
        (code, v["error"]["code"].as_str()),
        (502, Some("cli_failed"))
    );
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(msg.contains("boom") && !msg.contains('\u{1b}'), "{msg}");
    std::fs::remove_file(sb.bin.join("FAIL")).unwrap();

    // wrapping through the window
    let mut j = sb.claude_json();
    j["mcpServers"]["playwright"] =
        json!({"type":"stdio","command":"npx","args":["@playwright/mcp@latest"],"env":{}});
    std::fs::write(
        sb.home.join(".claude.json"),
        serde_json::to_vec(&j).unwrap(),
    )
    .unwrap();
    let (code, v) = w.req("GET", "/api/wrap", None).await;
    assert_eq!(code, 200);
    assert_eq!(v["servers"][0]["id"], "claude-code:playwright");
    assert_eq!(v["servers"][0]["wrapped"], false);
    let (code, v) = w
        .req(
            "POST",
            "/api/wrap",
            Some(json!({"id":"claude-code:playwright","enabled":true})),
        )
        .await;
    assert_eq!((code, v["result"].as_str()), (200, Some("wrapped")));
    assert_eq!(
        sb.claude_json()["mcpServers"]["playwright"]["args"][0],
        "wrap"
    );
    let (_, v) = w.req("GET", "/api/wrap", None).await;
    assert_eq!(v["servers"][0]["wrapped"], true);
    let (code, v) = w
        .req(
            "POST",
            "/api/wrap",
            Some(json!({"id":"claude-code:playwright","enabled":false})),
        )
        .await;
    assert_eq!((code, v["result"].as_str()), (200, Some("unwrapped")));
    assert_eq!(
        sb.claude_json()["mcpServers"]["playwright"]["command"],
        "npx"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_agent_is_recognised_by_its_parent_process() {
    let sb = Sb::new(&["claude", "codex"]);
    let o = sb.run(&broker(), &["setup", "--no-open", "--no-agents"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    // `claude` starts the broker the way Claude Code starts an MCP server, `<installed> mcp`
    for (fake, want) in [("claude", "claude-code"), ("codex", "codex")] {
        let guard = SPAWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut c = sb.cmd(&sb.bin.join(format!("{fake}{EXE}")));
        let mut child = c
            .arg("hold")
            .arg(&exe)
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        assert_eq!(line.trim(), "ready");
        drop(guard);
        let w = Win::open(&sb, &exe).await;
        let (_, v) = w.req("GET", "/api/connections", None).await;
        let cl = v["connections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["agent"] == want)
            .unwrap_or_else(|| panic!("no {want} in {v}"))
            .clone();
        assert_eq!(cl["image"], format!("vaultwarden-mcp-broker{EXE}"));
        assert_eq!(cl["parents"][0], format!("{fake}{EXE}"));
        assert_eq!(cl["args"], json!(["mcp"]));
        drop(child.stdin.take()); // the fake agent ends
        let _ = child.wait();
        let _ = std::io::stdout().flush();
    }
}

#[test]
fn update_replaces_the_file_under_a_running_daemon() {
    let sb = Sb::new(&["claude"]);
    let o = sb.run(&broker(), &["setup", "--no-open"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    let pid = sb.daemon_pid().unwrap();
    let run_before = autostart_value(&sb);
    let adds = sb.calls().len();

    // a "new version": the same program with a tail (the loaders of PE and ELF ignore it)
    let newer = sb.root.join("new-vaultwarden-mcp-broker.exe");
    let mut bytes = std::fs::read(&exe).unwrap();
    bytes.extend_from_slice(b"new build 0123456789");
    std::fs::write(&newer, &bytes).unwrap();
    assert_ne!(sha(&newer), sha(&exe));

    let o = sb.run(
        &exe,
        &[
            "update",
            "--from",
            newer.to_str().unwrap(),
            "--sha256",
            &sha_hex(&newer),
        ],
    );
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    assert!(out.contains("[done]") && out.contains("restarted"), "{out}");
    // nobody unlocked the vault of this sandbox: the text must not claim a restored key
    assert!(out.contains("restarted, the vault is locked"), "{out}");
    assert!(!out.contains("restored"), "{out}");
    assert_eq!(sha(&exe), sha(&newer), "the installed file is the new one");
    wait("the daemon restarts", 20, || {
        sb.daemon_pid().is_some_and(|p| p != pid) && sb.daemon_up(&exe)
    });
    assert_eq!(autostart_value(&sb), run_before, "autostart is kept");
    assert_eq!(sb.calls().len(), adds, "the agents are untouched");
    assert_eq!(
        sb.claude_json()["mcpServers"]["vaultwarden-mcp-broker"]["command"],
        exe.to_string_lossy().as_ref()
    );

    // the same file again: nothing to do
    let o = sb.run(
        &exe,
        &[
            "update",
            "--from",
            newer.to_str().unwrap(),
            "--sha256",
            &sha_hex(&newer),
        ],
    );
    assert!(o.status.success());
    assert!(!text(&o).contains("[done]"), "{}", text(&o));

    // not a broker: refused, the installed file stays
    let junk = sb.root.join("junk.exe");
    std::fs::write(&junk, b"not a program").unwrap();
    let o = sb.run(
        &exe,
        &[
            "update",
            "--from",
            junk.to_str().unwrap(),
            "--sha256",
            &sha_hex(&junk),
        ],
    );
    assert!(!o.status.success());
    assert!(text(&o).contains("[ERROR]"), "{}", text(&o));
    assert_eq!(sha(&exe), sha(&newer));
}

/// The daemon was started by a process that is still alive and keeps the handle of it (a launcher, a shell tool,
/// a monitor). On Windows a process that has ended stays in the system, with its id and its image name, until
/// the last handle to it is closed: the update must take the exit of the daemon for the stop, not the loss of
/// its image name (found on a real machine: "the broker did not stop", rolled back).
#[test]
fn update_stops_a_daemon_whose_starter_still_holds_its_handle() {
    let sb = Sb::new(&["claude"]);
    let o = sb.run(&broker(), &["setup", "--no-open"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    kill_pid(sb.daemon_pid().unwrap());
    wait("the daemon of the setup ends", 20, || !sb.daemon_up(&exe));
    // a daemon started here; `held` keeps the handle of its process open through the whole update
    let mut held = {
        let _g = SPAWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        sb.cmd(&exe)
            .arg("daemon")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };
    let pid = held.id();
    wait("the daemon started here answers", 20, || {
        sb.daemon_pid() == Some(pid) && sb.daemon_up(&exe)
    });

    let newer = sb.root.join("new-vaultwarden-mcp-broker.exe");
    let mut bytes = std::fs::read(&exe).unwrap();
    bytes.extend_from_slice(b"new build held-handle");
    std::fs::write(&newer, &bytes).unwrap();
    let o = sb.run(
        &exe,
        &[
            "update",
            "--from",
            newer.to_str().unwrap(),
            "--sha256",
            &sha_hex(&newer),
        ],
    );
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    assert!(out.contains("[done]") && out.contains("restarted"), "{out}");
    assert!(!out.contains("did not stop"), "{out}");
    assert_eq!(sha(&exe), sha(&newer), "the installed file is the new one");
    wait("the daemon restarts", 20, || {
        sb.daemon_pid().is_some_and(|p| p != pid) && sb.daemon_up(&exe)
    });
    let _ = held.wait();
}

fn setup_with_wrap(sb: &Sb) -> PathBuf {
    let o = sb.run(&broker(), &["setup", "--no-open"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    let mut j = sb.claude_json();
    j["mcpServers"]["playwright"] =
        json!({"type":"stdio","command":"npx","args":["@playwright/mcp@latest"],"env":{}});
    std::fs::write(
        sb.home.join(".claude.json"),
        serde_json::to_vec(&j).unwrap(),
    )
    .unwrap();
    let o = sb.run(&exe, &["agents", "wrap", "claude-code:playwright"]);
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(
        sb.claude_json()["mcpServers"]["playwright"]["args"][0],
        "wrap"
    );
    exe
}

#[cfg(windows)]
#[test]
fn the_shortcut_opens_the_window_and_starts_the_daemon() {
    let sb = Sb::new(&[]);
    let o = sb.run(&broker(), &["setup", "--no-open", "--no-agents"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    // what the "Start" menu runs: the target and the arguments of the shortcut, read back through IShellLink
    let spec = installer::shortcut::read(&sb.shortcut()).expect("the shortcut is readable");
    assert!(
        daemon::sys::same_path(&spec.target, &exe),
        "{:?}",
        spec.target
    );
    assert!(spec.arguments.starts_with("open"), "{}", spec.arguments);

    // no daemon: the shortcut must start it
    let pid = sb.daemon_pid().unwrap();
    let _ = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .output();
    wait("the daemon is gone", 15, || !sb.daemon_up(&exe));

    let o = {
        use std::os::windows::process::CommandExt;
        let _g = SPAWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut c = sb.cmd(&spec.target);
        c.current_dir(&spec.working_dir)
            .raw_arg(&spec.arguments)
            .output()
            .unwrap()
    };
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    assert!(out.contains("The broker window is open"), "{out}");
    assert!(
        !out.contains("#token=") && !out.contains("http://127.0.0.1"),
        "no address with a token may be printed: {out}"
    );
    assert!(sb.daemon_up(&exe), "the shortcut started the daemon");
}

#[test]
fn uninstall_removes_everything_but_the_data() {
    let sb = Sb::new(&["claude", "codex"]);
    let exe = setup_with_wrap(&sb);
    let o = sb.run(&exe, &["uninstall"]);
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    assert!(
        out.contains("Data and key") && out.contains("kept in"),
        "{out}"
    );
    // agents: the broker's entry is gone and the wrapped server is back to what it was
    let j = sb.claude_json();
    assert!(j["mcpServers"].get("vaultwarden-mcp-broker").is_none());
    assert_eq!(j["mcpServers"]["playwright"]["command"], "npx");
    assert_eq!(
        j["mcpServers"]["playwright"]["args"],
        json!(["@playwright/mcp@latest"])
    );
    let codex: toml::Table = std::fs::read_to_string(sb.home.join(".codex").join("config.toml"))
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        !codex["mcp_servers"]
            .as_table()
            .unwrap()
            .contains_key("vaultwarden-mcp-broker")
    );
    // registry
    assert!(autostart_value(&sb).is_none());
    #[cfg(windows)]
    assert!(registry::get_uninstall(&registry_cfg(&sb)).is_none());
    // the shortcut
    #[cfg(not(target_os = "macos"))]
    {
        assert!(out.contains(&format!("{SHORTCUT_TITLE}: removed")), "{out}");
        assert!(!sb.shortcut().exists());
    }
    // the daemon is gone
    assert!(!sb.run(&broker(), &["status"]).status.success());
    // the files go after this program ends
    wait("the program directory is removed", 25, || {
        !sb.install.exists()
    });
    // the data stays
    assert!(sb.data.exists());
    assert!(sb.data.join("daemon.log").exists());
    // a repeated removal is not an error
    let o = sb.run(&broker(), &["uninstall"]);
    assert!(o.status.success(), "{}", text(&o));
}

#[test]
fn uninstall_purge_removes_the_data_and_the_stored_key() {
    let sb = Sb::new(&["claude"]);
    let exe = setup_with_wrap(&sb);
    std::fs::write(sb.data.join("session.bin"), b"stored key").unwrap();
    std::fs::write(sb.data.join("settings.json"), b"{}").unwrap();
    let o = sb.run(&exe, &["uninstall", "--purge"]);
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    assert!(!sb.data.exists(), "data and key are gone: {out}");
    assert_eq!(
        sb.claude_json()["mcpServers"]["playwright"]["command"],
        "npx"
    );
    wait("the program directory is removed", 25, || {
        !sb.install.exists()
    });
}

// ---------- update verification: an update file is checked before anything starts it ----------

/// A "new version" that proves whether it was started: the fake CLI logs every call under the root of the folder
/// it runs in (`<data>\update-<pid>\vaultwarden-mcp-broker.exe` for the staged copy: `<data>\calls.log`).
fn marker_program(sb: &Sb) -> PathBuf {
    let p = sb.root.join(format!("marker-vaultwarden-mcp-broker{EXE}"));
    std::fs::copy(fakecli(), &p).unwrap();
    p
}

fn started(sb: &Sb) -> bool {
    [sb.data.join("calls.log"), sb.root.join("calls.log")]
        .iter()
        .any(|p| std::fs::read_to_string(p).is_ok_and(|t| t.contains("\"version\"")))
}

#[test]
fn update_verification_update_without_a_hash_does_not_start_the_file() {
    let sb = Sb::new(&["claude"]);
    let o = sb.run(&broker(), &["setup", "--no-open"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    let before = sha(&exe);
    let marker = marker_program(&sb);
    let o = sb.run(&exe, &["update", "--from", marker.to_str().unwrap()]);
    let out = text(&o);
    assert!(!o.status.success(), "{out}");
    assert!(
        out.contains("--sha256") && out.contains("--manifest"),
        "what to pass is said: {out}"
    );
    assert!(!started(&sb), "the file was started without a check");
    assert_eq!(sha(&exe), before, "the installed program stays");
    // --dry-run does not start it either
    let o = sb.run(
        &exe,
        &["update", "--from", marker.to_str().unwrap(), "--dry-run"],
    );
    assert!(!o.status.success());
    assert!(!started(&sb));
}

#[test]
fn update_verification_update_with_a_wrong_hash_does_not_start_the_file() {
    let sb = Sb::new(&["claude"]);
    let o = sb.run(&broker(), &["setup", "--no-open"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    let before = sha(&exe);
    let marker = marker_program(&sb);
    for wrong in ["00".repeat(32), "xyz".to_string()] {
        let o = sb.run(
            &exe,
            &[
                "update",
                "--from",
                marker.to_str().unwrap(),
                "--sha256",
                &wrong,
            ],
        );
        let out = text(&o);
        assert!(!o.status.success(), "{out}");
        assert!(out.contains("[ERROR]"), "{out}");
        assert!(
            !started(&sb),
            "the file was started although its hash is wrong"
        );
    }
    assert_eq!(sha(&exe), before);
    // the right hash lets the check go on: now the file is started (to ask for its version) and refused as not
    // being a broker, which shows that the start comes after the hash
    let o = sb.run(
        &exe,
        &[
            "update",
            "--from",
            marker.to_str().unwrap(),
            "--sha256",
            &sha_hex(&marker),
        ],
    );
    assert!(!o.status.success());
    assert!(started(&sb), "a verified file is asked for its version");
    assert_eq!(
        sha(&exe),
        before,
        "a file that is not a broker is not installed"
    );
}

#[test]
fn update_verification_a_signed_manifest_replaces_the_typed_hash() {
    use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
    let sb = Sb::new(&["claude"]);
    let o = sb.run(&broker(), &["setup", "--no-open"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    let newer = sb.root.join("new-vaultwarden-mcp-broker.exe");
    let mut bytes = std::fs::read(&exe).unwrap();
    // the file must report the version that the signed manifest promises
    bytes.extend_from_slice(
        b"
VWTEST version=9.9.9
",
    );
    std::fs::write(&newer, &bytes).unwrap();
    let kp = Ed25519KeyPair::from_seed_unchecked(&[5u8; 32]).unwrap();
    let pubkey: String = kp
        .public_key()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let (os, arch) = installer::release::platform();
    let day = |d: i64| {
        daemon::clock::rfc3339(
            std::time::SystemTime::now()
                + Duration::from_secs(86_400) * u32::try_from(d.max(0)).unwrap(),
        )
    };
    let manifest = json!({
        "schema": 1,
        "version": "9.9.9",
        "released_at": daemon::clock::rfc3339(std::time::SystemTime::now() - Duration::from_secs(3600)),
        "expires_at": day(90),
        "assets": [{
            "os": os,
            "arch": arch,
            "name": "vaultwarden-mcp-broker-test.bin",
            "url": "https://example.com/vaultwarden-mcp-broker-test.bin",
            "sha256": sha_hex(&newer),
            "size": std::fs::metadata(&newer).unwrap().len(),
        }],
    })
    .to_string();
    let mpath = sb.root.join("manifest.json");
    std::fs::write(&mpath, &manifest).unwrap();
    std::fs::write(
        sb.root.join("manifest.json.sig"),
        kp.sign(manifest.as_bytes()).as_ref(),
    )
    .unwrap();
    let run = |envs: &[(&str, &str)], manifest: &Path| {
        let _g = SPAWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut c = sb.cmd(&exe);
        for (k, v) in envs {
            c.env(k, v);
        }
        c.args([
            "update",
            "--from",
            newer.to_str().unwrap(),
            "--manifest",
            manifest.to_str().unwrap(),
            "--dry-run",
        ])
        .output()
        .unwrap()
    };
    // this build holds only the release key: a signature made with the test's own key does not verify
    let o = run(&[], &mpath);
    assert!(!o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("release key"), "{}", text(&o));
    // a development build can trust a key of the test's own
    let o = run(&[("VW_MCP_BROKER_RELEASE_PUBKEY", &pubkey)], &mpath);
    assert!(o.status.success(), "{}", text(&o));
    // the manifest changed after it was signed
    let forged = sb.root.join("forged.json");
    std::fs::write(&forged, manifest.replace("9.9.9", "9.9.8")).unwrap();
    std::fs::copy(
        sb.root.join("manifest.json.sig"),
        sb.root.join("forged.json.sig"),
    )
    .unwrap();
    let o = run(&[("VW_MCP_BROKER_RELEASE_PUBKEY", &pubkey)], &forged);
    assert!(!o.status.success(), "{}", text(&o));
    // a file other than the one in the manifest
    std::fs::write(&newer, b"another file").unwrap();
    let o = run(&[("VW_MCP_BROKER_RELEASE_PUBKEY", &pubkey)], &mpath);
    assert!(!o.status.success());
    assert!(text(&o).contains("does not match"), "{}", text(&o));
}

// ---------- window access: `open` for an agent ----------

#[cfg(windows)]
#[test]
fn window_access_open_is_refused_for_a_caller_that_has_an_agent_among_its_parents() {
    use std::os::windows::process::CommandExt;
    let sb = Sb::new(&["claude"]);
    sb.make_strict();
    let o = sb.run(&broker(), &["setup", "--no-open"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    // a "Claude Code": a copy of the command interpreter under the name claude.exe starts `vaultwarden-mcp-broker open`
    let claude = sb.root.join("agent").join("claude.exe");
    std::fs::create_dir_all(claude.parent().unwrap()).unwrap();
    std::fs::copy(r"C:\Windows\System32\cmd.exe", &claude).unwrap();
    let _g = SPAWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for extra in ["", " --no-browser"] {
        let mut cc = Command::new(&claude);
        // the rule is the daemon's: this run does not skip it (the daemon of the test lives without the switch)
        cc.env("VW_MCP_BROKER_INSTALL_DIR", &sb.install)
            .env("VW_MCP_BROKER_DATA_DIR", &sb.data)
            .env("VW_MCP_BROKER_HOME", &sb.home)
            .env("VW_MCP_BROKER_CLI_PATH", &sb.bin)
            .env("VW_MCP_BROKER_REGISTRY_ROOT", &sb.reg_root)
            .env("VW_MCP_BROKER_START_MENU_DIR", sb.start_menu())
            .env("VW_MCP_BROKER_NO_BROWSER", "1")
            .env("VW_MCP_BROKER_SESSION", "screen")
            .env("VW_MCP_BROKER_KEY_STORE", "file")
            .env("VW_MCP_BROKER_LANG", "en")
            .env("VW_MCP_BROKER_POLICY", sb.strict_policy())
            .raw_arg(format!("/D /C \"\"{}\" open{extra}\"", exe.display()))
            .stdin(Stdio::null());
        // an already running daemon (started by `setup` with the switch) would skip the rule: stop it first
        if let Some(pid) = sb.daemon_pid() {
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/F"])
                .output();
            std::thread::sleep(Duration::from_millis(500));
        }
        let o = cc.output().unwrap();
        let out = text(&o);
        assert!(!o.status.success(), "{out}");
        assert!(
            out.contains(&daemon::proto::window_forbidden_text()),
            "{out}"
        );
        assert!(
            !out.contains("#token="),
            "no address with a token may be printed: {out}"
        );
        assert!(!out.contains("http://127.0.0.1"), "{out}");
    }
}

#[cfg(unix)]
#[test]
fn window_access_open_is_refused_for_a_caller_that_has_an_agent_among_its_parents() {
    let sb = Sb::new(&["claude"]);
    sb.make_strict();
    let o = sb.run(&broker(), &["setup", "--no-open"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    let _g = SPAWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for extra in [None, Some("--no-browser")] {
        // a "Claude Code": the fake CLI under the name `claude` starts `vaultwarden-mcp-broker open` as its child
        let mut cc = sb.cmd(&sb.bin.join("claude"));
        // the rule is the daemon's: this run does not skip it (the daemon of the test lives without the switch)
        cc.env_remove("VW_MCP_BROKER_SKIP_AGENT_CHECK")
            .arg("run")
            .arg(&exe)
            .arg("open");
        if let Some(e) = extra {
            cc.arg(e);
        }
        // an already running daemon (started by `setup` with the switch) would skip the rule: stop it first
        if let Some(pid) = sb.daemon_pid() {
            kill_pid(pid);
            std::thread::sleep(Duration::from_millis(500));
        }
        let o = cc.output().unwrap();
        let out = text(&o);
        assert!(!o.status.success(), "{out}");
        assert!(
            out.contains(&daemon::proto::window_forbidden_text()),
            "{out}"
        );
        assert!(
            !out.contains("#token="),
            "no address with a token may be printed: {out}"
        );
        assert!(!out.contains("http://127.0.0.1"), "{out}");
    }
}

// ---------- the automatic update ----------
//
// A release server on the loopback (a thread with a socket): it serves `latest.json`, `latest.json.sig` (behind a
// redirect, as GitHub does) and the program file. The program under test is a development build that trusts the
// test's own key (`VW_MCP_BROKER_RELEASE_PUBKEY`) and takes the address from `VW_MCP_BROKER_UPDATE_URL`. A "new
// version" is the program itself with a tail that makes it report another version (`installer::config::dev_tail`).

use std::collections::HashMap;
use std::io::Read;
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};

struct Server {
    port: u16,
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    hits: Arc<Mutex<Vec<String>>>,
}

fn serve() -> Server {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let files: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::default();
    let hits: Arc<Mutex<Vec<String>>> = Arc::default();
    let (f, h) = (Arc::clone(&files), Arc::clone(&hits));
    std::thread::spawn(move || {
        for conn in l.incoming() {
            let Ok(mut s) = conn else { continue };
            let (f, h) = (Arc::clone(&f), Arc::clone(&h));
            std::thread::spawn(move || {
                let mut req = Vec::new();
                let mut b = [0u8; 1];
                while !req.ends_with(b"\r\n\r\n") {
                    match s.read(&mut b) {
                        Ok(1) => req.push(b[0]),
                        _ => return,
                    }
                }
                let text = String::from_utf8_lossy(&req).into_owned();
                let path = text
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/")
                    .to_string();
                h.lock().unwrap().push(path.clone());
                let resp = if let Some(rest) = path.strip_prefix("/latest/download/") {
                    // what GitHub does for `releases/latest/download/<file>`
                    format!(
                        "HTTP/1.1 302 Found\r\nLocation: /rel/{rest}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                    .into_bytes()
                } else if let Some(body) = f.lock().unwrap().get(&path) {
                    let mut r = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                    .into_bytes();
                    r.extend_from_slice(body);
                    r
                } else {
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        .to_vec()
                };
                let _ = std::io::Write::write_all(&mut s, &resp);
            });
        }
    });
    Server { port, files, hits }
}

impl Server {
    fn url(&self) -> String {
        format!("http://127.0.0.1:{}/latest/download/latest.json", self.port)
    }

    fn put(&self, path: &str, bytes: Vec<u8>) {
        self.files.lock().unwrap().insert(path.to_string(), bytes);
    }

    fn hit(&self, part: &str) -> bool {
        self.hits.lock().unwrap().iter().any(|p| p.contains(part))
    }
}

/// What a test publishes.
struct Pub {
    version: String,
    file: Vec<u8>,
    released_ago: u64,
    expires_in: i64,
    min_version: Option<String>,
    os: String,
    /// What the manifest says about the file, when it must differ from the truth.
    sha256: Option<String>,
    size: Option<u64>,
}

impl Pub {
    fn new(version: &str, file: Vec<u8>) -> Pub {
        Pub {
            version: version.into(),
            file,
            released_ago: 3600,
            expires_in: 90 * 86_400,
            min_version: None,
            os: std::env::consts::OS.into(),
            sha256: None,
            size: None,
        }
    }
}

struct Keys {
    kp: Ed25519KeyPair,
    hex: String,
}

fn keys(seed: u8) -> Keys {
    let kp = Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
    let hex = kp
        .public_key()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Keys { kp, hex }
}

/// Publishes a release: the file, the manifest and its signature. Returns the manifest bytes.
fn publish(srv: &Server, k: &Keys, p: &Pub) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let now = SystemTime::now();
    let at = |secs: i64| {
        let base = now
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        daemon::clock::rfc3339(daemon::clock::from_unix_secs(
            u64::try_from(i64::try_from(base).unwrap() + secs).unwrap(),
        ))
    };
    let name = format!("vaultwarden-mcp-broker-test-{}.bin", p.version);
    let sha = p.sha256.clone().unwrap_or_else(|| {
        Sha256::digest(&p.file)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    });
    let mut doc = json!({
        "schema": 1,
        "version": p.version,
        "released_at": at(-i64::try_from(p.released_ago).unwrap()),
        "expires_at": at(p.expires_in),
        "notes": "Fixes for the test",
        "assets": [{
            "os": p.os,
            "arch": std::env::consts::ARCH,
            "name": name,
            "url": format!("http://127.0.0.1:{}/files/{name}", srv.port),
            "sha256": sha,
            "size": p.size.unwrap_or(p.file.len() as u64),
        }],
    });
    if let Some(m) = &p.min_version {
        doc["min_version"] = json!(m);
    }
    let bytes = serde_json::to_vec_pretty(&doc).unwrap();
    srv.put("/rel/latest.json", bytes.clone());
    srv.put("/rel/latest.json.sig", k.kp.sign(&bytes).as_ref().to_vec());
    srv.put(&format!("/files/{name}"), p.file.clone());
    bytes
}

/// A copy of the program with a tail: another version, or a daemon that does not start.
fn with_tail(exe: &Path, tail: &str) -> Vec<u8> {
    let mut b = std::fs::read(exe).unwrap();
    b.extend_from_slice(format!("\nVWTEST {tail}\n").as_bytes());
    b
}

impl Sb {
    /// A command of the sandbox with the release server and the test key.
    fn run_up(&self, exe: &Path, srv: &Server, k: &Keys, args: &[&str]) -> Output {
        let _g = SPAWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.cmd_up(exe, srv, k).args(args).output().unwrap()
    }

    fn cmd_up(&self, exe: &Path, srv: &Server, k: &Keys) -> Command {
        let mut c = self.cmd(exe);
        // The daemon of the sandbox is started by these commands and the default policy is the automatic update:
        // after its first look (90 seconds by default) it would download and install a valid manifest by itself,
        // in the middle of a test that is not about the automatic update. On a loaded machine a test lasts that
        // long. The daemon looks once a day here; the tests of the automatic update set their own tick later.
        c.env("VW_MCP_BROKER_UPDATE_TICK_MS", "86400000")
            .env("VW_MCP_BROKER_UPDATE_URL", srv.url())
            .env("VW_MCP_BROKER_RELEASE_PUBKEY", &k.hex);
        c
    }

    fn update_state(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.data.join("update.json")).unwrap_or_default())
            .unwrap_or(Value::Null)
    }

    /// `.old-*` and `.new-*` files next to the installed program.
    fn leftovers(&self) -> Vec<String> {
        std::fs::read_dir(&self.install)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".old-") || n.contains(".new-"))
            .collect()
    }

    fn version_of(&self, exe: &Path) -> String {
        let o = self.run(exe, &["version"]);
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }
}

#[test]
fn update_check_follows_the_redirect_verifies_and_reports() {
    let sb = Sb::new(&["claude"]);
    let srv = serve();
    let k = keys(11);
    let exe = broker();
    let current = installer::config::VERSION;

    // the same version: nothing to do
    publish(&srv, &k, &Pub::new(current, b"same".to_vec()));
    let o = sb.run_up(&exe, &srv, &k, &["update", "--check"]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("latest version"), "{}", text(&o));
    assert!(
        srv.hit("/rel/latest.json.sig"),
        "the signature is fetched next to the manifest"
    );

    // a newer one: exit code 10 and the notes
    publish(&srv, &k, &Pub::new("9.9.9", b"new".to_vec()));
    let o = sb.run_up(&exe, &srv, &k, &["update", "--check"]);
    assert_eq!(o.status.code(), Some(10), "{}", text(&o));
    assert!(text(&o).contains("9.9.9") && text(&o).contains("Fixes for the test"));
    let st = sb.update_state();
    assert_eq!(st["latest"], "9.9.9");
    let o = sb.run_up(&exe, &srv, &k, &["update", "--check", "--json"]);
    let v: Value = serde_json::from_str(text(&o).trim()).unwrap();
    assert_eq!(
        (v["available"].clone(), v["forced"].clone()),
        (json!(true), json!(false))
    );

    // below min_version: forced
    let mut p = Pub::new("9.9.9", b"new".to_vec());
    p.min_version = Some("9.0.0".into());
    publish(&srv, &k, &p);
    let o = sb.run_up(&exe, &srv, &k, &["update", "--check"]);
    assert!(text(&o).contains("mandatory"), "{}", text(&o));
}

#[test]
fn update_check_refuses_a_forged_expired_old_or_foreign_manifest() {
    let sb = Sb::new(&["claude"]);
    let srv = serve();
    let k = keys(11);
    let exe = broker();
    let check = |sb: &Sb| {
        let o = sb.run_up(&exe, &srv, &k, &["update", "--check"]);
        (o.status.success() || o.status.code() == Some(10), text(&o))
    };

    // signed by another key
    publish(&srv, &keys(12), &Pub::new("9.9.9", b"new".to_vec()));
    let (ok, t) = check(&sb);
    assert!(!ok && t.contains("signature"), "{t}");

    // changed after signing
    let m = publish(&srv, &k, &Pub::new("9.9.9", b"new".to_vec()));
    srv.put(
        "/rel/latest.json",
        String::from_utf8(m)
            .unwrap()
            .replace("9.9.9", "9.9.8")
            .into_bytes(),
    );
    let (ok, t) = check(&sb);
    assert!(!ok && t.contains("signature"), "{t}");

    // expired
    let mut p = Pub::new("9.9.9", b"new".to_vec());
    p.released_ago = 200 * 86_400;
    p.expires_in = -100 * 86_400;
    publish(&srv, &k, &p);
    let (ok, t) = check(&sb);
    assert!(!ok && t.contains("expired"), "{t}");

    // older than the installed version: a replayed manifest
    publish(&srv, &k, &Pub::new("0.0.1", b"old".to_vec()));
    let (ok, t) = check(&sb);
    assert!(!ok && t.contains("older"), "{t}");

    // no file for this system
    let mut p = Pub::new("9.9.9", b"new".to_vec());
    p.os = if cfg!(windows) { "linux" } else { "windows" }.into();
    publish(&srv, &k, &p);
    let (ok, t) = check(&sb);
    assert!(!ok && t.contains("no file"), "{t}");

    // the server has nothing
    srv.files.lock().unwrap().clear();
    let (ok, t) = check(&sb);
    assert!(!ok && t.contains("answered with an error (404)"), "{t}");
    // and the failure is what the window will show
    assert!(sb.update_state()["error"].is_string());
}

#[test]
fn update_installs_the_new_version_keeps_the_old_one_and_rolls_back() {
    let sb = Sb::new(&["claude"]);
    let srv = serve();
    let k = keys(11);
    let o = sb.run_up(&broker(), &srv, &k, &["setup", "--no-open"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    let old_sha = sha(&exe);
    let pid = sb.daemon_pid().unwrap();
    let new_bytes = with_tail(&exe, "version=9.9.9");
    publish(&srv, &k, &Pub::new("9.9.9", new_bytes.clone()));

    let o = sb.run_up(&exe, &srv, &k, &["update"]);
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    assert!(out.contains("update") && out.contains("→ 9.9.9"), "{out}");
    assert_eq!(
        std::fs::read(&exe).unwrap(),
        new_bytes,
        "the installed file is the downloaded one"
    );
    assert_eq!(sb.version_of(&exe), "9.9.9");
    wait("the daemon restarts", 20, || {
        sb.daemon_pid().is_some_and(|p| p != pid) && sb.daemon_up(&exe)
    });
    // Windows cannot delete the running file that the update command itself was started from: a helper does it
    // a few seconds later
    wait("the replaced file is removed", 30, || {
        sb.leftovers().is_empty()
    });
    assert!(!sb.data.join("update-download").exists());
    let st = sb.update_state();
    assert_eq!(st["last_apply"]["outcome"], "applied", "{st}");
    assert_eq!(st["last_apply"]["to"], "9.9.9");
    assert_eq!(st["previous"]["version"], installer::config::VERSION);
    assert!(
        sb.data
            .join("previous")
            .join(format!("vaultwarden-mcp-broker{EXE}"))
            .is_file()
    );

    // the same version again: nothing to do
    let o = sb.run_up(&exe, &srv, &k, &["update"]);
    assert!(
        o.status.success() && text(&o).contains("nothing to update"),
        "{}",
        text(&o)
    );

    // back to the version that was replaced
    let pid = sb.daemon_pid().unwrap();
    let o = sb.run_up(&exe, &srv, &k, &["rollback"]);
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(sha(&exe), old_sha);
    assert_eq!(sb.version_of(&exe), installer::config::VERSION);
    wait("the daemon restarts", 20, || {
        sb.daemon_pid().is_some_and(|p| p != pid) && sb.daemon_up(&exe)
    });
    // the automatic update leaves the version that was rolled back from alone
    assert_eq!(sb.update_state()["skip_version"], "9.9.9");
}

#[test]
fn a_new_version_that_does_not_start_is_replaced_by_the_old_one() {
    let sb = Sb::new(&["claude"]);
    let srv = serve();
    let k = keys(11);
    let o = sb.run_up(&broker(), &srv, &k, &["setup", "--no-open"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    let old_sha = sha(&exe);
    publish(
        &srv,
        &k,
        &Pub::new("9.9.9", with_tail(&exe, "version=9.9.9 daemon=fail")),
    );
    let o = sb.run_up(&exe, &srv, &k, &["update"]);
    let out = text(&o);
    assert!(!o.status.success(), "{out}");
    assert!(
        out.contains("Rolling back to the previous version: the previous file was restored"),
        "{out}"
    );
    assert_eq!(sha(&exe), old_sha, "the old program is back");
    assert!(sb.daemon_up(&exe), "and it runs");
    let st = sb.update_state();
    assert_eq!(st["last_apply"]["outcome"], "rolled_back", "{st}");
    assert_eq!(st["last_apply"]["to"], "9.9.9");
    assert!(sb.leftovers().is_empty(), "{:?}", sb.leftovers());
}

#[test]
fn a_file_that_differs_from_the_manifest_is_not_installed() {
    let sb = Sb::new(&["claude"]);
    let srv = serve();
    let k = keys(11);
    let o = sb.run_up(&broker(), &srv, &k, &["setup", "--no-open"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    let old_sha = sha(&exe);
    let new_bytes = with_tail(&exe, "version=9.9.9");

    // the hash in the manifest is not the hash of the file
    let mut p = Pub::new("9.9.9", new_bytes.clone());
    p.sha256 = Some("00".repeat(32));
    publish(&srv, &k, &p);
    let o = sb.run_up(&exe, &srv, &k, &["update"]);
    assert!(
        !o.status.success() && text(&o).contains("The file hash does not match"),
        "{}",
        text(&o)
    );
    // another size
    let mut p = Pub::new("9.9.9", new_bytes.clone());
    p.size = Some(new_bytes.len() as u64 + 5);
    publish(&srv, &k, &p);
    let o = sb.run_up(&exe, &srv, &k, &["update"]);
    assert!(
        !o.status.success() && text(&o).contains("The file size"),
        "{}",
        text(&o)
    );
    // more bytes than the manifest allows
    let mut p = Pub::new("9.9.9", new_bytes.clone());
    p.size = Some(new_bytes.len() as u64 - 5);
    publish(&srv, &k, &p);
    let o = sb.run_up(&exe, &srv, &k, &["update"]);
    assert!(
        !o.status.success() && text(&o).contains("larger than expected"),
        "{}",
        text(&o)
    );

    assert_eq!(sha(&exe), old_sha, "nothing was installed");
    assert!(
        !sb.data.join("update-download").exists(),
        "a refused download is removed"
    );
    assert!(sb.leftovers().is_empty());
    assert!(sb.daemon_up(&exe));
    // a dry run downloads nothing
    publish(&srv, &k, &Pub::new("9.9.9", new_bytes));
    srv.hits.lock().unwrap().clear();
    let o = sb.run_up(&exe, &srv, &k, &["update", "--dry-run"]);
    assert!(
        o.status.success() && text(&o).contains("[plan]"),
        "{}",
        text(&o)
    );
    assert!(!srv.hit("/files/"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_window_checks_and_installs_through_the_helper() {
    let sb = Sb::new(&["claude"]);
    let srv = serve();
    let k = keys(11);
    let o = sb.run_up(&broker(), &srv, &k, &["setup", "--no-open"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    let pid = sb.daemon_pid().unwrap();
    let new_bytes = with_tail(&exe, "version=9.9.9");
    publish(&srv, &k, &Pub::new("9.9.9", new_bytes.clone()));

    // the window is opened with the same environment: the daemon was started with the address
    let w = {
        let _g = SPAWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let o = sb
            .cmd_up(&exe, &srv, &k)
            .args(["open", "--no-browser"])
            .output()
            .unwrap();
        drop(_g);
        assert!(o.status.success(), "{}", text(&o));
        let url = String::from_utf8_lossy(&o.stdout).trim().to_string();
        let (base, frag) = url.split_once("/#").unwrap();
        let token = frag
            .split('&')
            .find_map(|p| p.strip_prefix("token="))
            .unwrap();
        let http = reqwest::Client::new();
        let r = http
            .post(format!("{base}/api/session"))
            .header("origin", base)
            .json(&json!({"token": token}))
            .send()
            .await
            .unwrap();
        Win {
            http,
            base: base.to_string(),
            cookie: r.json::<Value>().await.unwrap()["session"]
                .as_str()
                .unwrap()
                .to_string(),
        }
    };
    let (_, st) = w.req("GET", "/api/status", None).await;
    assert_eq!(st["capabilities"]["updates"], true, "{st}");
    // the check runs in a job: the request answers at once and the window asks for the result
    let (code, v) = w.req("POST", "/api/update/check", Some(json!({}))).await;
    assert_eq!(code, 202, "{v}");
    let mut v = v;
    for _ in 0..300 {
        let (code, now) = w.req("GET", "/api/update", None).await;
        assert_eq!(code, 200, "{now}");
        v = now;
        if v["job"]["phase"] != "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(v["job"]["phase"], "done", "{v}");
    assert_eq!(
        (v["state"].clone(), v["latest"].clone()),
        (json!("available"), json!("9.9.9"))
    );
    assert_eq!(v["policy"], "notify", "the default is to tell");
    let (code, v) = w.req("POST", "/api/update/apply", Some(json!({}))).await;
    assert_eq!(code, 202, "{v}");
    assert_eq!(v["result"], "started");

    // the helper waits a few seconds, replaces the program and starts the new daemon
    wait("the program is replaced", 60, || {
        std::fs::read(&exe).is_ok_and(|b| b == new_bytes)
    });
    wait("the new daemon answers", 30, || {
        sb.daemon_pid().is_some_and(|p| p != pid) && sb.daemon_up(&exe)
    });
    wait("the result is recorded", 20, || {
        sb.update_state()["last_apply"]["outcome"] == "applied"
    });
    assert!(
        sb.update_state()["last_apply"]["detail"]
            .as_str()
            .unwrap()
            .contains("automatically")
    );
    wait("the replaced file is removed", 30, || {
        sb.leftovers().is_empty()
    });
}

#[test]
fn the_automatic_policy_is_an_explicit_choice_and_then_installs_without_being_asked() {
    let sb = Sb::new(&["claude"]);
    let srv = serve();
    let k = keys(11);
    let exe0 = broker();
    // the daemon looks at once and often (a development build only)
    let o = {
        let _g = SPAWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // the new version is published before the daemon starts, but the program that starts it is the old one
        let new_bytes = with_tail(&exe0, "version=9.9.9");
        publish(&srv, &k, &Pub::new("9.9.9", new_bytes));
        // `auto` is an explicit choice and a weakening: a person at a terminal reads the risk and says yes (the pipe
        // stands for the terminal in a development build), and the system, here a fake that answers yes, is asked
        let mut child = sb
            .cmd_up(&exe0, &srv, &k)
            .env("VW_MCP_BROKER_UPDATE_TICK_MS", "300")
            .env("VW_MCP_BROKER_ASSUME_TTY", "1")
            .env("VW_MCP_BROKER_VERIFIER", "approve")
            .env("VW_MCP_BROKER_SESSION", "screen")
            .args(["setup", "--no-open", "--update-policy", "auto"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        {
            use std::io::Write;
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(b"y\n").unwrap();
        }
        child.wait_with_output().unwrap()
    };
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    wait("the daemon installed the update by itself", 90, || {
        sb.update_state()["last_apply"]["outcome"] == "applied"
    });
    assert_eq!(sb.version_of(&exe), "9.9.9");
    wait("the new daemon answers", 30, || sb.daemon_up(&exe));
    assert!(
        sb.update_state()["last_apply"]["detail"]
            .as_str()
            .unwrap()
            .contains("automatically")
    );
}

#[test]
fn an_update_that_cannot_tell_whether_requests_wait_needs_the_users_word() {
    let sb = Sb::new(&["claude"]);
    let srv = serve();
    let k = keys(11);
    let o = sb.run_up(&broker(), &srv, &k, &["setup", "--no-open"]);
    assert!(o.status.success(), "{}", text(&o));
    let exe = sb.installed();
    let old_sha = sha(&exe);
    let new_bytes = with_tail(&exe, "version=9.9.9");
    publish(&srv, &k, &Pub::new("9.9.9", new_bytes.clone()));
    // this program is not the image of the running daemon, so the daemon refuses to say anything about its state
    let o = sb.run_up(&broker(), &srv, &k, &["update"]);
    assert!(!o.status.success(), "{}", text(&o));
    assert!(
        text(&o).contains("Broker restart postponed") && text(&o).contains("--yes"),
        "{}",
        text(&o)
    );
    assert_eq!(sha(&exe), old_sha, "nothing was replaced");
    assert!(sb.daemon_up(&exe));
    // the user agrees
    let o = sb.run_up(&broker(), &srv, &k, &["update", "--yes"]);
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(std::fs::read(&exe).unwrap(), new_bytes);
}

// ---------- a machine without a screen, driven through the command line only ----------

/// Runs a command with the sandbox's session and the policy that lets the fake vault's weak key derivation pass: a
/// machine without a screen (`VW_MCP_BROKER_SESSION=headless`), no terminal, standard input closed.
fn headless_cmd(sb: &Sb, exe: &Path, policy: &Path) -> Command {
    let mut c = sb.cmd(exe);
    c.env("VW_MCP_BROKER_SESSION", "headless")
        .env("VW_MCP_BROKER_POLICY", policy)
        .env("VW_MCP_BROKER_UPDATE_TICK_MS", "86400000");
    c
}

/// A process that an agent running as a service would start: its own process group (Windows: detached and a group of
/// its own), no terminal, output in a file.
fn detached(mut c: Command, out: &Path) -> Output {
    let _g = SPAWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let file = std::fs::File::create(out).unwrap();
    c.stdin(Stdio::null())
        .stdout(file.try_clone().unwrap())
        .stderr(file);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        c.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    let status = c.status().unwrap();
    Output {
        status,
        stdout: std::fs::read(out).unwrap_or_default(),
        stderr: Vec::new(),
    }
}

/// The same command started by an "agent": a program named `claude` that runs it as its child, so that the daemon sees
/// an agent among the parent processes of the caller (on Unix the fake agent CLI of the sandbox, on Windows a copy
/// of the command interpreter under that name).
fn as_agent(sb: &Sb, inner: &Command) -> Command {
    let program = inner.get_program().to_string_lossy().into_owned();
    let args: Vec<String> = inner
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    #[cfg(unix)]
    let mut c = {
        let mut c = Command::new(sb.bin.join("claude"));
        c.arg("run").arg(&program).args(&args);
        c
    };
    #[cfg(windows)]
    let mut c = {
        use std::os::windows::process::CommandExt;
        let claude = sb.root.join("agent").join("claude.exe");
        std::fs::create_dir_all(claude.parent().unwrap()).unwrap();
        if !claude.exists() {
            std::fs::copy(r"C:\Windows\System32\cmd.exe", &claude).unwrap();
        }
        let mut c = Command::new(&claude);
        c.raw_arg(format!("/D /C \"\"{program}\" {}\"", args.join(" ")));
        c
    };
    for (k, v) in inner.get_envs() {
        match v {
            Some(v) => c.env(k, v),
            None => c.env_remove(k),
        };
    }
    c
}

/// Everything the daemon journalled in the sandbox, as text.
fn audit_text(sb: &Sb) -> String {
    let mut all = String::new();
    if let Ok(rd) = std::fs::read_dir(sb.data.join("audit")) {
        for e in rd.flatten() {
            all.push_str(&std::fs::read_to_string(e.path()).unwrap_or_default());
        }
    }
    all
}

/// The machine of a server over SSH: no screen, no interactive session, nobody to answer a question. Everything goes
/// through the command line: unlock with the password on the standard input, the unattended mode with no end (by a
/// normal process and by one that an agent running as a service would start), a tool call that is allowed without a
/// question, the update check, the status. docs/headless.md.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_machine_without_a_screen_is_driven_through_the_command_line_alone() {
    use engine::testkit::{RpcClient, T_NOURI_PW, TestSrv, host_of};
    use vwclient::KdfParams;
    use vwclient::testkit::{Account, Fake, Item};

    const EMAIL: &str = "Fake.User@example.test";
    const MASTER: &str = "fake-master-pw-headless";

    let sb = Sb::new(&["claude"]);
    let exe = broker();
    let fake = Fake::start(Account::new(EMAIL, MASTER, KdfParams::pbkdf2(5000))).await;
    fake.add_item(&Item {
        name: "nouri".into(),
        pass: T_NOURI_PW.into(),
        ..Item::default()
    });
    let srv = TestSrv::new();
    let rel = serve();
    let k = keys(31);
    publish(
        &rel,
        &k,
        &Pub::new(installer::config::VERSION, b"same".to_vec()),
    );
    let policy = sb.root.join("policy.json");
    std::fs::write(&policy, r#"{"allow_weak_kdf": true}"#).unwrap();
    let cmd = |args: &[&str]| {
        let mut c = headless_cmd(&sb, &exe, &policy);
        c.env("VW_MCP_BROKER_UPDATE_URL", rel.url())
            .env("VW_MCP_BROKER_RELEASE_PUBKEY", &k.hex)
            .args(args);
        c
    };
    let run = |args: &[&str]| {
        let _g = SPAWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cmd(args).output().unwrap()
    };
    let get = |key: &str| {
        String::from_utf8_lossy(&run(&["settings", "get", key]).stdout)
            .trim()
            .to_string()
    };

    // 1. unlock: the password on the standard input, no terminal; the command starts the daemon
    let mut child = {
        let _g = SPAWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        cmd(&[
            "unlock",
            "--password-stdin",
            "--server",
            &fake.srv.url,
            "--email",
            EMAIL,
            "--days",
            "7",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
    };
    writeln!(child.stdin.take().unwrap(), "{MASTER}").unwrap();
    let o = child.wait_with_output().unwrap();
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("Unlocked until"), "{}", text(&o));
    assert!(!text(&o).contains(MASTER));

    // 2. the status of a machine without a screen
    let o = run(&["status"]);
    assert!(o.status.success(), "{}", text(&o));
    for want in ["Vault: unlocked", "Mode: no screen", "Confirmations: off"] {
        assert!(text(&o).contains(want), "{want}: {}", text(&o));
    }

    // 3. the unattended mode with no end: no terminal, no phrase, no screen, no question
    let o = run(&[
        "settings",
        "set",
        "approval_mode",
        "allow_all",
        "--for",
        "forever",
    ]);
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(get("approval_mode"), "allow_all");
    let st = text(&run(&["status"]));
    assert!(
        st.contains("Unattended mode is on") && st.contains("until you turn it off"),
        "{st}"
    );

    // 4. the same from a process that an agent running as a service would start: detached, no terminal
    let o = run(&["settings", "set", "approval_mode", "ask"]);
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(get("approval_mode"), "ask");
    let out = sb.root.join("detached.out");
    let o = detached(
        as_agent(
            &sb,
            &cmd(&[
                "settings",
                "set",
                "approval_mode",
                "allow_all",
                "--for",
                "forever",
            ]),
        ),
        &out,
    );
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(get("approval_mode"), "allow_all");
    // every other weakening works the same way
    for args in [
        ["settings", "set", "bind_host", "false"],
        ["settings", "set", "retention_days", "14"],
        ["settings", "set", "update_policy", "auto"],
        ["settings", "set", "bind_host", "true"],
        ["settings", "set", "update_policy", "notify"],
    ] {
        let o = detached(as_agent(&sb, &cmd(&args)), &out);
        assert!(o.status.success(), "{args:?}: {}", text(&o));
    }
    assert_eq!(get("retention_days"), "14");

    // 5. a tool call through the MCP client is allowed without a question
    let mut env: Vec<(String, String)> = cmd(&[])
        .get_envs()
        .filter_map(|(k, v)| Some((k.to_str()?.to_string(), v?.to_str()?.to_string())))
        .collect();
    env.push((
        "VW_MCP_BROKER_ALLOW_PRIVATE_HOSTS".into(),
        format!("{},{}", host_of(&srv.a_url), host_of(&srv.b_url)),
    ));
    let args: Vec<String> = ["mcp", "--client", "test-agent"].map(String::from).to_vec();
    let (answer, is_err) = {
        let c = RpcClient::start(&exe, &args, &env, false);
        c.initialize();
        tokio::task::block_in_place(|| {
            c.call_tool(
                "http_request",
                &json!({
                    "method": "POST",
                    "url": format!("{}/echo", srv.a_url),
                    "json": {"pw": "{{vw:nouri}}"}
                }),
            )
        })
    };
    assert!(!is_err && answer.contains(r#""status": 200"#), "{answer}");
    assert!(!answer.contains(T_NOURI_PW), "the value is in the answer");
    assert!(
        srv.log()
            .iter()
            .any(|l| String::from_utf8_lossy(&l.body).contains(T_NOURI_PW)),
        "the target did not receive the value"
    );
    let trail = audit_text(&sb);
    assert!(trail.contains(r#""decision":"allowed_auto""#), "{trail}");
    assert!(!trail.contains(T_NOURI_PW) && !trail.contains(MASTER));
    // the changes of the settings have their caller in the trail
    assert!(
        trail.contains(r#""tool":"verify""#) && trail.contains(r#""mode":"off""#),
        "{trail}"
    );
    assert!(trail.contains(r#""initiator":"cli""#), "{trail}");
    // the agent that changed the settings is named in the trail
    assert!(trail.contains(r#""agent":"claude-code""#), "{trail}");

    // 6. the update check works over SSH: exit 0 for the same version
    let o = run(&["update", "--check"]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("latest version"), "{}", text(&o));

    // 7. and the status at the end
    let o = run(&["status"]);
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("Vault: unlocked"), "{}", text(&o));
}
