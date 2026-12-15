//! The autostart value and the uninstall entry in `HKEY_CURRENT_USER` (no administrator rights). The subtree
//! comes from [`Config::registry_root`]: tests use `Software\vaultwarden-mcp-broker-test\…`.

use std::io;

use crate::config::{Config, RUN_VALUE};

/// What the uninstall entry says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstallInfo {
    /// `DisplayName`.
    pub display_name: String,
    /// `DisplayVersion`.
    pub version: String,
    /// `InstallLocation`.
    pub location: String,
    /// `UninstallString`.
    pub uninstall: String,
}

/// Reads the autostart command.
#[must_use]
pub fn get_run(cfg: &Config) -> Option<String> {
    imp::get_string(&cfg.run_key(), RUN_VALUE)
}

/// Writes the autostart command.
///
/// # Errors
/// Registry errors.
pub fn set_run(cfg: &Config, command: &str) -> io::Result<()> {
    imp::set_string(&cfg.run_key(), RUN_VALUE, command)
}

/// Removes the autostart value; `true` when it existed.
///
/// # Errors
/// Registry errors other than "not found".
pub fn remove_run(cfg: &Config) -> io::Result<bool> {
    imp::delete_value(&cfg.run_key(), RUN_VALUE)
}

/// Reads the uninstall entry.
#[must_use]
pub fn get_uninstall(cfg: &Config) -> Option<UninstallInfo> {
    let k = cfg.uninstall_key();
    Some(UninstallInfo {
        display_name: imp::get_string(&k, "DisplayName")?,
        version: imp::get_string(&k, "DisplayVersion").unwrap_or_default(),
        location: imp::get_string(&k, "InstallLocation").unwrap_or_default(),
        uninstall: imp::get_string(&k, "UninstallString").unwrap_or_default(),
    })
}

/// Writes the uninstall entry: the program appears in "Installed apps".
///
/// # Errors
/// Registry errors.
pub fn set_uninstall(
    cfg: &Config,
    exe: &std::path::Path,
    version: &str,
    date_yyyymmdd: &str,
    size_kb: u32,
) -> io::Result<()> {
    let k = cfg.uninstall_key();
    let exe_s = exe.display().to_string();
    let strings = [
        ("DisplayName", "Vaultwarden MCP Broker".to_string()),
        ("DisplayVersion", version.to_string()),
        (
            "Publisher",
            "vaultwarden-mcp-broker contributors".to_string(),
        ),
        ("InstallLocation", cfg.install_dir.display().to_string()),
        ("DisplayIcon", exe_s.clone()),
        ("UninstallString", format!("\"{exe_s}\" uninstall")),
        (
            "QuietUninstallString",
            format!("\"{exe_s}\" uninstall --quiet"),
        ),
        ("InstallDate", date_yyyymmdd.to_string()),
    ];
    for (n, v) in &strings {
        imp::set_string(&k, n, v)?;
    }
    imp::set_dword(&k, "EstimatedSize", size_kb)?;
    imp::set_dword(&k, "NoModify", 1)?;
    imp::set_dword(&k, "NoRepair", 1)
}

/// Removes the uninstall entry; `true` when it existed.
///
/// # Errors
/// Registry errors other than "not found".
pub fn remove_uninstall(cfg: &Config) -> io::Result<bool> {
    imp::delete_tree(&cfg.uninstall_key())
}

/// Removes a whole test subtree. Refuses anything but `Software\vaultwarden-mcp-broker-test…`.
///
/// # Errors
/// Registry errors; `InvalidInput` for a subtree that is not a test one.
pub fn remove_test_root(root: &str) -> io::Result<()> {
    if !root
        .to_lowercase()
        .starts_with(r"software\vaultwarden-mcp-broker-test")
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "only test subtrees may be removed",
        ));
    }
    imp::delete_tree(root).map(drop)
}

#[cfg(windows)]
mod imp {
    use std::io;

    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, KEY_WRITE};

    fn hkcu() -> RegKey {
        RegKey::predef(HKEY_CURRENT_USER)
    }

    pub fn get_string(key: &str, name: &str) -> Option<String> {
        hkcu()
            .open_subkey_with_flags(key, KEY_READ)
            .ok()?
            .get_value::<String, _>(name)
            .ok()
    }

    pub fn set_string(key: &str, name: &str, value: &str) -> io::Result<()> {
        let (k, _) = hkcu().create_subkey_with_flags(key, KEY_WRITE)?;
        k.set_value(name, &value)
    }

    pub fn set_dword(key: &str, name: &str, value: u32) -> io::Result<()> {
        let (k, _) = hkcu().create_subkey_with_flags(key, KEY_WRITE)?;
        k.set_value(name, &value)
    }

    pub fn delete_value(key: &str, name: &str) -> io::Result<bool> {
        let Ok(k) = hkcu().open_subkey_with_flags(key, KEY_SET_VALUE | KEY_READ) else {
            return Ok(false);
        };
        match k.delete_value(name) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    pub fn delete_tree(key: &str) -> io::Result<bool> {
        match hkcu().delete_subkey_all(key) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::io;

    fn unsupported() -> io::Error {
        io::Error::new(
            io::ErrorKind::Unsupported,
            i18n::t!("installer.registry.windowsOnly"),
        )
    }
    pub fn get_string(_: &str, _: &str) -> Option<String> {
        None
    }
    pub fn set_string(_: &str, _: &str, _: &str) -> io::Result<()> {
        Err(unsupported())
    }
    pub fn set_dword(_: &str, _: &str, _: u32) -> io::Result<()> {
        Err(unsupported())
    }
    pub fn delete_value(_: &str, _: &str) -> io::Result<bool> {
        Ok(false)
    }
    pub fn delete_tree(_: &str) -> io::Result<bool> {
        Ok(false)
    }
}
