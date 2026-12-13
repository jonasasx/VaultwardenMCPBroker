//! Where things are: the program directory, the data directory, the user's profile, the registry subtree.
//! Everything that tests must redirect is a field here, so that no test touches the real `Run` or `Uninstall`
//! keys, the real configuration of an agent or the real program directory.

use std::path::{Path, PathBuf};
use std::time::Duration;

use daemon::paths::Paths;

/// File name of the installed program.
pub const EXE_NAME: &str = "vaultwarden-mcp-broker.exe";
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
    /// The "Start" menu folder of the user (`...\Start Menu\Programs`) that holds the shortcut.
    pub const START_MENU_DIR: &str = "VW_MCP_BROKER_START_MENU_DIR";
    /// The state directory of Agent Hub that is read (`~/.agent-hub`); nothing is ever written there.
    pub const HUB_DIR: &str = "VW_MCP_BROKER_HUB_DIR";
}

/// `<appdata>\Microsoft\Windows\Start Menu\Programs`: the per-user "Start" menu folder.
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
    /// Program directory (`%LOCALAPPDATA%\Programs\vaultwarden-mcp-broker`).
    pub install_dir: PathBuf,
    /// Data directory of the daemon.
    pub data: Paths,
    /// `--data-dir` or `VW_MCP_BROKER_DATA_DIR` was given: the autostart command repeats it.
    pub data_dir_overridden: bool,
    /// The user's profile directory.
    pub home: PathBuf,
    /// `%APPDATA%`.
    pub appdata: PathBuf,
    /// `%LOCALAPPDATA%`.
    pub local_appdata: PathBuf,
    /// The "Start" menu folder of the user, the one that holds the shortcut of the program
    /// (`%APPDATA%\Microsoft\Windows\Start Menu\Programs`).
    pub start_menu: PathBuf,
    /// When set, the only places where agent CLIs are searched. `None`: `PATH` plus the known locations.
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
        let home = dev_var(env::HOME)
            .or_else(|| var("USERPROFILE"))
            .or_else(|| var("HOME"))
            .ok_or("не удалось определить профиль пользователя")?;
        let local = var("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData").join("Local"));
        let appdata = var("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming"));
        let install_dir = dev_var(env::INSTALL_DIR)
            .unwrap_or_else(|| local.join("Programs").join("vaultwarden-mcp-broker"));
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
            } else {
                default_start_menu(&appdata)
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
