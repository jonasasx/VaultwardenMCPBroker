//! The terminal commands: `unlock`, `watch`, `approvals`, `approve`, `log`, `decisions`, `settings`, `status`,
//! `send`, `receive` (docs/cli.md). The arguments are read here; the work is in the `cli` crate.

use std::collections::HashMap;

use cli::commands::{DecisionsCmd, LogOpts, SettingsCmd};
use cli::transfer::{ReceiveOpts, SendOpts, SshSpec};
use cli::unlock::UnlockOpts;
use cli::watch::WatchOpts;
use cli::{EXIT_USAGE, StdTerm, Term};

use super::{Spec, daemon_client, data_paths, flag_bool};

const UNLOCK_FLAGS: [Spec; 5] = [
    ("server", false),
    ("email", false),
    ("days", false),
    ("password-stdin", true),
    ("data-dir", false),
];
const DATA_ONLY: [Spec; 1] = [("data-dir", false)];
const LOG_FLAGS: [Spec; 7] = [
    ("since", false),
    ("follow", true),
    ("agent", false),
    ("result", false),
    ("limit", false),
    ("data-dir", false),
    ("f", true),
];
const SEND_FLAGS: [Spec; 3] = [("days", false), ("remote-bin", false), ("data-dir", false)];
const RECEIVE_FLAGS: [Spec; 2] = [("days", false), ("data-dir", false)];

/// The usage of the terminal commands.
pub const USAGE: &str = "терминал (docs/cli.md):
  vaultwarden-mcp-broker unlock [--server URL] [--email E] [--days N] [--password-stdin]
  vaultwarden-mcp-broker watch                            запросы агентов в терминале
  vaultwarden-mcp-broker approvals                        список ожидающих запросов
  vaultwarden-mcp-broker approve <номер> once|always|deny
  vaultwarden-mcp-broker log [--since 1h] [--follow] [--agent X] [--result ok|denied|error] [--limit N]
  vaultwarden-mcp-broker decisions [list | revoke <номер> | revoke-all]
  vaultwarden-mcp-broker settings [get [ключ] | set <ключ> <значение>]
  vaultwarden-mcp-broker status | lock
  vaultwarden-mcp-broker send <ssh-цель> [--days N] [--remote-bin путь] [-- аргументы ssh]
  vaultwarden-mcp-broker receive [--days N]               (запускает send по ssh)";

/// Flags with their values, the words that are not flags, and the tail after `--`.
type Split = (HashMap<String, String>, Vec<String>, Vec<String>);

/// Splits arguments into flags (with values where the spec says so) and the words that are not flags. Everything
/// after `--` goes to the second list untouched.
fn split(args: &[String], specs: &[&[Spec]]) -> Result<Split, String> {
    let mut flags = HashMap::new();
    let mut words = Vec::new();
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            rest = args[i + 1..].to_vec();
            break;
        }
        let Some(name) = a
            .strip_prefix("--")
            .or_else(|| a.strip_prefix('-'))
            .filter(|n| !n.is_empty())
        else {
            words.push(a.clone());
            i += 1;
            continue;
        };
        let (name, inline) = match name.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (name, None),
        };
        let spec = specs
            .iter()
            .flat_map(|s| s.iter())
            .find(|(n, _)| *n == name)
            .ok_or_else(|| format!("неизвестный флаг --{name}"))?;
        let value = match (inline, spec.1) {
            (Some(v), _) => v,
            (None, true) => "true".to_string(),
            (None, false) => {
                i += 1;
                args.get(i)
                    .cloned()
                    .ok_or_else(|| format!("флагу --{name} нужно значение"))?
            }
        };
        flags.insert(name.to_string(), value);
        i += 1;
    }
    Ok((flags, words, rest))
}

fn usage(term: &mut StdTerm, why: &str) -> i32 {
    term.err(&format!("vaultwarden-mcp-broker: {why}\n{USAGE}\n"));
    EXIT_USAGE
}

fn number(flags: &HashMap<String, String>, name: &str) -> Result<Option<u32>, String> {
    match flags.get(name) {
        None => Ok(None),
        Some(v) => v
            .trim()
            .parse::<u32>()
            .map(Some)
            .map_err(|_| format!("--{name}: нужно целое число")),
    }
}

