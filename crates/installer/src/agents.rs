//! Agents (Claude Code, Codex, Qwen Code): finding their CLIs, reading their configuration (read
//! only), and registering the broker through the **official CLI** of each agent. The configuration files of an
//! agent are never edited here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::cli;
use crate::config::{Config, SERVER_NAME};

/// An agent that has an official CLI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AgentId {
    /// Claude Code.
    ClaudeCode,
    /// Codex.
    Codex,
    /// Qwen Code.
    QwenCode,
}

impl AgentId {
    /// All agents with a CLI.
    pub const ALL: [AgentId; 3] = [AgentId::ClaudeCode, AgentId::Codex, AgentId::QwenCode];

    /// Stable identifier.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            AgentId::ClaudeCode => "claude-code",
            AgentId::Codex => "codex",
            AgentId::QwenCode => "qwen-code",
        }
    }

    /// Name for the user.
    #[must_use]
    pub fn display(self) -> &'static str {
        match self {
            AgentId::ClaudeCode => "Claude Code",
            AgentId::Codex => "Codex",
            AgentId::QwenCode => "Qwen Code",
        }
    }

    /// Parses an identifier.
    #[must_use]
    pub fn parse(s: &str) -> Option<AgentId> {
        AgentId::ALL.into_iter().find(|a| a.as_str() == s)
    }

    fn cli_names(self) -> &'static [&'static str] {
        match self {
            AgentId::ClaudeCode => &["claude.exe", "claude.cmd", "claude"],
            AgentId::Codex => &["codex.exe", "codex.cmd", "codex"],
            AgentId::QwenCode => &["qwen.exe", "qwen.cmd", "qwen"],
        }
    }
}

/// An MCP server registered at an agent (user scope).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct McpEntry {
    /// Name.
    pub name: String,
    /// Program of a stdio server.
    pub command: Option<String>,
    /// Its arguments.
    pub args: Vec<String>,
    /// Its environment.
    pub env: BTreeMap<String, String>,
    /// A local process (not a URL).
    pub stdio: bool,
}

/// How the broker is registered at an agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// Registered with the path of the installed program.
    Connected,
    /// Not registered.
    NotConnected,
    /// A broker entry that points elsewhere (an old path, other arguments).
    Stale,
    /// The name `vaultwarden-mcp-broker` is used by something that is not the broker.
    Foreign,
}

/// Why an operation on an agent failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentError {
    /// The CLI was not found.
    NotInstalled,
    /// The name is used by another program.
    NameTaken,
    /// The configuration cannot be read.
    Unreadable(String),
    /// The CLI failed; the text is already cleaned.
    CliFailed(String),
    /// The CLI did not finish in time.
    CliTimeout,
    /// The CLI reported success, but the entry is not there.
    NotRegistered,
    /// A name, path or argument that must not be passed to a CLI.
    Invalid(String),
    /// The agent does not support the operation.
    Unsupported(String),
    /// No such entry.
    NotFound,
}

impl AgentError {
    /// Stable code for the window.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            AgentError::NotInstalled => "not_installed",
            AgentError::NameTaken => "name_taken",
            AgentError::Unreadable(_) => "config_unreadable",
            AgentError::CliFailed(_) => "cli_failed",
            AgentError::CliTimeout => "cli_timeout",
            AgentError::NotRegistered => "not_registered",
            AgentError::Invalid(_) => "invalid",
            AgentError::Unsupported(_) => "unsupported",
            AgentError::NotFound => "not_found",
        }
    }
}

impl std::fmt::Display for AgentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AgentError::NotInstalled => f.write_str("Программа не найдена на этом компьютере"),
            AgentError::NameTaken => f.write_str(
                "Имя vaultwarden-mcp-broker занято другой записью агента. Брокер её не трогает: удалите или переименуйте её вручную",
            ),
            AgentError::Unreadable(e) => write!(f, "Не удалось прочитать настройки агента: {e}"),
            AgentError::CliFailed(e) => {
                if e.is_empty() {
                    f.write_str("Команда агента завершилась с ошибкой")
                } else {
                    write!(f, "Команда агента завершилась с ошибкой: {e}")
                }
            }
            AgentError::CliTimeout => {
                f.write_str("Команда агента не завершилась вовремя и остановлена")
            }
            AgentError::NotRegistered => f.write_str(
                "Команда агента выполнена, но запись в его настройках не появилась. Обновите агент и повторите",
            ),
            AgentError::Invalid(e) => write!(f, "Недопустимое значение: {e}"),
            AgentError::Unsupported(e) => f.write_str(e),
            AgentError::NotFound => f.write_str("Такой записи нет"),
        }
    }
}

