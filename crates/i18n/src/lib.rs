//! Texts of the terminal, the daemon, the installer and the agent-facing errors in ten languages.
//!
//! The dictionaries are JSON files in `locales/<language>/<namespace>.json`, compiled into the executable
//! (`include_str!`): there are no files to install. English is the source and the fallback. A value is a string
//! with `{name}` placeholders or a plural object (`one`, `few`, `many`, `other`; `other` is required) that is chosen
//! by the argument `count`. The window has its own dictionaries (`ui/src/i18n`) with the same languages.
//!
//! The language is process-wide: [`set_language`] once at start (from `--lang`, the setting `language`, the
//! environment or the operating system, see [`resolve`]) and [`t!`] everywhere. Library code never detects the
//! language by itself, so a unit test of a library function always gets English.

mod dict;
mod lang;
mod oslang;

use std::sync::atomic::{AtomicU8, Ordering};

pub use dict::{Msg, dictionary, placeholders, plural_categories};
pub use lang::{AUTO, Lang, is_valid_setting, match_tag, match_tags, parse_accept_language};

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The language of [`t!`].
#[must_use]
pub fn language() -> Lang {
    Lang::ALL
        .get(usize::from(CURRENT.load(Ordering::Relaxed)))
        .copied()
        .unwrap_or(Lang::En)
}

/// Sets the language of [`t!`] for the whole process.
pub fn set_language(lang: Lang) {
    let idx = Lang::ALL.iter().position(|l| *l == lang).unwrap_or(0);
    CURRENT.store(u8::try_from(idx).unwrap_or(0), Ordering::Relaxed);
}

/// The language the operating system asks for: `VW_MCP_BROKER_LANG`, then `LC_ALL`, `LC_MESSAGES`, `LANGUAGE`
/// and `LANG` (Linux, macOS), the user interface language (Windows). English when nothing is recognised.
#[must_use]
pub fn detect() -> Lang {
    oslang::detect()
}

/// The language for a setting value: `auto` or empty is [`detect`], a language id (`de`, `pt-BR`, also `pt_BR`,
/// `de-AT`) is that language, anything else is [`detect`].
#[must_use]
pub fn resolve(setting: &str) -> Lang {
    let s = setting.trim();
    if s.is_empty() || s.eq_ignore_ascii_case(AUTO) {
        return detect();
    }
    match_tag(s).unwrap_or_else(detect)
}

/// The text of a key in a language. Missing in the language: English; missing in English: the key itself.
/// Arguments replace `{name}`; a plural message takes its form from the argument `count`.
#[must_use]
pub fn translate(lang: Lang, key: &str, args: &[(&str, String)]) -> String {
    let msg = dict::dictionary(lang)
        .get(key)
        .or_else(|| dict::dictionary(Lang::En).get(key));
    let Some(msg) = msg else {
        return key.to_string();
    };
    let template = match msg {
        Msg::Text(s) => s.as_str(),
        Msg::Plural(forms) => {
            let count = args
                .iter()
                .find(|(n, _)| *n == "count")
                .and_then(|(_, v)| v.parse::<u64>().ok())
                .unwrap_or(0);
            let cat = dict::plural_category(lang, count);
            forms
                .get(cat)
                .or_else(|| forms.get("other"))
                .map_or("", String::as_str)
        }
    };
    interpolate(template, args)
}

fn interpolate(template: &str, args: &[(&str, String)]) -> String {
    if args.is_empty() || !template.contains('{') {
        return template.to_string();
    }
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let name_len = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        let closes = after[name_len..].starts_with('}');
        let name = &after[..name_len];
        match args.iter().find(|(n, _)| *n == name) {
            Some((_, v)) if closes && name_len > 0 => {
                out.push_str(v);
                rest = &after[name_len + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `t!("cli.unlock.title")`, `t!("daemon.wait", seconds = 5)`: the text in the language of [`language`].
/// A plural message needs the argument `count`.
#[macro_export]
macro_rules! t {
    ($key:expr $(, $name:ident = $val:expr)* $(,)?) => {
        $crate::translate($crate::language(), $key, &[$((stringify!($name), ($val).to_string())),*])
    };
}

/// Like [`t!`] in an explicit language: `tl!(lang, "key", name = value)`.
#[macro_export]
macro_rules! tl {
    ($lang:expr, $key:expr $(, $name:ident = $val:expr)* $(,)?) => {
        $crate::translate($lang, $key, &[$((stringify!($name), ($val).to_string())),*])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolation_keeps_foreign_braces() {
        let args = [("name", "x".to_string())];
        assert_eq!(interpolate("a {name} b", &args), "a x b");
        assert_eq!(interpolate("{{vw:item}} {name}", &args), "{{vw:item}} x");
        assert_eq!(interpolate("{other} {", &args), "{other} {");
        assert_eq!(interpolate("{name", &args), "{name");
        assert_eq!(interpolate("{}", &args), "{}");
    }

    #[test]
    fn missing_key_is_the_key() {
        assert_eq!(translate(Lang::De, "no.such.key", &[]), "no.such.key");
    }
}
