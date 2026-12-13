//! Agent Hub (<https://github.com/jonasasx/agent-hub>): finding it, reading whether the broker is in its MCP registry,
//! and preparing the entry a person adds there.
//!
//! Unlike Claude Code, Codex and Qwen Code, Agent Hub has no command that registers an MCP server on its own: a
//! server is added as a draft (`mcp_add` of a hub session, or the form on the MCP page of the hub) and a person
//! confirms it in the hub. So this module never writes anything. It reads one file: the cache of the registry that
//! the hub's agent keeps on every machine (`<state dir>/mcp-registry.json`, no secrets in it), and from it tells
//! whether the broker is listed. The state directory is `AGENT_STATE_DIR`, else `AGENT_HUB_HOME`, else
//! `<home>/.agent-hub`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::agents::{McpEntry, is_broker_command};
use crate::config::{Config, SERVER_NAME};

/// Identifier of Agent Hub in the window and in `agents status|connect|disconnect`.
pub const HUB_ID: &str = "agent-hub";
/// Name for the user.
pub const HUB_NAME: &str = "Agent Hub";
/// The registry cache inside the state directory.
pub const CACHE_FILE: &str = "mcp-registry.json";

/// The state directory of the hub, from the given sources (the environment is read by [`state_dir`]).
#[must_use]
pub fn state_dir_from(
    home: &Path,
    agent_state_dir: Option<OsString>,
    hub_home: Option<OsString>,
) -> PathBuf {
    agent_state_dir
        .filter(|v| !v.is_empty())
        .or(hub_home.filter(|v| !v.is_empty()))
        .map_or_else(|| home.join(".agent-hub"), PathBuf::from)
}

/// The state directory of the hub on this machine.
#[must_use]
pub fn state_dir(cfg: &Config) -> PathBuf {
    cfg.hub_dir.clone().unwrap_or_else(|| {
        state_dir_from(
            &cfg.home,
            std::env::var_os("AGENT_STATE_DIR"),
            std::env::var_os("AGENT_HUB_HOME"),
        )
    })
}

/// What the registry cache says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cache {
    /// No cache file: the hub's agent has not received a registry yet.
    Missing,
    /// The file exists but is not a registry snapshot.
    Unreadable,
    /// A snapshot. With `registry_enabled == false` the machine does not use the hub registry yet, and its
    /// sessions keep the MCP configuration of Claude Code, Codex or Qwen Code.
    Read {
        /// `registryEnabled` of the snapshot.
        registry_enabled: bool,
    },
}

/// Why an entry of the broker in the registry does not count as connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stale {
    /// It points to another program, or has other arguments than `mcp`.
    Command,
    /// It is not a `per-session` server: one process would serve several sessions and name them all the same.
    Mode,
}

/// How the broker is registered in the hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HubLink {
    /// No server named `vaultwarden-mcp-broker` in the cache.
    NotListed,
    /// Listed, enabled, pointing to this program with `mcp`, one process per session.
    Connected,
    /// Listed, but it does not match this installation.
    Stale(Stale),
    /// Listed and switched off.
    Disabled,
    /// The name is used by something that is not the broker.
    Foreign,
}

/// The state of Agent Hub on this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HubStatus {
    /// The state directory exists.
    pub installed: bool,
    /// Where it is (or would be).
    pub dir: PathBuf,
    /// The registry cache.
    pub cache: Cache,
    /// The broker in the registry.
    pub link: HubLink,
}

/// A server of the registry snapshot, as far as the broker needs it.
struct Server {
    entry: McpEntry,
    enabled: bool,
    per_session: bool,
}