impl std::error::Error for AgentError {}

/// What an operation did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Done now.
    Changed,
    /// Nothing to do: the state was already as asked.
    Already,
    /// A stale entry was replaced.
    Repaired,
}

/// The result of an operation, with the exact CLI calls (also in a dry run).
#[derive(Clone, Debug)]
pub struct Done {
    /// What happened (in a dry run: what would).
    pub outcome: Outcome,
    /// The CLI calls, as text for a human.
    pub commands: Vec<String>,
}

fn dirs_from_path() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default()
}

fn version_key(name: &str) -> Vec<u64> {
    name.split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.parse().ok())
        .collect()
}

/// Subdirectories of `dir` that hold `file`, the newest first (by version in the name, then by time).
fn newest_in_subdirs(dir: &Path, file: &str) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<(Vec<u64>, std::time::SystemTime, PathBuf)> = rd
        .filter_map(Result::ok)
        .filter_map(|e| {
            let p = e.path().join(file);
            let md = std::fs::metadata(&p).ok()?;
            if !md.is_file() {
                return None;
            }
            Some((
                version_key(&e.file_name().to_string_lossy()),
                md.modified().unwrap_or(std::time::UNIX_EPOCH),
                p,
            ))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    v.into_iter().map(|x| x.2).collect()
}

/// The CLI of an agent: the directories of `PATH` first, then the places where the installers put it
/// (`%APPDATA%\Claude\claude-code\<newest version>`, `%LOCALAPPDATA%\OpenAI\Codex\bin\<hash>`, `%APPDATA%\npm`).
#[must_use]
pub fn find_cli(cfg: &Config, id: AgentId) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut dirs: Vec<PathBuf> = match &cfg.cli_dirs {
        Some(d) => d.clone(),
        None => dirs_from_path(),
    };
    if cfg.cli_dirs.is_none() {
        match id {
            AgentId::ClaudeCode => {
                found.extend(newest_in_subdirs(
                    &cfg.appdata.join("Claude").join("claude-code"),
                    "claude.exe",
                ));
                dirs.push(cfg.home.join(".local").join("bin"));
            }
            AgentId::Codex => {
                found.extend(newest_in_subdirs(
                    &cfg.local_appdata.join("OpenAI").join("Codex").join("bin"),
                    "codex.exe",
                ));
                dirs.push(cfg.appdata.join("npm"));
            }
            AgentId::QwenCode => dirs.push(cfg.appdata.join("npm")),
        }
    }
    let mut ordered: Vec<PathBuf> = Vec::new();
    for d in &dirs {
        for n in id.cli_names() {
            ordered.push(d.join(n));
        }
    }
    ordered.extend(found);
    ordered
        .into_iter()
        .find(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0))
}

/// The version printed by `<cli> --version`, if it looks like one.
#[must_use]
pub fn cli_version(cfg: &Config, cli_path: &Path) -> Option<String> {
    let out = cli::run(
        cli_path,
        &["--version".to_string()],
        std::time::Duration::from_secs(8),
    )
    .ok()?;
    if !out.success() {
        return None;
    }
    out.stdout
        .split_whitespace()
        .find(|t| {
            t.chars().next().is_some_and(|c| c.is_ascii_digit())
                && t.chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".-+_".contains(c))
        })
        .map(|t| cli::sanitize(t, &cfg.home))
}

fn claude_json(cfg: &Config) -> PathBuf {
    match std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()) {
        Some(d) => PathBuf::from(d).join(".claude.json"),
        None => cfg.home.join(".claude.json"),
    }
}

fn codex_toml(cfg: &Config) -> PathBuf {
    match std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
        Some(d) => PathBuf::from(d).join("config.toml"),
        None => cfg.home.join(".codex").join("config.toml"),
    }
}

