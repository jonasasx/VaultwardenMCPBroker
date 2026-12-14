//! The smaller commands: `status`, `approvals`, `approve`, `log`, `decisions`, `settings`.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use daemon::DaemonClient;
use daemon::clock::rfc3339;
use daemon::proto::code;
use serde_json::{Value, json};

use crate::text::{
    Style, card, event_line, field, human_span, human_time, para, parse_since, styled,
};
use crate::{
    EXIT_FAIL, EXIT_OK, EXIT_USAGE, Fail, Line, Term, call, confirm, report, require_terminal,
};

fn s_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn b_of(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

/// Why the vault is locked, in words; `None` for a reason this version does not know.
fn lock_reason(r: &str) -> Option<String> {
    match r {
        "manual" | "expired" | "auth_failed" | "idle" | "tampered" | "server_unreachable" => Some(
            i18n::translate(i18n::language(), &format!("cli.lockReason.{r}"), &[]),
        ),
        _ => None,
    }
}

// ---------------------------------------------------------------- status

/// Where the user finds the shortcut of the program.
#[cfg(windows)]
const SHORTCUT_KEY: &str = "cli.status.shortcutWindows";
/// Where the user finds the shortcut of the program.
#[cfg(not(windows))]
const SHORTCUT_KEY: &str = "cli.status.shortcutOther";

/// `vaultwarden-mcp-broker status`.
pub async fn status(client: &Arc<DaemonClient>, term: &mut dyn Term) -> i32 {
    let st = Style::new(term.color());
    let w = term.width();
    let s = match call(client, term, "cli_status", json!({})).await {
        Ok(s) => s,
        Err(f) => return report(term, &f),
    };
    let mut o = String::new();
    o.push_str(&format!(
        "{}\n",
        i18n::t!("cli.status.running", version = s_of(&s, "version"))
    ));
    if s_of(&s, "state") == "unlocked" {
        match s.get("expires_at").and_then(Value::as_str) {
            Some(t) => {
                o.push_str(&format!(
                    "{}\n",
                    i18n::t!("cli.status.unlockedUntil", time = human_time(t))
                ));
                if let Some(left) = daemon::clock::parse_rfc3339(t)
                    .and_then(|e| e.duration_since(SystemTime::now()).ok())
                {
                    o.push_str(&format!(
                        "{}\n",
                        i18n::t!("cli.status.keyLeft", span = human_span(left))
                    ));
                }
            }
            None => o.push_str(&format!(
                "{}\n",
                i18n::t!("cli.status.unlockedUntilRestart")
            )),
        }
    } else {
        let reason = lock_reason(s.get("lock_reason").and_then(Value::as_str).unwrap_or(""));
        o.push_str(&format!(
            "{}\n",
            match reason {
                Some(reason) => i18n::t!("cli.status.lockedWithReason", reason = reason),
                None => i18n::t!("cli.status.locked"),
            }
        ));
        if s_of(&s, "state") == "locked" {
            o.push_str(&format!("{}\n", i18n::t!("cli.status.howToUnlock")));
        }
    }
    // the key of the saved session lives in the memory of the daemon: a restart of the daemon loses it
    if s.get("key_store")
        .and_then(|k| k.get("survives_restart"))
        .and_then(Value::as_bool)
        == Some(false)
    {
        o.push_str(&format!("{}\n", i18n::t!("cli.status.noKeyStore")));
    }
    if !s_of(&s, "server").is_empty() {
        o.push_str(&format!(
            "{}\n",
            i18n::t!(
                "cli.status.server",
                server = s_of(&s, "server"),
                email = s_of(&s, "email")
            )
        ));
    }
    let n = s
        .get("pending_approvals")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    o.push_str(&format!("{}\n", i18n::t!("cli.status.pending", count = n)));
    let mode = s.get("mode").cloned().unwrap_or(Value::Null);
    let headless = b_of(&mode, "headless");
    let mode_key = if headless {
        "cli.status.modeHeadless"
    } else {
        "cli.status.modeScreen"
    };
    o.push_str(&format!(
        "{}\n",
        i18n::translate(
            i18n::language(),
            mode_key,
            &[("setting", s_of(&mode, "setting").to_string())]
        )
    ));
    // the daemon runs in a session other than the one of the user at the console: it opens nothing by itself
    if !headless && mode.get("shows_ui").and_then(Value::as_bool) == Some(false) {
        let hint = i18n::translate(i18n::language(), SHORTCUT_KEY, &[]);
        o.push_str(&format!(
            "{}\n",
            i18n::t!("cli.status.notUserSession", hint = hint)
        ));
    }
    let win = s.get("windows").cloned().unwrap_or(Value::Null);
    o.push_str(&format!(
        "{}\n",
        if b_of(&win, "browser_open") {
            i18n::t!("cli.status.windowOpen")
        } else {
            i18n::t!("cli.status.windowClosed")
        }
    ));
    o.push_str(&format!(
        "{}\n",
        if b_of(&win, "terminals_watching") {
            i18n::t!("cli.status.watching")
        } else {
            i18n::t!("cli.status.notWatching")
        }
    ));
    o.push_str(&format!(
        "{}\n",
        i18n::t!(
            "cli.status.agents",
            count = s.get("clients").and_then(Value::as_u64).unwrap_or(0)
        )
    ));
    let approval = s.get("approval").cloned().unwrap_or(Value::Null);
    if s_of(&approval, "mode") == "allow_all" {
        o.push_str(&styled(&i18n::t!("cli.status.unattendedOn"), w, |l| {
            st.alarm(l)
        }));
        o.push_str(&match approval.get("until").and_then(Value::as_str) {
            Some(t) => format!(
                "{}\n",
                i18n::t!("cli.status.unattendedUntil", time = human_time(t))
            ),
            None => format!("{}\n", i18n::t!("cli.status.unattendedForever")),
        });
    }
    let prot = s.get("protection").cloned().unwrap_or(Value::Null);
    if !b_of(&prot, "ask_on_first_use") || !b_of(&prot, "bind_host") {
        o.push_str(&styled(
            &i18n::t!("cli.status.protectionWeakened"),
            w,
            |l| st.alarm(l),
        ));
        if !b_of(&prot, "ask_on_first_use") {
            o.push_str(&format!("{}\n", i18n::t!("cli.status.confirmationsOff")));
        }
        if !b_of(&prot, "bind_host") {
            o.push_str(&format!("{}\n", i18n::t!("cli.status.bindHostOff")));
        }
    }
    if let Some(t) = s.get("tamper_notice").and_then(Value::as_str) {
        o.push_str(&styled(
            &i18n::t!("cli.status.attention", text = t),
            w,
            |l| st.alarm(l),
        ));
    }
    if headless && n > 0 && !b_of(&win, "terminals_watching") {
        o.push_str(&styled(&i18n::t!("cli.status.requestsWaiting"), w, |l| {
            st.warn(l)
        }));
    }
    term.out(&o);
    EXIT_OK
}

// ---------------------------------------------------------------- approvals

/// `vaultwarden-mcp-broker approvals`: the list of the requests that wait.
pub async fn approvals(client: &Arc<DaemonClient>, term: &mut dyn Term) -> i32 {
    let w = term.width();
    let r = match call(client, term, "cli_approvals", json!({})).await {
        Ok(r) => r,
        Err(f) => return report(term, &f),
    };
    let list = r
        .get("approvals")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if list.is_empty() {
        term.out(&para(&i18n::t!("cli.approvals.none"), w));
        return EXIT_OK;
    }
    let st = Style::new(term.color());
    for p in &list {
        term.out(&card(p, w, st));
        term.out(&format!(
            "{}\n\n",
            i18n::t!("cli.approvals.answerHint", id = s_of(p, "id"))
        ));
    }
    EXIT_OK
}

/// `vaultwarden-mcp-broker approve <id> once|always|deny`.
pub async fn approve(
    client: &Arc<DaemonClient>,
    term: &mut dyn Term,
    id: &str,
    decision: &str,
) -> i32 {
    let w = term.width();
    let d = match decision {
        "once" => "allow_once",
        "always" => "allow_always",
        "deny" => "deny",
        _ => {
            term.err(&para(&i18n::t!("cli.approve.invalidDecision"), w));
            return EXIT_USAGE;
        }
    };
    if let Err(f) = require_terminal(term) {
        return report(term, &f);
    }
    match call(
        client,
        term,
        "cli_approve",
        json!({"id": id, "decision": d}),
    )
    .await
    {
        Ok(_) => {
            let said = match d {
                "allow_once" => i18n::t!("cli.approve.resultOnce"),
                "allow_always" => i18n::t!("cli.approve.resultAlways"),
                _ => i18n::t!("cli.approve.resultDeny"),
            };
            term.out(&format!("{said}\n"));
            EXIT_OK
        }
        Err(Fail::Refused {
            code: c, message, ..
        }) if c == code::INVALID_FIELD => {
            term.err(&para(&message, w));
            EXIT_USAGE
        }
        Err(f) => report(term, &f),
    }
}

// ---------------------------------------------------------------- log

/// Options of `log`.
#[derive(Clone, Debug, Default)]
pub struct LogOpts {
    /// `--since`: a period (`1h`) or a time.
    pub since: Option<String>,
    /// `--follow`.
    pub follow: bool,
    /// `--agent`.
    pub agent: Option<String>,
    /// `--result ok|denied|error`.
    pub result: Option<String>,
    /// `--limit`.
    pub limit: Option<u32>,
    /// Test only: how many polls `--follow` makes before it stops (`None`: until the terminal ends).
    pub follow_polls: Option<u32>,
}

/// `vaultwarden-mcp-broker log`.
pub async fn log(client: &Arc<DaemonClient>, term: &mut dyn Term, opts: &LogOpts) -> i32 {
    let w = term.width();
    let mut since = None;
    if let Some(s) = &opts.since {
        match parse_since(s, SystemTime::now()) {
            Ok(t) => since = Some(rfc3339(t)),
            Err(m) => {
                term.err(&para(&m, w));
                return EXIT_USAGE;
            }
        }
    }
    let mut params = json!({"limit": opts.limit.unwrap_or(200)});
    if let Some(o) = params.as_object_mut() {
        if let Some(s) = &since {
            o.insert("since".into(), json!(s));
        }
        if let Some(a) = &opts.agent {
            o.insert("agent".into(), json!(a));
        }
        if let Some(r) = &opts.result {
            o.insert("result".into(), json!(r));
        }
    }
    let r = match call(client, term, "cli_log", params.clone()).await {
        Ok(r) => r,
        Err(Fail::Refused {
            code: c, message, ..
        }) if c == code::INVALID_FIELD => {
            term.err(&para(&message, w));
            return EXIT_USAGE;
        }
        Err(f) => return report(term, &f),
    };
    // the daemon gives the newest first; a person reads from the oldest
    let mut events: Vec<Value> = r
        .get("events")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    events.reverse();
    let mut seen: HashSet<String> = HashSet::new();
    let mut last_t = since.clone();
    if events.is_empty() && !opts.follow {
        term.out(&para(&i18n::t!("cli.log.noEvents"), w));
    }
    for e in &events {
        if !term.out(&format!("{}\n", event_line(e))) {
            return EXIT_OK;
        }
        seen.insert(e.to_string());
        if let Some(t) = e.get("t").and_then(Value::as_str)
            && last_t.as_deref().is_none_or(|l| t > l)
        {
            last_t = Some(t.to_string());
        }
    }
    if !opts.follow {
        return EXIT_OK;
    }
    // follow: new events every second; the events of the last second are read again and the repeats dropped
    let mut polls = 0u32;
    loop {
        if let Some(max) = opts.follow_polls {
            if polls >= max {
                return EXIT_OK;
            }
            polls += 1;
        }
        match term.read_line(Some(Duration::from_secs(1))) {
            Line::Eof => return EXIT_OK,
            Line::Text(_) | Line::Timeout => {}
        }
        let from = last_t
            .as_deref()
            .and_then(daemon::clock::parse_rfc3339)
            .map(|t| rfc3339(t - Duration::from_secs(1)));
        let mut p = params.clone();
        if let (Some(o), Some(f)) = (p.as_object_mut(), from) {
            o.insert("since".into(), json!(f));
        }
        let Ok(r) = call(client, term, "cli_log", p).await else {
            continue;
        };
        let mut fresh: Vec<Value> = r
            .get("events")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        fresh.reverse();
        for e in fresh {
            let key = e.to_string();
            if !seen.insert(key) {
                continue;
            }
            if !term.out(&format!("{}\n", event_line(&e))) {
                return EXIT_OK;
            }
            if let Some(t) = e.get("t").and_then(Value::as_str)
                && last_t.as_deref().is_none_or(|l| t > l)
            {
                last_t = Some(t.to_string());
            }
        }
    }
}

// ---------------------------------------------------------------- decisions

/// What `decisions` does.
#[derive(Clone, Debug)]
pub enum DecisionsCmd {
    /// The list.
    List,
    /// Revokes one decision.
    Revoke(String),
    /// Revokes all of them.
    RevokeAll,
}

/// `vaultwarden-mcp-broker decisions [list|revoke <id>|revoke-all]`.
pub async fn decisions(client: &Arc<DaemonClient>, term: &mut dyn Term, cmd: &DecisionsCmd) -> i32 {
    let w = term.width();
    match cmd {
        DecisionsCmd::List => {
            let r = match call(client, term, "cli_decisions", json!({})).await {
                Ok(r) => r,
                Err(f) => return report(term, &f),
            };
            let list = r
                .get("decisions")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if list.is_empty() {
                term.out(&para(&i18n::t!("cli.decisions.none"), w));
                return EXIT_OK;
            }
            term.out(&para(&i18n::t!("cli.decisions.header"), w));
            for d in list {
                term.out(&format!(
                    "{}  {}",
                    s_of(&d, "id"),
                    field(
                        &i18n::t!("cli.decisions.agentLabel"),
                        &i18n::t!(
                            "cli.decisions.row",
                            client = s_of(&d, "client"),
                            item = s_of(&d, "item"),
                            scope = s_of(&d, "scope"),
                            time = human_time(s_of(&d, "created"))
                        ),
                        w.saturating_sub(14)
                    )
                ));
            }
            EXIT_OK
        }
        DecisionsCmd::Revoke(id) => {
            if let Err(f) = require_terminal(term) {
                return report(term, &f);
            }
            match call(client, term, "cli_decision_revoke", json!({"id": id})).await {
                Ok(_) => {
                    term.out(&format!("{}\n", i18n::t!("cli.decisions.revoked")));
                    EXIT_OK
                }
                Err(f) => report(term, &f),
            }
        }
        DecisionsCmd::RevokeAll => {
            if let Err(f) = require_terminal(term) {
                return report(term, &f);
            }
            let n = match call(client, term, "cli_decisions", json!({})).await {
                Ok(r) => r
                    .get("decisions")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len),
                Err(f) => return report(term, &f),
            };
            if n == 0 {
                term.out(&para(&i18n::t!("cli.decisions.none"), w));
                return EXIT_OK;
            }
            if !confirm(
                term,
                &i18n::t!("cli.decisions.confirmAll", count = n),
                false,
            ) {
                term.out(&format!("{}\n", i18n::t!("cli.decisions.unchanged")));
                return EXIT_FAIL;
            }
            match call(client, term, "cli_decision_revoke", json!({"all": true})).await {
                Ok(r) => {
                    term.out(&format!(
                        "{}\n",
                        i18n::t!(
                            "cli.decisions.revokedCount",
                            count = r.get("revoked").and_then(Value::as_u64).unwrap_or(0)
                        )
                    ));
                    EXIT_OK
                }
                Err(f) => report(term, &f),
            }
        }
    }
}

