//! Start of the daemon at login, without administrator rights.
//!
//! - Windows: the value `VaultwardenMcpBroker` in `HKCU\...\Run` (module [`crate::registry`]).
//! - Linux: a systemd user unit `~/.config/systemd/user/vaultwarden-mcp-broker.service`, enabled with
//!   `systemctl --user enable`; it starts with the user's manager (with `loginctl enable-linger <user>` already at
//!   boot, on a server without a login). Where there is no user manager (a container, a system without systemd),
//!   an XDG autostart entry `~/.config/autostart/vaultwarden-mcp-broker.desktop`, which a desktop session reads.
//! - macOS: a LaunchAgent `~/Library/LaunchAgents/io.github.jonasasx.vaultwarden-mcp-broker.plist`, which launchd
//!   loads at the next login.
//!
//! A configuration with its own agent directories (`Config::cli_dirs`, a test sandbox) writes the files into the
//! directories of the sandbox and runs nothing: no `systemctl`, no `launchctl`.

use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::config::Config;

/// Name of the systemd unit.
pub const UNIT_NAME: &str = "vaultwarden-mcp-broker.service";
/// File name of the XDG autostart entry.
pub const DESKTOP_AUTOSTART: &str = "vaultwarden-mcp-broker.desktop";
/// Label of the LaunchAgent.
pub const LAUNCHD_LABEL: &str = "io.github.jonasasx.vaultwarden-mcp-broker";

// ---------- quoting ----------

/// An argument of `ExecStart` in a systemd unit: in double quotes, with `\`, `"`, `%` (specifier) and `$`
/// (variable) escaped.
///
/// # Errors
/// When the text has a line break.
pub fn systemd_quote(s: &str) -> io::Result<String> {
    if s.contains(['\n', '\r']) {
        return Err(io::Error::other("a line break in a path"));
    }
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '%' => o.push_str("%%"),
            '$' => o.push_str("$$"),
            c => o.push(c),
        }
    }
    o.push('"');
    Ok(o)
}

