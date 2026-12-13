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

const MONTHS: [&str; 12] = [
    "января",
    "февраля",
    "марта",
    "апреля",
    "мая",
    "июня",
    "июля",
    "августа",
    "сентября",
    "октября",
    "ноября",
    "декабря",
];

/// "19 декабря 2026, 18:10 (UTC)" from an RFC 3339 time; the text unchanged when it is not one.
#[must_use]
pub fn human_time(rfc3339: &str) -> String {
    let Some(t) = daemon::clock::parse_rfc3339(rfc3339) else {
        return rfc3339.to_string();
    };
    let (y, m, d) = daemon::clock::ymd(t);
    let secs = t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let (h, min) = ((secs / 3600) % 24, (secs / 60) % 60);
    let month = usize::try_from(m)
        .ok()
        .and_then(|m| MONTHS.get(m.wrapping_sub(1)))
        .copied()
        .unwrap_or("");
    format!("{d:02} {month} {y}, {h:02}:{min:02} (UTC)")
}

/// "2 дн. 3 ч", "15 мин", "40 с".
#[must_use]
pub fn human_span(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 86_400 {
        let (days, hours) = (s / 86_400, (s % 86_400) / 3600);
        if hours == 0 {
            format!("{days} дн.")
        } else {
            format!("{days} дн. {hours} ч")
        }
    } else if s >= 3600 {
        let (h, m) = (s / 3600, (s % 3600) / 60);
        if m == 0 {
            format!("{h} ч")
        } else {
            format!("{h} ч {m} мин")
        }
    } else if s >= 60 {
        format!("{} мин", s / 60)
    } else {
        format!("{s} с")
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
    let bad = || "Время: период вида 30m, 1h, 2d или дата 2026-12-12T10:00:00Z".to_string();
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
    let n: u64 = s[..s.len() - 1].parse().map_err(|_| bad())?;
    now.checked_sub(Duration::from_secs(n.saturating_mul(mult)))
        .ok_or_else(bad)
}

/// How the retention reads in a list of choices.
#[must_use]
pub fn retention_label(days: u32) -> String {
    match days {
        0 => "до перезапуска брокера".to_string(),
        1 => "1 день".to_string(),
        d if (2..=4).contains(&(d % 10)) && !(12..=14).contains(&(d % 100)) => format!("{d} дня"),
        d => format!("{d} дней"),
    }
}

fn s_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// The word for the action of a request.
#[must_use]
pub fn action_label(action: &str) -> &'static str {
    match action {
        "http_request" => "запрос по сети (HTTP)",
        "exec" => "запуск команды",
        "write_file" => "запись файла",
        "mcp_tool" => "вызов инструмента браузера агента",
        _ => "действие",
    }
}

/// The card of a request of an agent: who, what, where, what exactly; the warnings in bold. Ends with the line
/// of the answers.
#[must_use]
pub fn card(p: &Value, width: usize, st: Style) -> String {
    let mut s = String::new();
    let rule = "─".repeat(width.min(60));
    s.push_str(&format!("{}\n", st.dim(&rule)));
    s.push_str(&styled(
        "Агент просит доступ к паролю",
        width,
        |l| st.bold(l),
    ));
    let client = s_of(p, "client");
    let agent = p.get("agent").and_then(Value::as_str);
    let who = if client.is_empty() {
        agent.unwrap_or("неизвестный агент").to_string()
    } else {
        client.to_string()
    };
    s.push_str(&field("Агент", &who, width));
    match agent {
        None => s.push_str(&styled(
            "Агент назвался сам: по запущенным процессам брокер не смог проверить, кто это",
            width,
            |l| st.warn(l),
        )),
        Some(a) if !client.is_empty() && !client.eq_ignore_ascii_case(a) => {
            s.push_str(&styled(
                &format!("Назвался «{client}», а по процессам найден «{a}»"),
                width,
                |l| st.warn(l),
            ));
        }
        Some(_) => {}
    }
    s.push_str(&field("Запись", s_of(p, "item"), width));
    let fields: Vec<&str> = p
        .get("fields")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if !fields.is_empty() {
        s.push_str(&field("Что берётся", &fields.join(", "), width));
    }
    s.push_str(&field("Действие", action_label(s_of(p, "action")), width));
    let host = s_of(p, "host");
    if !host.is_empty() {
        s.push_str(&field("Адрес", host, width));
    }
    let (method, path) = (s_of(p, "method"), s_of(p, "path"));
    if !method.is_empty() || !path.is_empty() {
        s.push_str(&field("Запрос", format!("{method} {path}").trim(), width));
    }
    for (label, key) in [
        ("Команда", "command_preview"),
        ("Файл", "file_path"),
        ("Начало содержимого", "template_preview"),
    ] {
        let v = s_of(p, key);
        if !v.is_empty() {
            s.push_str(&field(label, v, width));
        }
    }
    let mismatch = p.get("host_mismatch").and_then(Value::as_bool) == Some(true);
    let record_hosts: Vec<&str> = p
        .get("record_hosts")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if mismatch {
        s.push_str(&styled(
            "Адрес запроса не совпадает с адресом записи",
            width,
            |l| st.alarm(l),
        ));
    }
    if !record_hosts.is_empty() {
        s.push_str(&field("В записи указан", &record_hosts.join(", "), width));
    }
    let left = p.get("seconds_left").and_then(Value::as_u64).unwrap_or(0);
    let total = p.get("total_seconds").and_then(Value::as_u64).unwrap_or(0);
    let timer = format!("Осталось {} из {}", clock_mmss(left), clock_mmss(total));
    if left <= 30 {
        s.push_str(&styled(&timer, width, |l| st.alarm(l)));
    } else {
        s.push_str(&para(&timer, width));
    }
    s.push_str(&field("Номер запроса", s_of(p, "id"), width));
    s
}

