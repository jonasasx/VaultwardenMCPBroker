//! The commands of the installer: `setup` (also a double click), `update`, `uninstall`, `agents`.

use std::collections::HashMap;
use std::path::PathBuf;

use installer::agents::{self, AgentError, AgentId, Done, Outcome};
use installer::lifecycle::{self, Report, SetupOpts, UninstallOpts};

use super::{Spec, USAGE, flag_bool, parse_flags};

const SETUP_FLAGS: [Spec; 4] = [
    ("no-open", true),
    ("no-agents", true),
    ("dry-run", true),
    ("data-dir", false),
];
const UPDATE_FLAGS: [Spec; 7] = [
    ("from", false),
    ("sha256", false),
    ("manifest", false),
    ("signature", false),
    ("force", true),
    ("dry-run", true),
    ("data-dir", false),
];
const UNINSTALL_FLAGS: [Spec; 4] = [
    ("purge", true),
    ("dry-run", true),
    ("quiet", true),
    ("data-dir", false),
];
const AGENTS_FLAGS: [Spec; 2] = [("dry-run", true), ("data-dir", false)];

const TITLE: &str = "Vaultwarden MCP Broker";

/// Shows a result: in the console when there is one, else in a message box (a double click, "Installed apps").
fn announce(have_console: bool, quiet: bool, title: &str, text: &str, ok: bool) {
    if have_console {
        if ok {
            println!("{text}");
        } else {
            eprintln!("{text}");
        }
    } else if !quiet {
        installer::console::message_box(title, text);
    }
}

fn bad_flags(have_console: bool, e: &str) -> i32 {
    announce(
        have_console,
        false,
        TITLE,
        &format!("vaultwarden-mcp-broker: {e}\n{USAGE}"),
        false,
    );
    2
}

fn config(m: &HashMap<String, String>) -> Result<installer::Config, String> {
    installer::Config::from_env(m.get("data-dir").map(std::path::Path::new))
}

fn exit_of(rep: &Report) -> i32 {
    i32::from(!rep.ok())
}

fn flag(m: &HashMap<String, String>, name: &str) -> bool {
    flag_bool(m, name, false).unwrap_or(false)
}

pub(crate) async fn setup(args: &[String], have_console: bool, wizard: bool) -> i32 {
    let m = match parse_flags(args, &[&SETUP_FLAGS]) {
        Ok(m) => m,
        Err(e) => return bad_flags(have_console, &e),
    };
    let cfg = match config(&m) {
        Ok(c) => c,
        Err(e) => {
            announce(have_console, false, TITLE, &e, false);
            return 1;
        }
    };
    let opts = SetupOpts {
        no_open: flag(&m, "no-open"),
        no_agents: flag(&m, "no-agents"),
        dry_run: flag(&m, "dry-run"),
        ..SetupOpts::default()
    };
    let rep = lifecycle::setup(&cfg, &opts).await;
    let mut text = rep.render();
    if opts.dry_run {
        text.push_str("\nЭто план: ничего не изменено.\n");
    } else if rep.ok()
        && !opts.no_open
        && daemon::settings::headless_mode_in(&cfg.data.settings()).resolve()
    {
        text.push_str(
            "\nГотово. На этой машине нет экрана, поэтому окно не открывалось. Следующий шаг: запустите `vaultwarden-mcp-broker unlock` в терминале и введите пароль от хранилища; запросы агентов смотрите командой `vaultwarden-mcp-broker watch`. Затем перезапустите агентов, чтобы они увидели брокера.\n",
        );
    } else if rep.ok() {
        text.push_str(if opts.no_open {
            "\nГотово. Окно управления открывает команда vaultwarden-mcp-broker open.\n"
        } else {
            "\nГотово. В окне управления, которое открылось в браузере, введите пароль от хранилища паролей. Затем перезапустите агентов (Claude Code, Codex), чтобы они увидели брокера.\n"
        });
    } else {
        text.push_str("\nУстановка не завершена. Повторный запуск продолжит с места ошибки.\n");
    }
    // a script that runs `setup` without a console does not want a window; a double click does
    announce(
        have_console,
        !wizard,
        "Vaultwarden MCP Broker: установка",
        &text,
        rep.ok(),
    );
    exit_of(&rep)
}

