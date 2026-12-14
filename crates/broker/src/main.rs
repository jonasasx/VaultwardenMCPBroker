//! `vaultwarden-mcp-broker`: Vaultwarden MCP broker for AI agents.
//!
//! ```text
//! vaultwarden-mcp-broker mcp  [flags]                    MCP server over stdio: http_request, exec, write_file
//! vaultwarden-mcp-broker wrap [flags] -- <MCP command>   shell around a real stdio MCP server
//! vaultwarden-mcp-broker daemon                          the daemon: holds the unlocked vault, serves clients and the window
//! vaultwarden-mcp-broker lock | open                     ask the daemon, lock the vault, open the management window
//!                                               (the daemon opens the browser itself; an agent cannot get the window)
//! vaultwarden-mcp-broker                                 no arguments (double click): the installation wizard
//! vaultwarden-mcp-broker setup | update | uninstall      install or repair, replace the program file, remove
//! vaultwarden-mcp-broker agents status|connect|disconnect|wrap|unwrap   agents and wrapped MCP servers
//! ```

// A Windows (GUI) program: autostart and a double click show no console window. A start from a terminal attaches
// to the console of the parent, see `installer::console`.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod cli_cmd;
mod install_cmd;

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use daemon::paths::Paths;
use daemon::{
    ClientConfig, DaemonApprover, DaemonAuditor, DaemonClient, DaemonDecisions, DaemonResolver,
    DaemonSettings, SpawnSpec,
};
use engine::wrap::{ImagesMode, InstructionsMode, WrapConfig, run_wrap};
use engine::{
    Approver, Config, Decision, Engine, FileAuditor, FileResolver, Server, Settings,
    StaticApprover, StaticSettings,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The usage text, in the language of the process. Command names and flags stay as they are.
fn usage() -> String {
    i18n::t!("broker.usage")
}

/// A flag: its name and whether it is a boolean (`--ask` alone means true; a value needs `=`).
type Spec = (&'static str, bool);

const COMMON: [Spec; 10] = [
    ("provider", false),
    ("audit", false),
    ("client", false),
    ("plain-fields", false),
    ("bash", false),
    ("approve", false),
    ("ask", true),
    ("bind-host", true),
    ("approval-timeout", false),
    ("data-dir", false),
];
const WRAP_ONLY: [Spec; 7] = [
    ("images", false),
    ("instructions", false),
    ("instructions-limit", false),
    ("deny-args", false),
    ("deny-tools", false),
    ("grace", false),
    ("name", false),
];
const DAEMON_FLAGS: [Spec; 1] = [("data-dir", false)];
// `--no-browser` prints the login address: a development build only (tests). A release build has no way to get
// the address or the token out of the daemon.
const OPEN_FLAGS_DEV: [Spec; 2] = [("data-dir", false), ("no-browser", true)];
const OPEN_FLAGS_RELEASE: [Spec; 1] = [("data-dir", false)];

fn open_flags() -> &'static [Spec] {
    if daemon::DEV_ENV {
        &OPEN_FLAGS_DEV
    } else {
        &OPEN_FLAGS_RELEASE
    }
}

/// The value of a debug variable: development builds and tests only. A release build ignores them, because the
/// environment of the broker is whatever the agent's configuration says.
fn dev_env(name: &str) -> Option<String> {
    if daemon::DEV_ENV {
        std::env::var(name).ok()
    } else {
        None
    }
}

fn parse_flags(args: &[String], specs: &[&[Spec]]) -> Result<HashMap<String, String>, String> {
    let mut out = HashMap::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let name = a
            .strip_prefix("--")
            .or_else(|| a.strip_prefix('-'))
            .ok_or_else(|| i18n::t!("broker.err.unexpectedArg", arg = a))?;
        let (name, inline) = match name.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (name, None),
        };
        let spec = specs
            .iter()
            .flat_map(|s| s.iter())
            .find(|(n, _)| *n == name)
            .ok_or_else(|| i18n::t!("broker.err.unknownFlag", name = name))?;
        let value = match (inline, spec.1) {
            (Some(v), _) => v,
            (None, true) => "true".to_string(),
            (None, false) => {
                i += 1;
                args.get(i)
                    .cloned()
                    .ok_or_else(|| i18n::t!("broker.err.flagNeedsValue", name = name))?
            }
        };
        out.insert(name.to_string(), value);
        i += 1;
    }
    Ok(out)
}

