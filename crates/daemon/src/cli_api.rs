//! The IPC methods of the terminal commands (`vaultwarden-mcp-broker unlock`, `watch`, `approve`, `log`, `decisions`,
//! `settings`, `send`, `receive`, `status`): everything a person does in the window, from a terminal, for a
//! machine without a screen (docs/cli.md).
//!
//! In the default mode (`user_verification = off`) every method works for whoever can reach the IPC, on a machine
//! with a screen and on one without: the caller is identified (the client name, the agent found among its parents)
//! for the journal only, and every call that changes something is written as `tool: cli` with the initiator.
//!
//! In the strict mode (`user_verification = ask`, opt-in, or pinned by the administrator) a method that changes
//! something or carries a password belongs to a person at a terminal: the daemon admits it only when the client says
//! that its standard input and output are a terminal and none of the processes above the client is a recognised
//! agent (the same chain as for `open_window`). Both are hints that a detached process (`nohup`, `setsid`, a pty from
//! `script`) passes, so what hands out key material (`cli_export`) or weakens the protection (`cli_settings_set`)
//! also needs the verification of [`crate::verify`]: the operating system asks the person on the screen, and the
//! answer comes to the daemon, not through the client (docs/user-verification.md). The answers to requests
//! (`cli_approve`) need it as well.
//!
//! Reading methods (`cli_status`, `cli_log`, `cli_decisions`, `cli_settings_get`, `cli_approvals` without `watch`)
//! have no such condition in either mode: they return what the window shows without a login.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use engine::Decision;
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::app::App;
use crate::clock::{parse_rfc3339, rfc3339};
use crate::ipc::PeerInfo;
use crate::ipc_server::window_open_allowed;
use crate::proto::{code, human_required_text, message};
use crate::settings::{
    ApprovalMode, HeadlessMode, RETENTION_CHOICES, Settings, UpdatePolicy, UserVerification,
    Weakening, parse_allow_all_for, weakenings,
};
use crate::vault::{Factor, UnlockOutcome, UnlockRequest, VaultError};
use crate::verify::{Proof, Purpose, require_user, weakening_detail};

/// A refused call: the code, the text for the person and data for the client (always an object, so that the
/// client gets all of it).
#[derive(Debug)]
pub struct CliFail {
    /// Error code (see [`crate::proto::code`]).
    pub code: &'static str,
    /// Text for the person, in the language of the daemon.
    pub message: String,
    /// Further fields (`field`, `verify`, ...).
    pub data: Value,
}

impl CliFail {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        CliFail {
            code,
            message: message.into(),
            data: json!({}),
        }
    }

    fn of(code: &'static str) -> Self {
        CliFail::new(code, message(code))
    }

    fn with(code: &'static str, message: impl Into<String>, data: Value) -> Self {
        CliFail {
            code,
            message: message.into(),
            data,
        }
    }

    fn field(field: &str, message: impl Into<String>) -> Self {
        CliFail::with(code::INVALID_FIELD, message, json!({"field": field}))
    }
}

type Reply = Result<Value, CliFail>;

/// What the person is told about the protection that a change takes away, in the language of the daemon.
#[must_use]
pub fn weakening_risk(w: Weakening) -> String {
    match w {
        Weakening::AskOnFirstUse => i18n::t!("daemon.cli.riskAskOnFirstUse"),
        Weakening::BindHost => i18n::t!("daemon.cli.riskBindHost"),
        Weakening::Unattended => i18n::t!("daemon.cli.riskAllowAll"),
        Weakening::AutoUpdate => i18n::t!("daemon.verify.riskAutoUpdate"),
        Weakening::UpdatesOff => i18n::t!("daemon.verify.riskUpdatesOff"),
        Weakening::Retention => i18n::t!("daemon.verify.riskRetention"),
        Weakening::IdleLock => i18n::t!("daemon.verify.riskIdleLock"),
        Weakening::ServerAddress => i18n::t!("daemon.verify.riskServerAddress"),
        Weakening::Headless => i18n::t!("daemon.verify.riskHeadless"),
        Weakening::UserVerification => i18n::t!("daemon.verify.riskUserVerification"),
    }
}

