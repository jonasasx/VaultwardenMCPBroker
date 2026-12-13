//! "Protect password entry in Playwright MCP and others": a stdio MCP server that an agent already has is
//! re-registered through the agent's CLI as `vaultwarden-mcp-broker wrap -- <original command>`. The original entry is
//! saved first (a private file in the data directory) so that `unwrap` and a failed step restore it.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::agents::{
    AgentError, AgentId, Done, McpEntry, Outcome, add_args, display_command, find_cli,
    is_broker_command, read_entries, remove_args, run_cli, valid_name,
};
use crate::config::{Config, SERVER_NAME};

/// A server that can be wrapped, or is wrapped.
#[derive(Clone, Debug)]
pub struct Candidate {
    /// `<agent>:<name>`.
    pub id: String,
    /// The agent.
    pub agent: AgentId,
    /// Name of the server at the agent.
    pub name: String,
    /// Name for the user.
    pub label: String,
    /// The command with secret-looking arguments hidden.
    pub preview: String,
    /// Already wrapped.
    pub wrapped: bool,
    /// Why it cannot be wrapped.
    pub unsupported: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Backup {
    id: String,
    agent: String,
    name: String,
    command: String,
    args: Vec<String>,
    env: BTreeMap<String, String>,
}

fn backups_path(cfg: &Config) -> std::path::PathBuf {
    cfg.data.dir.join("wrap-backups.json")
}

fn load_backups(cfg: &Config) -> Vec<Backup> {
    std::fs::read(backups_path(cfg))
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<Backup>>(&b).ok())
        .unwrap_or_default()
}

fn save_backups(cfg: &Config, v: &[Backup]) -> Result<(), AgentError> {
    let p = backups_path(cfg);
    if v.is_empty() {
        let _ = daemon::fsutil::wipe_and_remove(&p);
        return Ok(());
    }
    daemon::fsutil::ensure_private_dir(&cfg.data.dir)
        .and_then(|()| {
            daemon::fsutil::write_private(&p, &serde_json::to_vec(v).unwrap_or_default())
        })
        .map_err(|_| AgentError::Unreadable("не удалось сохранить резервную копию записи".into()))
}

fn is_wrapped(e: &McpEntry) -> bool {
    e.stdio
        && e.name != SERVER_NAME
        && e.command.as_deref().is_some_and(is_broker_command)
        && e.args.first().map(String::as_str) == Some("wrap")
}

/// The command after the `--` of a wrapped entry.
fn original_of(e: &McpEntry) -> Option<(String, Vec<String>)> {
    let i = e.args.iter().position(|a| a == "--")?;
    let rest = &e.args[i + 1..];
    let (c, a) = rest.split_first()?;
    Some((c.clone(), a.to_vec()))
}

fn looks_secret(s: &str) -> bool {
    let l = s.to_lowercase();
    [
        "token", "key", "secret", "password", "passwd", "auth", "cookie", "bearer",
    ]
    .iter()
    .any(|k| l.contains(k))
}

fn preview(command: &str, args: &[String]) -> String {
    let base = command.rsplit(['\\', '/']).next().unwrap_or(command);
    let mut parts = vec![base.to_string()];
    let mut hide_next = false;
    for a in args.iter().take(8) {
        if hide_next {
            parts.push("…".into());
            hide_next = false;
        } else if let Some((k, _)) = a.split_once('=')
            && looks_secret(k)
        {
            parts.push(format!("{k}=…"));
        } else if a.starts_with('-') && looks_secret(a) {
            parts.push(a.clone());
            hide_next = true;
        } else {
            parts.push(a.chars().take(60).collect());
        }
    }
    parts.join(" ").chars().take(160).collect()
}

fn label(name: &str, command: &str, args: &[String]) -> String {
    let hay = format!("{name} {command} {}", args.join(" ")).to_lowercase();
    if hay.contains("playwright") {
        "Браузер агента".into()
    } else {
        name.to_string()
    }
}

fn parse_id(id: &str) -> Result<(AgentId, String), AgentError> {
    let (a, n) = id
        .split_once(':')
        .ok_or_else(|| AgentError::Invalid("идентификатор записи".into()))?;
    let agent = AgentId::parse(a).ok_or_else(|| AgentError::Invalid("агент".into()))?;
    if !valid_name(n) {
        return Err(AgentError::Invalid("имя записи".into()));
    }
    Ok((agent, n.to_string()))
}