fn split_csv(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

/// Go-style durations: `500ms`, `3s`, `2m`, `1h30m`.
fn parse_duration(s: &str) -> Result<Duration, String> {
    let bad = || i18n::t!("broker.err.badDuration", value = s);
    let mut total = 0f64;
    let mut rest = s.trim();
    if rest.is_empty() {
        return Err(bad());
    }
    while !rest.is_empty() {
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .ok_or_else(bad)?;
        let num: f64 = rest[..end].parse().map_err(|_| bad())?;
        rest = &rest[end..];
        let unit_end = rest
            .find(|c: char| c.is_ascii_digit() || c == '.')
            .unwrap_or(rest.len());
        let mult = match &rest[..unit_end] {
            "ns" => 1e-9,
            "us" | "µs" => 1e-6,
            "ms" => 1e-3,
            "s" => 1.0,
            "m" => 60.0,
            "h" => 3600.0,
            _ => return Err(bad()),
        };
        total += num * mult;
        rest = &rest[unit_end..];
    }
    Ok(Duration::from_secs_f64(total))
}

fn flag_bool(m: &HashMap<String, String>, name: &str, def: bool) -> Result<bool, String> {
    match m.get(name).map(String::as_str) {
        None => Ok(def),
        Some("true" | "1" | "t") => Ok(true),
        Some("false" | "0" | "f") => Ok(false),
        Some(_) => Err(i18n::t!("broker.err.boolFlag", name = name)),
    }
}

fn data_paths(m: &HashMap<String, String>) -> Paths {
    m.get("data-dir")
        .filter(|d| !d.is_empty())
        .map_or_else(Paths::default_location, Paths::new)
}

fn daemon_client(m: &HashMap<String, String>, paths: &Paths, spawn: bool) -> Arc<DaemonClient> {
    let exe =
        daemon::sys::current_exe().unwrap_or_else(|_| PathBuf::from("vaultwarden-mcp-broker"));
    let mut spawn_args = vec!["daemon".to_string()];
    if let Some(d) = m.get("data-dir") {
        spawn_args.push("--data-dir".into());
        spawn_args.push(d.clone());
    }
    DaemonClient::new(ClientConfig {
        endpoint: paths.endpoint(),
        client_hint: m.get("client").cloned().unwrap_or_default(),
        args: std::env::args().skip(1).take(8).collect(),
        spawn: spawn.then_some(SpawnSpec {
            exe,
            args: spawn_args,
        }),
        start_wait: if spawn {
            Duration::from_secs(5)
        } else {
            Duration::ZERO
        },
    })
}

/// The engine and, with the daemon as the source, the auditor to flush before exit.
type Built = (Arc<Engine>, Option<Arc<DaemonAuditor>>);

fn build_engine(m: &HashMap<String, String>) -> Result<Built, String> {
    let provider = m
        .get("provider")
        .cloned()
        .or_else(|| dev_env("VW_MCP_BROKER_PROVIDER"))
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "daemon".to_string());
    let audit = m
        .get("audit")
        .cloned()
        .or_else(|| dev_env("VW_MCP_BROKER_AUDIT"))
        .unwrap_or_default();
    let mut own_paths: Vec<PathBuf> = Vec::new();
    let settings = Settings {
        ask_on_first_use: flag_bool(m, "ask", true)?,
        bind_host: flag_bool(m, "bind-host", true)?,
        allow_all: false,
    };
    let mut cfg = Config {
        client: m.get("client").cloned().unwrap_or_default(),
        bash: m.get("bash").cloned().unwrap_or_default(),
        plain_fields: Some(split_csv(
            m.get("plain-fields")
                .map_or("username,login", String::as_str),
        )),
        // development builds only: loopback endpoints of the tests' servers that http_request may reach
        allow_private_hosts: split_csv(
            &dev_env("VW_MCP_BROKER_ALLOW_PRIVATE_HOSTS").unwrap_or_default(),
        ),
        ..Config::default()
    };
    let mut daemon_auditor = None;
    if provider == "daemon" {
        let paths = data_paths(m);
        let c = daemon_client(m, &paths, true);
        own_paths.push(paths.dir.clone());
        own_paths.push(daemon::paths::policy_path());
        cfg.resolver = Some(Arc::new(DaemonResolver(Arc::clone(&c))));
        cfg.approver = Some(Arc::new(DaemonApprover(Arc::clone(&c))));
        cfg.decisions = Some(Arc::new(DaemonDecisions(Arc::clone(&c))));
        cfg.settings = Some(Arc::new(DaemonSettings(Arc::clone(&c))));
        // the daemon asks the user itself; the engine's own timer must not fire before the daemon's
        cfg.approval_timeout = Some(Duration::from_secs(330));
        if audit.is_empty() {
            let a = Arc::new(DaemonAuditor::new(c));
            cfg.auditor = Some(a.clone());
            daemon_auditor = Some(a);
        }
    } else if let Some(path) = provider.strip_prefix("file:") {
        own_paths.push(PathBuf::from(path));
        cfg.resolver = Some(Arc::new(FileResolver::new(path)));
        let approver: Arc<dyn Approver> = match m.get("approve").map_or("deny", String::as_str) {
            "deny" => Arc::new(StaticApprover(Decision::Deny)),
            "once" => Arc::new(StaticApprover(Decision::AllowOnce)),
            "always" => Arc::new(StaticApprover(Decision::AllowAlways)),
            _ => return Err(i18n::t!("broker.err.approveValues")),
        };
        cfg.approver = Some(approver);
        cfg.settings = Some(Arc::new(StaticSettings(settings)));
    } else {
        return Err(i18n::t!(
            "broker.err.sourceUnsupported",
            name = provider.split(':').next().unwrap_or("")
        ));
    }
    if let Some(t) = m.get("approval-timeout") {
        cfg.approval_timeout = Some(parse_duration(t)?);
    }
    if !audit.is_empty() {
        own_paths.push(PathBuf::from(&audit));
        cfg.auditor = Some(Arc::new(FileAuditor::new(audit)));
    }
    cfg.own_paths = own_paths;
    Ok((Engine::new(cfg), daemon_auditor))
}