fn qwen_json(cfg: &Config) -> PathBuf {
    cfg.home.join(".qwen").join("settings.json")
}

/// The configuration file of an agent that holds its user-scope MCP servers.
#[must_use]
pub fn config_path(cfg: &Config, id: AgentId) -> PathBuf {
    match id {
        AgentId::ClaudeCode => claude_json(cfg),
        AgentId::Codex => codex_toml(cfg),
        AgentId::QwenCode => qwen_json(cfg),
    }
}

fn entry_from_json(name: &str, v: &Value) -> McpEntry {
    let command = v.get("command").and_then(Value::as_str).map(str::to_string);
    let kind = v.get("type").and_then(Value::as_str).unwrap_or("stdio");
    let remote = v.get("url").is_some() || v.get("httpUrl").is_some();
    McpEntry {
        name: name.to_string(),
        stdio: command.is_some() && kind == "stdio" && !remote,
        command,
        args: v
            .get("args")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        env: v
            .get("env")
            .and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .filter_map(|(k, x)| x.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn read_text(path: &Path) -> Result<Option<String>, AgentError> {
    match std::fs::read(path) {
        Ok(b) => Ok(Some(String::from_utf8_lossy(&b).into_owned())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(AgentError::Unreadable("файл недоступен".into())),
    }
}

/// The MCP servers of an agent at user scope. Read only.
///
/// # Errors
/// When the file exists but cannot be read or parsed.
pub fn read_entries(cfg: &Config, id: AgentId) -> Result<Vec<McpEntry>, AgentError> {
    let path = config_path(cfg, id);
    let Some(text) = read_text(&path)? else {
        return Ok(Vec::new());
    };
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    match id {
        AgentId::ClaudeCode | AgentId::QwenCode => {
            let v: Value = serde_json::from_str(&text)
                .map_err(|_| AgentError::Unreadable("файл не разобран".into()))?;
            Ok(v.get("mcpServers")
                .and_then(Value::as_object)
                .map(|o| o.iter().map(|(k, x)| entry_from_json(k, x)).collect())
                .unwrap_or_default())
        }
        AgentId::Codex => {
            let t: toml::Table = text
                .parse()
                .map_err(|_| AgentError::Unreadable("файл не разобран".into()))?;
            let Some(servers) = t.get("mcp_servers").and_then(toml::Value::as_table) else {
                return Ok(Vec::new());
            };
            Ok(servers
                .iter()
                .map(|(name, x)| {
                    let command = x
                        .get("command")
                        .and_then(toml::Value::as_str)
                        .map(str::to_string);
                    McpEntry {
                        name: name.clone(),
                        stdio: command.is_some() && x.get("url").is_none(),
                        command,
                        args: x
                            .get("args")
                            .and_then(toml::Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(|y| y.as_str().map(str::to_string))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        env: x
                            .get("env")
                            .and_then(toml::Value::as_table)
                            .map(|o| {
                                o.iter()
                                    .filter_map(|(k, y)| {
                                        y.as_str().map(|s| (k.clone(), s.to_string()))
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    }
                })
                .collect())
        }
    }
}

fn file_stem_lower(p: &str) -> String {
    let name = p.rsplit(['\\', '/']).next().unwrap_or(p).to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

/// A program that is the broker (by file name), wherever it lies.
#[must_use]
pub fn is_broker_command(command: &str) -> bool {
    file_stem_lower(command) == "vaultwarden-mcp-broker"
}

/// How `entries` register the broker relative to the program `exe`.
#[must_use]
pub fn link_state(entries: &[McpEntry], exe: &Path) -> Link {
    let Some(e) = entries.iter().find(|e| e.name == SERVER_NAME) else {
        return Link::NotConnected;
    };
    let Some(cmd) = e.command.as_deref().filter(|_| e.stdio) else {
        return Link::Foreign;
    };
    if !is_broker_command(cmd) {
        return Link::Foreign;
    }
    if daemon::sys::same_path(Path::new(cmd), exe) && e.args == ["mcp"] {
        Link::Connected
    } else {
        Link::Stale
    }
}

/// Arguments of the CLI that register a server.
#[must_use]
pub fn add_args(
    id: AgentId,
    name: &str,
    command: &str,
    args: &[String],
    env: &BTreeMap<String, String>,
) -> Vec<String> {
    let s = |x: &str| x.to_string();
    let mut v = vec![s("mcp"), s("add")];
    match id {
        AgentId::ClaudeCode => {
            v.extend([s("--scope"), s("user"), s(name)]);
            for (k, val) in env {
                v.extend([s("-e"), format!("{k}={val}")]);
            }
            v.push(s("--"));
        }
        AgentId::Codex => {
            v.push(s(name));
            for (k, val) in env {
                v.extend([s("--env"), format!("{k}={val}")]);
            }
            v.push(s("--"));
        }
        AgentId::QwenCode => {
            v.extend([s("--scope"), s("user"), s(name)]);
        }
    }
    v.push(s(command));
    v.extend(args.iter().cloned());
    v
}

/// Arguments of the CLI that remove a server.
#[must_use]
pub fn remove_args(id: AgentId, name: &str) -> Vec<String> {
    let s = |x: &str| x.to_string();
    match id {
        AgentId::ClaudeCode => vec![s("mcp"), s("remove"), s(name), s("--scope"), s("user")],
        AgentId::Codex => vec![s("mcp"), s("remove"), s(name)],
        AgentId::QwenCode => vec![s("mcp"), s("remove"), s("--scope"), s("user"), s(name)],
    }
}

/// A name that may be passed to a CLI.
#[must_use]
pub fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

/// A path or argument without characters that a CLI wrapper (`.cmd`) could misread.
fn valid_arg(a: &str) -> bool {
    !a.contains(['\0', '\r', '\n'])
}

fn quote(a: &str) -> String {
    if a.is_empty() || a.contains([' ', '\t', '"']) {
        format!("\"{}\"", a.replace('"', "\\\""))
    } else {
        a.to_string()
    }
}

/// A CLI call as text (for plans and logs). Values of `KEY=VALUE` pairs after `-e`/`--env` are hidden.
#[must_use]
pub fn display_command(cli_path: &Path, args: &[String]) -> String {
    let stem = file_stem_lower(&cli_path.to_string_lossy());
    let mut out = vec![stem];
    let mut hide = false;
    for a in args {
        if hide {
            let k = a.split('=').next().unwrap_or("");
            out.push(format!("{k}=…"));
            hide = false;
            continue;
        }
        hide = a == "-e" || a == "--env";
        out.push(quote(a));
    }
    out.join(" ")
}

/// Runs a CLI call and turns the result into an error.
///
/// # Errors
/// [`AgentError::CliFailed`], [`AgentError::CliTimeout`], [`AgentError::Invalid`].
pub fn run_cli(cfg: &Config, cli_path: &Path, args: &[String]) -> Result<(), AgentError> {
    if !args.iter().all(|a| valid_arg(a)) {
        return Err(AgentError::Invalid(
            "аргумент с управляющими символами".into(),
        ));
    }
    match cli::run(cli_path, args, cfg.cli_timeout) {
        Ok(o) if o.timed_out => Err(AgentError::CliTimeout),
        Ok(o) if o.success() => Ok(()),
        Ok(o) => {
            let text = if o.stderr.trim().is_empty() {
                &o.stdout
            } else {
                &o.stderr
            };
            Err(AgentError::CliFailed(cli::sanitize(text, &cfg.home)))
        }
        Err(e) => Err(AgentError::CliFailed(cli::sanitize(
            &e.to_string(),
            &cfg.home,
        ))),
    }
}

/// Registers the broker at an agent through its CLI. Idempotent: an existing correct entry is left alone, a
/// stale one is replaced, a foreign one with the same name is not touched.
///
/// # Errors
/// See [`AgentError`].
pub fn connect(cfg: &Config, id: AgentId, exe: &Path, dry: bool) -> Result<Done, AgentError> {
    let cli_path = find_cli(cfg, id).ok_or(AgentError::NotInstalled)?;
    let exe_s = exe.to_string_lossy().into_owned();
    if !valid_arg(&exe_s) {
        return Err(AgentError::Invalid("путь к программе".into()));
    }
    let entries = read_entries(cfg, id)?;
    let (outcome, remove) = match link_state(&entries, exe) {
        Link::Connected => {
            return Ok(Done {
                outcome: Outcome::Already,
                commands: Vec::new(),
            });
        }
        Link::Foreign => return Err(AgentError::NameTaken),
        Link::Stale => (Outcome::Repaired, true),
        Link::NotConnected => (Outcome::Changed, false),
    };
    let mut calls: Vec<Vec<String>> = Vec::new();
    if remove {
        calls.push(remove_args(id, SERVER_NAME));
    }
    calls.push(add_args(
        id,
        SERVER_NAME,
        &exe_s,
        &["mcp".to_string()],
        &BTreeMap::new(),
    ));
    let commands = calls
        .iter()
        .map(|c| display_command(&cli_path, c))
        .collect();
    if !dry {
        for c in &calls {
            run_cli(cfg, &cli_path, c)?;
        }
        if link_state(&read_entries(cfg, id)?, exe) != Link::Connected {
            return Err(AgentError::NotRegistered);
        }
    }
    Ok(Done { outcome, commands })
}

/// Removes the broker's own entry (and only it) from an agent.
///
/// # Errors
/// See [`AgentError`].
pub fn disconnect(cfg: &Config, id: AgentId, dry: bool) -> Result<Done, AgentError> {
    let cli_path = find_cli(cfg, id).ok_or(AgentError::NotInstalled)?;
    let entries = read_entries(cfg, id)?;
    let Some(e) = entries.iter().find(|e| e.name == SERVER_NAME) else {
        return Ok(Done {
            outcome: Outcome::Already,
            commands: Vec::new(),
        });
    };
    if !e.command.as_deref().is_some_and(is_broker_command) {
        return Err(AgentError::NameTaken);
    }
    let call = remove_args(id, SERVER_NAME);
    let commands = vec![display_command(&cli_path, &call)];
    if !dry {
        run_cli(cfg, &cli_path, &call)?;
        if read_entries(cfg, id)?.iter().any(|e| e.name == SERVER_NAME) {
            return Err(AgentError::NotRegistered);
        }
    }
    Ok(Done {
        outcome: Outcome::Changed,
        commands,
    })
}

/// The state of one agent for the window and `agents status`.
#[derive(Clone, Debug)]
pub struct Status {
    /// Which agent.
    pub id: AgentId,
    /// Its CLI.
    pub cli: Option<PathBuf>,
    /// How the broker is registered.
    pub link: Result<Link, AgentError>,
}

/// Reads the state of an agent (no CLI is started).
#[must_use]
pub fn status(cfg: &Config, id: AgentId, exe: &Path) -> Status {
    let cli = find_cli(cfg, id);
    let link = read_entries(cfg, id).map(|e| link_state(&e, exe));
    Status { id, cli, link }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arg_shapes() {
        let a = add_args(
            AgentId::ClaudeCode,
            "vaultwarden-mcp-broker",
            r"C:\b\vaultwarden-mcp-broker.exe",
            &["mcp".into()],
            &BTreeMap::new(),
        );
        assert_eq!(
            a,
            [
                "mcp",
                "add",
                "--scope",
                "user",
                "vaultwarden-mcp-broker",
                "--",
                r"C:\b\vaultwarden-mcp-broker.exe",
                "mcp"
            ]
        );
        let c = add_args(
            AgentId::Codex,
            "x",
            "npx",
            &["-y".into()],
            &BTreeMap::from([("K".into(), "V".into())]),
        );
        assert_eq!(c, ["mcp", "add", "x", "--env", "K=V", "--", "npx", "-y"]);
        assert_eq!(
            display_command(Path::new("C:/x/codex.exe"), &c),
            "codex mcp add x --env K=… -- npx -y"
        );
    }

    #[test]
    fn broker_names() {
        assert!(is_broker_command(r"C:\Users\a\vaultwarden-mcp-broker.exe"));
        assert!(is_broker_command("/usr/bin/vaultwarden-mcp-broker"));
        assert!(!is_broker_command("npx"));
        assert!(valid_name("playwright"));
        assert!(!valid_name("a b"));
        assert!(!valid_name("a;b"));
    }
}