// ---------------------------------------------------------------- settings

fn setting_rows(v: &Value) -> Vec<(&'static str, String, String)> {
    let s = v.get("settings").cloned().unwrap_or(Value::Null);
    let onoff = |k: &str| if b_of(&s, k) { "true" } else { "false" }.to_string();
    let num = |k: &str| s.get(k).and_then(Value::as_u64).unwrap_or(0).to_string();
    let desc = |k: &str| {
        let args = [("languages", crate::text::language_ids())];
        i18n::translate(i18n::language(), &format!("cli.settings.desc.{k}"), &args)
    };
    vec![
        ("server", s_of(&s, "server").to_string(), desc("server")),
        ("email", s_of(&s, "email").to_string(), desc("email")),
        (
            "retention_days",
            num("retention_days"),
            desc("retention_days"),
        ),
        (
            "ask_on_first_use",
            onoff("ask_on_first_use"),
            desc("ask_on_first_use"),
        ),
        ("bind_host", onoff("bind_host"), desc("bind_host")),
        (
            "idle_lock_minutes",
            num("idle_lock_minutes"),
            desc("idle_lock_minutes"),
        ),
        (
            "approval_mode",
            s_of(&s, "approval_mode").to_string(),
            desc("approval_mode"),
        ),
        (
            "headless",
            s_of(&s, "headless").to_string(),
            desc("headless"),
        ),
        (
            "update_policy",
            s_of(&s, "update_policy").to_string(),
            desc("update_policy"),
        ),
        (
            "language",
            s_of(&s, "language").to_string(),
            desc("language"),
        ),
    ]
}