async fn run_mcp(args: &[String]) -> i32 {
    let m = match parse_flags(args, &[&COMMON]) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("vaultwarden-mcp-broker: {e}\n{}", usage());
            return 2;
        }
    };
    let (engine, auditor) = match build_engine(&m) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("vaultwarden-mcp-broker: {e}");
            return 2;
        }
    };
    let mut server = Server::new(Arc::clone(&engine));
    server.version = VERSION.to_string();
    let res = tokio::select! {
        r = server.serve(tokio::io::stdin(), tokio::io::stdout()) => r,
        _ = tokio::signal::ctrl_c() => Ok(()),
    };
    engine.close();
    if let Some(a) = auditor {
        a.flush().await;
    }
    match res {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("vaultwarden-mcp-broker: {e}");
            1
        }
    }
}

async fn run_wrap_cmd(args: &[String]) -> i32 {
    let Some(dd) = args.iter().position(|a| a == "--") else {
        eprintln!("{}", usage());
        return 2;
    };
    if dd == args.len() - 1 {
        eprintln!("{}", usage());
        return 2;
    }
    let m = match parse_flags(&args[..dd], &[&COMMON, &WRAP_ONLY]) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("vaultwarden-mcp-broker: {e}\n{}", usage());
            return 2;
        }
    };
    let (engine, auditor) = match build_engine(&m) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("vaultwarden-mcp-broker: {e}");
            return 2;
        }
    };
    let mut cfg = WrapConfig::new(args[dd + 1..].to_vec());
    let parsed: Result<(), String> = (|| {
        cfg.name = m.get("name").cloned().unwrap_or_default();
        cfg.images = match m.get("images").map_or("mark", String::as_str) {
            "mark" => ImagesMode::Mark,
            "drop" => ImagesMode::Drop,
            "pass" => ImagesMode::Pass,
            _ => return Err(i18n::t!("broker.err.imagesValues")),
        };
        cfg.instructions = match m.get("instructions").map_or("append", String::as_str) {
            "append" => InstructionsMode::Append,
            "prepend" => InstructionsMode::Prepend,
            "off" => InstructionsMode::Off,
            _ => return Err(i18n::t!("broker.err.instructionsValues")),
        };
        if let Some(l) = m.get("instructions-limit") {
            cfg.instructions_limit = l
                .parse()
                .map_err(|_| i18n::t!("broker.err.instructionsLimit"))?;
        }
        cfg.deny_args = split_csv(m.get("deny-args").map_or("", String::as_str));
        cfg.deny_tools = split_csv(m.get("deny-tools").map_or("", String::as_str));
        if let Some(g) = m.get("grace") {
            cfg.grace = parse_duration(g)?;
        }
        Ok(())
    })();
    if let Err(e) = parsed {
        eprintln!("vaultwarden-mcp-broker: {e}");
        return 2;
    }
    let cancel = cfg.cancel.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        cancel.cancel();
    });
    let code = run_wrap(Arc::clone(&engine), cfg).await;
    engine.close();
    if let Some(a) = auditor {
        a.flush().await;
    }
    code
}

