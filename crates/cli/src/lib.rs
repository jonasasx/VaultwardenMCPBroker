//! The terminal commands of the broker (docs/cli.md): everything a person does in the window, from a terminal,
//! for a machine that has no screen, and the transfer of the key of the vault from a laptop to such a machine.
//!
//! The commands talk to the daemon over its IPC with the `cli_*` methods and print in the language of the process
//! (`i18n`), in the words of the window (docs/ui-glossary.md). Every command works without a terminal and from a
//! process that an agent started, on a machine with a screen and on one without (docs/headless.md); only the strict
//! mode (`user_verification = ask`, opt-in) asks for a person at a terminal, and the daemon decides that itself.
//! [`term::Term`] stands between the commands and the real terminal, so that tests drive them with a script.

pub mod commands;
pub mod fake;
pub mod term;
pub mod text;
pub mod transfer;
pub mod unlock;
pub mod watch;

use std::sync::Arc;

use daemon::proto::{code, human_required_text};
use daemon::{CallError, DaemonClient};
use serde_json::{Value, json};
use zeroize::Zeroize;

pub use term::{Line, StdTerm, Term};

/// Exit code: the command did what was asked.
pub const EXIT_OK: i32 = 0;
/// Exit code: it failed (no daemon, refused by the server, wrong input).
pub const EXIT_FAIL: i32 = 1;
/// Exit code: wrong arguments.
pub const EXIT_USAGE: i32 = 2;
/// Exit code: the command belongs to a person at a terminal and this was not one.
pub const EXIT_HUMAN: i32 = 3;

/// What stops a call.
#[derive(Debug)]
pub enum Fail {
    /// The daemon does not run (and the command did not start it).
    NoDaemon,
    /// The connection broke.
    Io,
    /// A command of a person at a terminal was started without one, or by an agent.
    Human,
    /// The daemon refused and explained.
    Refused {
        /// Code of the refusal.
        code: String,
        /// Text for the person.
        message: String,
        /// Further fields.
        data: Value,
    },
}

impl Fail {
    /// The code of a refusal.
    #[must_use]
    pub fn code(&self) -> Option<&str> {
        match self {
            Fail::Refused { code, .. } => Some(code),
            Fail::Human => Some(code::HUMAN_REQUIRED),
            Fail::NoDaemon | Fail::Io => None,
        }
    }

    /// A field of the data of a refusal.
    #[must_use]
    pub fn data(&self, k: &str) -> Option<&Value> {
        match self {
            Fail::Refused { data, .. } => data.get(k),
            _ => None,
        }
    }
}

/// What to say when the daemon does not run.
#[must_use]
pub fn no_daemon_text() -> String {
    i18n::t!("cli.error.noDaemon")
}

/// The state of the terminal that goes with every call: the daemon admits a command of a person only when the
/// standard input and output are a terminal.
fn tty_of(term: &dyn Term) -> Value {
    json!({"stdin": term.is_input_tty(), "stdout": term.is_output_tty()})
}

/// Overwrites the strings inside a JSON value with zeros.
pub fn wipe(v: &mut Value) {
    match v {
        Value::String(s) => s.zeroize(),
        Value::Array(a) => a.iter_mut().for_each(wipe),
        Value::Object(o) => o.iter_mut().for_each(|(_, x)| wipe(x)),
        _ => {}
    }
}

/// One call of a `cli_*` method. `tty` is added to the parameters, and the strings of the parameters are wiped
/// when the call is over.
///
/// # Errors
/// See [`Fail`].
pub async fn call(
    client: &Arc<DaemonClient>,
    term: &dyn Term,
    method: &str,
    params: Value,
) -> Result<Value, Fail> {
    let mut params = params;
    if let Some(o) = params.as_object_mut() {
        o.insert("tty".into(), tty_of(term));
    }
    let answer = client.call_with::<Value>(method, &params).await;
    // a password, a code or a key in the parameters does not stay in the memory of this process
    wipe(&mut params);
    match answer {
        Ok(v) => Ok(v),
        Err(CallError::NoDaemon) => Err(Fail::NoDaemon),
        Err(CallError::Io) => Err(Fail::Io),
        Err(CallError::Detail {
            code: c,
            message,
            data,
        }) => {
            if c == code::HUMAN_REQUIRED {
                Err(Fail::Human)
            } else {
                Err(Fail::Refused {
                    code: c,
                    message,
                    data,
                })
            }
        }
        Err(CallError::Daemon(c)) => Err(Fail::Refused {
            message: daemon::proto::message(&c).to_string(),
            code: c,
            data: json!({}),
        }),
    }
}

/// How many codes a person may type for one action before the command gives up.
const CODE_TRIES: usize = 3;

/// Reads a line, handing the worker over first on a multi-threaded runtime (a terminal reads synchronously).
fn read_blocking(term: &mut dyn Term) -> Line {
    match tokio::runtime::Handle::try_current().map(|h| h.runtime_flavor()) {
        Ok(tokio::runtime::RuntimeFlavor::MultiThread) => {
            tokio::task::block_in_place(|| term.read_line(None))
        }
        _ => term.read_line(None),
    }
}