/// What `settings` does.
#[derive(Clone, Debug)]
pub enum SettingsCmd {
    /// Shows all settings or one.
    Get(Option<String>),
    /// Changes one.
    Set(String, String),
    /// Changes one that takes a duration (`approval_mode allow_all --for 1h`).
    SetFor(String, String, String),
}

impl SettingsCmd {
    /// The key, the value and the duration of a `set`.
    fn set_parts(&self) -> Option<(&str, &str, Option<&str>)> {
        match self {
            SettingsCmd::Get(_) => None,
            SettingsCmd::Set(k, v) => Some((k, v, None)),
            SettingsCmd::SetFor(k, v, d) => Some((k, v, Some(d))),
        }
    }
}

/// `vaultwarden-mcp-broker settings [get [<key>]|set <key> <value>]`.
pub async fn settings(client: &Arc<DaemonClient>, term: &mut dyn Term, cmd: &SettingsCmd) -> i32 {
    let st = Style::new(term.color());
    let w = term.width();
    match cmd {
        SettingsCmd::Get(key) => {
            let r = match call(client, term, "cli_settings_get", json!({})).await {
                Ok(r) => r,
                Err(f) => return report(term, &f),
            };
            let rows = setting_rows(&r);
            if let Some(k) = key {
                return match rows.iter().find(|(name, _, _)| name == k) {
                    Some((_, v, _)) => {
                        term.out(&format!("{v}\n"));
                        EXIT_OK
                    }
                    None => {
                        term.err(&para(&i18n::t!("cli.settings.notFound"), w));
                        EXIT_USAGE
                    }
                };
            }
            for (name, v, what) in rows {
                term.out(&field(
                    name,
                    &format!("{} ({what})", if v.is_empty() { "—" } else { &v }),
                    w,
                ));
            }
            if b_of(&r, "headless_now") {
                term.out(&format!("{}\n", i18n::t!("cli.settings.headlessNow")));
            }
            if let Some(t) = r
                .get("approval")
                .and_then(|a| a.get("until"))
                .and_then(Value::as_str)
            {
                term.out(&styled(
                    &i18n::t!("cli.settings.allowAllUntil", time = human_time(t)),
                    w,
                    |l| st.alarm(l),
                ));
            }
            EXIT_OK
        }
        SettingsCmd::Set(..) | SettingsCmd::SetFor(..) => {
            let Some((key, value, duration)) = cmd.set_parts() else {
                return EXIT_USAGE;
            };
            if let Err(f) = require_terminal(term) {
                return report(term, &f);
            }
            let mut params = json!({"key": key, "value": value});
            if let (Some(d), Some(o)) = (duration, params.as_object_mut()) {
                o.insert("for".into(), json!(d));
            }
            let mut phrase_sent = false;
            loop {
                match call(client, term, "cli_settings_set", params.clone()).await {
                    Ok(_) => {
                        term.out(&format!(
                            "{}\n",
                            st.good(&i18n::t!("cli.settings.changed", key = key))
                        ));
                        return EXIT_OK;
                    }
                    Err(Fail::Refused {
                        code: c,
                        message,
                        data,
                    }) if c == code::CONFIRMATION_REQUIRED || c == code::INVALID_CONFIRM_PHRASE => {
                        if c == code::INVALID_CONFIRM_PHRASE || phrase_sent {
                            term.err(&styled(&message, w, |l| st.alarm(l)));
                            return EXIT_FAIL;
                        }
                        match data.get("kind").and_then(Value::as_str) {
                            Some("phrase") => {
                                let phrase =
                                    data.get("phrase").and_then(Value::as_str).unwrap_or("");
                                let risk = data.get("risk").and_then(Value::as_str).unwrap_or("");
                                term.out(&styled(
                                    &i18n::t!("cli.settings.protectionWeakened"),
                                    w,
                                    |l| st.alarm(l),
                                ));
                                term.out(&para(risk, w));
                                term.out(&para(
                                    &i18n::t!("cli.settings.confirmPhrase", phrase = phrase),
                                    w,
                                ));
                                term.out("> ");
                                let typed = match term.read_line(None) {
                                    Line::Text(t) => t,
                                    _ => return EXIT_FAIL,
                                };
                                if let Some(o) = params.as_object_mut() {
                                    o.insert("confirm_phrase".into(), json!(typed));
                                }
                                phrase_sent = true;
                            }
                            Some("server_change") => {
                                term.out(&styled(&message, w, |l| st.warn(l)));
                                if !confirm(term, &i18n::t!("cli.settings.changeServer"), false) {
                                    return EXIT_FAIL;
                                }
                                if let Some(o) = params.as_object_mut() {
                                    o.insert("confirm_server_change".into(), json!(true));
                                }
                            }
                            _ => {
                                term.err(&para(&message, w));
                                return EXIT_FAIL;
                            }
                        }
                    }
                    Err(Fail::Refused {
                        code: c, message, ..
                    }) if c == code::INVALID_FIELD || c == code::LOCKED_REQUIRED => {
                        term.err(&para(&message, w));
                        return if c == code::INVALID_FIELD {
                            EXIT_USAGE
                        } else {
                            EXIT_FAIL
                        };
                    }
                    Err(f) => return report(term, &f),
                }
            }
        }
    }
}