pub(crate) async fn update(args: &[String], have_console: bool) -> i32 {
    let m = match parse_flags(args, &[&UPDATE_FLAGS]) {
        Ok(m) => m,
        Err(e) => return bad_flags(have_console, &e),
    };
    let Some(from) = m.get("from").filter(|f| !f.is_empty()) else {
        return bad_flags(
            have_console,
            "update: укажите файл: --from <vaultwarden-mcp-broker.exe>",
        );
    };
    let cfg = match config(&m) {
        Ok(c) => c,
        Err(e) => {
            announce(have_console, false, TITLE, &e, false);
            return 1;
        }
    };
    // the file is not started and not installed until its hash is known to be the right one: typed by the user
    // (`--sha256`, from the release announcement) or listed in a manifest signed with the release key
    let expected = match expected_hash(&m) {
        Ok(h) => h,
        Err(e) => {
            announce(
                have_console,
                true,
                "Vaultwarden MCP Broker: обновление",
                &format!("[ОШИБКА] Проверка файла обновления: {e}\n"),
                false,
            );
            return 1;
        }
    };
    let opts = SetupOpts {
        no_open: true,
        dry_run: flag(&m, "dry-run"),
        force: flag(&m, "force"),
        source: Some(PathBuf::from(from)),
        expected_sha256: Some(expected),
        ..SetupOpts::default()
    };
    let rep = lifecycle::setup(&cfg, &opts).await;
    announce(
        have_console,
        true,
        "Vaultwarden MCP Broker: обновление",
        &rep.render(),
        rep.ok(),
    );
    exit_of(&rep)
}

/// The SHA-256 the update file must have: from `--sha256`, or from the manifest whose signature the release key
/// confirms. Both given: they must agree. None: an error that says what to pass.
fn expected_hash(m: &HashMap<String, String>) -> Result<String, String> {
    let typed = m
        .get("sha256")
        .filter(|h| !h.is_empty())
        .map(|h| installer::release::normalize_sha256(h))
        .transpose()?;
    let signed = match m.get("manifest").filter(|p| !p.is_empty()) {
        Some(path) => {
            let sig_path = m
                .get("signature")
                .filter(|p| !p.is_empty())
                .cloned()
                .unwrap_or_else(|| format!("{path}.sig"));
            let manifest = std::fs::read(path).map_err(|_| "манифест не читается".to_string())?;
            let sig = std::fs::read(&sig_path)
                .map_err(|_| format!("файл подписи не читается: {sig_path}"))?;
            Some(installer::release::verify_manifest(
                &manifest,
                &sig,
                &installer::release::trusted_keys(),
            )?)
        }
        None => None,
    };
    match (typed, signed) {
        (Some(a), Some(b)) if a != b => {
            Err("хэш из --sha256 не совпадает с хэшем в подписанном манифесте".into())
        }
        (Some(h), _) | (None, Some(h)) => Ok(h),
        (None, None) => Err("укажите хэш файла из объявления о релизе (--sha256 <хэш>) или подписанный манифест (--manifest <файл>). Файл без проверки не запускается и не ставится".into()),
    }
}

pub(crate) async fn uninstall(args: &[String], have_console: bool) -> i32 {
    let m = match parse_flags(args, &[&UNINSTALL_FLAGS]) {
        Ok(m) => m,
        Err(e) => return bad_flags(have_console, &e),
    };
    let cfg = match config(&m) {
        Ok(c) => c,
        Err(e) => {
            announce(have_console, false, TITLE, &e, false);
            return 1;
        }
    };
    let quiet = flag(&m, "quiet");
    let opts = UninstallOpts {
        purge: flag(&m, "purge"),
        dry_run: flag(&m, "dry-run"),
    };
    let rep = lifecycle::uninstall(&cfg, &opts).await;
    let mut text = rep.render();
    if opts.dry_run {
        text.push_str("\nЭто план: ничего не удалено.\n");
    } else if rep.ok() {
        text.push_str(
            "\nVaultwarden MCP Broker удалён. Перезапустите агентов, чтобы они перестали искать брокера.\n",
        );
    }
    announce(
        have_console,
        quiet,
        "Vaultwarden MCP Broker: удаление",
        &text,
        rep.ok(),
    );
    exit_of(&rep)
}

fn print_done(title: &str, res: &Result<Done, AgentError>, dry: bool) -> bool {
    match res {
        Ok(d) if d.outcome == Outcome::Already => {
            println!("{title}: ничего не нужно, состояние уже такое");
            true
        }
        Ok(d) if dry => {
            println!("{title}: план");
            for c in &d.commands {
                println!("    {c}");
            }
            true
        }
        Ok(_) => {
            println!("{title}: готово");
            true
        }
        Err(AgentError::NotInstalled) => {
            println!("{title}: не установлен на этом компьютере, пропущено");
            true
        }
        Err(e) => {
            println!("{title}: ошибка: {e}");
            false
        }
    }
}