/// A call of a method that needs the verification of the person (docs/user-verification.md): the operating
/// system asks him on the screen of this computer while the call waits (at most `limit`), or a dialog on that screen
/// shows a code, which is typed here and sent with the repeated call. The code is not in any answer of the daemon:
/// a command that cannot see the screen cannot go on.
///
/// # Errors
/// See [`Fail`]; a refusal of the verification is a `Fail::Refused` with its code (`verification_denied`,
/// `verification_unavailable`, ...).
pub async fn call_verified(
    client: &Arc<DaemonClient>,
    term: &mut dyn Term,
    method: &str,
    params: Value,
    limit: std::time::Duration,
) -> Result<Value, Fail> {
    // say what to expect when the system is going to ask
    if let Ok(st) = call(client, term, "cli_status", json!({})).await
        && st
            .get("verification")
            .and_then(|v| v.get("mode"))
            .and_then(Value::as_str)
            == Some("system")
    {
        term.out(&format!("{}\n", i18n::t!("cli.verify.system")));
    }
    let mut params = params;
    let mut tries = 0;
    loop {
        let r = match tokio::time::timeout(limit, call(client, term, method, params.clone())).await
        {
            Ok(r) => r,
            Err(_) => Err(Fail::Io),
        };
        let Err(Fail::Refused {
            code: c,
            message,
            data,
        }) = &r
        else {
            return r;
        };
        let challenge = c == code::VERIFICATION_REQUIRED || c == code::INVALID_VERIFICATION_CODE;
        let id = data.get("id").and_then(Value::as_str).unwrap_or("");
        if !challenge || id.is_empty() || tries >= CODE_TRIES {
            return r;
        }
        if c == code::INVALID_VERIFICATION_CODE {
            term.err(&text::para(message, term.width()));
        }
        tries += 1;
        term.out(&format!("{}\n> ", i18n::t!("cli.verify.typeCode")));
        let typed = match read_blocking(term) {
            Line::Text(t) => t,
            _ => return r,
        };
        if let Some(o) = params.as_object_mut() {
            o.insert("verify".into(), json!({"id": id, "code": typed}));
        }
    }
}

/// Prints the reason of a failure and gives the exit code.
pub fn report(term: &mut dyn Term, f: &Fail) -> i32 {
    let st = text::Style::new(term.color());
    let w = term.width();
    match f {
        Fail::NoDaemon => {
            term.err(&text::para(&no_daemon_text(), w));
            EXIT_FAIL
        }
        Fail::Io => {
            term.err(&text::para(&i18n::t!("cli.error.noAnswer"), w));
            EXIT_FAIL
        }
        Fail::Human => {
            term.err(&text::styled(&human_required_text(), w, |l| st.alarm(l)));
            EXIT_HUMAN
        }
        Fail::Refused {
            code: c, message, ..
        } => {
            let m = if message.is_empty() {
                daemon::proto::message(c).to_string()
            } else {
                message.clone()
            };
            term.err(&text::para(&m, w));
            if c == code::HUMAN_REQUIRED {
                EXIT_HUMAN
            } else {
                EXIT_FAIL
            }
        }
    }
}

/// Whether the daemon runs in the strict mode (`verification.strict` of its status). A daemon that does not answer
/// counts as strict: the command stops before it does anything.
async fn strict_mode(client: &Arc<DaemonClient>, term: &dyn Term) -> bool {
    match call(client, term, "cli_status", json!({})).await {
        Ok(st) => st
            .get("verification")
            .and_then(|v| v.get("strict"))
            .and_then(Value::as_bool)
            .unwrap_or(true),
        // nothing runs: the command reports that itself, with its own words
        Err(Fail::NoDaemon) => false,
        Err(_) => true,
    }
}

/// Refuses a command when the standard input or output is not a terminal and the daemon is in the strict mode (the
/// text is the same as the daemon's: the person is told to open a terminal and start the command there). In the
/// default mode a command without a terminal is what a script, a service or an agent runs, and it goes on.
///
/// # Errors
/// [`Fail::Human`].
pub async fn require_terminal(client: &Arc<DaemonClient>, term: &dyn Term) -> Result<(), Fail> {
    if (term.is_input_tty() && term.is_output_tty()) || !strict_mode(client, term).await {
        Ok(())
    } else {
        Err(Fail::Human)
    }
}

static ASSUME_YES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `--yes`: every yes or no question that a command asks is answered with yes (a script has nobody to answer).
pub fn set_assume_yes(on: bool) {
    ASSUME_YES.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// Asks a yes or no question; the answer to a bare Enter is `default`. `y` and `yes` are always yes, and so are
/// the words of the dictionary entry `cli.confirm.yesWords`.
pub fn confirm(term: &mut dyn Term, question: &str, default: bool) -> bool {
    if ASSUME_YES.load(std::sync::atomic::Ordering::SeqCst) {
        return true;
    }
    let hint = if default {
        i18n::t!("cli.confirm.hintDefaultYes")
    } else {
        i18n::t!("cli.confirm.hintDefaultNo")
    };
    term.out(&format!("{question} {hint}: "));
    match term.read_line(None) {
        Line::Text(s) => {
            let typed = s.trim().to_lowercase();
            if typed.is_empty() {
                return default;
            }
            typed == "y"
                || typed == "yes"
                || i18n::t!("cli.confirm.yesWords")
                    .split('|')
                    .any(|w| w.to_lowercase() == typed)
        }
        _ => false,
    }
}