/// An argument of `Exec=` in a desktop entry: in double quotes, with `"`, `` ` ``, `$` and `\` escaped by a
/// backslash (a second one inside the string of the file) and `%` doubled (field code).
///
/// # Errors
/// When the text has a line break.
pub fn desktop_quote(s: &str) -> io::Result<String> {
    if s.contains(['\n', '\r']) {
        return Err(io::Error::other("a line break in a path"));
    }
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' | '`' | '$' => {
                o.push_str("\\\\");
                o.push(c);
            }
            '\\' => o.push_str("\\\\\\\\"),
            '%' => o.push_str("%%"),
            c => o.push(c),
        }
    }
    o.push('"');
    Ok(o)
}

#[cfg(any(target_os = "macos", test))]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

// ---------- the files ----------

/// The systemd unit of the daemon.
///
/// # Errors
/// When a path cannot be written into a unit.
pub fn unit_text(cfg: &Config, exe: &Path) -> io::Result<String> {
    let mut exec = systemd_quote(&exe.display().to_string())?;
    for a in cfg.daemon_args() {
        exec.push(' ');
        exec.push_str(&systemd_quote(&a)?);
    }
    Ok(format!(
        "[Unit]\n\
         Description=Vaultwarden MCP Broker (daemon)\n\
         \n\
         [Service]\n\
         ExecStart={exec}\n\
         KillMode=process\n\
         Restart=on-failure\n\
         RestartSec=10\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n"
    ))
}

/// The XDG autostart entry of the daemon.
///
/// # Errors
/// When a path cannot be written into the file.
pub fn desktop_text(cfg: &Config, exe: &Path) -> io::Result<String> {
    let mut exec = desktop_quote(&exe.display().to_string())?;
    for a in cfg.daemon_args() {
        exec.push(' ');
        exec.push_str(&desktop_quote(&a)?);
    }
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Vaultwarden MCP Broker (daemon)\n\
         Exec={exec}\n\
         Terminal=false\n\
         NoDisplay=true\n\
         X-GNOME-Autostart-enabled=true\n"
    ))
}

/// The LaunchAgent of the daemon.
#[cfg(any(target_os = "macos", test))]
#[must_use]
pub fn plist_text(cfg: &Config, exe: &Path) -> String {
    let mut args = format!(
        "    <string>{}</string>\n",
        xml_escape(&exe.display().to_string())
    );
    for a in cfg.daemon_args() {
        args.push_str(&format!("    <string>{}</string>\n", xml_escape(&a)));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \x20 <key>Label</key>\n\
         \x20 <string>{LAUNCHD_LABEL}</string>\n\
         \x20 <key>ProgramArguments</key>\n\
         \x20 <array>\n\
         {args}\
         \x20 </array>\n\
         \x20 <key>RunAtLoad</key>\n\
         \x20 <true/>\n\
         \x20 <key>KeepAlive</key>\n\
         \x20 <dict>\n\
         \x20   <key>SuccessfulExit</key>\n\
         \x20   <false/>\n\
         \x20 </dict>\n\
         \x20 <key>ThrottleInterval</key>\n\
         \x20 <integer>10</integer>\n\
         </dict>\n\
         </plist>\n"
    )
}

// ---------- the choice on Linux ----------

/// The way the daemon is started at login.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// The registry (Windows).
    Registry,
    /// A systemd user unit.
    Systemd,
    /// An XDG autostart entry.
    Xdg,
    /// A LaunchAgent.
    Launchd,
}

impl Method {
    /// Short name for the report.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Method::Registry => i18n::t!("installer.autostart.method.registry"),
            Method::Systemd => i18n::t!("installer.autostart.method.systemd"),
            Method::Xdg => i18n::t!("installer.autostart.method.xdg"),
            Method::Launchd => i18n::t!("installer.autostart.method.launchd"),
        }
    }
}

fn sandboxed(cfg: &Config) -> bool {
    cfg.cli_dirs.is_some()
}

/// A binary of the system by its usual places.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn system_tool(name: &str) -> Option<PathBuf> {
    ["/usr/bin", "/bin", "/usr/local/bin", "/sbin", "/usr/sbin"]
        .iter()
        .map(|d| Path::new(d).join(name))
        .find(|p| p.is_file())
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn system_tool(_: &str) -> Option<PathBuf> {
    None
}

/// `systemctl --user <args>`; `Ok(true)` when it succeeded.
fn systemctl(args: &[&str]) -> io::Result<bool> {
    let tool = system_tool("systemctl").ok_or_else(|| io::Error::other("no systemctl"))?;
    let args: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    let mut all = vec!["--user".to_string()];
    all.extend(args);
    crate::cli::run(&tool, &all, Duration::from_secs(20)).map(|o| o.success())
}

/// The method of this machine and user.
#[must_use]
pub fn method(cfg: &Config) -> Method {
    if cfg!(windows) {
        Method::Registry
    } else if cfg!(target_os = "macos") {
        Method::Launchd
    } else if sandboxed(cfg) {
        // a sandbox cannot ask the user's manager: it follows what the files of the sandbox say
        if xdg_path(cfg).exists() && !unit_path(cfg).exists() {
            Method::Xdg
        } else {
            Method::Systemd
        }
    } else if systemctl(&["show-environment"]).unwrap_or(false) {
        Method::Systemd
    } else {
        Method::Xdg
    }
}

fn unit_path(cfg: &Config) -> PathBuf {
    cfg.appdata.join("systemd").join("user").join(UNIT_NAME)
}

fn xdg_path(cfg: &Config) -> PathBuf {
    cfg.appdata.join("autostart").join(DESKTOP_AUTOSTART)
}

fn plist_path(cfg: &Config) -> PathBuf {
    cfg.home
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{LAUNCHD_LABEL}.plist"))
}

/// Where the autostart of `method` lives (a file; the registry value on Windows is a key name).
#[must_use]
pub fn location(cfg: &Config, method: Method) -> String {
    match method {
        Method::Registry => i18n::t!(
            "installer.autostart.registryLocation",
            key = cfg.run_key(),
            name = crate::config::RUN_VALUE
        ),
        Method::Systemd => unit_path(cfg).display().to_string(),
        Method::Xdg => xdg_path(cfg).display().to_string(),
        Method::Launchd => plist_path(cfg).display().to_string(),
    }
}

fn wanted_text(cfg: &Config, exe: &Path, method: Method) -> io::Result<String> {
    match method {
        Method::Registry => Ok(cfg.autostart_command(exe)),
        Method::Systemd => unit_text(cfg, exe),
        Method::Xdg => desktop_text(cfg, exe),
        #[cfg(any(target_os = "macos", test))]
        Method::Launchd => Ok(plist_text(cfg, exe)),
        #[cfg(not(any(target_os = "macos", test)))]
        Method::Launchd => Err(io::Error::other("LaunchAgent is for macOS")),
    }
}

fn file_of(cfg: &Config, method: Method) -> Option<PathBuf> {
    match method {
        Method::Registry => None,
        Method::Systemd => Some(unit_path(cfg)),
        Method::Xdg => Some(xdg_path(cfg)),
        Method::Launchd => Some(plist_path(cfg)),
    }
}

fn current_text(cfg: &Config, method: Method) -> Option<String> {
    match file_of(cfg, method) {
        None => crate::registry::get_run(cfg),
        Some(p) => std::fs::read_to_string(p).ok(),
    }
}

/// Whether the autostart is set as it must be for `exe`.
#[must_use]
pub fn is_current(cfg: &Config, exe: &Path) -> bool {
    let m = method(cfg);
    match (wanted_text(cfg, exe, m), current_text(cfg, m)) {
        (Ok(want), Some(cur)) => want == cur,
        _ => false,
    }
}

/// Whether any autostart of the daemon is set (to remove it).
#[must_use]
pub fn is_present(cfg: &Config) -> bool {
    if cfg!(windows) {
        return crate::registry::get_run(cfg).is_some();
    }
    [Method::Systemd, Method::Xdg, Method::Launchd]
        .into_iter()
        .filter_map(|m| file_of(cfg, m))
        .any(|p| p.exists())
}

/// Sets the autostart; the text says how.
///
/// # Errors
/// When a file cannot be written or the user's manager refuses the unit.
pub fn install(cfg: &Config, exe: &Path) -> io::Result<String> {
    let m = method(cfg);
    let text = wanted_text(cfg, exe, m)?;
    let Some(path) = file_of(cfg, m) else {
        crate::registry::set_run(cfg, &text)?;
        return Ok(i18n::t!("installer.autostart.configured"));
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, text)?;
    // the other way would start a second daemon at login (it would stop at once, but it is noise)
    for other in [Method::Systemd, Method::Xdg] {
        if other != m
            && let Some(p) = file_of(cfg, other)
        {
            let _ = std::fs::remove_file(p);
        }
    }
    if !sandboxed(cfg) && m == Method::Systemd {
        let _ = systemctl(&["daemon-reload"]);
        if !systemctl(&["enable", UNIT_NAME])? {
            return Err(io::Error::other(i18n::t!(
                "installer.autostart.enableFailed"
            )));
        }
    }
    Ok(i18n::t!(
        "installer.autostart.configuredVia",
        method = m.label()
    ))
}

/// Removes the autostart; `true` when there was one.
///
/// # Errors
/// When a file cannot be removed.
pub fn remove(cfg: &Config) -> io::Result<bool> {
    if cfg!(windows) {
        return crate::registry::remove_run(cfg);
    }
    let mut had = false;
    if !sandboxed(cfg) && unit_path(cfg).exists() {
        let _ = systemctl(&["disable", UNIT_NAME]);
    }
    #[cfg(target_os = "macos")]
    if !sandboxed(cfg)
        && plist_path(cfg).exists()
        && let (Some(tool), Ok(uid)) = (system_tool("launchctl"), daemon::sys::current_user_sid())
    {
        // the agent loaded at login stops with the daemon; a failure here only means it was not loaded
        let _ = crate::cli::run(
            &tool,
            &["bootout".to_string(), format!("gui/{uid}/{LAUNCHD_LABEL}")],
            Duration::from_secs(20),
        );
    }
    for m in [Method::Systemd, Method::Xdg, Method::Launchd] {
        if let Some(p) = file_of(cfg, m)
            && p.exists()
        {
            std::fs::remove_file(&p)?;
            had = true;
        }
    }
    if had && !sandboxed(cfg) {
        let _ = systemctl(&["daemon-reload"]);
    }
    Ok(had)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn systemd_quoting_protects_percent_dollar_and_quotes() {
        assert_eq!(systemd_quote("/home/a b/x").unwrap(), "\"/home/a b/x\"");
        assert_eq!(
            systemd_quote("a%h$HOME\"\\").unwrap(),
            "\"a%%h$$HOME\\\"\\\\\""
        );
        assert!(systemd_quote("a\nb").is_err());
    }

    #[test]
    fn desktop_quoting_protects_the_special_characters() {
        assert_eq!(desktop_quote("/home/a b/x").unwrap(), "\"/home/a b/x\"");
        assert_eq!(desktop_quote("a$b").unwrap(), "\"a\\\\$b\"");
        assert_eq!(desktop_quote("50%").unwrap(), "\"50%%\"");
        assert!(desktop_quote("a\rb").is_err());
    }

    #[test]
    fn xml_escape_covers_the_markup_characters() {
        assert_eq!(xml_escape("a&b<c>"), "a&amp;b&lt;c&gt;");
    }
}