/// Runs a terminal command; `None`: it is not one of them.
pub(crate) async fn run(cmd: &str, args: &[String]) -> Option<i32> {
    let mut term = StdTerm::new();
    let code = match cmd {
        "unlock" => unlock(args, &mut term).await,
        "watch" => watch(args, &mut term).await,
        "approvals" => approvals(args, &mut term).await,
        "approve" => approve(args, &mut term).await,
        "log" => log(args, &mut term).await,
        "decisions" => decisions(args, &mut term).await,
        "settings" => settings(args, &mut term).await,
        "status" => status(args, &mut term).await,
        "send" => send(args, &mut term).await,
        "receive" => receive(args, &mut term).await,
        _ => return None,
    };
    Some(code)
}

async fn approvals(args: &[String], term: &mut StdTerm) -> i32 {
    let (flags, words, _) = match split(args, &[&DATA_ONLY]) {
        Ok(x) => x,
        Err(e) => return usage(term, &e),
    };
    if !words.is_empty() {
        return usage(term, "лишние аргументы");
    }
    let c = daemon_client(&flags, &data_paths(&flags), true);
    cli::commands::approvals(&c, term).await
}

async fn status(args: &[String], term: &mut StdTerm) -> i32 {
    let (flags, words, _) = match split(args, &[&DATA_ONLY]) {
        Ok(x) => x,
        Err(e) => return usage(term, &e),
    };
    if !words.is_empty() {
        return usage(term, "лишние аргументы");
    }
    // `status` does not start a daemon that is not running
    let c = daemon_client(&flags, &data_paths(&flags), false);
    cli::commands::status(&c, term).await
}

async fn unlock(args: &[String], term: &mut StdTerm) -> i32 {
    let (flags, words, _) = match split(args, &[&UNLOCK_FLAGS]) {
        Ok(x) => x,
        Err(e) => return usage(term, &e),
    };
    if !words.is_empty() {
        return usage(
            term,
            "лишние аргументы: пароль не передаётся в командной строке, его спросит сама команда",
        );
    }
    let days = match number(&flags, "days") {
        Ok(d) => d,
        Err(e) => return usage(term, &e),
    };
    let Ok(password_stdin) = flag_bool(&flags, "password-stdin", false) else {
        return usage(term, "--password-stdin: true или false");
    };
    let c = daemon_client(&flags, &data_paths(&flags), true);
    let opts = UnlockOpts {
        server: flags.get("server").cloned(),
        email: flags.get("email").cloned(),
        days,
        password_stdin,
    };
    cli::unlock::run(&c, term, &opts).await
}

async fn watch(args: &[String], term: &mut StdTerm) -> i32 {
    let (flags, words, _) = match split(args, &[&DATA_ONLY]) {
        Ok(x) => x,
        Err(e) => return usage(term, &e),
    };
    if !words.is_empty() {
        return usage(term, "лишние аргументы");
    }
    let c = daemon_client(&flags, &data_paths(&flags), true);
    let opts = WatchOpts::default();
    tokio::select! {
        code = cli::watch::run(&c, term, &opts) => code,
        _ = tokio::signal::ctrl_c() => {
            println!("\nСлежение остановлено.");
            cli::EXIT_OK
        }
    }
}

async fn approve(args: &[String], term: &mut StdTerm) -> i32 {
    let (flags, words, _) = match split(args, &[&DATA_ONLY]) {
        Ok(x) => x,
        Err(e) => return usage(term, &e),
    };
    let [id, decision] = words.as_slice() else {
        return usage(term, "approve <номер> once|always|deny");
    };
    let c = daemon_client(&flags, &data_paths(&flags), true);
    cli::commands::approve(&c, term, id, decision).await
}

async fn log(args: &[String], term: &mut StdTerm) -> i32 {
    let (flags, words, _) = match split(args, &[&LOG_FLAGS]) {
        Ok(x) => x,
        Err(e) => return usage(term, &e),
    };
    if !words.is_empty() {
        return usage(term, "лишние аргументы");
    }
    let limit = match number(&flags, "limit") {
        Ok(l) => l,
        Err(e) => return usage(term, &e),
    };
    let follow = flag_bool(&flags, "follow", false).unwrap_or(false)
        || flag_bool(&flags, "f", false).unwrap_or(false);
    let opts = LogOpts {
        since: flags.get("since").cloned(),
        follow,
        agent: flags.get("agent").cloned(),
        result: flags.get("result").cloned(),
        limit,
        follow_polls: None,
    };
    let c = daemon_client(&flags, &data_paths(&flags), true);
    tokio::select! {
        code = cli::commands::log(&c, term, &opts) => code,
        _ = tokio::signal::ctrl_c() => cli::EXIT_OK,
    }
}

