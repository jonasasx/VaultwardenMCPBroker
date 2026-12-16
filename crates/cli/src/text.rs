//! What the commands print: line wrapping that survives a narrow terminal, bold and colour, dates and periods in
//! words, the card of an agent's request and a line of the journal. The words are those of the window
//! (`docs/ui-glossary.md`).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

/// Text styles; they only add escape sequences when the terminal takes them.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    on: bool,
}

impl Style {
    /// Styles on or off.
    #[must_use]
    pub fn new(on: bool) -> Self {
        Style { on }
    }

    fn wrap(self, code: &str, s: &str) -> String {
        if self.on {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }

    /// Bold.
    #[must_use]
    pub fn bold(self, s: &str) -> String {
        self.wrap("1", s)
    }

    /// A warning: bold yellow.
    #[must_use]
    pub fn warn(self, s: &str) -> String {
        self.wrap("1;33", s)
    }

    /// An alarm: bold red.
    #[must_use]
    pub fn alarm(self, s: &str) -> String {
        self.wrap("1;31", s)
    }

    /// Quiet text.
    #[must_use]
    pub fn dim(self, s: &str) -> String {
        self.wrap("2", s)
    }

    /// Good news: green.
    #[must_use]
    pub fn good(self, s: &str) -> String {
        self.wrap("32", s)
    }
}

/// Cuts text into lines of at most `width` characters: at spaces when it can, inside a word when it must (a long
/// path or an address). `indent` goes before every line after the first. Control characters are dropped: the
/// text may come from an agent, and an escape sequence in it must not reach the terminal.
#[must_use]
pub fn wrap(text: &str, width: usize, indent: &str) -> Vec<String> {
    let width = width.max(20);
    let clean: String = text
        .chars()
        .map(|c| if c == '\n' || c == '\t' { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect();
    let indent_len = indent.chars().count();
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut cur_len = 0usize;
    let limit = |first: bool| {
        if first {
            width
        } else {
            width.saturating_sub(indent_len).max(10)
        }
    };
    for word in clean.split(' ').filter(|w| !w.is_empty()) {
        let mut word: Vec<char> = word.chars().collect();
        loop {
            let lim = limit(lines.is_empty());
            let space = usize::from(cur_len > 0);
            if cur_len + space + word.len() <= lim {
                if cur_len > 0 {
                    cur.push(' ');
                }
                cur.extend(word.iter());
                cur_len += space + word.len();
                break;
            }
            if cur_len > 0 {
                lines.push(std::mem::take(&mut cur));
                cur_len = 0;
                continue;
            }
            // a word longer than a line: cut it
            let take = lim.min(word.len());
            lines.push(word.drain(..take).collect());
            if word.is_empty() {
                break;
            }
        }
    }
    if cur_len > 0 || lines.is_empty() {
        lines.push(cur);
    }
    lines
        .into_iter()
        .enumerate()
        .map(|(i, l)| if i == 0 { l } else { format!("{indent}{l}") })
        .collect()
}

/// A paragraph for the terminal: wrapped, one line per row, ending with a newline.
#[must_use]
pub fn para(text: &str, width: usize) -> String {
    let mut s = wrap(text, width, "").join("\n");
    s.push('\n');
    s
}

/// A paragraph whose every line gets a style (the escape sequences are added after the wrapping).
#[must_use]
pub fn styled(text: &str, width: usize, f: impl Fn(&str) -> String) -> String {
    let mut s = wrap(text, width, "")
        .iter()
        .map(|l| f(l))
        .collect::<Vec<_>>()
        .join("\n");
    s.push('\n');
    s
}

/// `Label: value`, wrapped with a hanging indent.
#[must_use]
pub fn field(label: &str, value: &str, width: usize) -> String {
    let head = format!("{label}: ");
    let pad = " ".repeat(head.chars().count().min(width / 2));
    let mut s = wrap(&format!("{head}{value}"), width, &pad).join("\n");
    s.push('\n');
    s
}

/// "19 December 2026, 18:10 (UTC)" from an RFC 3339 time (in the language of the process); the text unchanged
/// when it is not one.
#[must_use]
pub fn human_time(rfc3339: &str) -> String {
    let Some(t) = daemon::clock::parse_rfc3339(rfc3339) else {
        return rfc3339.to_string();
    };
    let (y, m, d) = daemon::clock::ymd(t);
    let secs = t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let (h, min) = ((secs / 3600) % 24, (secs / 60) % 60);
    let month = i18n::translate(i18n::language(), &format!("cli.time.month{m}"), &[]);
    i18n::t!(
        "cli.time.dateTime",
        day = d,
        month = month,
        year = y,
        time = format!("{h:02}:{min:02}")
    )
}

/// "2 days 3 hours", "15 min", "40 s".
#[must_use]
pub fn human_span(d: Duration) -> String {
    let s = d.as_secs();
    let (big, small, big_key, small_key) = if s >= 86_400 {
        (
            s / 86_400,
            (s % 86_400) / 3600,
            "cli.time.days",
            "cli.time.hours",
        )
    } else if s >= 3600 {
        (
            s / 3600,
            (s % 3600) / 60,
            "cli.time.hours",
            "cli.time.minutes",
        )
    } else if s >= 60 {
        (s / 60, 0, "cli.time.minutes", "")
    } else {
        (s, 0, "cli.time.seconds", "")
    };
    let part =
        |key: &str, n: u64| i18n::translate(i18n::language(), key, &[("count", n.to_string())]);
    if small == 0 {
        part(big_key, big)
    } else {
        format!("{} {}", part(big_key, big), part(small_key, small))
    }
}

/// "4:55" from seconds.
#[must_use]
pub fn clock_mmss(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// A period typed on the command line: `30s`, `15m`, `1h`, `2d`, or an RFC 3339 time. The result is the time it
/// means, counted back from `now` for a period.
///
/// # Errors
/// A message for the person.
pub fn parse_since(s: &str, now: SystemTime) -> Result<SystemTime, String> {
    let bad = || i18n::t!("cli.log.badPeriod");
    let s = s.trim();
    if let Some(t) = daemon::clock::parse_rfc3339(s) {
        return Ok(t);
    }
    let unit = s.chars().last().ok_or_else(bad)?;
    let mult = match unit {
        's' => 1,
        'm' => 60,
        'h' => 3600,
        'd' => 86_400,
        _ => return Err(bad()),
    };
    let n: u64 = s[..s.len() - unit.len_utf8()].parse().map_err(|_| bad())?;
    now.checked_sub(Duration::from_secs(n.saturating_mul(mult)))
        .ok_or_else(bad)
}

/// How the retention reads in a list of choices.
#[must_use]
pub fn retention_label(days: u32) -> String {
    if days == 0 {
        i18n::t!("cli.retention.untilRestart")
    } else {
        i18n::t!("cli.retention.days", count = days)
    }
}

/// The ids of the languages, for the help texts: "en, ru, zh-CN, ...".
#[must_use]
pub fn language_ids() -> String {
    i18n::Lang::ALL
        .iter()
        .map(|l| l.id())
        .collect::<Vec<_>>()
        .join(", ")
}

fn s_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// The word for the action of a request.
#[must_use]
pub fn action_label(action: &str) -> String {
    let key = match action {
        "http_request" | "exec" | "write_file" | "mcp_tool" => format!("cli.action.{action}"),
        _ => "cli.action.other".to_string(),
    };
    i18n::translate(i18n::language(), &key, &[])
}

/// The card of a request of an agent: who, what, where, what exactly; the warnings in bold. Ends with the line
/// of the answers.
#[must_use]
pub fn card(p: &Value, width: usize, st: Style) -> String {
    let mut s = String::new();
    let rule = "─".repeat(width.min(60));
    s.push_str(&format!("{}\n", st.dim(&rule)));
    s.push_str(&styled(&i18n::t!("cli.card.title"), width, |l| st.bold(l)));
    let client = s_of(p, "client");
    let agent = p.get("agent").and_then(Value::as_str);
    let who = if client.is_empty() {
        agent.map_or_else(|| i18n::t!("cli.card.unknownAgent"), str::to_string)
    } else {
        client.to_string()
    };
    s.push_str(&field(&i18n::t!("cli.card.agent"), &who, width));
    match agent {
        None => s.push_str(&styled(&i18n::t!("cli.card.selfNamed"), width, |l| {
            st.warn(l)
        })),
        Some(a) if !client.is_empty() && !client.eq_ignore_ascii_case(a) => {
            s.push_str(&styled(
                &i18n::t!("cli.card.nameMismatch", client = client, agent = a),
                width,
                |l| st.warn(l),
            ));
        }
        Some(_) => {}
    }
    s.push_str(&field(&i18n::t!("cli.card.item"), s_of(p, "item"), width));
    let fields: Vec<&str> = p
        .get("fields")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if !fields.is_empty() {
        s.push_str(&field(
            &i18n::t!("cli.card.fields"),
            &fields.join(", "),
            width,
        ));
    }
    s.push_str(&field(
        &i18n::t!("cli.card.action"),
        &action_label(s_of(p, "action")),
        width,
    ));
    let host = s_of(p, "host");
    if !host.is_empty() {
        s.push_str(&field(&i18n::t!("cli.card.host"), host, width));
    }
    let (method, path) = (s_of(p, "method"), s_of(p, "path"));
    if !method.is_empty() || !path.is_empty() {
        s.push_str(&field(
            &i18n::t!("cli.card.request"),
            format!("{method} {path}").trim(),
            width,
        ));
    }
    for (label, key) in [
        (i18n::t!("cli.card.command"), "command_preview"),
        (i18n::t!("cli.card.file"), "file_path"),
        (i18n::t!("cli.card.contentStart"), "template_preview"),
    ] {
        let v = s_of(p, key);
        if !v.is_empty() {
            s.push_str(&field(&label, v, width));
        }
    }
    let mismatch = p.get("host_mismatch").and_then(Value::as_bool) == Some(true);
    let record_hosts: Vec<&str> = p
        .get("record_hosts")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if mismatch {
        s.push_str(&styled(&i18n::t!("cli.card.hostMismatch"), width, |l| {
            st.alarm(l)
        }));
    }
    if !record_hosts.is_empty() {
        s.push_str(&field(
            &i18n::t!("cli.card.itemHosts"),
            &record_hosts.join(", "),
            width,
        ));
    }
    let left = p.get("seconds_left").and_then(Value::as_u64).unwrap_or(0);
    let total = p.get("total_seconds").and_then(Value::as_u64).unwrap_or(0);
    let timer = i18n::t!(
        "cli.card.timer",
        left = clock_mmss(left),
        total = clock_mmss(total)
    );
    if left <= 30 {
        s.push_str(&styled(&timer, width, |l| st.alarm(l)));
    } else {
        s.push_str(&para(&timer, width));
    }
    s.push_str(&field(
        &i18n::t!("cli.card.requestNumber"),
        s_of(p, "id"),
        width,
    ));
    s
}

/// Whether the answer "always" may be offered for this request.
#[must_use]
pub fn always_offered(p: &Value) -> bool {
    p.get("always_allowed").and_then(Value::as_bool) == Some(true)
        && p.get("host_mismatch").and_then(Value::as_bool) != Some(true)
}

/// The answers a person can give to a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Allow once.
    Once,
    /// Always allow.
    Always,
    /// Deny.
    Deny,
    /// Leave the card for later.
    Skip,
}

impl Answer {
    const ALL: [Answer; 4] = [Answer::Once, Answer::Always, Answer::Deny, Answer::Skip];

    fn suffix(self) -> &'static str {
        match self {
            Answer::Once => "Once",
            Answer::Always => "Always",
            Answer::Deny => "Deny",
            Answer::Skip => "Skip",
        }
    }

    /// The key of the answer in the current language (a letter from the dictionary).
    #[must_use]
    pub fn key(self) -> String {
        let key = format!("cli.approve.key{}", self.suffix());
        i18n::translate(i18n::language(), &key, &[])
    }

    /// The name of the answer in the current language ("Allow once").
    #[must_use]
    pub fn label(self) -> String {
        let key = format!("cli.approve.label{}", self.suffix());
        i18n::translate(i18n::language(), &key, &[])
    }

    /// "[o] Allow once", with the key in bold when a style is given.
    fn option(self, st: Option<Style>) -> String {
        let key = self.key();
        let key = st.map_or_else(|| key.clone(), |st| st.bold(&key));
        i18n::t!("cli.approve.option", key = key, label = self.label())
    }
}

/// What a typed line means for a card: the key of the current language, or the English letters `o`, `a`, `d`, `s`
/// and the words `once`, `always`, `deny`, `skip`, or the Latin letters on the keys of the Russian ones (`v`,
/// `z`, `p`); `None` when it is none of them.
#[must_use]
pub fn parse_answer(typed: &str) -> Option<Answer> {
    let t = typed.trim().to_lowercase();
    if let Some(a) = Answer::ALL
        .into_iter()
        .find(|a| a.key().to_lowercase() == t)
    {
        return Some(a);
    }
    fallback_answer(&t)
}

/// The words every language accepts besides its own keys: the English letters and words, and the Latin letters of
/// the first Russian version (`v`, `z`, `p`).
fn fallback_answer(t: &str) -> Option<Answer> {
    match t {
        "o" | "once" => Some(Answer::Once),
        "a" | "always" | "v" => Some(Answer::Always),
        "d" | "deny" | "z" => Some(Answer::Deny),
        "s" | "skip" | "p" => Some(Answer::Skip),
        _ => None,
    }
}

/// The line of the answers under a card, filled to the width of the terminal option by option (the keys of the
/// answers in bold); it ends with `> `, where the person types.
#[must_use]
pub fn answers_line(p: &Value, st: Style, width: usize) -> String {
    let width = width.max(20);
    // (text as shown, its length on the screen)
    let mut words: Vec<(String, usize)> = Vec::new();
    let prompt = i18n::t!("cli.approve.prompt");
    let n = prompt.chars().count();
    words.push((prompt, n));
    for a in Answer::ALL {
        if a == Answer::Always && !always_offered(p) {
            continue;
        }
        words.push((a.option(Some(st)), a.option(None).chars().count()));
    }
    let mut out = String::new();
    let mut col = 0usize;
    let last = words.len() - 1;
    for (i, (w, n)) in words.into_iter().enumerate() {
        // one space after the prompt, two between the options
        let gap = if i == 1 { 1 } else { 2 };
        // the last option keeps the room for the closing ` > `
        let need = if i == last { n + 3 } else { n };
        if col > 0 && col + gap + need > width {
            out.push('\n');
            col = 0;
        } else if col > 0 {
            out.push_str(&" ".repeat(gap));
            col += gap;
        }
        out.push_str(&w);
        col += n;
    }
    out.push_str(" > ");
    out
}

/// A canonical UUID (8-4-4-4-12 hexadecimal digits).
fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == b'-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// The item and the field of the `ref` of a journal entry (`item:field`, or `id:<uuid>:field` for the id form).
#[must_use]
pub fn split_ref(r: &str) -> (&str, &str) {
    let cut =
        if r.len() >= 39 && r.starts_with("id:") && r.is_char_boundary(39) && is_uuid(&r[3..39]) {
            r[39..].find(':').map(|i| i + 39)
        } else {
            r.find(':')
        };
    match cut {
        Some(i) => (&r[..i], &r[i + 1..]),
        None => (r, ""),
    }
}

/// A refused call in words: what was not found, and the names the broker gave the agent to try instead. `None`
/// for an entry that has no code (the line then shows the raw error).
fn refusal_text(e: &Value) -> Option<String> {
    let code = s_of(e, "code");
    let (item, field) = split_ref(s_of(e, "ref"));
    // the entry that an engine writes where it refused an address has no item: the one next to it has
    if item.is_empty() && code != "vault_locked" {
        return None;
    }
    let options = e
        .get("options")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let key = match (code, options.is_empty()) {
        ("item_not_found", true) => "cli.log.refused.itemNotFound",
        ("item_not_found", false) => "cli.log.refused.itemNotFoundNear",
        ("field_not_found", false) => "cli.log.refused.fieldNotFound",
        ("field_not_found", true) => "cli.log.refused.fieldNotFoundBare",
        ("field_empty", _) => "cli.log.refused.fieldEmpty",
        ("item_ambiguous", _) => "cli.log.refused.itemAmbiguous",
        ("field_ambiguous", _) => "cli.log.refused.fieldAmbiguous",
        ("host_not_allowed", false) => "cli.log.refused.hostNotAllowed",
        ("host_not_allowed", true) => "cli.log.refused.hostNotAllowedBare",
        ("vault_locked", _) => "cli.log.refused.vaultLocked",
        _ => return None,
    };
    Some(i18n::translate(
        i18n::language(),
        key,
        &[
            ("item", item.to_string()),
            ("field", field.to_string()),
            ("options", options),
        ],
    ))
}

/// One line of the journal for a person.
#[must_use]
pub fn event_line(e: &Value) -> String {
    let t = s_of(e, "t");
    // "2026-12-12T18:10:09.123Z" -> "2026-12-12 18:10:09"
    let when: String = t
        .chars()
        .take(19)
        .map(|c| if c == 'T' { ' ' } else { c })
        .collect();
    let who = [s_of(e, "agent"), s_of(e, "client")]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or("-");
    let tool = s_of(e, "tool");
    let status = s_of(e, "status");
    let decision = s_of(e, "decision");
    let what = match tool {
        "http_request" => format!(
            "HTTP {} {}{}",
            s_of(e, "method"),
            s_of(e, "host"),
            s_of(e, "path")
        ),
        "exec" => i18n::t!(
            "cli.log.command",
            count = e.get("command_len").and_then(Value::as_u64).unwrap_or(0)
        ),
        "write_file" => i18n::t!("cli.log.file", path = s_of(e, "at")),
        "find_items" => i18n::t!("cli.log.findItems", query = s_of(e, "query")),
        "approval" => i18n::t!(
            "cli.log.approval",
            decision = decision,
            note = s_of(e, "note")
        ),
        "vault" => i18n::t!("cli.log.vault", note = s_of(e, "note")),
        "cli" => i18n::t!(
            "cli.log.cli",
            note = s_of(e, "note"),
            initiator = s_of(e, "initiator")
        ),
        "settings" => i18n::t!("cli.log.settings", note = s_of(e, "note")),
        "window" => i18n::t!("cli.log.window", note = s_of(e, "note")),
        "daemon" => i18n::t!("cli.log.daemon", note = s_of(e, "note")),
        "" => i18n::t!("cli.log.event"),
        other => other.to_string(),
    };
    let placeholders: Vec<&str> = e
        .get("placeholders")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut line = format!("{when}  {who}  {what}");
    if !placeholders.is_empty() {
        line.push_str(&format!("  [{}]", placeholders.join(", ")));
    } else if let Some(item) = e
        .get("destination_item")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        // an address admitted by an item, no value of it used
        line.push_str(&format!("  [{item}]"));
    }
    if !decision.is_empty() && tool != "approval" {
        line.push_str(&format!(
            "  {}",
            i18n::t!("cli.log.decision", decision = decision)
        ));
    }
    if !status.is_empty() {
        line.push_str(&format!("  {status}"));
    }
    let err = s_of(e, "error");
    if let Some(why) = refusal_text(e) {
        line.push_str(&format!("  ({why})"));
    } else if !err.is_empty() {
        line.push_str(&format!("  ({err})"));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_keeps_lines_within_the_width_even_for_a_long_word() {
        for w in [20, 25, 40, 80] {
            let long = "x".repeat(130);
            let text = format!(
                "Request to {long} from an agent with a very long description of the action"
            );
            for l in wrap(&text, w, "  ") {
                assert!(l.chars().count() <= w, "{w}: {l:?}");
            }
        }
    }

    #[test]
    fn an_event_that_names_an_item_only_for_its_address_shows_the_item() {
        let e = serde_json::json!({"t": "2026-12-19T18:10:00Z", "tool": "http_request", "client": "agent",
            "host": "metabase.corp.example", "destination_item": "Metabase (prod)", "status": "ok"});
        assert!(
            event_line(&e).contains("[Metabase (prod)]"),
            "{}",
            event_line(&e)
        );
        let used = serde_json::json!({"t": "2026-12-19T18:10:00Z", "tool": "http_request", "client": "agent",
            "placeholders": ["Metabase (prod):password"], "destination_item": "Other", "status": "ok"});
        assert!(!event_line(&used).contains("Other"));
    }

    #[test]
    fn a_refused_lookup_is_told_in_words() {
        let e = serde_json::json!({"t": "2026-12-19T18:10:00Z", "tool": "exec", "client": "agent",
            "status": "error", "error": "secret item_not_found", "code": "item_not_found",
            "ref": "ivolynkin sudo (Hetzner\u{2026}:password", "options": ["ivolynkin sudo (Hetzner/corp servers)"],
            "hint": "Closest items: ..."});
        let l = event_line(&e);
        assert!(
            l.contains("item not found: \u{201C}ivolynkin sudo (Hetzner\u{2026}\u{201D}; closest: ivolynkin sudo (Hetzner/corp servers)"),
            "{l}"
        );
        assert!(!l.contains("secret item_not_found"), "{l}");
        let f = serde_json::json!({"t": "2026-12-19T18:10:00Z", "tool": "exec", "client": "agent",
            "code": "field_not_found", "ref": "Git:tokn", "options": ["username", "password"]});
        assert!(
            event_line(&f).contains(
                "no field \u{201C}tokn\u{201D} in \u{201C}Git\u{201D}; it has: username, password"
            ),
            "{}",
            event_line(&f)
        );
        let h = serde_json::json!({"t": "2026-12-19T18:10:00Z", "tool": "http_request", "client": "agent",
            "code": "host_not_allowed", "ref": "Git", "options": ["https://git.example.test"]});
        assert!(
            event_line(&h).contains(
                "address not allowed for \u{201C}Git\u{201D}; it allows: https://git.example.test"
            ),
            "{}",
            event_line(&h)
        );
        // an entry without a code keeps the raw error; the search shows its query, not its results
        let old = serde_json::json!({"t": "2026-12-19T18:10:00Z", "tool": "exec", "error": "secret not_found"});
        assert!(event_line(&old).contains("(secret not_found)"));
        let q = serde_json::json!({"t": "2026-12-19T18:10:00Z", "tool": "find_items", "query": "tracker", "status": "ok", "note": "3 of 3"});
        assert!(
            event_line(&q).contains("search for items: \u{201C}tracker\u{201D}"),
            "{}",
            event_line(&q)
        );
    }

    #[test]
    fn the_ref_of_an_entry_splits_into_item_and_field() {
        let id = "1f6b009f-aaaa-4bbb-8ccc-000000000001";
        assert_eq!(split_ref("Git:token"), ("Git", "token"));
        assert_eq!(split_ref("Git"), ("Git", ""));
        assert_eq!(split_ref("Git:field:API key"), ("Git", "field:API key"));
        assert_eq!(
            split_ref(&format!("id:{id}:totp")),
            (format!("id:{id}").as_str(), "totp")
        );
        assert_eq!(split_ref("id:token"), ("id", "token"));
    }

    #[test]
    fn wrap_drops_control_characters() {
        let t = wrap("a\x1b[31mred\x07\nb", 40, "").join("|");
        assert!(!t.contains('\x1b') && !t.contains('\x07'), "{t:?}");
    }

    #[test]
    fn dates_and_periods_are_in_words() {
        assert_eq!(
            human_time("2026-12-19T18:10:00Z"),
            "19 December 2026, 18:10 (UTC)"
        );
        assert_eq!(human_span(Duration::from_secs(90_000)), "1 day 1 hour");
        assert_eq!(human_span(Duration::from_secs(180_000)), "2 days 2 hours");
        assert_eq!(human_span(Duration::from_secs(150)), "2 min");
        assert_eq!(human_span(Duration::from_secs(40)), "40 s");
        assert_eq!(retention_label(0), "until the broker restarts");
        assert_eq!(retention_label(1), "1 day");
        assert_eq!(retention_label(3), "3 days");
        assert_eq!(clock_mmss(295), "4:55");
    }

    #[test]
    fn periods_follow_the_plural_rules_of_each_language() {
        let ru = |n: u32| i18n::tl!(i18n::Lang::Ru, "cli.retention.days", count = n);
        assert_eq!(ru(1), "1 день");
        assert_eq!(ru(3), "3 дня");
        assert_eq!(ru(7), "7 дней");
        assert_eq!(ru(11), "11 дней");
        assert_eq!(ru(14), "14 дней");
        assert_eq!(ru(21), "21 день");
        assert_eq!(ru(22), "22 дня");
        let en = |n: u32| i18n::tl!(i18n::Lang::En, "cli.retention.days", count = n);
        assert_eq!(en(1), "1 day");
        assert_eq!(en(2), "2 days");
        assert_eq!(en(11), "11 days");
        assert_eq!(
            i18n::tl!(i18n::Lang::Ru, "cli.log.command", count = 21),
            "команда (21 знак)"
        );
        assert_eq!(
            i18n::tl!(i18n::Lang::Ru, "cli.log.command", count = 5),
            "команда (5 знаков)"
        );
        assert_eq!(
            i18n::tl!(
                i18n::Lang::Ru,
                "cli.time.dateTime",
                day = 5,
                month = "марта",
                year = 2026,
                time = "09:05"
            ),
            "5 марта 2026, 09:05 (UTC)"
        );
    }

    #[test]
    fn answer_keys_follow_the_language_and_english_letters_always_work() {
        // the library language is English in tests
        assert_eq!(parse_answer(" O "), Some(Answer::Once));
        assert_eq!(parse_answer("a"), Some(Answer::Always));
        assert_eq!(parse_answer("D"), Some(Answer::Deny));
        assert_eq!(parse_answer("skip"), Some(Answer::Skip));
        assert_eq!(parse_answer(""), None);
        assert_eq!(parse_answer("yes"), None);
        assert_eq!(Answer::Once.key(), "o");
        // the Russian dictionary has its own single letters
        let ru: Vec<String> = ["Once", "Always", "Deny", "Skip"]
            .iter()
            .map(|n| i18n::translate(i18n::Lang::Ru, &format!("cli.approve.key{n}"), &[]))
            .collect();
        assert_eq!(ru, ["о", "в", "з", "п"]);
        let p = serde_json::json!({"always_allowed": true});
        assert_eq!(
            answers_line(&p, Style::new(false), 80),
            "Reply: [o] Allow once  [a] Always allow  [d] Deny  [s] Skip > "
        );
        let narrow = answers_line(&p, Style::new(false), 30);
        assert!(narrow.lines().all(|l| l.chars().count() <= 30), "{narrow}");
        let never = serde_json::json!({});
        assert!(!answers_line(&never, Style::new(false), 80).contains("Always"));
    }

    #[test]
    fn periods_on_the_command_line() {
        let now = UNIX_EPOCH + Duration::from_secs(1_000_000);
        assert_eq!(
            parse_since("1h", now).unwrap(),
            now - Duration::from_secs(3600)
        );
        assert!(parse_since("1x", now).is_err());
        assert!(parse_since("", now).is_err());
    }

    /// The key of every answer in every language: four different keys, and a key that is also a fallback word
    /// (the English letters) means the same answer there. Otherwise a letter typed from habit could grant more
    /// than it did in English ("s" is skip in English and must not become "always allow" in another language).
    #[test]
    fn answer_keys_are_distinct_and_never_shadow_a_fallback_word_with_another_meaning() {
        for lang in i18n::Lang::ALL {
            let mut seen = std::collections::BTreeSet::new();
            for a in Answer::ALL {
                let key = i18n::translate(lang, &format!("cli.approve.key{}", a.suffix()), &[])
                    .trim()
                    .to_lowercase();
                assert_eq!(key.chars().count(), 1, "{}: key of {a:?}", lang.id());
                assert!(seen.insert(key.clone()), "{}: key {key} twice", lang.id());
                if let Some(fallback) = fallback_answer(&key) {
                    assert_eq!(
                        fallback,
                        a,
                        "{}: the key {key} of {a:?} is a fallback word for {fallback:?}",
                        lang.id()
                    );
                }
            }
        }
    }
}
