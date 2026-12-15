//! `vaultwarden-mcp-broker unlock`: the wizard of the window in a terminal: server, e-mail, the password from the vault
//! typed without an echo, the second factor, how long not to ask for the password, and the result.
//!
//! The password reaches the daemon only through the IPC (a frame, wiped after use): it is not an argument of the
//! command, not a variable of the environment, not a line of the history and not part of any message. With
//! `--password-stdin` a script, a service or an agent may pass it on the standard input, when that is not a terminal
//! (docs/headless.md); `--code` gives the code of an authenticator app the same way.

use std::sync::Arc;

use daemon::DaemonClient;
use daemon::proto::code;
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::text::{Style, human_time, para, retention_label, styled};
use crate::{EXIT_FAIL, EXIT_OK, EXIT_USAGE, Fail, Line, Term, call, confirm, report};

/// Options of `unlock`.
#[derive(Clone, Debug, Default)]
pub struct UnlockOpts {
    /// `--server`: the address of the vault.
    pub server: Option<String>,
    /// `--email`.
    pub email: Option<String>,
    /// `--days`: how long not to ask for the password.
    pub days: Option<u32>,
    /// `--password-stdin`: the password comes on the standard input (which must not be a terminal).
    pub password_stdin: bool,
    /// `--code`: the code of the second factor (an authenticator app), for a run that has nobody to type it.
    pub code: Option<String>,
}

/// What the wizard asks in a line: the question, and the answer or `None` at the end of the input.
fn ask(term: &mut dyn Term, question: &str) -> Option<String> {
    term.out(&format!("{question}: "));
    match term.read_line(None) {
        Line::Text(s) => Some(s.trim().to_string()),
        _ => None,
    }
}

fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// Picks the retention from the list the policy allows; the recommended one is the default.
fn choose_days(term: &mut dyn Term, choices: &[u32], recommended: u32) -> Option<u32> {
    let w = term.width();
    term.out(&para(&i18n::t!("cli.unlock.retentionQuestion"), w));
    let rec = if choices.contains(&recommended) {
        recommended
    } else {
        choices.iter().copied().rfind(|d| *d <= 7).unwrap_or(0)
    };
    for (i, d) in choices.iter().enumerate() {
        let mark = if *d == rec {
            format!(" {}", i18n::t!("cli.unlock.recommended"))
        } else {
            String::new()
        };
        term.out(&format!("  {}) {}{}\n", i + 1, retention_label(*d), mark));
    }
    loop {
        term.out(&i18n::t!("cli.unlock.pickNumber"));
        match term.read_line(None) {
            Line::Text(s) => {
                let s = s.trim();
                if s.is_empty() {
                    return Some(rec);
                }
                if let Some(d) = s
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=choices.len()).contains(n))
                    .map(|n| choices[n - 1])
                {
                    return Some(d);
                }
                term.out(&format!("{}\n", i18n::t!("cli.unlock.pickInvalid")));
            }
            _ => return None,
        }
    }
}

/// How a second factor is named for the person.
fn factor_label(f: &str) -> String {
    match f {
        "authenticator" => i18n::t!("cli.unlock.factorAuthenticator"),
        "email" => i18n::t!("cli.unlock.factorEmail"),
        _ => i18n::t!("cli.unlock.factorOther"),
    }
}

