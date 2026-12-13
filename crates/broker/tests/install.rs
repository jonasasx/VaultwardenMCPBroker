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
const SHORTCUT_TITLE: &str = "Ярлык в меню «Пуск»";
#[cfg(not(windows))]
#[cfg_attr(target_os = "macos", allow(dead_code))]
const SHORTCUT_TITLE: &str = "Ярлык в меню приложений";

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
            .env("VW_MCP_BROKER_KEY_STORE", "file")
            // the tests run under an agent themselves; the refusal for an agent has a test of its own
            .env("VW_MCP_BROKER_SKIP_AGENT_CHECK", "1")
            .env("VW_MCP_BROKER_POLICY", self.root.join("no-policy.json"))
            .stdin(Stdio::null());
        c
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
        o.status.success() && String::from_utf8_lossy(&o.stdout).contains("запущен")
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
    assert!(text(&o).contains("не найден"), "{}", text(&o));
    let o = sb.run(&exe, &["agents", "status"]);
    assert!(
        text(&o).contains("Agent Hub") && text(&o).contains("не установлен"),
        "{}",
        text(&o)
    );

    // present, no cache: a manual step, the entry for this installation, exit code 3
    std::fs::create_dir_all(&hub).unwrap();
    let o = sb.run(&exe, &["agents", "connect", "agent-hub"]);
    let out = text(&o);
    assert_eq!(o.status.code(), Some(3), "{out}");
    assert!(
        out.contains("нужен ручной шаг") && out.contains("mcp_add"),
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
        text(&o).contains("подключён (по кэшу реестра хаба)"),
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
    assert!(out.contains("[план]"), "{out}");
    assert!(
        out.contains("claude mcp add --scope user vaultwarden-mcp-broker --"),
        "{out}"
    );
    assert!(out.contains("Это план: ничего не изменено"), "{out}");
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
    assert!(out.contains("Qwen Code: не установлен"), "{out}");
    assert!(out.contains("Agent Hub"), "{out}");
    #[cfg(not(target_os = "macos"))]
    {
        assert!(out.contains(&format!("{SHORTCUT_TITLE}: создан")), "{out}");
        assert!(
            sb.shortcut().is_file(),
            "the shortcut is in the sandbox menu"
        );
    }
    let adds = sb.calls().len();
    assert_eq!(adds, 2);
    let pid = sb.daemon_pid().unwrap();

    // a second run changes nothing: no [готово], no CLI call, the same daemon
    let o = sb.run(&exe, &["setup", "--no-open"]);
    let out2 = text(&o);
    assert!(o.status.success(), "{out2}");
    assert!(!out2.contains("[готово]"), "{out2}");
    assert_eq!(sb.calls().len(), adds);
    assert_eq!(sb.daemon_pid(), Some(pid));

    // `agents status` reads the configuration only
    let o = sb.run(&exe, &["agents", "status"]);
    let st = text(&o);
    assert!(
        st.contains("Claude Code") && st.contains("подключён"),
        "{st}"
    );
    assert!(
        st.contains("Qwen Code") && st.contains("не установлен"),
        "{st}"
    );
    assert_eq!(sb.calls().len(), adds);

    // the window: agents list, disconnect, connect
    let w = Win::open(&sb, &exe).await;
    let (code, v) = w.req("GET", "/api/status", None).await;
    assert_eq!(code, 200);
    assert_eq!(v["capabilities"], json!({"clients": true, "wrap": true}));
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
            .contains("не найдена")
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
    assert!(
        out.contains("[готово]") && out.contains("перезапущен"),
        "{out}"
    );
    // nobody unlocked the vault of this sandbox: the text must not claim a restored key
    assert!(
        out.contains("перезапущен, хранилище заблокировано"),
        "{out}"
    );
    assert!(!out.contains("восстановлен"), "{out}");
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
    assert!(!text(&o).contains("[готово]"), "{}", text(&o));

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
    assert!(text(&o).contains("[ОШИБКА]"), "{}", text(&o));
    assert_eq!(sha(&exe), sha(&newer));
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
    assert!(out.contains("Окно брокера открыто"), "{out}");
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
        out.contains("Данные и ключ") && out.contains("сохранены"),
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
        assert!(out.contains(&format!("{SHORTCUT_TITLE}: удалён")), "{out}");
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
        assert!(out.contains("[ОШИБКА]"), "{out}");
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
    bytes.extend_from_slice(b"signed build");
    std::fs::write(&newer, &bytes).unwrap();
    let kp = Ed25519KeyPair::from_seed_unchecked(&[5u8; 32]).unwrap();
    let pubkey: String = kp
        .public_key()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let manifest = format!(
        r#"{{"version":"9.9.9","files":{{"{}":"{}"}}}}"#,
        installer::config::EXE_NAME,
        sha_hex(&newer)
    );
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
    assert!(text(&o).contains("ключом релизов"), "{}", text(&o));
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
    assert!(text(&o).contains("не совпал"), "{}", text(&o));
}

// ---------- window access: `open` for an agent ----------

#[cfg(windows)]
#[test]
fn window_access_open_is_refused_for_a_caller_that_has_an_agent_among_its_parents() {
    use std::os::windows::process::CommandExt;
    let sb = Sb::new(&["claude"]);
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
            .env("VW_MCP_BROKER_POLICY", sb.root.join("no-policy.json"))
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
            out.contains("Окно нужно открыть самому: меню «Пуск» → «Vaultwarden MCP Broker»"),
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
            out.contains("Окно нужно открыть самому: меню приложений"),
            "{out}"
        );
        assert!(
            !out.contains("#token="),
            "no address with a token may be printed: {out}"
        );
        assert!(!out.contains("http://127.0.0.1"), "{out}");
    }
}