// ---------- daemon, status, lock, open ----------

fn init_logging(paths: &Paths) {
    let log = paths.log();
    if std::fs::metadata(&log).is_ok_and(|m| m.len() > 5 << 20) {
        let _ = std::fs::remove_file(&log);
    }
    let _ = daemon::fsutil::ensure_private_dir(&paths.dir);
    if let Ok(f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
    {
        // static texts only: the daemon never formats a value into a log line
        let _ = tracing_subscriber::fmt()
            .with_writer(std::sync::Mutex::new(f))
            .with_ansi(false)
            .with_max_level(tracing::Level::INFO)
            .try_init();
    }
}

async fn run_daemon(args: &[String]) -> i32 {
    // a development build can be made to refuse to start (the tests of the rollback)
    if installer::config::dev_tail().daemon_fails {
        eprintln!(
            "vaultwarden-mcp-broker: {}",
            i18n::t!("broker.daemon.devFails")
        );
        return 1;
    }
    let m = match parse_flags(args, &[&DAEMON_FLAGS]) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("vaultwarden-mcp-broker: {e}\n{}", usage());
            return 2;
        }
    };
    let paths = data_paths(&m);
    init_logging(&paths);
    let mut cfg = daemon::DaemonConfig::new(paths);
    // a development build can look for updates at once and often (the tests of the automatic update)
    if let Some(ms) = dev_env("VW_MCP_BROKER_UPDATE_TICK_MS").and_then(|v| v.parse::<u64>().ok()) {
        let d = Duration::from_millis(ms.max(50));
        cfg.update_timing = daemon::updates::AutoTiming {
            first_delay: d,
            poll: d,
            ..daemon::updates::AutoTiming::default()
        };
    }
    if let (Ok(icfg), Some(exe)) = (
        installer::Config::from_env(m.get("data-dir").map(std::path::Path::new)),
        cfg.allowed_image.clone(),
    ) {
        cfg.updater = installer::update::UpdateService::new(icfg.clone())
            .map(|u| u as std::sync::Arc<dyn daemon::updates::Updater>);
        cfg.integrations = Some(installer::Manager::new(icfg, exe));
    }
    if cfg.allowed_image.is_none() {
        // without the path of its own image the daemon could not tell its clients from other programs
        eprintln!(
            "vaultwarden-mcp-broker: {}",
            i18n::t!("broker.daemon.noImage")
        );
        return 1;
    }
    match daemon::daemon::run(cfg).await {
        Ok(()) => 0,
        Err(daemon::StartError::AlreadyRunning) => {
            eprintln!(
                "vaultwarden-mcp-broker: {}",
                i18n::t!("broker.daemon.alreadyRunning")
            );
            0
        }
        Err(e) => {
            eprintln!(
                "vaultwarden-mcp-broker: {}",
                i18n::t!("broker.daemon.startFailed", error = e)
            );
            1
        }
    }
}

fn not_running() -> i32 {
    eprintln!("{}", i18n::t!("broker.notRunning"));
    1
}

