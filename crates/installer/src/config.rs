//! Where things are: the program directory, the data directory, the user's profile, the registry subtree.
//! Everything that tests must redirect is a field here, so that no test touches the real `Run` or `Uninstall`
//! keys, the real configuration of an agent or the real program directory.
//!
//! Locations of the installation:
//!
//! | | Windows | Linux | macOS |
//! |---|---|---|---|
//! | program | `%LOCALAPPDATA%\Programs\vaultwarden-mcp-broker` | `~/.local/bin` | `~/.local/bin` |
//! | autostart | `Run` key | systemd user unit, else XDG autostart | LaunchAgent |
//! | shortcut | Start menu | `~/.local/share/applications` | none |

use std::path::{Path, PathBuf};
use std::time::Duration;

use daemon::paths::Paths;

/// File name of the installed program.
#[cfg(windows)]
pub const EXE_NAME: &str = "vaultwarden-mcp-broker.exe";
/// File name of the installed program.
#[cfg(not(windows))]
pub const EXE_NAME: &str = "vaultwarden-mcp-broker";
/// Name of the autostart value in `Run`.
pub const RUN_VALUE: &str = "VaultwardenMcpBroker";
/// Name of the subkey in `Uninstall`.
pub const UNINSTALL_KEY: &str = "vaultwarden-mcp-broker";
/// Name under which the broker is registered at every agent.
pub const SERVER_NAME: &str = "vaultwarden-mcp-broker";
/// Program version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Environment variables that move the installation. They exist in development builds and tests only
/// (feature `dev-env`): in a release build the environment of whoever started the broker (an agent may set it
/// in its configuration) cannot point the installer at another program directory, profile or registry subtree.
pub mod env {
    /// Program directory.
    pub const INSTALL_DIR: &str = "VW_MCP_BROKER_INSTALL_DIR";
    /// Registry subtree instead of `Software` (the `Run` and `Uninstall` keys live below it).
    pub const REGISTRY_ROOT: &str = "VW_MCP_BROKER_REGISTRY_ROOT";
    /// The user's profile directory (the configuration files of the agents).
    pub const HOME: &str = "VW_MCP_BROKER_HOME";
    /// Directories searched for the CLIs of the agents, separated by `;` (replaces `PATH` and the known places).
    pub const CLI_PATH: &str = "VW_MCP_BROKER_CLI_PATH";
    /// The folder that holds the shortcut: the "Start" menu folder of the user (`...\Start Menu\Programs`), on Linux
    /// the folder of the application launchers.
    pub const START_MENU_DIR: &str = "VW_MCP_BROKER_START_MENU_DIR";
    /// The state directory of Agent Hub that is read (`~/.agent-hub`); nothing is ever written there.
    pub const HUB_DIR: &str = "VW_MCP_BROKER_HUB_DIR";
}

/// `<appdata>/Microsoft/Windows/Start Menu/Programs`: the per-user "Start" menu folder.
#[must_use]
pub fn default_start_menu(appdata: &Path) -> PathBuf {
    appdata
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
}