async fn decisions(args: &[String], term: &mut StdTerm) -> i32 {
    let (flags, words, _) = match split(args, &[&DATA_ONLY]) {
        Ok(x) => x,
        Err(e) => return usage(term, &e),
    };
    let cmd = match words
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] | ["list"] => DecisionsCmd::List,
        ["revoke", id] => DecisionsCmd::Revoke((*id).to_string()),
        ["revoke-all"] => DecisionsCmd::RevokeAll,
        _ => return usage(term, "decisions [list | revoke <номер> | revoke-all]"),
    };
    let c = daemon_client(&flags, &data_paths(&flags), true);
    cli::commands::decisions(&c, term, &cmd).await
}

async fn settings(args: &[String], term: &mut StdTerm) -> i32 {
    let (flags, words, _) = match split(args, &[&DATA_ONLY]) {
        Ok(x) => x,
        Err(e) => return usage(term, &e),
    };
    let cmd = match words
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] | ["get"] => SettingsCmd::Get(None),
        ["get", k] => SettingsCmd::Get(Some((*k).to_string())),
        ["set", k, v] => SettingsCmd::Set((*k).to_string(), (*v).to_string()),
        _ => return usage(term, "settings [get [ключ] | set <ключ> <значение>]"),
    };
    let c = daemon_client(&flags, &data_paths(&flags), true);
    cli::commands::settings(&c, term, &cmd).await
}

async fn send(args: &[String], term: &mut StdTerm) -> i32 {
    let (flags, words, ssh_args) = match split(args, &[&SEND_FLAGS]) {
        Ok(x) => x,
        Err(e) => return usage(term, &e),
    };
    let [target] = words.as_slice() else {
        return usage(term, "send <ssh-цель> [--days N] [-- аргументы ssh]");
    };
    if target.starts_with('-') {
        return usage(term, "цель ssh не может начинаться с «-»");
    }
    let days = match number(&flags, "days") {
        Ok(d) => d,
        Err(e) => return usage(term, &e),
    };
    // the program that starts the other end: ssh, or in a development build the stand-in of the tests
    let program = if daemon::DEV_ENV {
        std::env::var("VW_MCP_BROKER_SSH").unwrap_or_else(|_| "ssh".to_string())
    } else {
        "ssh".to_string()
    };
    let spec = SshSpec {
        program,
        target: target.clone(),
        ssh_args,
        remote_bin: flags
            .get("remote-bin")
            .cloned()
            .unwrap_or_else(|| "vaultwarden-mcp-broker".to_string()),
        days,
    };
    let c = daemon_client(&flags, &data_paths(&flags), true);
    cli::transfer::send_over_ssh(&c, term, &spec, &SendOpts { days }).await
}

async fn receive(args: &[String], term: &mut StdTerm) -> i32 {
    let (flags, words, _) = match split(args, &[&RECEIVE_FLAGS]) {
        Ok(x) => x,
        Err(e) => return usage(term, &e),
    };
    if !words.is_empty() {
        return usage(term, "лишние аргументы");
    }
    let days = match number(&flags, "days") {
        Ok(d) => d,
        Err(e) => return usage(term, &e),
    };
    let c = daemon_client(&flags, &data_paths(&flags), true);
    let mut input = tokio::io::BufReader::new(tokio::io::stdin());
    let mut output = tokio::io::stdout();
    let opts = ReceiveOpts {
        days,
        kdf: cli::transfer::KDF,
    };
    cli::transfer::receive(&c, term, &mut input, &mut output, &opts).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn words_flags_and_the_ssh_tail_are_separated() {
        let (f, w, rest) = split(
            &v(&["me@host", "--days", "3", "--", "-p", "2222"]),
            &[&SEND_FLAGS],
        )
        .unwrap();
        assert_eq!(f["days"], "3");
        assert_eq!(w, ["me@host"]);
        assert_eq!(rest, ["-p", "2222"]);
        assert!(split(&v(&["--password", "x"]), &[&UNLOCK_FLAGS]).is_err());
        let (f, _, _) = split(&v(&["--password-stdin"]), &[&UNLOCK_FLAGS]).unwrap();
        assert_eq!(f["password-stdin"], "true");
    }

    #[test]
    fn the_password_has_no_flag() {
        // nothing in the flags of `unlock` takes a password or a code
        for (n, _) in UNLOCK_FLAGS {
            assert!(!n.contains("pass") || n == "password-stdin", "{n}");
        }
    }
}
