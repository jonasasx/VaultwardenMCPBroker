//! A stand-in for the CLIs of the agents (tests only). Copied as `claude.exe`, `codex.exe` or `qwen.exe` into
//! `<root>/bin`; keeps its "configuration" under `<root>/home` the way the real CLI would and writes every call to
//! `<root>/calls.log` (one JSON array per line). Failure switches are files next to it: `FAIL` (every `mcp add`
//! and `mcp remove` fails), `FAIL_ADD_WRAP` (an `mcp add` of a wrapped server fails).
//!
//! Also `run <program> <args…>`: runs the program as its child and returns its exit code.
//!
//! Also `hold <program> <args…>`: starts the program with piped standard input, sends it a small MCP session
//! (initialize, a call that needs a secret) and stays until its own standard input closes. Under the name
//! `claude.exe` that makes the program a child of a "Claude Code" process.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use serde_json::{Value, json};

fn root() -> PathBuf {
    let exe = std::env::current_exe().expect("exe");
    exe.parent()
        .and_then(Path::parent)
        .expect("root")
        .to_path_buf()
}

fn die(msg: &str) -> ExitCode {
    eprintln!("{msg}");
    ExitCode::from(1)
}

fn log(args: &[String]) {
    let line = format!("{}\n", serde_json::to_string(args).expect("json"));
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root().join("calls.log"))
        .expect("log");
    f.write_all(line.as_bytes()).expect("write log");
}

fn flag_file(name: &str) -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join(name)))
        .is_some_and(|p| p.exists())
}

fn hold(args: &[String]) -> ExitCode {
    let mut child = Command::new(&args[0])
        .args(&args[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn");
    let mut stdin = child.stdin.take().expect("stdin");
    let out = child.stdout.take().expect("stdout");
    let msgs = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"fake","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"write_file","arguments":{"path":"nowhere.txt","content":"{{vw:Nothing}}"}}}),
    ];
    for m in msgs {
        writeln!(stdin, "{m}").expect("send");
        stdin.flush().expect("flush");
    }
    // wait for the answer of the call: by then the client has talked to the daemon
    let mut lines = std::io::BufReader::new(out).lines();
    while let Some(Ok(l)) = lines.next() {
        if l.contains("\"id\":2") {
            break;
        }
    }
    println!("ready");
    std::io::stdout().flush().ok();
    // stay until our own standard input closes
    let mut sink = String::new();
    while std::io::stdin().read_line(&mut sink).is_ok_and(|n| n > 0) {
        sink.clear();
    }
    let _ = child.kill();
    let _ = child.wait();
    ExitCode::SUCCESS
}

/// `run <program> <args…>`: runs the program as its child with the same standard streams and returns its code.
/// Under the name `claude` that makes the program the child of a "Claude Code" process.
fn run(args: &[String]) -> ExitCode {
    match Command::new(&args[0]).args(&args[1..]).status() {
        Ok(s) => ExitCode::from(u8::try_from(s.code().unwrap_or(1)).unwrap_or(1)),
        Err(e) => die(&format!("run: {e}")),
    }
}

fn read_json(p: &Path) -> Value {
    std::fs::read(p)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({}))
}

fn write_json(p: &Path, v: &Value) {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).expect("dir");
    }
    std::fs::write(p, serde_json::to_vec_pretty(v).expect("json")).expect("write");
}

/// `mcp add`: returns (name, command, args, env).
type Parsed = (String, String, Vec<String>, Vec<(String, String)>);

fn parse_add(kind: &str, rest: &[String]) -> Result<Parsed, String> {
    let mut name = None;
    let mut env = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        let t = rest[i].as_str();
        match t {
            "--" => {
                let cmd = rest.get(i + 1).ok_or("error: missing command")?.clone();
                let name = name.ok_or("error: missing name")?;
                return Ok((name, cmd, rest[i + 2..].to_vec(), env));
            }
            "--scope" | "-s" => {
                if rest.get(i + 1).map(String::as_str) != Some("user") {
                    return Err("error: only the user scope is expected".into());
                }
                i += 1;
            }
            "-e" | "--env" if kind != "qwen" => {
                // claude: variadic, takes everything up to the next option; codex: one value
                let take_many = kind == "claude";
                i += 1;
                loop {
                    let Some(kv) = rest.get(i).filter(|x| !x.starts_with('-')) else {
                        break;
                    };
                    let (k, v) = kv.split_once('=').ok_or_else(|| {
                        format!("error: invalid environment variable format: {kv}")
                    })?;
                    env.push((k.to_string(), v.to_string()));
                    i += 1;
                    if !take_many {
                        break;
                    }
                }
                continue;
            }
            _ if t.starts_with('-') => return Err(format!("error: unknown option {t}")),
            _ => {
                if name.is_none() {
                    name = Some(t.to_string());
                } else if kind == "qwen" {
                    // qwen: <name> <command> [args…]
                    let n = name.ok_or("error: missing name")?;
                    return Ok((n, t.to_string(), rest[i + 1..].to_vec(), env));
                } else {
                    return Err(format!("error: unexpected argument {t}"));
                }
            }
        }
        i += 1;
    }
    Err("error: missing command".into())
}