fn supported(agent: AgentId) -> Result<(), AgentError> {
    if agent == AgentId::QwenCode {
        return Err(AgentError::Unsupported(
            "Для Qwen Code обёртка пока не поддерживается".into(),
        ));
    }
    Ok(())
}

/// Servers of all installed agents that can be wrapped, and those already wrapped. Read only.
#[must_use]
pub fn candidates(cfg: &Config) -> Vec<Candidate> {
    let mut out = Vec::new();
    for agent in AgentId::ALL {
        if find_cli(cfg, agent).is_none() {
            continue;
        }
        let Ok(entries) = read_entries(cfg, agent) else {
            continue;
        };
        for e in entries {
            if e.name == SERVER_NAME || !e.stdio {
                continue;
            }
            let wrapped = is_wrapped(&e);
            let (command, args) = if wrapped {
                match original_of(&e) {
                    Some(x) => x,
                    None => continue,
                }
            } else {
                (e.command.clone().unwrap_or_default(), e.args.clone())
            };
            if !wrapped && is_broker_command(&command) {
                continue;
            }
            let unsupported = if !valid_name(&e.name) {
                Some("Имя записи содержит недопустимые символы".to_string())
            } else {
                supported(agent).err().map(|e| e.to_string())
            };
            out.push(Candidate {
                id: format!("{}:{}", agent.as_str(), e.name),
                agent,
                label: label(&e.name, &command, &args),
                preview: preview(&command, &args),
                name: e.name,
                wrapped,
                unsupported,
            });
        }
    }
    out
}

fn fail_text(e: &AgentError) -> String {
    match e {
        AgentError::CliFailed(t) => t.clone(),
        other => other.to_string(),
    }
}

fn restore(
    cfg: &Config,
    cli_path: &Path,
    agent: AgentId,
    name: &str,
    command: &str,
    args: &[String],
    env: &BTreeMap<String, String>,
) -> bool {
    let _ = run_cli(cfg, cli_path, &remove_args(agent, name));
    run_cli(cfg, cli_path, &add_args(agent, name, command, args, env)).is_ok()
}