/// `agents connect|disconnect agent-hub`: Agent Hub takes a server only after a person confirms it in the hub, so
/// nothing is changed here. Connect prints the entry to add. Exit code 0 when there is nothing to do (the hub is
/// not here, the broker is already listed for connect, not listed for disconnect), 3 when a manual step remains.
fn hub_cmd(cfg: &installer::Config, exe: &std::path::Path, connect: bool) -> i32 {
    use installer::hub::{self, HubLink};
    let s = hub::status(cfg, exe);
    if !s.installed {
        println!(
            "Agent Hub: не найден на этом компьютере ({}), пропущено",
            s.dir.display()
        );
        return 0;
    }
    if connect {
        if s.link == HubLink::Connected {
            println!("Agent Hub: брокер уже есть в реестре хаба, ничего не делаю");
            return 0;
        }
        println!("Agent Hub: нужен ручной шаг. {}.", hub::TERMINAL_STEP);
        if s.link != HubLink::NotListed {
            println!("{}", s.reason().unwrap_or_default());
        }
        if s.wants_entry() {
            println!("Запись для mcp_add:");
            println!("{}", hub::entry(exe));
        }
        return 3;
    }
    if s.link == HubLink::NotListed {
        println!("Agent Hub: брокера нет в реестре хаба, ничего не делаю");
        return 0;
    }
    println!(
        "Agent Hub: нужен ручной шаг. Запись удаляется в самом хабе (mcp_remove или страница MCP); брокер чужие настройки не меняет."
    );
    3
}

pub(crate) fn agents_cmd(args: &[String], have_console: bool) -> i32 {
    let mut pos: Vec<String> = Vec::new();
    let mut flags: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i].starts_with('-') {
            flags.push(args[i].clone());
            if args[i].trim_start_matches('-') == "data-dir" {
                i += 1;
                if let Some(v) = args.get(i) {
                    flags.push(v.clone());
                }
            }
        } else {
            pos.push(args[i].clone());
        }
        i += 1;
    }
    let m = match parse_flags(&flags, &[&AGENTS_FLAGS]) {
        Ok(m) => m,
        Err(e) => return bad_flags(have_console, &e),
    };
    let cfg = match config(&m) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let dry = flag(&m, "dry-run");
    let exe = cfg.exe_path();
    let sub = pos.first().map_or("", String::as_str);
    let target = pos.get(1).map(String::as_str);
    let mut ok = true;
    match (sub, target) {
        ("status", None) => {
            for l in lifecycle::agents_status_lines(&cfg) {
                println!("{l}");
            }
        }
        ("connect" | "disconnect", Some(installer::hub::HUB_ID)) => {
            return hub_cmd(&cfg, &exe, sub == "connect");
        }
        ("connect" | "disconnect", Some(t)) => {
            let ids: Vec<AgentId> = if t == "all" {
                AgentId::ALL.to_vec()
            } else if let Some(a) = AgentId::parse(t) {
                vec![a]
            } else {
                eprintln!(
                    "Неизвестный агент «{t}». Доступны: claude-code, codex, qwen-code, agent-hub, all"
                );
                return 2;
            };
            for id in ids {
                let res = if sub == "connect" {
                    agents::connect(&cfg, id, &exe, dry)
                } else {
                    agents::disconnect(&cfg, id, dry)
                };
                ok &= print_done(id.display(), &res, dry);
            }
        }
        ("wrap", None) => {
            let list = installer::wrap::candidates(&cfg);
            if list.is_empty() {
                println!("Нет серверов, которые можно обернуть");
            }
            for c in list {
                let mark = if c.wrapped {
                    "под защитой"
                } else if c.unsupported.is_some() {
                    "не поддерживается"
                } else {
                    "можно обернуть"
                };
                println!("{:<32} {:<26} {mark}\n    {}", c.id, c.label, c.preview);
            }
        }
        ("wrap", Some(t)) => ok &= print_done(t, &installer::wrap::wrap(&cfg, t, &exe, dry), dry),
        ("unwrap", Some("all")) => {
            for id in installer::wrap::wrapped_ids(&cfg) {
                ok &= print_done(&id, &installer::wrap::unwrap(&cfg, &id, &exe, dry), dry);
            }
        }
        ("unwrap", Some(t)) => {
            ok &= print_done(t, &installer::wrap::unwrap(&cfg, t, &exe, dry), dry);
        }
        _ => {
            eprintln!("{USAGE}");
            return 2;
        }
    }
    i32::from(!ok)
}