/// Whether the answer «всегда» may be offered for this request.
#[must_use]
pub fn always_offered(p: &Value) -> bool {
    p.get("always_allowed").and_then(Value::as_bool) == Some(true)
        && p.get("host_mismatch").and_then(Value::as_bool) != Some(true)
}

/// The line of the answers under a card, filled to the width of the terminal word by word (the letters of the
/// answers in bold); it ends with a colon and a space, where the person types.
#[must_use]
pub fn answers_line(p: &Value, st: Style, width: usize) -> String {
    let width = width.max(20);
    // (text as shown, its length on the screen)
    let mut words: Vec<(String, usize)> = vec![("Разрешить:".into(), 10)];
    let opt = |head: &str, letter: &str, tail: &str, sep: &str| {
        (
            format!("[{}]{tail}{sep}", st.bold(letter)),
            head.chars().count()
                + letter.chars().count()
                + 2
                + tail.chars().count()
                + sep.chars().count(),
        )
    };
    words.push(opt("", "о", "дин", ""));
    words.push(("раз,".into(), 4));
    if always_offered(p) {
        words.push(opt("", "в", "сегда,", ""));
    }
    words.push(opt("", "з", "апретить,", ""));
    words.push(opt("", "п", "ропустить:", ""));
    let mut out = String::new();
    let mut col = 0usize;
    for (w, n) in words {
        if col > 0 && col + 1 + n > width {
            out.push('\n');
            col = 0;
        } else if col > 0 {
            out.push(' ');
            col += 1;
        }
        out.push_str(&w);
        col += n;
    }
    out.push(' ');
    out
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
        "exec" => format!(
            "команда ({} знаков)",
            e.get("command_len").and_then(Value::as_u64).unwrap_or(0)
        ),
        "write_file" => format!("файл {}", s_of(e, "at")),
        "approval" => format!("ответ на запрос: {} ({})", decision, s_of(e, "note")),
        "vault" => format!("хранилище: {}", s_of(e, "note")),
        "cli" => format!(
            "команда терминала: {} ({})",
            s_of(e, "note"),
            s_of(e, "initiator")
        ),
        "settings" => format!("настройки: {}", s_of(e, "note")),
        "window" => format!("окно: {}", s_of(e, "note")),
        "daemon" => format!("брокер: {}", s_of(e, "note")),
        "" => "событие".to_string(),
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
    }
    if !decision.is_empty() && tool != "approval" {
        line.push_str(&format!("  решение: {decision}"));
    }
    if !status.is_empty() {
        line.push_str(&format!("  {status}"));
    }
    let err = s_of(e, "error");
    if !err.is_empty() {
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
            let text = format!("Запрос к {long} от агента с очень длинным описанием действия");
            for l in wrap(&text, w, "  ") {
                assert!(l.chars().count() <= w, "{w}: {l:?}");
            }
        }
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
            "19 декабря 2026, 18:10 (UTC)"
        );
        assert_eq!(human_span(Duration::from_secs(90_000)), "1 дн. 1 ч");
        assert_eq!(human_span(Duration::from_secs(150)), "2 мин");
        assert_eq!(retention_label(3), "3 дня");
        assert_eq!(retention_label(7), "7 дней");
        assert_eq!(retention_label(14), "14 дней");
        assert_eq!(clock_mmss(295), "4:55");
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
}