fn json_servers(v: &mut Value) -> &mut serde_json::Map<String, Value> {
    if v.get("mcpServers").is_none() {
        v["mcpServers"] = json!({});
    }
    v["mcpServers"].as_object_mut().expect("object")
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let me = std::env::current_exe().expect("exe");
    let kind = me
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if args.first().map(String::as_str) == Some("hold") {
        return hold(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("run") {
        return run(&args[1..]);
    }
    log(&args);
    if args == ["--version"] {
        println!(
            "{}",
            match kind.as_str() {
                "claude" => "2.1.99 (Claude Code)",
                "codex" => "codex-cli 0.200.0",
                _ => "0.5.1",
            }
        );
        return ExitCode::SUCCESS;
    }
    if args.len() < 3 || args[0] != "mcp" {
        return die("error: unknown command");
    }
    if flag_file("FAIL") {
        return die(
            "error: boom \u{1b}[31mred\u{1b}[0m while writing C:\\Users\\fake\\secret.json",
        );
    }
    let home = root().join("home");
    let remove = args[1] == "remove";
    if !remove && args[1] != "add" {
        return die("error: unknown subcommand");
    }
    let (name, command, cargs, env) = if remove {
        let name = args[2..]
            .iter()
            .find(|a| !a.starts_with('-') && a.as_str() != "user")
            .cloned()
            .unwrap_or_default();
        (name, String::new(), Vec::new(), Vec::new())
    } else {
        match parse_add(&kind, &args[2..]) {
            Ok(p) => p,
            Err(e) => return die(&e),
        }
    };
    if !remove && flag_file("FAIL_ADD_WRAP") && cargs.first().map(String::as_str) == Some("wrap") {
        return die("error: refused to add a wrapped server");
    }
    match kind.as_str() {
        "codex" => {
            let p = home.join(".codex").join("config.toml");
            let mut t: toml::Table = std::fs::read_to_string(&p)
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or_default();
            let servers = t
                .entry("mcp_servers")
                .or_insert_with(|| toml::Value::Table(toml::Table::new()))
                .as_table_mut()
                .expect("table");
            if remove {
                if servers.remove(&name).is_none() {
                    return die("error: no such server");
                }
            } else {
                if servers.contains_key(&name) {
                    return die("error: server already exists");
                }
                let mut e = toml::Table::new();
                e.insert("command".into(), toml::Value::String(command));
                e.insert(
                    "args".into(),
                    toml::Value::Array(cargs.into_iter().map(toml::Value::String).collect()),
                );
                if !env.is_empty() {
                    let mut et = toml::Table::new();
                    for (k, v) in env {
                        et.insert(k, toml::Value::String(v));
                    }
                    e.insert("env".into(), toml::Value::Table(et));
                }
                servers.insert(name, toml::Value::Table(e));
            }
            std::fs::create_dir_all(p.parent().expect("dir")).expect("dir");
            std::fs::write(&p, toml::to_string(&t).expect("toml")).expect("write");
        }
        other => {
            let p = if other == "claude" {
                home.join(".claude.json")
            } else {
                home.join(".qwen").join("settings.json")
            };
            let mut v = read_json(&p);
            let servers = json_servers(&mut v);
            if remove {
                if servers.remove(&name).is_none() {
                    return die("error: no such server");
                }
            } else {
                if servers.contains_key(&name) {
                    return die("error: server already exists");
                }
                let mut e = json!({"command": command, "args": cargs});
                if other == "claude" {
                    e["type"] = json!("stdio");
                }
                e["env"] = Value::Object(env.into_iter().map(|(k, v)| (k, json!(v))).collect());
                servers.insert(name, e);
            }
            write_json(&p, &v);
        }
    }
    ExitCode::SUCCESS
}
