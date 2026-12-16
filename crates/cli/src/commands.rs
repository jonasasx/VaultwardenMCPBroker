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
    EXIT_FAIL, EXIT_OK, EXIT_USAGE, Fail, Line, Term, call, call_verified, confirm, report,
    require_terminal,
};

/// How long a command waits for the person to answer the question of the operating system (the daemon gives up at
/// 75 seconds).
pub const VERIFY_WAIT: Duration = Duration::from_secs(100);

fn s_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn b_of(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

/// Why the vault is locked, in words; `None` for a reason this version does not know.
fn lock_reason(r: &str) -> Option<String> {
    match r {
        "manual" | "expired" | "auth_failed" | "idle" | "tampered" | "server_unreachable"
        | "restoring" => Some(i18n::translate(
            i18n::language(),
            &format!("cli.lockReason.{r}"),
            &[],
        )),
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
        // a restore after a start needs nothing from the person: the broker is checking the saved sign-in
        if s_of(&s, "state") == "locked" && s_of(&s, "lock_reason") != "restoring" {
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
    // the daemon runs in a session that nobody sees (the service session, a disconnected or a locked one): it opens
    // nothing by itself
    if !headless && mode.get("shows_ui").and_then(Value::as_bool) == Some(false) {
        let hint = i18n::translate(i18n::language(), SHORTCUT_KEY, &[]);
        o.push_str(&format!(
            "{}\n",
            i18n::t!("cli.status.notUserSession", hint = hint)
        ));
    }
    // how the person is asked before the sign-in leaves or the protection is weakened
    if let Some(v) = s
        .get("verification")
        .and_then(|v| v.get("mode"))
        .and_then(Value::as_str)
    {
        let key = match v {
            "system" => "cli.status.verifySystem",
            "challenge" => "cli.status.verifyChallenge",
            "off" => "cli.status.verifyOff",
            _ => "cli.status.verifyUnavailable",
        };
        o.push_str(&format!(
            "{}\n",
            i18n::translate(i18n::language(), key, &[])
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
    if let Err(f) = require_terminal(client, term).await {
        return report(term, &f);
    }
    let params = json!({"id": id, "decision": d});
    let res = if d == "deny" {
        call(client, term, "cli_approve", params).await
    } else {
        // the operating system asks the person before an agent is let in (where the machine can ask)
        call_verified(client, term, "cli_approve", params, VERIFY_WAIT).await
    };
    match res {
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
            if let Err(f) = require_terminal(client, term).await {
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
            if let Err(f) = require_terminal(client, term).await {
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
            "user_verification",
            s_of(&s, "user_verification").to_string(),
            desc("user_verification"),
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
            if let Err(f) = require_terminal(client, term).await {
                return report(term, &f);
            }
            let mut params = json!({"key": key, "value": value});
            if let (Some(d), Some(o)) = (duration, params.as_object_mut()) {
                o.insert("for".into(), json!(d));
            }
            loop {
                // a change that weakens the protection is asked of the person by the operating system (on the
                // screen of this computer); the first answers only tell what it costs
                let confirmed = params.get("confirm_risk").is_some();
                let res = if confirmed {
                    call_verified(
                        client,
                        term,
                        "cli_settings_set",
                        params.clone(),
                        VERIFY_WAIT,
                    )
                    .await
                } else {
                    call(client, term, "cli_settings_set", params.clone()).await
                };
                match res {
                    Ok(reply) => {
                        term.out(&format!(
                            "{}
",
                            st.good(&i18n::t!("cli.settings.changed", key = key))
                        ));
                        // the default mode asks nothing: the reply names what the change took away
                        if let Some(risk) = reply.get("risk").and_then(Value::as_str) {
                            term.out(&styled(
                                &i18n::t!("cli.settings.protectionWeakened"),
                                w,
                                |l| st.alarm(l),
                            ));
                            term.out(&para(risk, w));
                        }
                        return EXIT_OK;
                    }
                    Err(Fail::Refused {
                        code: c,
                        message,
                        data,
                    }) if c == code::CONFIRMATION_REQUIRED => {
                        match data.get("kind").and_then(Value::as_str) {
                            Some("risk") if !confirmed => {
                                let risk = data.get("risk").and_then(Value::as_str).unwrap_or("");
                                term.out(&styled(
                                    &i18n::t!("cli.settings.protectionWeakened"),
                                    w,
                                    |l| st.alarm(l),
                                ));
                                term.out(&para(risk, w));
                                if !confirm(term, &i18n::t!("cli.settings.weakenQuestion"), false) {
                                    return EXIT_FAIL;
                                }
                                if let Some(o) = params.as_object_mut() {
                                    o.insert("confirm_risk".into(), json!(true));
                                }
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

// ---------------------------------------------------------------- install-time settings

/// The person's answer to the question of the operating system, for a command that runs without a daemon (the
/// installer): the same service as in the daemon, asked from this process. A code that a dialog shows is typed here.
/// `Ok` or the exit code to return.
async fn verify_here(
    term: &mut dyn Term,
    verifier: &daemon::verify::Verifier,
    purpose: daemon::verify::Purpose,
    detail: &str,
) -> Result<(), i32> {
    use daemon::verify::{Denied, Proof, reason_text};
    let w = term.width();
    let reason = reason_text(purpose, detail);
    if verifier.state() == "system" {
        term.out(&format!("{}\n", i18n::t!("cli.verify.system")));
    }
    let mut proof: Option<Proof> = None;
    for _ in 0..4 {
        match verifier
            .require(purpose, &reason, proof.as_ref(), "installer")
            .await
        {
            Ok(()) => return Ok(()),
            Err(d @ (Denied::Required { .. } | Denied::WrongCode { .. })) => {
                let (Denied::Required { id } | Denied::WrongCode { id, .. }) = &d else {
                    return Err(EXIT_FAIL);
                };
                if matches!(d, Denied::WrongCode { .. }) {
                    term.err(&para(&d.text(), w));
                }
                term.out(&format!("{}\n> ", i18n::t!("cli.verify.typeCode")));
                let Line::Text(code) = term.read_line(None) else {
                    return Err(EXIT_FAIL);
                };
                proof = Some(Proof {
                    id: id.clone(),
                    code,
                });
            }
            Err(d) => {
                term.err(&para(&d.text(), w));
                return Err(EXIT_FAIL);
            }
        }
    }
    Err(EXIT_FAIL)
}

/// What a command that weakens the protection at install time does before it writes: it needs a terminal and a
/// process that no agent is seen above (hints), then shows what is taken away and asks, then the operating system
/// asks the person on the screen (the authority). `Ok` to go on, or the exit code.
async fn confirm_weakening(
    term: &mut dyn Term,
    chain: &[daemon::sys::ProcInfo],
    skip_agent_check: bool,
    verifier: &daemon::verify::Verifier,
    weakening: daemon::settings::Weakening,
) -> Result<(), i32> {
    // in the default mode nothing is asked and nobody is refused for who they are (the journal names the caller): a
    // setup run by a script, a service or an agent writes the setting
    if verifier.is_off() {
        return Ok(());
    }
    let st = Style::new(term.color());
    let w = term.width();
    let agent = daemon::ipc_server::window_open_allowed(chain).is_err();
    if !(term.is_input_tty() && term.is_output_tty()) || (agent && !skip_agent_check) {
        return Err(report(term, &Fail::Human));
    }
    term.out(&styled(
        &i18n::t!("cli.settings.protectionWeakened"),
        w,
        |l| st.alarm(l),
    ));
    term.out(&para(&daemon::cli_api::weakening_risk(weakening), w));
    if !confirm(term, &i18n::t!("cli.settings.weakenQuestion"), false) {
        return Err(EXIT_FAIL);
    }
    verify_here(
        term,
        verifier,
        daemon::verify::Purpose::Settings,
        &daemon::verify::weakening_detail(&[weakening], &daemon::settings::Settings::default()),
    )
    .await
}

/// `update --from <file> --sha256 <hash>`: a hash that the caller typed says nothing about who made the file, so the
/// operating system asks the person on the screen before the program is replaced. A file whose hash a manifest signed
/// with the release key lists needs none. `Ok` to go on, or the exit code.
pub async fn confirm_program_change(
    term: &mut dyn Term,
    verifier: &daemon::verify::Verifier,
) -> Result<(), i32> {
    verify_here(term, verifier, daemon::verify::Purpose::Program, "").await
}

fn offline_result(
    term: &mut dyn Term,
    r: Result<(), daemon::daemon::OfflineError>,
) -> Result<(), i32> {
    let w = term.width();
    match r {
        Ok(()) => Ok(()),
        Err(daemon::daemon::OfflineError::Running) => {
            term.err(&para(&i18n::t!("cli.setup.daemonRunning"), w));
            Err(EXIT_FAIL)
        }
        Err(daemon::daemon::OfflineError::Io(e)) => {
            term.err(&para(
                &format!("{}: {e}", i18n::t!("daemon.msg.saveFailed")),
                w,
            ));
            Err(EXIT_FAIL)
        }
    }
}

/// `setup --approval-mode ask|allow_all [--for 1h|24h|7d]`: sets the mode in the data of a program that is not running
/// yet. Turning the unattended mode on is a weakening of the protection and follows the rules of `settings set`: a
/// terminal, no recognised agent among the parents of the process (`chain`; `skip_agent_check` is the debug switch of
/// the tests), a question that names the risk, and the verification of the person by the operating system
/// (`verifier`; docs/user-verification.md). `ask` needs none of that.
#[allow(clippy::too_many_arguments)]
pub async fn install_approval_mode(
    term: &mut dyn Term,
    chain: &[daemon::sys::ProcInfo],
    skip_agent_check: bool,
    verifier: &daemon::verify::Verifier,
    paths: &daemon::Paths,
    policy_file: &std::path::Path,
    mode_text: &str,
    for_text: &str,
) -> i32 {
    use daemon::settings::{ApprovalMode, Weakening, parse_allow_all_for};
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
    if mode == ApprovalMode::AllowAll
        && let Err(code) = confirm_weakening(
            term,
            chain,
            skip_agent_check,
            verifier,
            Weakening::Unattended,
        )
        .await
    {
        return code;
    }
    let clock = daemon::clock::SystemClock;
    let r = daemon::daemon::set_approval_mode_offline(paths, policy_file, &clock, mode, duration);
    if let Err(code) = offline_result(term, r) {
        return code;
    }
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

/// `setup --update-policy auto|notify|off`: sets the policy in the data of a program that is not running yet.
/// `auto` lets the program install new versions by itself, so it is a weakening and goes through the same steps as
/// the unattended mode; `notify` and `off` need none.
pub async fn install_update_policy(
    term: &mut dyn Term,
    chain: &[daemon::sys::ProcInfo],
    skip_agent_check: bool,
    verifier: &daemon::verify::Verifier,
    paths: &daemon::Paths,
    policy_file: &std::path::Path,
    policy_text: &str,
) -> i32 {
    use daemon::settings::{UpdatePolicy, Weakening};
    let w = term.width();
    let Some(policy) = UpdatePolicy::parse(policy_text) else {
        term.err(&para(&i18n::t!("daemon.cli.updatePolicyValues"), w));
        return EXIT_USAGE;
    };
    if policy == UpdatePolicy::Auto
        && let Err(code) = confirm_weakening(
            term,
            chain,
            skip_agent_check,
            verifier,
            Weakening::AutoUpdate,
        )
        .await
    {
        return code;
    }
    let r = daemon::daemon::set_update_policy_offline(paths, policy_file, policy);
    if let Err(code) = offline_result(term, r) {
        return code;
    }
    term.out(&format!(
        "{}\n",
        i18n::t!("cli.setup.updatePolicySet", policy = policy.as_str())
    ));
    EXIT_OK
}