/// Settings of one installation.
#[derive(Clone, Debug)]
pub struct Config {
    /// Program directory: `%LOCALAPPDATA%\Programs\vaultwarden-mcp-broker` on Windows, `~/.local/bin` on Linux and
    /// macOS (a directory that other programs share, see [`Config::install_dir_is_shared`]).
    pub install_dir: PathBuf,
    /// Data directory of the daemon.
    pub data: Paths,
    /// `--data-dir` or `VW_MCP_BROKER_DATA_DIR` was given: the autostart command repeats it.
    pub data_dir_overridden: bool,
    /// The user's profile directory.
    pub home: PathBuf,
    /// `%APPDATA%`; on Linux and macOS the configuration directory (`$XDG_CONFIG_HOME`, `~/.config`).
    pub appdata: PathBuf,
    /// `%LOCALAPPDATA%`; on Linux and macOS the data directory (`$XDG_DATA_HOME`, `~/.local/share`).
    pub local_appdata: PathBuf,
    /// The folder that holds the shortcut of the program: the "Start" menu folder of the user
    /// (`%APPDATA%\Microsoft\Windows\Start Menu\Programs`), on Linux `~/.local/share/applications`.
    pub start_menu: PathBuf,
    /// When set, the only places where agent CLIs are searched. `None`: `PATH` plus the known locations.
    /// A configuration with this set is a sandbox of a test: nothing outside the given directories is touched
    /// (no `systemctl`, no `launchctl`).
    pub cli_dirs: Option<Vec<PathBuf>>,
    /// Registry subtree below `HKEY_CURRENT_USER`; `Software` in production.
    pub registry_root: String,
    /// The state directory of Agent Hub (read only). `None`: `AGENT_STATE_DIR`, `AGENT_HUB_HOME`, else
    /// `<home>/.agent-hub`.
    pub hub_dir: Option<PathBuf>,
    /// How long one agent CLI may run.
    pub cli_timeout: Duration,
    /// The running program: the source of a copy.
    pub self_exe: PathBuf,
}

impl Config {
    /// The configuration of this machine and user, with the `VW_MCP_BROKER_*` overrides.
    ///
    /// # Errors
    /// When the profile or the running program cannot be found.
    pub fn from_env(data_dir: Option<&Path>) -> Result<Config, String> {
        let var = |n: &str| {
            std::env::var_os(n)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        // the debug switches: absent from a release build
        let dev_var = |n: &str| -> Option<PathBuf> {
            #[cfg(any(test, feature = "dev-env"))]
            {
                var(n)
            }
            #[cfg(not(any(test, feature = "dev-env")))]
            {
                let _ = n;
                None
            }
        };
        let home_moved = dev_var(env::HOME).is_some();
        let home = dev_var(env::HOME)
            .or_else(|| var("USERPROFILE"))
            .or_else(|| var("HOME"))
            .ok_or("не удалось определить профиль пользователя")?;
        let (local, appdata) = if cfg!(windows) {
            (
                var("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData").join("Local")),
                var("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming")),
            )
        } else if home_moved {
            // a moved profile (a test) takes nothing from the real environment of the user
            (home.join(".local").join("share"), home.join(".config"))
        } else {
            (
                var("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local").join("share")),
                var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")),
            )
        };
        let default_install = if cfg!(windows) {
            local.join("Programs").join("vaultwarden-mcp-broker")
        } else {
            home.join(".local").join("bin")
        };
        let install_dir = dev_var(env::INSTALL_DIR).unwrap_or(default_install);
        let data_dir_overridden =
            data_dir.is_some() || dev_var(daemon::paths::ENV_DATA_DIR).is_some();
        let data = data_dir.map_or_else(Paths::default_location, Paths::new);
        let cli_dirs = dev_var(env::CLI_PATH).map(|v| {
            v.to_string_lossy()
                .split(';')
                .filter(|p| !p.is_empty())
                .map(PathBuf::from)
                .collect()
        });
        let registry_root = dev_var(env::REGISTRY_ROOT)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Software".to_string());
        // A development build that moves the installation, the profile or the registry must not write into the
        // real "Start" menu: without a folder of its own it gets one inside the moved program directory.
        let start_menu = dev_var(env::START_MENU_DIR).unwrap_or_else(|| {
            let moved = dev_var(env::INSTALL_DIR).is_some()
                || dev_var(env::HOME).is_some()
                || dev_var(env::REGISTRY_ROOT).is_some();
            if moved {
                install_dir.join(".start-menu")
            } else if cfg!(windows) {
                default_start_menu(&appdata)
            } else {
                local.join("applications")
            }
        });
        let self_exe = daemon::sys::current_exe()
            .map_err(|_| "не удалось определить путь к запущенной программе".to_string())?;
        Ok(Config {
            install_dir,
            data,
            data_dir_overridden,
            home,
            appdata,
            local_appdata: local,
            start_menu,
            cli_dirs,
            registry_root,
            hub_dir: dev_var(env::HUB_DIR),
            cli_timeout: Duration::from_secs(45),
            self_exe,
        })
    }

    /// The installed program.
    #[must_use]
    pub fn exe_path(&self) -> PathBuf {
        self.install_dir.join(EXE_NAME)
    }

    /// The program directory is `~/.local/bin`, which other programs use too: removal deletes the program file and
    /// leaves the directory.
    #[must_use]
    pub fn install_dir_is_shared(&self) -> bool {
        !cfg!(windows) && self.install_dir == self.home.join(".local").join("bin")
    }

    /// `<root>\Microsoft\Windows\CurrentVersion\Run`.
    #[must_use]
    pub fn run_key(&self) -> String {
        format!(
            r"{}\Microsoft\Windows\CurrentVersion\Run",
            self.registry_root
        )
    }

    /// `<root>\Microsoft\Windows\CurrentVersion\Uninstall\vaultwarden-mcp-broker`.
    #[must_use]
    pub fn uninstall_key(&self) -> String {
        format!(
            r"{}\Microsoft\Windows\CurrentVersion\Uninstall\{UNINSTALL_KEY}",
            self.registry_root
        )
    }

    /// The arguments of the daemon for the autostart: `daemon`, and the data directory when it was given.
    #[must_use]
    pub fn daemon_args(&self) -> Vec<String> {
        let mut a = vec!["daemon".to_string()];
        if self.data_dir_overridden {
            a.push("--data-dir".into());
            a.push(self.data.dir.display().to_string());
        }
        a
    }

    /// The command line of the daemon for the autostart.
    #[must_use]
    pub fn autostart_command(&self, exe: &Path) -> String {
        let mut s = format!("\"{}\" daemon", exe.display());
        if self.data_dir_overridden {
            s.push_str(&format!(" --data-dir \"{}\"", self.data.dir.display()));
        }
        s
    }
}