/// The wizard.
pub async fn run(client: &Arc<DaemonClient>, term: &mut dyn Term, opts: &UnlockOpts) -> i32 {
    let st = Style::new(term.color());
    let w = term.width();
    // the two ways to give the password: typed on the terminal (hidden), or on the standard input by a script of
    // the person when the standard input is not a terminal
    if opts.password_stdin {
        if term.is_input_tty() {
            term.err(&para(&i18n::t!("cli.unlock.stdinTerminal"), w));
            return EXIT_USAGE;
        }
    } else if !(term.is_input_tty() && term.is_output_tty()) {
        // the strict mode wants a person at a terminal; otherwise there is nobody to type the password, and the
        // command says how a script gives it
        if crate::require_terminal(client, term).await.is_err() {
            return report(term, &Fail::Human);
        }
        term.err(&para(&i18n::t!("cli.unlock.needTerminal"), w));
        return EXIT_USAGE;
    }

    let status = match call(client, term, "cli_status", json!({})).await {
        Ok(s) => s,
        Err(f) => return report(term, &f),
    };
    if str_of(&status, "state") == "unlocked" {
        let msg = match status.get("expires_at").and_then(Value::as_str) {
            Some(t) => i18n::t!("cli.unlock.alreadyUnlocked", time = human_time(t)),
            None => i18n::t!("cli.unlock.alreadyUnlockedRestart"),
        };
        term.out(&para(&msg, w));
        return EXIT_OK;
    }
    let saved_server = str_of(&status, "server").to_string();
    let saved_email = str_of(&status, "email").to_string();
    let default_server = status
        .get("policy")
        .map(|p| str_of(p, "default_server").to_string())
        .unwrap_or_default();

    term.out(&format!("{}\n", st.bold(&i18n::t!("cli.unlock.title"))));
    // 1. the address: the flag, the saved one, the one the administrator offers, or typed
    let mut server = opts.server.clone().unwrap_or_default();
    if server.is_empty() {
        server = saved_server.clone();
    }
    if server.is_empty() {
        server = default_server.clone();
    }
    if opts.password_stdin {
        if server.is_empty() {
            term.err(&para(&i18n::t!("cli.unlock.needServer"), w));
            return EXIT_USAGE;
        }
    } else if opts.server.is_none() {
        let offer = server.clone();
        let q = if offer.is_empty() {
            i18n::t!("cli.unlock.askServer")
        } else {
            i18n::t!("cli.unlock.askServerDefault", offer = offer)
        };
        let Some(typed) = ask(term, &q) else {
            return EXIT_FAIL;
        };
        if !typed.is_empty() {
            server = typed;
        }
    }
    if server.is_empty() {
        term.err(&para(&i18n::t!("cli.unlock.noServer"), w));
        return EXIT_USAGE;
    }
    // 2. the e-mail
    let mut email = opts.email.clone().unwrap_or_default();
    if email.is_empty() {
        email = saved_email.clone();
    }
    if opts.password_stdin {
        if email.is_empty() {
            term.err(&para(&i18n::t!("cli.unlock.needEmail"), w));
            return EXIT_USAGE;
        }
    } else if opts.email.is_none() {
        let q = if email.is_empty() {
            i18n::t!("cli.unlock.askEmail")
        } else {
            i18n::t!("cli.unlock.askEmailDefault", email = email)
        };
        let Some(typed) = ask(term, &q) else {
            return EXIT_FAIL;
        };
        if !typed.is_empty() {
            email = typed;
        }
    }
    if email.is_empty() {
        term.err(&para(&i18n::t!("cli.unlock.noEmail"), w));
        return EXIT_USAGE;
    }
    // 3. does the server answer, and is it a vault: before the password goes anywhere
    if !opts.password_stdin {
        match call(client, term, "cli_server_check", json!({"server": server})).await {
            Ok(r) => {
                let msg = str_of(&r, "message").to_string();
                let ok = r
                    .get("kind")
                    .and_then(Value::as_str)
                    .is_some_and(|k| k != "unknown");
                if ok {
                    term.out(&styled(&msg, w, |l| st.good(l)));
                } else {
                    term.out(&styled(&msg, w, |l| st.warn(l)));
                    if !confirm(term, &i18n::t!("cli.unlock.confirmAnyway"), false) {
                        return EXIT_FAIL;
                    }
                }
            }
            Err(Fail::Refused {
                code: c, message, ..
            }) if c == code::INVALID_FIELD => {
                term.err(&para(&message, w));
                return EXIT_USAGE;
            }
            Err(f) => return report(term, &f),
        }
    }
    // 4. how long not to ask for the password
    let choices: Vec<u32> = status
        .get("policy")
        .and_then(|p| p.get("choices"))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_u64)
                .filter_map(|n| u32::try_from(n).ok())
                .collect()
        })
        .unwrap_or_else(|| vec![0, 1, 3, 7, 14, 30]);
    let recommended = status
        .get("default_retention_days")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(7);
    let days = match opts.days {
        Some(d) if choices.contains(&d) => d,
        Some(_) => {
            let list: Vec<String> = choices.iter().map(u32::to_string).collect();
            term.err(&para(
                &i18n::t!("cli.unlock.daysInvalid", list = list.join(", ")),
                w,
            ));
            return EXIT_USAGE;
        }
        None if opts.password_stdin => recommended.min(choices.iter().copied().max().unwrap_or(0)),
        None => match choose_days(term, &choices, recommended) {
            Some(d) => d,
            None => return EXIT_FAIL,
        },
    };
    // 5. the password
    let password: Zeroizing<String> = if opts.password_stdin {
        match term.read_line(None) {
            Line::Text(s) if !s.is_empty() => Zeroizing::new(s),
            _ => {
                term.err(&para(&i18n::t!("cli.unlock.noStdinPassword"), w));
                return EXIT_FAIL;
            }
        }
    } else {
        match term.read_secret(&i18n::t!("cli.unlock.passwordPrompt")) {
            Ok(p) if !p.is_empty() => p,
            Ok(_) => {
                term.err(&para(&i18n::t!("cli.unlock.noPassword"), w));
                return EXIT_FAIL;
            }
            Err(_) => return report(term, &Fail::Human),
        }
    };
    // 6. the unlock itself
    let mut confirm_server = false;
    let mut send_password = true;
    let mut tf: Option<(String, Zeroizing<String>)> = None;
    let mut waited_code = false;
    let mut code_flag = opts.code.clone().filter(|c| !c.trim().is_empty());
    let mut attempts = 0u32;
    loop {
        let mut p = json!({
            "server": server,
            "email": email,
            "retention_days": days,
            "confirm_server_change": confirm_server,
            "password_stdin": opts.password_stdin,
        });
        if send_password && let Some(o) = p.as_object_mut() {
            o.insert("password".into(), Value::String((*password).clone()));
        }
        if let Some((prov, c)) = &tf
            && let Some(o) = p.as_object_mut()
        {
            o.insert(
                "twofactor".into(),
                json!({"provider": prov, "code": (**c).clone()}),
            );
        }
        let answer = call(client, term, "cli_unlock", p).await;
        // the code is used once: it does not stay in memory
        tf = None;
        match answer {
            Ok(r) if str_of(&r, "result") == "unlocked" => {
                if let Some(wn) = r.get("warning").and_then(Value::as_str) {
                    term.out(&styled(wn, w, |l| st.warn(l)));
                }
                let s = r.get("status").cloned().unwrap_or(Value::Null);
                let done = match s.get("expires_at").and_then(Value::as_str) {
                    Some(t) => i18n::t!("cli.unlock.done", time = human_time(t)),
                    None => i18n::t!("cli.unlock.doneRestart"),
                };
                term.out(&format!("{}\n", st.good(&done)));
                return EXIT_OK;
            }
            Ok(r) if str_of(&r, "result") == "twofactor_required" => {
                attempts += 1;
                if attempts > 3 {
                    term.err(&para(&i18n::t!("cli.unlock.codeFailed"), w));
                    return EXIT_FAIL;
                }
                let providers: Vec<String> = r
                    .get("providers")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                if providers.is_empty() {
                    term.err(&para(&i18n::t!("cli.unlock.factorUnsupported"), w));
                    return EXIT_FAIL;
                }
                // the code from `--code` goes once, with the authenticator when the account has it; a wrong one is not
                // repeated: nobody is there to type another
                if let Some(c) = code_flag.take() {
                    let provider = if providers.iter().any(|p| p == "authenticator") {
                        "authenticator".to_string()
                    } else {
                        providers[0].clone()
                    };
                    tf = Some((provider, Zeroizing::new(c.trim().to_string())));
                    send_password = false;
                    continue;
                }
                if opts.password_stdin {
                    // an account with only the code by e-mail: the first run asks for the code to be sent, the
                    // second gives it with `--code` (the password goes again)
                    if providers.iter().all(|p| p == "email") && !waited_code {
                        match call(client, term, "cli_unlock_email", json!({})).await {
                            Ok(_) => {
                                term.err(&para(&i18n::t!("cli.unlock.emailCodeSent"), w));
                            }
                            Err(f) => return report(term, &f),
                        }
                        return EXIT_FAIL;
                    }
                    term.err(&para(&i18n::t!("cli.unlock.needCodeStdin"), w));
                    return EXIT_FAIL;
                }
                if r.get("retry").and_then(Value::as_bool) == Some(true) {
                    term.out(&styled(
                        &i18n::t!("cli.unlock.codeWrong", attempt = attempts),
                        w,
                        |l| st.warn(l),
                    ));
                }
                let provider = if providers.len() == 1 {
                    providers[0].clone()
                } else {
                    term.out(&format!("{}\n", i18n::t!("cli.unlock.howVerify")));
                    for (i, p) in providers.iter().enumerate() {
                        term.out(&format!("  {}) {}\n", i + 1, factor_label(p)));
                    }
                    loop {
                        let Some(n) = ask(term, &i18n::t!("cli.unlock.methodNumber")) else {
                            return EXIT_FAIL;
                        };
                        if let Some(p) = n
                            .parse::<usize>()
                            .ok()
                            .filter(|i| (1..=providers.len()).contains(i))
                            .map(|i| providers[i - 1].clone())
                        {
                            break p;
                        }
                        term.out(&format!("{}\n", i18n::t!("cli.unlock.pickInvalid")));
                    }
                };
                if provider == "email" && !waited_code {
                    waited_code = true;
                    match call(client, term, "cli_unlock_email", json!({})).await {
                        Ok(_) => {
                            term.out(&format!("{}\n", i18n::t!("cli.unlock.codeSent")));
                        }
                        Err(f) => return report(term, &f),
                    }
                }
                let prompt = i18n::t!("cli.unlock.codePrompt", factor = factor_label(&provider));
                let code_text = match term.read_secret(&prompt) {
                    Ok(c) if !c.trim().is_empty() => Zeroizing::new(c.trim().to_string()),
                    _ => return EXIT_FAIL,
                };
                tf = Some((provider, code_text));
                // the password is not sent again: the daemon keeps the started unlock for two minutes
                send_password = false;
            }
            Ok(_) => {
                term.err(&para(&i18n::t!("cli.unlock.unexpected"), w));
                return EXIT_FAIL;
            }
            Err(Fail::Refused { code: c, data, .. }) if c == code::CONFIRMATION_REQUIRED => {
                let (old, new) = (
                    data.get("old").and_then(Value::as_str).unwrap_or(""),
                    data.get("new").and_then(Value::as_str).unwrap_or(""),
                );
                term.out(&styled(
                    &i18n::t!("cli.unlock.serverChange", new = new, old = old),
                    w,
                    |l| st.warn(l),
                ));
                if !confirm(term, &i18n::t!("cli.unlock.sendToNew"), false) {
                    return EXIT_FAIL;
                }
                confirm_server = true;
            }
            Err(Fail::Refused {
                code: c,
                message,
                data,
            }) if c == code::NO_PENDING_UNLOCK => {
                // the started unlock expired: the password goes again
                let _ = data;
                if send_password {
                    term.err(&para(&message, w));
                    return EXIT_FAIL;
                }
                send_password = true;
            }
            Err(Fail::Refused {
                code: c, message, ..
            }) if c == code::INVALID_CREDENTIALS || c == code::INVALID_FIELD => {
                term.err(&styled(&message, w, |l| st.alarm(l)));
                return EXIT_FAIL;
            }
            Err(Fail::Human) => return report(term, &Fail::Human),
            Err(f) => return report(term, &f),
        }
    }
}