/// The risks of all the weakenings of one change, one paragraph each.
#[must_use]
pub fn weakening_risks(ws: &[Weakening]) -> String {
    ws.iter()
        .map(|w| weakening_risk(*w))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Verifies the person for `purpose` and turns a refusal into the answer of the terminal methods. A challenge belongs
/// to the process that started it (its pid): another process can neither answer it nor burn its tries.
async fn verified(
    app: &App,
    peer: &PeerInfo,
    purpose: Purpose,
    detail: &str,
    params: &Value,
) -> Result<(), CliFail> {
    let proof = Proof::from_json(params);
    let owner = format!(
        "pid:{}",
        peer.pid.map_or_else(|| "?".to_string(), |p| p.to_string())
    );
    let caller = window_open_allowed(&app.parent_chain_of(peer.pid)).err();
    require_user(
        app,
        purpose,
        detail,
        proof.as_ref(),
        "cli",
        &owner,
        caller.as_deref(),
    )
    .await
    .map_err(|d| CliFail::with(d.code(), d.text(), d.data()))
}

/// What a request of an agent says in the question that the system asks: the agent and the item.
fn approval_detail(app: &App, id: &str) -> String {
    app.approvals
        .list()
        .into_iter()
        .find(|a| a.id == id)
        .map(|a| {
            let who = a.agent.clone().unwrap_or_else(|| a.client.clone());
            format!("{who} → {} ({})", a.item, a.action)
        })
        .unwrap_or_default()
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_lowercase().as_str() {
        "true" | "1" | "on" | "yes" | "да" | "вкл" => Some(true),
        "false" | "0" | "off" | "no" | "нет" | "выкл" => Some(false),
        _ => None,
    }
}

fn str_of(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

fn opt_u32(v: &Value, k: &str) -> Option<u32> {
    v.get(k)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
}

fn vault_fail(e: &VaultError) -> CliFail {
    match e {
        VaultError::Locked => CliFail::of(code::LOCKED),
        VaultError::AuthFailed => CliFail::of(code::INVALID_CREDENTIALS),
        VaultError::Unavailable => {
            CliFail::new(code::UNAVAILABLE, i18n::t!("daemon.msg.serverUnreachable"))
        }
        VaultError::TwoFactorUnsupported(_) => CliFail::new(
            code::TWOFACTOR_UNSUPPORTED,
            i18n::t!("daemon.msg.twofactorUnsupported"),
        ),
        VaultError::NewDevice => CliFail::new(code::NEW_DEVICE, i18n::t!("daemon.msg.newDevice")),
        VaultError::NoPending => CliFail::of(code::NO_PENDING_UNLOCK),
        VaultError::Invalid(i) if i.field == "blob" => {
            CliFail::new(code::BAD_TRANSFER, i.message.clone())
        }
        VaultError::Invalid(i) => CliFail::field(i.field, i.message.clone()),
        VaultError::NotFound
        | VaultError::Ambiguous
        | VaultError::BadResponse
        | VaultError::Internal(_) => {
            CliFail::new(code::INTERNAL, i18n::t!("daemon.msg.internalRetry"))
        }
    }
}

/// How a command is admitted.
#[derive(Clone, Copy)]
struct Gate {
    /// The client's standard input and output must be a terminal.
    tty: bool,
    /// The successful call is journalled too (a refusal always is).
    audit_ok: bool,
    /// The call counts against the limit of commands per minute (the polling of `watch` does not).
    limited: bool,
}

const HUMAN: Gate = Gate {
    tty: true,
    audit_ok: true,
    limited: true,
};

/// Admits a call and journals it. In the strict mode only a person at a terminal passes, and anything else is refused
/// with [`code::HUMAN_REQUIRED`]. In the default mode nobody is refused for who they are: the caller (the agent found
/// among its parents, or `terminal`) goes to the journal and that is all.
fn human(
    app: &App,
    peer: &PeerInfo,
    params: &Value,
    method: &str,
    gate: Gate,
) -> Result<(), CliFail> {
    let flag = |k: &str| {
        params
            .get("tty")
            .and_then(|t| t.get(k))
            .and_then(Value::as_bool)
            .unwrap_or(false)
    };
    let chain = app.parent_chain_of(peer.pid);
    let agent = window_open_allowed(&chain).err();
    let refusal = if !app.strict() {
        None
    } else if gate.tty && !(flag("stdin") && flag("stdout")) {
        Some("no terminal")
    } else if agent.is_some() && !app.skip_agent_check {
        Some("an agent is among the parent processes")
    } else {
        None
    };
    let initiator = agent.clone().unwrap_or_else(|| "terminal".to_string());
    if let Some(why) = refusal {
        app.audit.daemon_event(
            "cli",
            &[
                ("note", json!(method)),
                ("status", json!("denied")),
                ("error", json!(why)),
                ("initiator", json!(initiator)),
                ("agent", json!(agent)),
                ("pid", json!(peer.pid)),
            ],
        );
        return Err(CliFail::new(code::HUMAN_REQUIRED, human_required_text()));
    }
    // the limit of commands per minute is a brake for the strict mode; a script of the default mode may loop
    if gate.limited
        && app.strict()
        && let Err(wait) = app.cli_limiter.hit(app.clock.now())
    {
        return Err(CliFail::new(
            code::RATE_LIMITED,
            i18n::t!("daemon.cli.tooManyCommands", wait = wait),
        ));
    }
    if gate.audit_ok {
        app.audit.daemon_event(
            "cli",
            &[
                ("note", json!(method)),
                ("status", json!("ok")),
                ("initiator", json!(initiator)),
                ("agent", json!(agent)),
                ("pid", json!(peer.pid)),
            ],
        );
    }
    Ok(())
}

/// The state shown by `vaultwarden-mcp-broker status` and the first screen of the other commands.
#[must_use]
pub fn status_json(app: &App) -> Value {
    let _ = app.allow_all.is_on();
    let v = app.vault.status();
    let s = app.settings.get();
    json!({
        "version": app.version,
        "state": if v.unlocked { "unlocked" } else { "locked" },
        "lock_reason": v.lock_reason,
        "expires_at": v.expires_at,
        "retention_days": v.retention_days,
        "memory_only": v.memory_only,
        "key_store": crate::protector::key_store_json(),
        "restore_pending": v.restore_pending,
        "server": v.server,
        "email": v.email,
        "configured": !s.server.is_empty() && !s.email.is_empty(),
        "pending_approvals": app.approvals.count(),
        "clients": app.clients().len(),
        "windows": {
            "browser_open": app.window.is_open(),
            "terminals_watching": app.window.terminal_open(),
        },
        "mode": {
            "headless": app.window.is_headless(),
            "setting": s.headless.as_str(),
            "shows_ui": app.window.shows_ui(),
        },
        "protection": {"ask_on_first_use": s.ask_on_first_use, "bind_host": s.bind_host},
        "verification": app.verification_json(),
        "approval": app.allow_all.state_json(),
        "approval_default": crate::settings::DEFAULT_APPROVAL_MODE.as_str(),
        "default_retention_days": s.retention_days,
        "policy": {
            "max_retention_days": app.policy.max_retention_days,
            "choices": app.policy.choices(),
            "invalid": app.policy.invalid,
            "default_server": app.policy.default_server,
        },
        "tamper_notice": app.tamper_notice(),
        "language": s.language,
        "language_effective": crate::lang::effective(),
    })
}

fn settings_view(app: &App) -> Value {
    let _ = app.allow_all.is_on();
    let s = app.settings.get();
    json!({
        "settings": {
            "server": s.server,
            "email": s.email,
            "retention_days": s.retention_days,
            "ask_on_first_use": s.ask_on_first_use,
            "bind_host": s.bind_host,
            "idle_lock_minutes": s.idle_lock_minutes,
            "headless": s.headless.as_str(),
            "update_policy": s.update_policy.as_str(),
            "language": s.language,
            "approval_mode": s.approval_mode.as_str(),
            "allow_all_until": s.allow_all_until,
            "user_verification": s.user_verification.as_str(),
        },
        "approval": app.allow_all.state_json(),
        "verification": app.verification_json(),
        "headless_now": app.window.is_headless(),
        "policy": {
            "max_retention_days": app.policy.max_retention_days,
            "choices": app.policy.choices(),
            "invalid": app.policy.invalid,
        },
        "retention_choices": RETENTION_CHOICES,
    })
}

/// Serves a `cli_*` method. `None`: the method is not one of these.
pub async fn handle(
    app: &Arc<App>,
    peer: &PeerInfo,
    method: &str,
    mut params: Value,
) -> Option<Reply> {
    // a stopping daemon answers nothing: its state is being torn down, and what it would say now (no pending
    // requests) is not true; the check is made again after the answer is made, so that an answer built while the
    // teardown ran is never given
    let stopping = || app.stopping.load(std::sync::atomic::Ordering::SeqCst);
    if stopping() {
        return Some(Err(CliFail::of(code::SHUTTING_DOWN)));
    }
    let reply = match method {
        "cli_status" => Ok(status_json(app)),
        "cli_settings_get" => Ok(settings_view(app)),
        "cli_decisions" => Ok(json!({"decisions": app.decisions.list()})),
        "cli_log" => log(app, &params),
        "cli_approvals" => approvals(app, peer, &params),
        "cli_approve" => approve(app, peer, &params).await,
        "cli_decision_revoke" => revoke(app, peer, &params),
        "cli_settings_set" => settings_set(app, peer, &params).await,
        "cli_server_check" => server_check(app, peer, &params).await,
        "cli_unlock" => unlock(app, peer, &mut params).await,
        "cli_unlock_email" => unlock_email(app, peer, &params).await,
        "cli_export" => export(app, peer, &params).await,
        "cli_import" => import(app, peer, &params).await,
        "cli_receive_begin" => receive_begin(app, peer, &params),
        "cli_send_begin" => send_begin(app, peer, &params),
        _ => return None,
    };
    if stopping() {
        return Some(Err(CliFail::of(code::SHUTTING_DOWN)));
    }
    Some(reply)
}

// ---------------------------------------------------------------- reading

fn log(app: &App, params: &Value) -> Reply {
    let since = match params.get("since").and_then(Value::as_str) {
        Some(s) if !s.is_empty() => Some(
            parse_rfc3339(s)
                .ok_or_else(|| CliFail::field("since", i18n::t!("daemon.msg.sinceFormat")))?,
        ),
        _ => None,
    };
    let limit = match params.get("limit") {
        None | Some(Value::Null) => 200,
        Some(v) => v
            .as_u64()
            .filter(|n| (1..=1000).contains(n))
            .ok_or_else(|| CliFail::field("limit", i18n::t!("daemon.msg.limitRange")))?
            as usize,
    };
    let agent = str_of(params, "agent").to_lowercase();
    let result = str_of(params, "result").to_lowercase();
    if !matches!(result.as_str(), "" | "ok" | "denied" | "error") {
        return Err(CliFail::field(
            "result",
            i18n::t!("daemon.cli.resultValues"),
        ));
    }
    let events: Vec<Value> = app
        .audit
        .read(since, 1000)
        .into_iter()
        .filter(|e| {
            let text = |k: &str| {
                e.get(k)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_lowercase()
            };
            let agent_ok = agent.is_empty() || text("agent") == agent || text("client") == agent;
            let status = text("status");
            let result_ok = match result.as_str() {
                "" => true,
                // a request nobody answered counts as a refusal
                "denied" => status == "denied" || status == "timeout",
                other => status == other,
            };
            agent_ok && result_ok
        })
        .take(limit)
        .collect();
    Ok(json!({"events": events}))
}

fn approvals(app: &App, peer: &PeerInfo, params: &Value) -> Reply {
    // a terminal that watches the queue counts as a viewer: only a person at a terminal may be one
    if params.get("watch").and_then(Value::as_bool) == Some(true) {
        human(
            app,
            peer,
            params,
            "watch",
            Gate {
                tty: true,
                audit_ok: false,
                limited: false,
            },
        )?;
        app.window.terminal_ping();
    } else if !app.strict() {
        // in the default mode nobody has to run `watch`: a script that lists the requests is the observer
        app.window.terminal_ping();
    }
    let v = app.vault.status();
    Ok(json!({
        "approvals": app.approvals.list(),
        "state": if v.unlocked { "unlocked" } else { "locked" },
        "expires_at": v.expires_at,
    }))
}

// ---------------------------------------------------------------- answers

async fn approve(app: &App, peer: &PeerInfo, params: &Value) -> Reply {
    human(app, peer, params, "approve", HUMAN)?;
    if !app.strict() {
        app.window.terminal_ping();
    }
    let id = str_of(params, "id");
    let d = match str_of(params, "decision").as_str() {
        "allow_once" | "once" => Decision::AllowOnce,
        "allow_always" | "always" => {
            // "always" exists for an HTTP request to a host only
            if app
                .approvals
                .action_of(&id)
                .is_some_and(|a| !engine::always_allowed(&a))
            {
                return Err(CliFail::field(
                    "decision",
                    i18n::t!("daemon.msg.alwaysUnavailable"),
                ));
            }
            Decision::AllowAlways
        }
        "deny" => Decision::Deny,
        _ => {
            return Err(CliFail::field(
                "decision",
                i18n::t!("daemon.cli.decisionValues"),
            ));
        }
    };
    // an answer that lets an agent in needs the person on the screen. A machine that cannot ask refuses it as well
    // (the administrator's `policy.json` is the way out for a server): otherwise an agent could make the machine
    // unable to ask, by starting the daemon in another session, and answer its own requests
    // (docs/user-verification.md)
    if d != Decision::Deny {
        verified(
            app,
            peer,
            Purpose::Approve,
            &approval_detail(app, &id),
            params,
        )
        .await?;
    }
    if app.approvals.decide(&id, d) {
        Ok(json!({"result": "ok"}))
    } else {
        Err(CliFail::new(
            code::NOT_FOUND,
            i18n::t!("daemon.msg.requestHandled"),
        ))
    }
}

fn revoke(app: &App, peer: &PeerInfo, params: &Value) -> Reply {
    human(app, peer, params, "decisions_revoke", HUMAN)?;
    let agent = window_open_allowed(&app.parent_chain_of(peer.pid)).err();
    let journal = |id: &str| {
        app.audit.daemon_event(
            "approval",
            &[
                ("decision", json!("revoked")),
                ("note", json!(id)),
                ("via", json!("cli")),
                ("agent", json!(agent)),
            ],
        );
    };
    if params.get("all").and_then(Value::as_bool) == Some(true) {
        let ids: Vec<String> = app.decisions.list().into_iter().map(|d| d.id).collect();
        let mut n = 0;
        for id in &ids {
            if app.decisions.revoke(id) {
                journal(id);
                n += 1;
            }
        }
        return Ok(json!({"result": "ok", "revoked": n}));
    }
    let id = str_of(params, "id");
    if id.is_empty() {
        return Err(CliFail::field(
            "id",
            i18n::t!("daemon.cli.decisionIdNeeded"),
        ));
    }
    if app.decisions.revoke(&id) {
        journal(&id);
        Ok(json!({"result": "ok", "revoked": 1}))
    } else {
        Err(CliFail::new(
            code::NOT_FOUND,
            i18n::t!("daemon.msg.noSuchDecision"),
        ))
    }
}

// ---------------------------------------------------------------- settings

/// The settings that the request asks for, on top of `old`; the key and the value are checked.
fn settings_apply(app: &App, params: &Value, old: &Settings) -> Result<Settings, CliFail> {
    let key = str_of(params, "key");
    let value = str_of(params, "value");
    let mut s = old.clone();
    let bool_of = |what: &str| {
        parse_bool(&value).ok_or_else(|| CliFail::field(what, i18n::t!("daemon.cli.boolValues")))
    };
    let number = |what: &str| {
        value
            .trim()
            .parse::<u32>()
            .map_err(|_| CliFail::field(what, i18n::t!("daemon.cli.integerNeeded")))
    };
    match key.as_str() {
        "server" => s.server = value.trim().trim_end_matches('/').to_string(),
        "email" => s.email = value.trim().to_string(),
        "retention_days" => s.retention_days = number("retention_days")?,
        "ask_on_first_use" => s.ask_on_first_use = bool_of("ask_on_first_use")?,
        "bind_host" => s.bind_host = bool_of("bind_host")?,
        "idle_lock_minutes" => s.idle_lock_minutes = number("idle_lock_minutes")?,
        "approval_mode" => match ApprovalMode::parse(&value) {
            Some(ApprovalMode::AllowAll) => {
                let dur = parse_allow_all_for(&str_of(params, "for")).map_err(|()| {
                    CliFail::field("for", i18n::t!("daemon.cli.allowAllForValues"))
                })?;
                s.approval_mode = ApprovalMode::AllowAll;
                s.allow_all_until = dur.map(|d| app.allow_all.end_after(d));
            }
            Some(ApprovalMode::Ask) => {
                s.approval_mode = ApprovalMode::Ask;
                s.allow_all_until = None;
            }
            None => {
                return Err(CliFail::field(
                    "approval_mode",
                    i18n::t!("daemon.cli.approvalModeValues"),
                ));
            }
        },
        "headless" => {
            s.headless = HeadlessMode::parse(&value)
                .ok_or_else(|| CliFail::field("headless", i18n::t!("daemon.cli.headlessValues")))?;
        }
        "user_verification" => {
            s.user_verification = UserVerification::parse(&value).ok_or_else(|| {
                CliFail::field(
                    "user_verification",
                    i18n::t!("daemon.cli.userVerificationValues"),
                )
            })?;
        }
        "update_policy" => {
            s.update_policy = UpdatePolicy::parse(&value).ok_or_else(|| {
                CliFail::field("update_policy", i18n::t!("daemon.cli.updatePolicyValues"))
            })?;
        }
        "language" => {
            let v = value.trim();
            s.language = if v.eq_ignore_ascii_case(i18n::AUTO) {
                i18n::AUTO.to_string()
            } else if let Some(l) = i18n::Lang::from_id(v) {
                l.id().to_string()
            } else {
                return Err(CliFail::field(
                    "language",
                    crate::settings::language_invalid_text(),
                ));
            };
        }
        _ => {
            return Err(CliFail::field("key", i18n::t!("daemon.cli.unknownSetting")));
        }
    }
    if let Err(i) = s.validate(&app.policy) {
        return Err(CliFail::field(i.field, i.message));
    }
    Ok(s)
}

async fn settings_set(app: &App, peer: &PeerInfo, params: &Value) -> Reply {
    human(app, peer, params, "settings_set", HUMAN)?;
    // a timed unattended mode that has run out is closed first, so that `old` is what is in force
    let _ = app.allow_all.is_on();
    let old = app.settings.get();
    let s = settings_apply(app, params, &old)?;
    if (s.server != old.server || s.email != old.email) && app.vault.status().unlocked {
        return Err(CliFail::new(
            code::LOCKED_REQUIRED,
            i18n::t!("daemon.cli.lockFirst"),
        ));
    }
    // a changed server address: the password from the vault goes there from now on
    if !old.server.is_empty()
        && s.server != old.server
        && params.get("confirm_server_change").and_then(Value::as_bool) != Some(true)
    {
        return Err(CliFail::with(
            code::CONFIRMATION_REQUIRED,
            i18n::t!("daemon.msg.serverChange", new = s.server, old = old.server),
            json!({"kind": "server_change", "field": "server", "old": old.server, "new": s.server}),
        ));
    }
    // a change that takes protection away: the person reads what it costs, then the operating system asks him
    // on the screen. Nothing the client sends stands in for that answer.
    let weak = weakenings(&old, &s);
    // in the default mode nobody is asked, a terminal included: a script has nobody to answer "Make this change
    // anyway?", and the risk is printed by the command, not demanded
    if !weak.is_empty() {
        if app.strict() && params.get("confirm_risk").and_then(Value::as_bool) != Some(true) {
            return Err(CliFail::with(
                code::CONFIRMATION_REQUIRED,
                i18n::t!("daemon.cli.weakenConfirm"),
                json!({"kind": "risk", "field": weak[0].key(), "risk": weakening_risks(&weak)}),
            ));
        }
        verified(
            app,
            peer,
            Purpose::Settings,
            &weakening_detail(&weak, &s),
            params,
        )
        .await?;
    }
    // read, change, save: one writer at a time (no `await` below)
    let txn = app.settings.txn();
    let cur = app.settings.get();
    let s = if cur == old {
        s
    } else {
        settings_apply(app, params, &cur)?
    };
    // the settings moved while the person was asked: what was verified must cover what is saved
    if !weakenings(&cur, &s).iter().all(|w| weak.contains(w)) {
        return Err(CliFail::new(
            code::CONFLICT,
            i18n::t!("daemon.msg.settingsChangedRetry"),
        ));
    }
    let old = cur;
    if app.settings.set(s.clone()).is_err() {
        return Err(CliFail::new(
            code::INTERNAL,
            i18n::t!("daemon.msg.saveFailed"),
        ));
    }
    if s.language != old.language {
        crate::lang::apply_setting(&s.language);
    }
    if s.ask_on_first_use != old.ask_on_first_use || s.bind_host != old.bind_host {
        app.audit.daemon_event(
            "settings",
            &[(
                "note",
                json!(format!(
                    "ask_on_first_use={} bind_host={}",
                    s.ask_on_first_use, s.bind_host
                )),
            )],
        );
    }
    drop(txn);
    let initiator = window_open_allowed(&app.parent_chain_of(peer.pid)).err();
    app.settings_changed(&old, &s, "cli", initiator.as_deref());
    app.journal_settings_diff(&old, &s, "cli", initiator.as_deref());
    // the default mode asks nothing, so the reply says what the change took away
    if !app.strict() && !weak.is_empty() {
        let mut v = settings_view(app);
        v["risk"] = json!(weakening_risks(&weak));
        return Ok(v);
    }
    if s.headless != old.headless {
        app.audit.daemon_event(
            "settings",
            &[("note", json!(format!("headless={}", s.headless.as_str())))],
        );
    }
    if s.update_policy != old.update_policy {
        app.audit.daemon_event(
            "settings",
            &[(
                "note",
                json!(format!("update_policy={}", s.update_policy.as_str())),
            )],
        );
    }
    if s.retention_days != old.retention_days {
        app.audit.daemon_event(
            "settings",
            &[(
                "note",
                json!(format!("retention_days={}", s.retention_days)),
            )],
        );
    }
    Ok(settings_view(app))
}

// ---------------------------------------------------------------- unlock

async fn server_check(app: &App, peer: &PeerInfo, params: &Value) -> Reply {
    human(
        app,
        peer,
        params,
        "server_check",
        Gate {
            tty: true,
            audit_ok: false,
            limited: true,
        },
    )?;
    if let Err(wait) = app.check_limiter.hit(app.clock.now()) {
        return Err(CliFail::new(
            code::RATE_LIMITED,
            i18n::t!("daemon.msg.tooManyChecks", wait = wait),
        ));
    }
    let server = str_of(params, "server")
        .trim()
        .trim_end_matches('/')
        .to_string();
    match app.vault.probe_server(&server).await {
        Ok(p) => {
            let (kind, text) = match p.kind {
                vwclient::ServerKind::Vaultwarden => {
                    ("vaultwarden", i18n::t!("daemon.msg.probeVaultwarden"))
                }
                vwclient::ServerKind::Bitwarden => {
                    ("bitwarden", i18n::t!("daemon.msg.probeBitwarden"))
                }
                vwclient::ServerKind::Unknown => ("unknown", i18n::t!("daemon.msg.probeUnknown")),
            };
            Ok(json!({"reachable": true, "kind": kind, "version": p.version, "message": text}))
        }
        Err(VaultError::Unavailable) => Ok(json!({
            "reachable": false, "kind": null, "version": null,
            "message": i18n::t!("daemon.msg.probeUnreachable")
        })),
        Err(e) => Err(vault_fail(&e)),
    }
}

async fn unlock_email(app: &App, peer: &PeerInfo, params: &Value) -> Reply {
    human(
        app,
        peer,
        params,
        "unlock_email",
        Gate {
            tty: true,
            audit_ok: false,
            limited: true,
        },
    )?;
    app.vault
        .send_email_code()
        .await
        .map(|()| json!({"result": "sent"}))
        .map_err(|e| vault_fail(&e))
}

/// Takes a string out of the request so that it can be wiped (the request buffer itself is wiped by the reader).
fn take_secret(params: &mut Value, path: &[&str]) -> Option<Zeroizing<String>> {
    let mut cur = params;
    for k in path {
        cur = cur.get_mut(*k)?;
    }
    match cur {
        Value::String(s) => Some(Zeroizing::new(std::mem::take(s))),
        _ => None,
    }
}

async fn unlock(app: &App, peer: &PeerInfo, params: &mut Value) -> Reply {
    // the password may come on the standard input of the command, which is then not a terminal; the command
    // still is not an agent's
    let stdin_password = params.get("password_stdin").and_then(Value::as_bool) == Some(true);
    human(
        app,
        peer,
        params,
        "unlock",
        Gate {
            tty: !stdin_password,
            audit_ok: true,
            limited: true,
        },
    )?;
    let password = take_secret(params, &["password"]).filter(|p| !p.is_empty());
    let code_text = take_secret(params, &["twofactor", "code"]);
    let factor = match params
        .get("twofactor")
        .and_then(|t| t.get("provider"))
        .and_then(Value::as_str)
    {
        Some(p) => Some(Factor::parse(p).ok_or_else(|| {
            CliFail::field(
                "twofactor.provider",
                i18n::t!("daemon.msg.twofactorProvider"),
            )
        })?),
        None => None,
    };
    let given_server = str_of(params, "server")
        .trim()
        .trim_end_matches('/')
        .to_string();
    let saved = app.settings.get();
    // an address other than the saved one gets the password: the person confirms it
    if !given_server.is_empty()
        && !saved.server.is_empty()
        && given_server.to_lowercase() != saved.server.trim_end_matches('/').to_lowercase()
        && params.get("confirm_server_change").and_then(Value::as_bool) != Some(true)
    {
        return Err(CliFail::with(
            code::CONFIRMATION_REQUIRED,
            i18n::t!(
                "daemon.msg.unlockServerChange",
                given = given_server,
                saved = saved.server
            ),
            json!({"kind": "server_change", "field": "server", "old": saved.server, "new": given_server}),
        ));
    }
    let tf = match (factor, code_text) {
        (Some(f), Some(c)) => Some((f, c)),
        _ => None,
    };
    let result = match password {
        Some(password) => {
            if let Err(wait) = app.unlock_limiter.hit(app.clock.now()) {
                return Err(CliFail::new(
                    code::RATE_LIMITED,
                    i18n::t!("daemon.msg.tooManyUnlocks", wait = wait),
                ));
            }
            let email_given = str_of(params, "email");
            let server = if given_server.is_empty() {
                saved.server.clone()
            } else {
                given_server
            };
            let email = if email_given.is_empty() {
                saved.email.clone()
            } else {
                email_given
            };
            let retention_days = opt_u32(params, "retention_days").unwrap_or(saved.retention_days);
            let first = app
                .vault
                .begin_unlock(UnlockRequest {
                    server,
                    email,
                    password,
                    retention_days,
                })
                .await;
            match (first, tf) {
                (Ok(UnlockOutcome::TwoFactor { .. }), Some((f, c))) => {
                    app.vault.continue_unlock(f, c).await
                }
                (r, _) => r,
            }
        }
        None => match tf {
            Some((f, c)) => app.vault.continue_unlock(f, c).await,
            None => {
                return Err(CliFail::field(
                    "password",
                    i18n::t!("daemon.msg.passwordRequired"),
                ));
            }
        },
    };
    match result {
        Ok(UnlockOutcome::Unlocked { warning }) => {
            Ok(json!({"result": "unlocked", "warning": warning, "status": status_json(app)}))
        }
        Ok(UnlockOutcome::TwoFactor {
            providers,
            attempt,
            retry,
        }) => Ok(json!({
            "result": "twofactor_required",
            "providers": providers,
            "attempt": attempt,
            "retry": retry,
            "message": if retry { i18n::t!("daemon.msg.codeRetry") } else { i18n::t!("daemon.msg.codeNeeded") },
        })),
        Err(VaultError::AuthFailed) => {
            app.audit.daemon_event(
                "vault",
                &[("note", json!("unlock_failed")), ("status", json!("error"))],
            );
            Err(vault_fail(&VaultError::AuthFailed))
        }
        Err(e) => Err(vault_fail(&e)),
    }
}

// ---------------------------------------------------------------- the key to another machine

async fn export(app: &App, peer: &PeerInfo, params: &Value) -> Reply {
    human(app, peer, params, "send", HUMAN)?;
    // the saved sign-in is the whole vault of the person: only after the operating system has asked him
    verified(app, peer, Purpose::Export, "", params).await?;
    let blob = app
        .vault
        .export_transfer(opt_u32(params, "days"))
        .map_err(|e| vault_fail(&e))?;
    Ok(json!({"blob": STANDARD.encode(&*blob)}))
}

/// `send` asks before it starts ssh whether a person at this terminal may send a key at all, so that an agent is
/// refused before anything leaves the machine.
fn send_begin(app: &App, peer: &PeerInfo, params: &Value) -> Reply {
    human(
        app,
        peer,
        params,
        "send_begin",
        Gate {
            tty: true,
            audit_ok: false,
            limited: true,
        },
    )?;
    Ok(json!({"state": status_json(app)["state"]}))
}

/// `receive` asks before it shows a code whether a person at this end may take a key at all.
fn receive_begin(app: &App, peer: &PeerInfo, params: &Value) -> Reply {
    human(
        app,
        peer,
        params,
        "receive_begin",
        Gate {
            tty: false,
            audit_ok: false,
            limited: true,
        },
    )?;
    Ok(json!({
        "state": status_json(app)["state"],
        "max_retention_days": app.policy.max_retention_days,
    }))
}

async fn import(app: &App, peer: &PeerInfo, params: &Value) -> Reply {
    // the session arrives over the pipe of ssh: the standard input of `receive` is not a terminal
    human(
        app,
        peer,
        params,
        "receive",
        Gate {
            tty: false,
            audit_ok: true,
            limited: true,
        },
    )?;
    let blob = Zeroizing::new(STANDARD.decode(str_of(params, "blob").as_bytes()).map_err(
        |_| {
            CliFail::new(
                code::BAD_TRANSFER,
                i18n::t!("daemon.vault.transferUnrecognized"),
            )
        },
    )?);
    let out = app
        .vault
        .import_transfer(&blob, opt_u32(params, "days"))
        .await
        .map_err(|e| vault_fail(&e))?;
    Ok(json!({
        "result": "unlocked",
        "expires_at": out.expires_at,
        "warning": out.warning,
        "status": status_json(app),
        "at": rfc3339(app.clock.now()),
    }))
}