/// Wraps a server of an agent.
///
/// # Errors
/// See [`AgentError`]; after a failed step the original entry is restored and the error says so.
pub fn wrap(cfg: &Config, id: &str, exe: &Path, dry: bool) -> Result<Done, AgentError> {
    let (agent, name) = parse_id(id)?;
    supported(agent)?;
    if name == SERVER_NAME {
        return Err(AgentError::Invalid("это запись самого брокера".into()));
    }
    let cli_path = find_cli(cfg, agent).ok_or(AgentError::NotInstalled)?;
    let entries = read_entries(cfg, agent)?;
    let e = entries
        .iter()
        .find(|e| e.name == name)
        .ok_or(AgentError::NotFound)?;
    if is_wrapped(e) {
        return Ok(Done {
            outcome: Outcome::Already,
            commands: Vec::new(),
        });
    }
    let command = match (&e.command, e.stdio) {
        (Some(c), true) if !is_broker_command(c) => c.clone(),
        (_, false) => {
            return Err(AgentError::Unsupported(
                "Обернуть можно только локальный сервер, запускаемый командой".into(),
            ));
        }
        _ => return Err(AgentError::Invalid("запись принадлежит брокеру".into())),
    };
    if e.env
        .keys()
        .any(|k| k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
    {
        return Err(AgentError::Invalid("имя переменной окружения".into()));
    }
    let exe_s = exe.to_string_lossy().into_owned();
    let mut wrapped_args = vec![
        "wrap".to_string(),
        "--name".into(),
        name.clone(),
        "--".into(),
        command.clone(),
    ];
    wrapped_args.extend(e.args.iter().cloned());
    let rm = remove_args(agent, &name);
    let add = add_args(agent, &name, &exe_s, &wrapped_args, &e.env);
    let commands = vec![
        display_command(&cli_path, &rm),
        display_command(&cli_path, &add),
    ];
    if dry {
        return Ok(Done {
            outcome: Outcome::Changed,
            commands,
        });
    }
    let mut backups = load_backups(cfg);
    backups.retain(|b| b.id != id);
    backups.push(Backup {
        id: id.to_string(),
        agent: agent.as_str().into(),
        name: name.clone(),
        command: command.clone(),
        args: e.args.clone(),
        env: e.env.clone(),
    });
    save_backups(cfg, &backups)?;
    let step = run_cli(cfg, &cli_path, &rm).and_then(|()| run_cli(cfg, &cli_path, &add));
    let verified = step.is_ok()
        && read_entries(cfg, agent)?
            .iter()
            .any(|x| x.name == name && is_wrapped(x));
    if !verified {
        let err = step.err().unwrap_or(AgentError::NotRegistered);
        let back = restore(cfg, &cli_path, agent, &name, &command, &e.args, &e.env);
        if back {
            backups.retain(|b| b.id != id);
            save_backups(cfg, &backups)?;
            return Err(AgentError::CliFailed(format!(
                "{}. Исходная запись восстановлена",
                fail_text(&err)
            )));
        }
        return Err(AgentError::CliFailed(format!(
            "{}. Исходную запись не удалось восстановить автоматически: резервная копия сохранена, выполните «vaultwarden-mcp-broker agents unwrap {id}»",
            fail_text(&err)
        )));
    }
    Ok(Done {
        outcome: Outcome::Changed,
        commands,
    })
}

/// Restores the original entry of a wrapped server.
///
/// # Errors
/// See [`AgentError`].
pub fn unwrap(cfg: &Config, id: &str, exe: &Path, dry: bool) -> Result<Done, AgentError> {
    let (agent, name) = parse_id(id)?;
    let cli_path = find_cli(cfg, agent).ok_or(AgentError::NotInstalled)?;
    let entries = read_entries(cfg, agent)?;
    let mut backups = load_backups(cfg);
    let entry = entries.iter().find(|e| e.name == name);
    let Some(e) = entry.filter(|e| is_wrapped(e)) else {
        // nothing is wrapped any more: only the stale backup goes
        if backups.iter().any(|b| b.id == id) && !dry {
            backups.retain(|b| b.id != id);
            save_backups(cfg, &backups)?;
        }
        return if entry.is_some() || backups.iter().any(|b| b.id == id) {
            Ok(Done {
                outcome: Outcome::Already,
                commands: Vec::new(),
            })
        } else {
            Err(AgentError::NotFound)
        };
    };
    let (command, args, env) = match backups.iter().find(|b| b.id == id) {
        Some(b) => (b.command.clone(), b.args.clone(), b.env.clone()),
        None => {
            let (c, a) = original_of(e).ok_or(AgentError::NotFound)?;
            (c, a, e.env.clone())
        }
    };
    let rm = remove_args(agent, &name);
    let add = add_args(agent, &name, &command, &args, &env);
    let commands = vec![
        display_command(&cli_path, &rm),
        display_command(&cli_path, &add),
    ];
    if dry {
        return Ok(Done {
            outcome: Outcome::Changed,
            commands,
        });
    }
    let step = run_cli(cfg, &cli_path, &rm).and_then(|()| run_cli(cfg, &cli_path, &add));
    let verified = step.is_ok()
        && read_entries(cfg, agent)?.iter().any(|x| {
            x.name == name && !is_wrapped(x) && x.command.as_deref() == Some(command.as_str())
        });
    if !verified {
        let err = step.err().unwrap_or(AgentError::NotRegistered);
        // put the wrapped entry back so that the agent keeps a working server
        let mut wa = vec![
            "wrap".to_string(),
            "--name".into(),
            name.clone(),
            "--".into(),
            command.clone(),
        ];
        wa.extend(args.iter().cloned());
        let back = restore(
            cfg,
            &cli_path,
            agent,
            &name,
            &exe.to_string_lossy(),
            &wa,
            &env,
        );
        return Err(AgentError::CliFailed(format!(
            "{}. {}",
            fail_text(&err),
            if back {
                "Запись оставлена под защитой брокера"
            } else {
                "Резервная копия сохранена"
            }
        )));
    }
    backups.retain(|b| b.id != id);
    save_backups(cfg, &backups)?;
    Ok(Done {
        outcome: Outcome::Changed,
        commands,
    })
}

/// Ids of all wrapped servers of installed agents.
#[must_use]
pub fn wrapped_ids(cfg: &Config) -> Vec<String> {
    candidates(cfg)
        .into_iter()
        .filter(|c| c.wrapped)
        .map(|c| c.id)
        .collect()
}
