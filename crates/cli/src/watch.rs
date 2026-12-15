//! `vaultwarden-mcp-broker watch`: the queue of the requests of agents in a terminal. A new request is a card, a bell and a
//! question; the answer goes to the daemon at once. Works over SSH and in tmux: it reads whole lines, moves no
//! cursor, wraps to the width of the terminal and survives a daemon that restarts. A terminal that goes away ends
//! the command and leaves the requests to the window or to their timeout; nothing is answered on its behalf.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use daemon::DaemonClient;
use daemon::proto::code;
use serde_json::{Value, json};

use crate::commands::VERIFY_WAIT;
use crate::text::{Answer, Style, always_offered, answers_line, card, para, parse_answer, styled};
use crate::{EXIT_OK, EXIT_USAGE, Fail, Line, Term, call, call_verified, report};

/// Options of `watch`.
#[derive(Clone, Debug)]
pub struct WatchOpts {
    /// How often the daemon is asked.
    pub poll: Duration,
    /// How long to wait before a lost connection to the daemon is tried again.
    pub retry: Duration,
    /// The longest a call to the daemon may take (a connection that went half dead must not freeze the watch: the
    /// call is dropped and tried again like any lost connection).
    pub call_timeout: Duration,
    /// Test only: stop after this many polls (`None`: until the terminal ends or the person stops it).
    pub max_polls: Option<u32>,
}

impl Default for WatchOpts {
    fn default() -> Self {
        WatchOpts {
            poll: Duration::from_secs(1),
            retry: Duration::from_secs(2),
            call_timeout: Duration::from_secs(10),
            max_polls: None,
        }
    }
}

fn s_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

struct Current {
    card: Value,
    warned_last_seconds: bool,
    /// When the time left on the card was read: a request that vanishes about that long after it was timed out.
    read_at: Instant,
}

/// Waits for a line for at most `limit`. The wait blocks its thread (a terminal reads synchronously), so on a
/// multi-threaded runtime the worker is handed over first: a watch that spins in a lost connection must not keep
/// the timers and the other tasks of its runtime from running.
fn wait_line(term: &mut dyn Term, limit: Duration) -> Line {
    match tokio::runtime::Handle::try_current().map(|h| h.runtime_flavor()) {
        Ok(tokio::runtime::RuntimeFlavor::MultiThread) => {
            tokio::task::block_in_place(|| term.read_line(Some(limit)))
        }
        _ => term.read_line(Some(limit)),
    }
}

/// A call that gives up after `limit` and counts as a lost connection.
async fn timed(
    client: &Arc<DaemonClient>,
    term: &dyn Term,
    method: &str,
    params: Value,
    limit: Duration,
) -> Result<Value, Fail> {
    let res = tokio::time::timeout(limit, call(client, term, method, params)).await;
    match res {
        Ok(Err(Fail::Refused { code: c, .. })) if c == code::SHUTTING_DOWN => Err(Fail::Io),
        Ok(r) => r,
        Err(_) => Err(Fail::Io),
    }
}

