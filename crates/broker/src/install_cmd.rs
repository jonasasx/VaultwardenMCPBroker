//! The commands of the installer: `setup` (also a double click), `update`, `uninstall`, `agents`.

use std::collections::HashMap;
use std::path::PathBuf;

use installer::agents::{self, AgentError, AgentId, Done, Outcome};
use installer::lifecycle::{self, Report, SetupOpts, UninstallOpts};

use super::{Spec, flag_bool, parse_flags, usage};

const SETUP_FLAGS: [Spec; 7] = [
    ("no-open", true),
    ("no-agents", true),
    ("dry-run", true),
    ("data-dir", false),
    ("approval-mode", false),
    ("for", false),
    ("update-policy", false),
];
const UPDATE_FLAGS: [Spec; 13] = [
    ("from", false),
    ("sha256", false),
    ("manifest", false),
    ("signature", false),
    ("force", true),
    ("dry-run", true),
    ("data-dir", false),
    ("check", true),
    ("yes", true),
    // the helper that the daemon starts: wait, the version the manifest promised, where the order came from
    ("delay", false),
    ("expect-version", false),
    ("source", false),
    ("json", true),
];
const ROLLBACK_FLAGS: [Spec; 3] = [("yes", true), ("dry-run", true), ("data-dir", false)];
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
        &format!("vaultwarden-mcp-broker: {e}\n{}", usage()),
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
    // the approval mode is written before anything starts: the daemon then reads it as its own
    if m.contains_key("for") && !m.contains_key("approval-mode") {
        return bad_flags(have_console, &i18n::t!("cli.args.forNeedsMode"));
    }
    // what is written before anything starts is the person's decision: a setting that weakens the protection
    // (the unattended mode, installing updates by itself) is confirmed on the screen by the operating system
    // (docs/user-verification.md), not by a phrase that this process could have typed for itself
    if (m.contains_key("approval-mode") || m.contains_key("update-policy")) && !opts.dry_run {
        let mut term = cli::StdTerm::new();
        let paths = daemon::Paths::new(cfg.data.dir.clone());
        let chain = daemon::sys::parent_chain(std::process::id(), 10);
        let skip = daemon::DEV_ENV && std::env::var_os("VW_MCP_BROKER_SKIP_AGENT_CHECK").is_some();
        let policy_file = daemon::paths::policy_path();
        let verifier = daemon::verify::standalone(&policy_file, &cfg.data.dir);
        if let Some(mode) = m.get("approval-mode") {
            let code = cli::commands::install_approval_mode(
                &mut term,
                &chain,
                skip,
                &verifier,
                &paths,
                &policy_file,
                mode,
                m.get("for").map_or("", String::as_str),
            )
            .await;
            if code != 0 {
                return code;
            }
        }
        if let Some(policy) = m.get("update-policy") {
            let code = cli::commands::install_update_policy(
                &mut term,
                &chain,
                skip,
                &verifier,
                &paths,
                &policy_file,
                policy,
            )
            .await;
            if code != 0 {
                return code;
            }
        }
    }
    let rep = lifecycle::setup(&cfg, &opts).await;
    let mut text = rep.render();
    if opts.dry_run {
        text.push_str(&format!("\n{}\n", i18n::t!("installer.cmd.setup.plan")));
    } else if rep.ok()
        && !opts.no_open
        && daemon::settings::headless_mode_in(&cfg.data.settings()).resolve()
    {
        text.push_str(&format!(
            "\n{}\n",
            i18n::t!("installer.cmd.setup.doneHeadless")
        ));
    } else if rep.ok() {
        text.push_str(&format!(
            "\n{}\n",
            if opts.no_open {
                i18n::t!("installer.cmd.setup.doneNoOpen")
            } else {
                i18n::t!("installer.cmd.setup.doneOpened")
            }
        ));
    } else {
        text.push_str(&format!(
            "\n{}\n",
            i18n::t!("installer.cmd.setup.incomplete")
        ));
    }
    // a script that runs `setup` without a console does not want a window; a double click does
    announce(
        have_console,
        !wizard,
        &i18n::t!("installer.cmd.setup.title"),
        &text,
        rep.ok(),
    );
    exit_of(&rep)
}

/// A failed line in the style of the steps: `[ERROR] <what>: <why>`.
fn failed_line(what: &str, why: &dyn std::fmt::Display) -> String {
    format!("{} {what}: {why}\n", i18n::t!("installer.mark.failed"))
}

/// Exit code of `update --check` when a newer version is published.
const EXIT_UPDATE_AVAILABLE: i32 = 10;