// ---------------------------------------------------------------- install-time approval mode

/// `setup --approval-mode ask|allow_all [--for 1h|24h|7d]`: sets the mode in the data of a program that is not running
/// yet. Turning the unattended mode on is a weakening of the protection and follows the rules of `settings set`: a
/// terminal, no recognised agent among the parents of the process (`chain`; `skip_agent_check` is the debug switch of
/// the tests) and the typed phrase. `ask` needs none of that.
pub fn install_approval_mode(
    term: &mut dyn Term,
    chain: &[daemon::sys::ProcInfo],
    skip_agent_check: bool,
    paths: &daemon::Paths,
    policy_file: &std::path::Path,
    mode_text: &str,
    for_text: &str,
) -> i32 {
    use daemon::settings::{ApprovalMode, parse_allow_all_for};
    let st = Style::new(term.color());
    let w = term.width();
    let Some(mode) = ApprovalMode::parse(mode_text) else {
        term.err(&para(&i18n::t!("daemon.cli.approvalModeValues"), w));
        return EXIT_USAGE;
    };
    let Ok(duration) = parse_allow_all_for(for_text) else {
        term.err(&para(&i18n::t!("daemon.cli.allowAllForValues"), w));
        return EXIT_USAGE;
    };
    if mode == ApprovalMode::AllowAll {
        let agent = daemon::ipc_server::window_open_allowed(chain).is_err();
        if require_terminal(term).is_err() || (agent && !skip_agent_check) {
            return report(term, &Fail::Human);
        }
        let Some((phrase, risk)) = daemon::cli_api::weaken_phrase("approval_mode") else {
            return EXIT_FAIL;
        };
        term.out(&styled(
            &i18n::t!("cli.settings.protectionWeakened"),
            w,
            |l| st.alarm(l),
        ));
        term.out(&para(&risk, w));
        term.out(&para(
            &i18n::t!("cli.settings.confirmPhrase", phrase = phrase),
            w,
        ));
        term.out("> ");
        let typed = match term.read_line(None) {
            Line::Text(t) => t,
            _ => return EXIT_FAIL,
        };
        let norm = |s: &str| {
            s.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
        };
        if norm(&typed) != norm(&phrase) {
            term.err(&styled(&i18n::t!("daemon.cli.phraseMismatch"), w, |l| {
                st.alarm(l)
            }));
            return EXIT_FAIL;
        }
    }
    let clock = daemon::clock::SystemClock;
    match daemon::daemon::set_approval_mode_offline(paths, policy_file, &clock, mode, duration) {
        Ok(()) => {
            match mode {
                ApprovalMode::Ask => {
                    term.out(&format!("{}\n", i18n::t!("cli.setup.approvalAsk")));
                }
                ApprovalMode::AllowAll => {
                    term.out(&styled(&i18n::t!("cli.status.unattendedOn"), w, |l| {
                        st.alarm(l)
                    }));
                    term.out(&match duration {
                        Some(d) => format!(
                            "{}\n",
                            i18n::t!(
                                "cli.status.unattendedUntil",
                                time = human_time(&rfc3339(SystemTime::now() + d))
                            )
                        ),
                        None => format!("{}\n", i18n::t!("cli.status.unattendedForever")),
                    });
                }
            }
            EXIT_OK
        }
        Err(daemon::daemon::OfflineError::Running) => {
            term.err(&para(&i18n::t!("cli.setup.daemonRunning"), w));
            EXIT_FAIL
        }
        Err(daemon::daemon::OfflineError::Io(e)) => {
            term.err(&para(
                &format!("{}: {e}", i18n::t!("daemon.msg.saveFailed")),
                w,
            ));
            EXIT_FAIL
        }
    }
}