/// The watch.
pub async fn run(client: &Arc<DaemonClient>, term: &mut dyn Term, opts: &WatchOpts) -> i32 {
    let st = Style::new(term.color());
    let w = term.width();
    if !(term.is_input_tty() && term.is_output_tty()) {
        // the strict mode wants a person at a terminal; otherwise `watch` is simply an interactive command, and the
        // one without a terminal is `approvals` with `approve`
        if crate::require_terminal(client, term).await.is_err() {
            return report(term, &Fail::Human);
        }
        term.err(&para(&i18n::t!("cli.watch.needTerminal"), w));
        return EXIT_USAGE;
    }
    if !term.out(&format!(
        "{}{}",
        styled(&i18n::t!("cli.watch.title"), w, |l| st.bold(l)),
        para(&i18n::t!("cli.watch.hint"), w)
    )) {
        return EXIT_OK;
    }
    let mut queue: Vec<String> = Vec::new();
    let mut known: HashSet<String> = HashSet::new();
    let mut skipped: HashSet<String> = HashSet::new();
    let mut current: Option<Current> = None;
    let mut lost = false;
    // the card on the screen was shown before the connection broke: its request may have died with the daemon
    let mut lost_with_card = false;
    let mut told_locked = false;
    let mut polls = 0u32;
    loop {
        if let Some(max) = opts.max_polls {
            if polls >= max {
                return EXIT_OK;
            }
            polls += 1;
        }
        let r = match timed(
            client,
            term,
            "cli_approvals",
            json!({"watch": true}),
            opts.call_timeout,
        )
        .await
        {
            Ok(r) => r,
            Err(Fail::NoDaemon | Fail::Io) => {
                if !lost {
                    lost = true;
                    lost_with_card = current.is_some();
                    if !term.out(&styled(&i18n::t!("cli.watch.lostConnection"), w, |l| {
                        st.warn(l)
                    })) {
                        return EXIT_OK;
                    }
                }
                // the person may type meanwhile: that answer cannot be delivered, and they are told so
                match wait_line(term, opts.retry) {
                    Line::Eof => {
                        term.err(&format!("\n{}\n", i18n::t!("cli.watch.terminalClosed")));
                        return EXIT_OK;
                    }
                    Line::Text(t) if !t.trim().is_empty() => {
                        if !term.out(&styled(&i18n::t!("cli.watch.answerLost"), w, |l| {
                            st.warn(l)
                        })) {
                            return EXIT_OK;
                        }
                    }
                    Line::Text(_) | Line::Timeout => {}
                }
                continue;
            }
            Err(f) => return report(term, &f),
        };
        if lost {
            lost = false;
            if !term.out(&styled(&i18n::t!("cli.watch.reconnected"), w, |l| {
                st.good(l)
            })) {
                return EXIT_OK;
            }
        }
        let broke_meanwhile = std::mem::take(&mut lost_with_card);
        if s_of(&r, "state") == "locked" {
            if !told_locked {
                told_locked = true;
                term.out(&para(&i18n::t!("cli.watch.locked"), w));
            }
        } else {
            told_locked = false;
        }
        let list: Vec<Value> = r
            .get("approvals")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let ids: HashSet<String> = list.iter().map(|p| s_of(p, "id").to_string()).collect();
        // a request answered elsewhere (the window) or timed out leaves the queue
        queue.retain(|id| ids.contains(id));
        known.retain(|id| ids.contains(id));
        skipped.retain(|id| ids.contains(id));
        if let Some(cur) = &current {
            let id = s_of(&cur.card, "id");
            if !ids.contains(id) {
                let left = cur
                    .card
                    .get("seconds_left")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                // it vanished about when its time was out: the time ran out, else somebody answered
                let timed_out = cur.read_at.elapsed().as_secs_f64() + 1.5 >= left as f64;
                let msg = if broke_meanwhile {
                    i18n::t!("cli.watch.closedBroken")
                } else if timed_out {
                    i18n::t!("cli.watch.closedTimeout")
                } else {
                    i18n::t!("cli.watch.closedElsewhere")
                };
                if !term.out(&para(&msg, w)) {
                    return EXIT_OK;
                }
                current = None;
            }
        }
        for p in &list {
            let id = s_of(p, "id").to_string();
            if known.insert(id.clone()) {
                queue.push(id);
            }
        }
        // the card on the screen gets its timer refreshed and its last seconds announced
        if let Some(cur) = current.as_mut()
            && let Some(p) = list.iter().find(|p| s_of(p, "id") == s_of(&cur.card, "id"))
        {
            cur.card = p.clone();
            cur.read_at = Instant::now();
            let left = p.get("seconds_left").and_then(Value::as_u64).unwrap_or(0);
            if left <= 30 && !cur.warned_last_seconds {
                cur.warned_last_seconds = true;
                if !term.out(&format!(
                    "\n{}",
                    styled(&i18n::t!("cli.watch.lastSeconds", left = left), w, |l| st
                        .alarm(l))
                )) {
                    return EXIT_OK;
                }
            }
        }
        if current.is_none() {
            let next = queue.iter().position(|id| !skipped.contains(id));
            if let Some(i) = next {
                let id = queue.remove(i);
                if let Some(p) = list.iter().find(|p| s_of(p, "id") == id) {
                    let mut text = String::from("\n");
                    text.push_str(&card(p, w, st));
                    text.push_str(&answers_line(p, st, w));
                    if !term.out(&text) {
                        return EXIT_OK;
                    }
                    term.bell();
                    current = Some(Current {
                        card: p.clone(),
                        warned_last_seconds: p
                            .get("seconds_left")
                            .and_then(Value::as_u64)
                            .unwrap_or(0)
                            <= 30,
                        read_at: Instant::now(),
                    });
                }
            }
        }
        // wait for the person, but not longer than a poll
        match wait_line(term, opts.poll) {
            Line::Timeout => {}
            Line::Eof => {
                term.err(&format!(
                    "\n{}\n",
                    i18n::t!("cli.watch.terminalClosedQueue")
                ));
                return EXIT_OK;
            }
            Line::Text(t) => {
                let Some(cur) = current.take() else {
                    // typed with no card on the screen
                    if !t.trim().is_empty()
                        && !term.out(&para(&i18n::t!("cli.watch.noRequests"), w))
                    {
                        return EXIT_OK;
                    }
                    continue;
                };
                let reply = parse_answer(&t);
                let id = s_of(&cur.card, "id").to_string();
                let decision = match reply {
                    Some(Answer::Once) => "allow_once",
                    Some(Answer::Always) if always_offered(&cur.card) => "allow_always",
                    Some(Answer::Always) => {
                        if !term.out(&para(
                            &i18n::t!(
                                "cli.watch.alwaysUnavailable",
                                always = Answer::Always.label(),
                                once = Answer::Once.label(),
                                deny = Answer::Deny.label(),
                                skip = Answer::Skip.label()
                            ),
                            w,
                        )) {
                            return EXIT_OK;
                        }
                        term.out(&answers_line(&cur.card, st, w));
                        current = Some(cur);
                        // the loss is known now, whether or not a poll has failed yet: the card on the screen
                        // is reported as closed when the connection comes back and it is gone
                        if !lost {
                            lost = true;
                            if !term.out(&styled(&i18n::t!("cli.watch.lostConnection"), w, |l| {
                                st.warn(l)
                            })) {
                                return EXIT_OK;
                            }
                        }
                        lost_with_card = true;
                        continue;
                    }
                    Some(Answer::Deny) => "deny",
                    Some(Answer::Skip) => {
                        skipped.insert(id);
                        if !term.out(&para(&i18n::t!("cli.watch.skipped"), w)) {
                            return EXIT_OK;
                        }
                        continue;
                    }
                    None => {
                        let keys = i18n::t!(
                            "cli.watch.notUnderstood",
                            once = Answer::Once.key(),
                            always = Answer::Always.key(),
                            deny = Answer::Deny.key(),
                            skip = Answer::Skip.key()
                        );
                        if !term.out(&para(&keys, w)) {
                            return EXIT_OK;
                        }
                        term.out(&answers_line(&cur.card, st, w));
                        current = Some(cur);
                        continue;
                    }
                };
                let said = match decision {
                    "allow_once" => i18n::t!("cli.approve.resultOnce"),
                    "allow_always" => i18n::t!("cli.approve.resultAlways"),
                    _ => i18n::t!("cli.approve.resultDeny"),
                };
                let params = json!({"id": id, "decision": decision});
                let res = if decision == "deny" {
                    timed(client, term, "cli_approve", params, opts.call_timeout).await
                } else {
                    // the operating system asks the person before an agent is let in (where the machine can ask)
                    match call_verified(client, term, "cli_approve", params, VERIFY_WAIT).await {
                        Err(Fail::Refused { code: c, .. }) if c == code::SHUTTING_DOWN => {
                            Err(Fail::Io)
                        }
                        r => r,
                    }
                };
                match res {
                    Ok(_) => {
                        if !term.out(&styled(&said, w, |l| st.good(l))) {
                            return EXIT_OK;
                        }
                    }
                    Err(Fail::Refused {
                        code: c, message, ..
                    }) if c == code::NOT_FOUND || c == code::INVALID_FIELD => {
                        if !term.out(&para(&message, w)) {
                            return EXIT_OK;
                        }
                    }
                    Err(Fail::NoDaemon | Fail::Io) => {
                        if !term.out(&styled(&i18n::t!("cli.watch.answerLost"), w, |l| {
                            st.warn(l)
                        })) {
                            return EXIT_OK;
                        }
                        // the card stays on the screen as the current one: when the connection comes back it is
                        // either still there, or it is reported as closed (the daemon lost it); the same whether the
                        // loss was noticed before the answer or by it
                        term.out(&answers_line(&cur.card, st, w));
                        current = Some(cur);
                    }
                    Err(f) => return report(term, &f),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_in_both_layouts() {
        assert_eq!(parse_answer("o"), Some(Answer::Once));
        assert_eq!(parse_answer(" O "), Some(Answer::Once));
        assert_eq!(parse_answer("A"), Some(Answer::Always));
        assert_eq!(parse_answer("d"), Some(Answer::Deny));
        assert_eq!(parse_answer("s"), Some(Answer::Skip));
        assert_eq!(parse_answer(""), None);
        assert_eq!(parse_answer("yes"), None);
    }
}