async fn run_lock(args: &[String]) -> i32 {
    let Ok(m) = parse_flags(args, &[&DAEMON_FLAGS]) else {
        eprintln!("{}", usage());
        return 2;
    };
    let c = daemon_client(&m, &data_paths(&m), false);
    match c.lock().await {
        Ok(()) => {
            println!("{}", i18n::t!("broker.locked"));
            0
        }
        Err(daemon::CallError::NoDaemon) => not_running(),
        Err(_) => {
            eprintln!("{}", i18n::t!("broker.noAnswer"));
            1
        }
    }
}

/// A failure of `open`. A start from the "Start" menu has no console: the message goes into a message box, or the
/// user would see nothing at all.
fn open_failed(have_console: bool, text: &str) {
    if have_console {
        eprintln!("{text}");
    } else {
        installer::console::message_box("Vaultwarden MCP Broker", text);
    }
}

/// Starts the browser on the window address. A development build with `VW_MCP_BROKER_NO_BROWSER` starts nothing
/// (tests must not open real browsers).
fn launch_window_browser(url: &str) -> std::io::Result<()> {
    if daemon::DEV_ENV
        && std::env::var_os("VW_MCP_BROKER_NO_BROWSER").is_some_and(|v| !v.is_empty())
    {
        return Ok(());
    }
    daemon::window::launch_browser(url)
}

async fn run_open(args: &[String], have_console: bool) -> i32 {
    let Ok(m) = parse_flags(args, &[open_flags()]) else {
        eprintln!("{}", usage());
        return 2;
    };
    let c = daemon_client(&m, &data_paths(&m), true);
    // a development build prints the login address instead of opening a browser (tests)
    if daemon::DEV_ENV && flag_bool(&m, "no-browser", false).unwrap_or(false) {
        return match c.login_url("status").await {
            Ok(url) => {
                println!("{url}");
                0
            }
            Err(daemon::CallError::Daemon(code))
                if code == daemon::proto::code::WINDOW_FORBIDDEN =>
            {
                open_failed(have_console, &daemon::proto::window_forbidden_text());
                1
            }
            Err(_) => {
                open_failed(have_console, &i18n::t!("broker.open.startFailed"));
                1
            }
        };
    }
    // The window opens in the session of the person who started this command: the daemon (which may run in
    // another session) hands over the address, this process starts the browser, and the address is printed
    // nowhere.
    if !daemon::sys::graphical_session() {
        open_failed(have_console, &daemon::proto::headless_text());
        return 1;
    }
    match c.open_window("status").await {
        Ok(url) => match launch_window_browser(&url) {
            Ok(()) => {
                println!("{}", i18n::t!("broker.open.opened"));
                0
            }
            Err(_) => {
                open_failed(have_console, &i18n::t!("broker.open.browserFailed"));
                1
            }
        },
        Err(daemon::CallError::Daemon(code)) if code == daemon::proto::code::WINDOW_FORBIDDEN => {
            open_failed(have_console, &daemon::proto::window_forbidden_text());
            1
        }
        Err(daemon::CallError::Daemon(code)) if code == daemon::proto::code::HEADLESS => {
            open_failed(have_console, &daemon::proto::headless_text());
            1
        }
        Err(_) => {
            open_failed(have_console, &i18n::t!("broker.open.startFailedManual"));
            1
        }
    }
}

/// The value of `--data-dir` (before a `--`), to find the settings file of the right data directory.
fn data_dir_arg(args: &[String]) -> Option<String> {
    let end = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let mut it = args[..end].iter();
    while let Some(a) = it.next() {
        let name = a.strip_prefix("--").or_else(|| a.strip_prefix('-'));
        match name.map(|n| n.split_once('=')) {
            Some(Some(("data-dir", v))) => return Some(v.to_string()),
            Some(None) if name == Some("data-dir") => return it.next().cloned(),
            _ => {}
        }
    }
    None
}

/// Takes `--lang <id>` / `--lang=<id>` out of the arguments (before a `--`, which starts the command of a
/// wrapped server). Returns the value, or the error text.
fn take_lang(args: &mut Vec<String>) -> Result<Option<String>, String> {
    let end = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let mut found = None;
    let mut i = 0;
    let mut limit = end;
    while i < limit {
        if args[i] == "--lang" {
            let Some(v) = args.get(i + 1).filter(|_| i + 1 < limit) else {
                return Err(i18n::t!("broker.lang.needsValue"));
            };
            found = Some(v.clone());
            args.drain(i..i + 2);
            limit -= 2;
        } else if let Some(v) = args[i].strip_prefix("--lang=") {
            found = Some(v.to_string());
            args.remove(i);
            limit -= 1;
        } else {
            i += 1;
        }
    }
    Ok(found)
}