fn parse_cache(text: &str) -> Option<(bool, Vec<Server>)> {
    let v: Value = serde_json::from_str(text).ok()?;
    let obj = v.as_object()?;
    let servers = obj.get("servers")?.as_array()?;
    let registry_enabled = obj
        .get("registryEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let list = servers
        .iter()
        .filter_map(|s| {
            let name = s.get("name")?.as_str()?.to_string();
            let command = s.get("command").and_then(Value::as_str).map(str::to_string);
            let stdio = s.get("transport").and_then(Value::as_str) == Some("stdio");
            Some(Server {
                entry: McpEntry {
                    name,
                    stdio: stdio && command.is_some(),
                    command,
                    args: s
                        .get("args")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default(),
                    env: std::collections::BTreeMap::new(),
                },
                enabled: s.get("enabled").and_then(Value::as_bool) != Some(false),
                per_session: s.get("mode").and_then(Value::as_str) == Some("per-session"),
            })
        })
        .collect();
    Some((registry_enabled, list))
}

fn link_of(servers: &[Server], exe: &Path) -> HubLink {
    let Some(s) = servers.iter().find(|s| s.entry.name == SERVER_NAME) else {
        return HubLink::NotListed;
    };
    let Some(cmd) = s.entry.command.as_deref().filter(|_| s.entry.stdio) else {
        return HubLink::Foreign;
    };
    if !is_broker_command(cmd) {
        return HubLink::Foreign;
    }
    if !s.enabled {
        return HubLink::Disabled;
    }
    if !daemon::sys::same_path(Path::new(cmd), exe) || s.entry.args != ["mcp"] {
        return HubLink::Stale(Stale::Command);
    }
    if !s.per_session {
        return HubLink::Stale(Stale::Mode);
    }
    HubLink::Connected
}

/// Reads the state of Agent Hub (one directory check and one file read; nothing is started or written).
#[must_use]
pub fn status(cfg: &Config, exe: &Path) -> HubStatus {
    let dir = state_dir(cfg);
    let installed = dir.is_dir();
    let (cache, link) = match std::fs::read(dir.join(CACHE_FILE)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Cache::Missing, HubLink::NotListed),
        Err(_) => (Cache::Unreadable, HubLink::NotListed),
        Ok(b) => match parse_cache(&String::from_utf8_lossy(&b)) {
            None => (Cache::Unreadable, HubLink::NotListed),
            Some((registry_enabled, servers)) => (
                Cache::Read { registry_enabled },
                // a snapshot of a machine that does not use the registry carries no servers
                link_of(&servers, exe),
            ),
        },
    };
    HubStatus {
        installed,
        dir,
        cache,
        link,
    }
}

/// The entry for `mcp_add` of the hub, ready to paste (JSON). It is for this machine and this installation:
/// the program is `exe`, one process per session. `machineScope` is left out: `mcp_add` then limits the server to
/// the machine of the session that calls it.
#[must_use]
pub fn entry(exe: &Path) -> String {
    let v = serde_json::json!({
        "server": {
            "name": SERVER_NAME,
            "enabled": true,
            "transport": "stdio",
            "mode": "per-session",
            "command": exe.to_string_lossy(),
            "args": ["mcp"]
        }
    });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

/// What to do by hand, in words of the window (no technical terms: see `docs/ui-glossary.md`).
pub const MANUAL_STEP: &str = "Agent Hub добавляет подключения только после подтверждения человеком: скопируйте запись ниже, попросите агента в Agent Hub добавить её и подтвердите добавление в самом Agent Hub";

/// The state for the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// No state directory: the hub is not on this machine.
    NotFound,
    /// Present, the broker is not (or not correctly) in its registry: a person has to add it.
    Manual,
    /// The broker is in the registry.
    Connected,
}

impl HubStatus {
    /// Which of the three states the window shows.
    #[must_use]
    pub fn view(&self) -> View {
        if !self.installed {
            View::NotFound
        } else if self.link == HubLink::Connected {
            View::Connected
        } else {
            View::Manual
        }
    }

    /// Whether the entry for `mcp_add` helps: not when the name is taken by another program.
    #[must_use]
    pub fn wants_entry(&self) -> bool {
        self.installed && !matches!(self.link, HubLink::Connected | HubLink::Foreign)
    }

    /// A sentence about the state for the window (`None`: everything is in order). The words follow the glossary of
    /// the window: no technical terms. The terminal gets [`HubStatus::line`] and [`TERMINAL_STEP`].
    #[must_use]
    pub fn reason(&self) -> Option<String> {
        if !self.installed {
            return Some("Agent Hub не найден на этом компьютере".into());
        }
        let step = match self.link {
            HubLink::Connected => return None,
            HubLink::NotListed => MANUAL_STEP,
            HubLink::Stale(Stale::Command) => {
                "Запись брокера в Agent Hub указывает на другой файл или на другие параметры запуска. Обновите её в Agent Hub значениями ниже и подтвердите изменение"
            }
            HubLink::Stale(Stale::Mode) => {
                "Запись брокера в Agent Hub настроена иначе, чем нужно: брокер должен запускаться отдельно для каждой сессии агента. Обновите её в Agent Hub значениями ниже и подтвердите изменение"
            }
            HubLink::Disabled => "Запись брокера в Agent Hub выключена. Включите её в Agent Hub",
            HubLink::Foreign => {
                "Имя брокера в Agent Hub занято другим сервером. Брокер его не трогает: удалите или переименуйте его в Agent Hub"
            }
        };
        let note = match self.cache {
            Cache::Missing => {
                " Список подключений Agent Hub на этом компьютере ещё не получен, поэтому подключение подтвердится после первой синхронизации."
            }
            Cache::Unreadable => {
                " Список подключений Agent Hub на этом компьютере не прочитан, поэтому состояние неизвестно."
            }
            Cache::Read {
                registry_enabled: false,
            } => {
                " Подключения Agent Hub на этом компьютере ещё не включены: пока сессии Agent Hub используют настройки самих агентов, и брокер подключается к ним кнопками выше."
            }
            Cache::Read {
                registry_enabled: true,
            } => "",
        };
        Some(format!("{step}.{note}"))
    }