/// What `update` was asked to do.
pub(crate) async fn update(args: &[String], have_console: bool) -> i32 {
    let m = match parse_flags(args, &[&UPDATE_FLAGS]) {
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
    // the helper of the daemon waits until the answer to the window has gone out
    if let Some(d) = m.get("delay").and_then(|v| v.parse::<u64>().ok()) {
        tokio::time::sleep(std::time::Duration::from_secs(d.min(30))).await;
    }
    if flag(&m, "check") {
        return check_cmd(&cfg, &m, have_console).await;
    }
    match m.get("from").filter(|f| !f.is_empty()) {
        Some(from) => update_from(&cfg, &m, from, have_console).await,
        None => update_online(&cfg, &m, have_console).await,
    }
}

fn announce_update(have_console: bool, text: &str, ok: bool) {
    announce(
        have_console,
        true,
        &i18n::t!("installer.cmd.update.title"),
        text,
        ok,
    );
}

/// `update --check`: asks the release server, verifies, prints. Exit 0: nothing newer; 10: a newer version; 1: failed.
async fn check_cmd(
    cfg: &installer::Config,
    m: &HashMap<String, String>,
    have_console: bool,
) -> i32 {
    use installer::release::Verdict;
    let env = match installer::update::Env::from_build() {
        Ok(e) => e,
        Err(e) => {
            announce_update(
                have_console,
                &failed_line(&i18n::t!("installer.cmd.update.checkTitle"), &e),
                false,
            );
            return 1;
        }
    };
    let now = std::time::SystemTime::now();
    let res = installer::update::check(&env, now).await;
    installer::update::record_check(cfg, now, &res);
    match res {
        Err(e) => {
            announce_update(
                have_console,
                &failed_line(&i18n::t!("installer.cmd.update.checkTitle"), &e),
                false,
            );
            1
        }
        Ok(c) => {
            let (available, forced) = match c.verdict {
                Verdict::UpToDate => (false, false),
                Verdict::Available { forced } => (true, forced),
            };
            let text = if flag(m, "json") {
                format!(
                    "{}\n",
                    serde_json::json!({
                        "current": env.current.as_str(),
                        "latest": c.manifest.version.as_str(),
                        "available": available,
                        "forced": forced,
                        "notes": c.manifest.notes,
                    })
                )
            } else if available {
                let mut t = format!(
                    "{}\n",
                    i18n::t!(
                        if forced {
                            "installer.cmd.check.availableForced"
                        } else {
                            "installer.cmd.check.available"
                        },
                        current = env.current.as_str(),
                        latest = c.manifest.version.as_str()
                    )
                );
                if !c.manifest.notes.is_empty() {
                    t.push_str(&format!(
                        "{}\n",
                        i18n::t!("installer.cmd.check.notes", notes = c.manifest.notes)
                    ));
                }
                t.push_str(&format!("{}\n", i18n::t!("installer.cmd.check.install")));
                t
            } else {
                format!(
                    "{}\n",
                    i18n::t!("installer.cmd.check.latest", current = env.current.as_str())
                )
            };
            announce_update(have_console, &text, true);
            if available { EXIT_UPDATE_AVAILABLE } else { 0 }
        }
    }
}

fn setup_opts(m: &HashMap<String, String>, source: &str, gated: bool) -> SetupOpts {
    SetupOpts {
        no_open: true,
        dry_run: flag(m, "dry-run"),
        force: flag(m, "force"),
        gate: gated.then(|| lifecycle::GateOpts {
            allow_lock: flag(m, "yes"),
        }),
        record: Some(source.to_string()),
        ..SetupOpts::default()
    }
}

/// `update` without a file: fetch, verify, download, install.
async fn update_online(
    cfg: &installer::Config,
    m: &HashMap<String, String>,
    have_console: bool,
) -> i32 {
    use installer::release::Verdict;
    let env = match installer::update::Env::from_build() {
        Ok(e) => e,
        Err(e) => {
            announce_update(
                have_console,
                &failed_line(&i18n::t!("installer.step.update"), &e),
                false,
            );
            return 1;
        }
    };
    let now = std::time::SystemTime::now();
    let res = installer::update::check(&env, now).await;
    installer::update::record_check(cfg, now, &res);
    let checked = match res {
        Ok(c) => c,
        Err(e) => {
            announce_update(
                have_console,
                &failed_line(&i18n::t!("installer.cmd.update.checkTitle"), &e),
                false,
            );
            return 1;
        }
    };
    let Verdict::Available { .. } = checked.verdict else {
        announce_update(
            have_console,
            &format!(
                "{}\n",
                i18n::t!(
                    "installer.cmd.update.nothingToUpdate",
                    current = env.current.as_str()
                )
            ),
            true,
        );
        return 0;
    };
    let Some(asset) = checked.asset.clone() else {
        announce_update(
            have_console,
            &format!(
                "{} {}\n",
                i18n::t!("installer.mark.failed"),
                i18n::t!("installer.cmd.update.noAsset")
            ),
            false,
        );
        return 1;
    };
    let version = checked.manifest.version.as_str().to_string();
    if flag(m, "dry-run") {
        announce_update(
            have_console,
            &format!(
                "{} {}\n",
                i18n::t!("installer.mark.planned"),
                i18n::t!(
                    "installer.cmd.update.plan",
                    name = asset.name,
                    version = version,
                    current = env.current.as_str()
                )
            ),
            true,
        );
        return 0;
    }
    let dir = installer::update::download_dir(cfg);
    let file = match installer::update::download(&asset, &dir).await {
        Ok(f) => f,
        Err(e) => {
            announce_update(
                have_console,
                &failed_line(&i18n::t!("installer.cmd.update.downloadTitle"), &e),
                false,
            );
            return 1;
        }
    };
    let mut opts = setup_opts(m, "manual", true);
    opts.source = Some(file);
    opts.expected_sha256 = Some(asset.sha256.clone());
    opts.expected_version = Some(version);
    let rep = lifecycle::setup(cfg, &opts).await;
    if !flag(m, "dry-run") {
        daemon::daemon::journal_installer_action(
            &cfg.data,
            "program updated from the release server (update)",
            rep.ok(),
            &[("version", serde_json::json!(opts.expected_version))],
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
    let mut text = rep.render();
    if !rep.ok()
        && rep
            .steps
            .iter()
            .any(|s| s.title == lifecycle::restart_deferred_title())
    {
        text.push_str(&format!("\n{}\n", i18n::t!("installer.cmd.update.retry")));
    }
    announce_update(have_console, &text, rep.ok());
    exit_of(&rep)
}

/// `update --from <file>`: the file is the user's; the hash comes from the user or from a signed manifest. The
/// helper of the daemon uses the same path with `--source auto`.
async fn update_from(
    cfg: &installer::Config,
    m: &HashMap<String, String>,
    from: &str,
    have_console: bool,
) -> i32 {
    // the file is not started and not installed until its hash is known to be the right one: typed by the user
    // (`--sha256`, from the release announcement) or listed in a manifest signed with the release key
    let (expected, manifest_version) = match expected_hash(m) {
        Ok(h) => h,
        Err(e) => {
            announce_update(
                have_console,
                &failed_line(&i18n::t!("installer.step.verifyFile"), &e),
                false,
            );
            return 1;
        }
    };
    // a hash that the caller typed says nothing about who made the file: whoever can run this command can type the
    // hash of a file of his own. Only a signed manifest stands for the release key; a typed hash needs the person
    // on the screen (docs/user-verification.md)
    let manifest_version_is_none = manifest_version.is_none();
    if manifest_version.is_none() {
        let mut term = cli::StdTerm::new();
        let policy_file = daemon::paths::policy_path();
        let verifier = daemon::verify::standalone(&policy_file, &cfg.data.dir);
        if let Err(code) = cli::commands::confirm_program_change(&mut term, &verifier).await {
            return code;
        }
    }
    let source = m.get("source").map_or("manual", String::as_str);
    let mut opts = setup_opts(m, source, m.contains_key("source"));
    opts.source = Some(PathBuf::from(from));
    opts.expected_sha256 = Some(expected);
    opts.expected_version = m.get("expect-version").cloned().or(manifest_version);
    let hash_typed = manifest_version_is_none;
    let rep = lifecycle::setup(cfg, &opts).await;
    if !flag(m, "dry-run") {
        daemon::daemon::journal_installer_action(
            &cfg.data,
            "program replaced from a file (update --from)",
            rep.ok(),
            &[
                ("source", serde_json::json!(from)),
                ("hash_typed", serde_json::json!(hash_typed)),
            ],
        );
    }
    // the verified download of the automatic update is not kept
    let dl = installer::update::download_dir(cfg);
    if std::path::Path::new(from).starts_with(&dl) {
        let _ = std::fs::remove_dir_all(&dl);
    }
    announce_update(have_console, &rep.render(), rep.ok());
    exit_of(&rep)
}

pub(crate) async fn rollback(args: &[String], have_console: bool) -> i32 {
    let m = match parse_flags(args, &[&ROLLBACK_FLAGS]) {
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
    let rep = lifecycle::rollback(&cfg, flag(&m, "dry-run"), flag(&m, "yes")).await;
    if !flag(&m, "dry-run") {
        daemon::daemon::journal_installer_action(&cfg.data, "rollback", rep.ok(), &[]);
    }
    announce(
        have_console,
        true,
        &i18n::t!("installer.cmd.rollback.title"),
        &rep.render(),
        rep.ok(),
    );
    exit_of(&rep)
}

/// The SHA-256 the update file must have, and the version it must report when a manifest names one: from
/// `--sha256`, or from the manifest whose signature the release key confirms (the file for this system). Both
/// given: they must agree. None: an error that says what to pass.
fn expected_hash(m: &HashMap<String, String>) -> Result<(String, Option<String>), String> {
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
            let manifest = std::fs::read(path)
                .map_err(|_| i18n::t!("installer.cmd.hash.manifestUnreadable"))?;
            let sig = std::fs::read(&sig_path)
                .map_err(|_| i18n::t!("installer.cmd.hash.signatureUnreadable", path = sig_path))?;
            let ok = installer::release::verify_manifest(
                &manifest,
                &sig,
                &installer::release::trusted_keys(),
                std::time::SystemTime::now(),
            )
            .map_err(|e| e.message)?;
            let (os, arch) = installer::release::platform();
            let asset = ok.asset_for(os, arch).map_err(|e| e.message)?;
            Some((asset.sha256.clone(), ok.version.as_str().to_string()))
        }
        None => None,
    };
    match (typed, signed) {
        (Some(a), Some((b, _))) if a != b => Err(i18n::t!("installer.cmd.hash.mismatch")),
        (Some(h), None) => Ok((h, None)),
        (_, Some((h, v))) => Ok((h, Some(v))),
        (None, None) => Err(i18n::t!("installer.cmd.hash.required")),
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
        text.push_str(&format!("\n{}\n", i18n::t!("installer.cmd.uninstall.plan")));
    } else if rep.ok() {
        text.push_str(&format!("\n{}\n", i18n::t!("installer.cmd.uninstall.done")));
    }
    announce(
        have_console,
        quiet,
        &i18n::t!("installer.cmd.uninstall.title"),
        &text,
        rep.ok(),
    );
    exit_of(&rep)
}

fn print_done(title: &str, res: &Result<Done, AgentError>, dry: bool) -> bool {
    match res {
        Ok(d) if d.outcome == Outcome::Already => {
            println!("{title}: {}", i18n::t!("installer.cmd.done.nothingToDo"));
            true
        }
        Ok(d) if dry => {
            println!("{title}: {}", i18n::t!("installer.cmd.done.plan"));
            for c in &d.commands {
                println!("    {c}");
            }
            true
        }
        Ok(_) => {
            println!("{title}: {}", i18n::t!("installer.cmd.done.done"));
            true
        }
        Err(AgentError::NotInstalled) => {
            println!("{title}: {}", i18n::t!("installer.cmd.done.notInstalled"));
            true
        }
        Err(e) => {
            println!(
                "{title}: {}",
                i18n::t!("installer.cmd.done.error", detail = e)
            );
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
            "{}",
            i18n::t!("installer.cmd.hub.notFound", dir = s.dir.display())
        );
        return 0;
    }
    if connect {
        if s.link == HubLink::Connected {
            println!("{}", i18n::t!("installer.cmd.hub.alreadyListed"));
            return 0;
        }
        println!(
            "{}",
            i18n::t!("installer.cmd.hub.manual", step = hub::terminal_step())
        );
        if s.link != HubLink::NotListed {
            println!("{}", s.reason().unwrap_or_default());
        }
        if s.wants_entry() {
            println!("{}", i18n::t!("installer.cmd.hub.entryForAdd"));
            println!("{}", hub::entry(exe));
        }
        return 3;
    }
    if s.link == HubLink::NotListed {
        println!("{}", i18n::t!("installer.cmd.hub.notListed"));
        return 0;
    }
    println!("{}", i18n::t!("installer.cmd.hub.removeManually"));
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
                eprintln!("{}", i18n::t!("installer.cmd.unknownAgent", target = t));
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
                println!("{}", i18n::t!("installer.cmd.wrap.none"));
            }
            for c in list {
                let mark = if c.wrapped {
                    i18n::t!("installer.cmd.wrap.wrapped")
                } else if c.unsupported.is_some() {
                    i18n::t!("installer.cmd.wrap.unsupported")
                } else {
                    i18n::t!("installer.cmd.wrap.wrappable")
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
            eprintln!("{}", usage());
            return 2;
        }
    }
    i32::from(!ok)
}
