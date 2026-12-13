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
    ///
    /// Unix: for the default data directory the socket is `vaultwarden-mcp-broker/daemon.sock` in the user's runtime
    /// directory (`$XDG_RUNTIME_DIR`, else `/run/user/<uid>`), which the system empties at logout and which no other
    /// user can enter; without such a directory, and for another data directory, it is `daemon.sock` in the data
    /// directory itself (a path too long for a socket moves it to the temporary directory, named by a hash).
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
            self.unix_socket().to_string_lossy().into_owned()
        }
    }

    /// The socket of this data directory (see [`Paths::endpoint`]).
    fn unix_socket(&self) -> PathBuf {
        let default =
            std::env::var_os(ENV_DATA_DIR).is_none() && self.dir == Paths::default_location().dir;
        if default && let Some(rt) = runtime_dir() {
            return rt.join("vaultwarden-mcp-broker").join("daemon.sock");
        }
        let inside = self.dir.join("daemon.sock");
        // `sun_path` holds 104 bytes on macOS and 108 on Linux, with the terminating zero
        if inside.as_os_str().len() <= MAX_SOCKET_PATH {
            return inside;
        }
        let h = Sha256::digest(self.dir.to_string_lossy().as_bytes());
        let short: String = h.iter().take(6).map(|b| format!("{b:02x}")).collect();
        let uid = sys::current_user_sid().unwrap_or_else(|_| "0".into());
        std::env::temp_dir()
            .join(format!("vaultwarden-mcp-broker-{uid}"))
            .join(format!("{short}.sock"))
    }
}

/// The longest socket path that fits `sun_path` on both Linux and macOS.
const MAX_SOCKET_PATH: usize = 100;

/// The runtime directory of the user: `$XDG_RUNTIME_DIR`, or `/run/user/<uid>` where systemd makes one. It is
/// not taken from the environment alone: a client that an agent started with a scrubbed environment must name
/// the same socket as the daemon that was started from a desktop session.
fn runtime_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)
        && d.is_absolute()
        && d.is_dir()
    {
        return Some(d);
    }
    if cfg!(target_os = "linux") {
        let d = PathBuf::from(format!("/run/user/{}", sys::current_user_sid().ok()?));
        return d.is_dir().then_some(d);
    }
    None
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