    /// One line for `agents status` (a terminal: technical terms are fine).
    #[must_use]
    pub fn line(&self) -> String {
        match (self.installed, self.link) {
            (false, _) => "не установлен".into(),
            (true, HubLink::Connected) => "подключён (по кэшу реестра хаба)".into(),
            (true, HubLink::NotListed) => "установлен; брокера в реестре нет, нужен ручной шаг (mcp_add с подтверждением в хабе; запись — «agents connect agent-hub»)".into(),
            (true, HubLink::Stale(_)) => "запись брокера в реестре устарела; обновите её в хабе («agents connect agent-hub» покажет значения)".into(),
            (true, HubLink::Disabled) => "запись брокера в реестре хаба выключена".into(),
            (true, HubLink::Foreign) => "имя vaultwarden-mcp-broker в реестре хаба занято чужим сервером".into(),
        }
    }
}

/// What to do by hand, for a terminal.
pub const TERMINAL_STEP: &str = "Agent Hub добавляет серверы в реестр только после подтверждения человеком в хабе: передайте запись инструменту mcp_add агента в сессии Agent Hub (или добавьте сервер на странице MCP хаба с теми же значениями) и подтвердите добавление в хабе";

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn cfg(root: &Path) -> Config {
        Config {
            install_dir: root.join("install"),
            data: daemon::paths::Paths::new(root.join("data")),
            data_dir_overridden: true,
            home: root.join("home"),
            appdata: root.join("appdata"),
            local_appdata: root.join("local"),
            start_menu: root.join("menu"),
            cli_dirs: Some(Vec::new()),
            registry_root: "Software".into(),
            hub_dir: Some(root.join("hub")),
            cli_timeout: Duration::from_secs(1),
            self_exe: PathBuf::from("unused"),
        }
    }

    #[test]
    fn the_state_directory_follows_the_hub_agent() {
        let home = Path::new("/h");
        let d = |a: Option<&str>, b: Option<&str>| {
            state_dir_from(home, a.map(OsString::from), b.map(OsString::from))
        };
        assert_eq!(d(None, None), home.join(".agent-hub"));
        assert_eq!(d(Some("/s"), Some("/i")), PathBuf::from("/s"));
        assert_eq!(d(None, Some("/i")), PathBuf::from("/i"));
        assert_eq!(d(Some(""), Some("")), home.join(".agent-hub"));
    }

    #[test]
    fn the_entry_is_for_the_given_program() {
        let v: Value =
            serde_json::from_str(&entry(Path::new("/opt/b/vaultwarden-mcp-broker"))).expect("json");
        let s = &v["server"];
        assert_eq!(s["name"], "vaultwarden-mcp-broker");
        assert_eq!(s["mode"], "per-session");
        assert_eq!(s["command"], "/opt/b/vaultwarden-mcp-broker");
        assert!(s.get("machineScope").is_none());
    }

    #[test]
    fn a_broken_cache_is_unreadable_not_empty() {
        assert!(parse_cache("not json").is_none());
        assert!(parse_cache("{}").is_none());
        assert!(parse_cache("[]").is_none());
        let (on, list) = parse_cache(r#"{"servers": []}"#).expect("snapshot");
        assert!(!on && list.is_empty());
    }

    #[test]
    fn nothing_is_written_by_a_status_call() {
        let root = std::env::temp_dir().join(format!("hubunit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let c = cfg(&root);
        let s = status(&c, Path::new("/x/vaultwarden-mcp-broker"));
        assert!(!s.installed);
        assert_eq!(s.view(), View::NotFound);
        assert!(!root.exists(), "a status call must not create anything");
    }
}
