//! A sandbox for the installer tests: a profile directory, fake agent CLIs that record their calls, an install
//! directory and a registry subtree of their own.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use daemon::paths::Paths;
use installer::Config;

static N: AtomicU32 = AtomicU32::new(0);

pub struct Fx {
    pub root: PathBuf,
    pub cfg: Config,
}

pub fn fakecli() -> PathBuf {
    let exe = std::env::current_exe().expect("exe");
    let p = exe
        .parent()
        .and_then(Path::parent)
        .expect("target dir")
        .join("examples")
        .join(if cfg!(windows) {
            "fakecli.exe"
        } else {
            "fakecli"
        });
    assert!(
        p.exists(),
        "{} is missing: run `cargo test --workspace` (it builds the examples)",
        p.display()
    );
    p
}

fn base() -> PathBuf {
    std::env::var_os("VW_MCP_BROKER_TMP")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

impl Fx {
    /// A sandbox with fake CLIs for the named agents (`claude`, `codex`, `qwen`).
    pub fn new(agents: &[&str]) -> Fx {
        let n = N.fetch_add(1, Ordering::SeqCst);
        let root = base().join(format!("inst-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).expect("bin");
        std::fs::create_dir_all(root.join("home")).expect("home");
        for a in agents {
            let ext = if cfg!(windows) { ".exe" } else { "" };
            std::fs::copy(fakecli(), bin.join(format!("{a}{ext}"))).expect("copy fakecli");
        }
        let cfg = Config {
            install_dir: root.join("install"),
            data: Paths::new(root.join("data")),
            data_dir_overridden: true,
            home: root.join("home"),
            appdata: root.join("home").join("AppData").join("Roaming"),
            local_appdata: root.join("home").join("AppData").join("Local"),
            start_menu: root.join("start-menu"),
            cli_dirs: Some(vec![bin]),
            registry_root: format!(
                r"Software\vaultwarden-mcp-broker-test\t{}-{n}",
                std::process::id()
            ),
            hub_dir: Some(root.join("home").join(".agent-hub")),
            cli_timeout: Duration::from_secs(30),
            self_exe: PathBuf::from("unused"),
        };
        Fx { root, cfg }
    }

    pub fn exe(&self) -> PathBuf {
        self.cfg.exe_path()
    }

    pub fn bin(&self) -> PathBuf {
        self.root.join("bin")
    }

    /// The recorded calls of the fake CLIs.
    pub fn calls(&self) -> Vec<Vec<String>> {
        std::fs::read_to_string(self.root.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).expect("log line"))
            .collect()
    }

    /// Calls other than `--version`.
    pub fn mcp_calls(&self) -> Vec<String> {
        self.calls()
            .into_iter()
            .filter(|c| c.first().map(String::as_str) == Some("mcp"))
            .map(|c| c.join(" "))
            .collect()
    }

    pub fn flag(&self, name: &str) {
        std::fs::write(self.bin().join(name), b"").expect("flag");
    }

    pub fn unflag(&self, name: &str) {
        let _ = std::fs::remove_file(self.bin().join(name));
    }

    pub fn claude_json(&self) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(self.cfg.home.join(".claude.json")).expect("read"))
            .expect("json")
    }

    pub fn write_claude_json(&self, v: &serde_json::Value) {
        std::fs::write(
            self.cfg.home.join(".claude.json"),
            serde_json::to_vec_pretty(v).expect("json"),
        )
        .expect("write");
    }

    pub fn codex_toml(&self) -> toml::Table {
        std::fs::read_to_string(self.cfg.home.join(".codex").join("config.toml"))
            .expect("read")
            .parse()
            .expect("toml")
    }
}

impl Drop for Fx {
    fn drop(&mut self) {
        let _ = installer::registry::remove_test_root(&self.cfg.registry_root);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