/// What a development build reads from the end of its own program file: a test makes "another version" of the
/// program by appending `\nVWTEST version=<x.y.z> daemon=fail\n` to a copy (the loaders of PE, ELF and Mach-O
/// ignore a tail). `version` is then what `version` prints; `daemon=fail` makes the `daemon` command exit at
/// once, which is how the tests break a new version. A release build reads nothing.
#[derive(Clone, Debug, Default)]
pub struct DevTail {
    /// The version to print instead of the real one.
    pub version: Option<String>,
    /// The daemon must not start.
    pub daemon_fails: bool,
}

/// The tail of the running program file (development builds only).
#[must_use]
pub fn dev_tail() -> DevTail {
    #[cfg(any(test, feature = "dev-env"))]
    {
        use std::io::{Read, Seek, SeekFrom};
        let Ok(exe) = daemon::sys::current_exe() else {
            return DevTail::default();
        };
        let Ok(mut f) = std::fs::File::open(exe) else {
            return DevTail::default();
        };
        let Ok(len) = f.seek(SeekFrom::End(0)) else {
            return DevTail::default();
        };
        let take = len.min(256);
        let mut buf = vec![0u8; usize::try_from(take).unwrap_or(0)];
        if f.seek(SeekFrom::Start(len - take)).is_err() || f.read_exact(&mut buf).is_err() {
            return DevTail::default();
        }
        let text = String::from_utf8_lossy(&buf).into_owned();
        let Some(i) = text.rfind("\nVWTEST ") else {
            return DevTail::default();
        };
        let line = text[i + 8..].lines().next().unwrap_or("");
        let mut t = DevTail::default();
        for w in line.split_whitespace() {
            if let Some(v) = w.strip_prefix("version=") {
                t.version = Some(v.to_string());
            } else if w == "daemon=fail" {
                t.daemon_fails = true;
            }
        }
        t
    }
    #[cfg(not(any(test, feature = "dev-env")))]
    {
        DevTail::default()
    }
}

/// The version this program reports: [`VERSION`], or in a development build the one from the tail of the file.
#[must_use]
pub fn program_version_text() -> String {
    dev_tail().version.unwrap_or_else(|| VERSION.to_string())
}