fn lang_error(id: &str) -> String {
    let ids: Vec<&str> = i18n::Lang::ALL.iter().map(|l| l.id()).collect();
    i18n::t!("broker.lang.unknown", id = id, list = ids.join(", "))
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let lang_flag = match take_lang(&mut args) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("vaultwarden-mcp-broker: {e}");
            return ExitCode::from(2);
        }
    };
    if let Some(id) = &lang_flag
        && i18n::match_tag(id).is_none()
    {
        eprintln!("vaultwarden-mcp-broker: {}", lang_error(id));
        return ExitCode::from(2);
    }
    let data_dir = data_dir_arg(&args);
    let paths = data_dir.map_or_else(Paths::default_location, Paths::new);
    daemon::init_language_in(lang_flag.as_deref(), &paths);
    let first = args.first().map(String::as_str);
    installer::console::protect_std_handles();
    // a terminal user wants the output in the terminal; the service commands keep their own handles
    let have_console = if matches!(first, Some("mcp" | "wrap" | "daemon")) {
        true
    } else {
        installer::console::attach_parent_console()
    };
    // a double click starts the installation wizard
    let wizard = first.is_none();
    let cmd = first.unwrap_or("setup");
    let rest: &[String] = if wizard { &[] } else { &args[1..] };
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("vaultwarden-mcp-broker: {e}");
            return ExitCode::from(1);
        }
    };
    let code = match cmd {
        "mcp" => rt.block_on(run_mcp(&args[1..])),
        "wrap" => rt.block_on(run_wrap_cmd(&args[1..])),
        "daemon" => rt.block_on(run_daemon(&args[1..])),
        "lock" => rt.block_on(run_lock(&args[1..])),
        "open" => rt.block_on(run_open(&args[1..], have_console)),
        "setup" => rt.block_on(install_cmd::setup(rest, have_console, wizard)),
        "update" => rt.block_on(install_cmd::update(rest, have_console)),
        "rollback" => rt.block_on(install_cmd::rollback(rest, have_console)),
        "uninstall" => rt.block_on(install_cmd::uninstall(rest, have_console)),
        "agents" => install_cmd::agents_cmd(rest, have_console),
        "version" | "--version" => {
            // a development build can be made to report another version (the tests of the updater)
            println!("{}", installer::config::program_version_text());
            0
        }
        // which flavour this binary is: a release build must say `release`
        "build-info" => {
            println!(
                "{}",
                if daemon::DEV_ENV {
                    "dev-env"
                } else {
                    "release"
                }
            );
            0
        }
        other => match rt.block_on(cli_cmd::run(other, rest)) {
            Some(code) => code,
            None => {
                eprintln!("{}\n{}", usage(), cli_cmd::usage_text());
                2
            }
        },
    };
    // A blocking read of the process's stdin may still be pending: do not wait for it.
    rt.shutdown_background();
    std::process::exit(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn flags() {
        let m = parse_flags(
            &v(&[
                "--provider",
                "file:x",
                "--ask=false",
                "-audit",
                "a.log",
                "--bind-host",
            ]),
            &[&COMMON],
        )
        .unwrap();
        assert_eq!(m["provider"], "file:x");
        assert_eq!(m["ask"], "false");
        assert_eq!(m["audit"], "a.log");
        assert_eq!(m["bind-host"], "true");
        assert!(parse_flags(&v(&["--nope"]), &[&COMMON]).is_err());
        assert!(parse_flags(&v(&["--provider"]), &[&COMMON]).is_err());
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("500ms").unwrap(), Duration::from_millis(500));
        assert_eq!(parse_duration("3s").unwrap(), Duration::from_secs(3));
        assert_eq!(parse_duration("1h30m").unwrap(), Duration::from_secs(5400));
        assert_eq!(parse_duration("2m").unwrap(), Duration::from_secs(120));
        assert!(parse_duration("abc").is_err());
        assert!(parse_duration("5").is_err());
    }
}
