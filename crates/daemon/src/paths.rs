//! Where the daemon keeps its files and how its IPC endpoint is named.
//!
//! The environment variables that move the data directory or `policy.json` exist in development builds only
//! (feature `dev-env`, tests): in a release build the environment of the agent that started the broker cannot
//! point the daemon at foreign state or lift the ceiling of the key's lifetime.

use std::path::PathBuf;

use sha2::{Digest, Sha256};

use crate::sys;

/// Environment variable that moves the data directory (development builds and tests).
pub const ENV_DATA_DIR: &str = "VW_MCP_BROKER_DATA_DIR";
/// Environment variable that moves `policy.json` (development builds and tests).
pub const ENV_POLICY: &str = "VW_MCP_BROKER_POLICY";

/// Files of one daemon instance.
#[derive(Clone, Debug)]
pub struct Paths {
    /// Data directory.
    pub dir: PathBuf,
}

impl Paths {
    /// Files under `dir`.
    #[must_use]
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Paths { dir: dir.into() }
    }

    /// The default location: `VW_MCP_BROKER_DATA_DIR`, else `%LOCALAPPDATA%\vaultwarden-mcp-broker` (Windows),
    /// `~/Library/Application Support/vaultwarden-mcp-broker` (macOS), `$XDG_DATA_HOME/vaultwarden-mcp-broker` (Linux).
    #[must_use]
    pub fn default_location() -> Paths {
        #[cfg(any(test, feature = "dev-env"))]
        if let Some(d) = std::env::var_os(ENV_DATA_DIR).filter(|d| !d.is_empty()) {
            return Paths::new(d);
        }
        let base = if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        } else if cfg!(target_os = "macos") {
            home().map(|h| h.join("Library").join("Application Support"))
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .filter(|d| !d.is_empty())
                .map(PathBuf::from)
                .or_else(|| home().map(|h| h.join(".local").join("share")))
        };
        Paths::new(
            base.unwrap_or_else(std::env::temp_dir)
                .join("vaultwarden-mcp-broker"),
        )
    }

    /// `settings.json`.
    #[must_use]
    pub fn settings(&self) -> PathBuf {
        self.dir.join("settings.json")
    }
    /// `decisions.json`.
    #[must_use]
    pub fn decisions(&self) -> PathBuf {
        self.dir.join("decisions.json")
    }
    /// `audit/`.
    #[must_use]
    pub fn audit_dir(&self) -> PathBuf {
        self.dir.join("audit")
    }
    /// `session.bin`.
    #[must_use]
    pub fn session(&self) -> PathBuf {
        self.dir.join("session.bin")
    }
    /// `session.entropy`.
    #[must_use]
    pub fn entropy(&self) -> PathBuf {
        self.dir.join("session.entropy")
    }
    /// `daemon.lock`: held by the running daemon.
    #[must_use]
    pub fn lock(&self) -> PathBuf {
        self.dir.join("daemon.lock")
    }
    /// `daemon.json`: pid, window port, endpoint of the running daemon.
    #[must_use]
    pub fn info(&self) -> PathBuf {
        self.dir.join("daemon.json")
    }
    /// `daemon.log`.
    #[must_use]
    pub fn log(&self) -> PathBuf {
        self.dir.join("daemon.log")
    }

    /// Name of the IPC endpoint. Windows: `\\.\pipe\vaultwarden-mcp-broker-<sid>`; Unix: the socket `daemon.sock` in the
    /// data directory. A data directory other than the default gets its own suffix so that instances never mix.
    #[must_use]
    pub fn endpoint(&self) -> String {
        if cfg!(windows) {
            let sid = sys::current_user_sid().unwrap_or_else(|_| "unknown".into());
            let default = std::env::var_os(ENV_DATA_DIR).is_none()
                && self.dir == Paths::default_location().dir;
            if default {
                format!(r"\\.\pipe\vaultwarden-mcp-broker-{sid}")
            } else {
                let h = Sha256::digest(self.dir.to_string_lossy().to_lowercase().as_bytes());
                let short: String = h.iter().take(6).map(|b| format!("{b:02x}")).collect();
                format!(r"\\.\pipe\vaultwarden-mcp-broker-{sid}-{short}")
            }
        } else {
            self.dir.join("daemon.sock").to_string_lossy().into_owned()
        }
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// Location of the administrator's `policy.json`: `VW_MCP_BROKER_POLICY`, else
/// `%PROGRAMDATA%\vaultwarden-mcp-broker\policy.json` (Windows), `/Library/Application Support/vaultwarden-mcp-broker/policy.json`
/// (macOS), `/etc/vaultwarden-mcp-broker/policy.json` (Linux).
#[must_use]
pub fn policy_path() -> PathBuf {
    #[cfg(any(test, feature = "dev-env"))]
    if let Some(p) = std::env::var_os(ENV_POLICY).filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    let base: PathBuf = if cfg!(windows) {
        std::env::var_os("PROGRAMDATA")
            .map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from)
    } else if cfg!(target_os = "macos") {
        PathBuf::from("/Library/Application Support")
    } else {
        PathBuf::from("/etc")
    };
    base.join("vaultwarden-mcp-broker").join("policy.json")
}
