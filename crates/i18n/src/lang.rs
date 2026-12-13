//! The set of languages and the matching of language tags.

/// The setting value "follow the system".
pub const AUTO: &str = "auto";

/// The interface languages; the same set as the window and Agent Hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    /// English: the source and the fallback.
    En,
    /// Russian.
    Ru,
    /// Simplified Chinese.
    ZhCn,
    /// Spanish.
    Es,
    /// Brazilian Portuguese.
    PtBr,
    /// German.
    De,
    /// French.
    Fr,
    /// Japanese.
    Ja,
    /// Korean.
    Ko,
    /// Thai.
    Th,
}

impl Lang {
    /// Every language, English first; the order of the language list in the window.
    pub const ALL: [Lang; 10] = [
        Lang::En,
        Lang::Ru,
        Lang::ZhCn,
        Lang::Es,
        Lang::PtBr,
        Lang::De,
        Lang::Fr,
        Lang::Ja,
        Lang::Ko,
        Lang::Th,
    ];

    /// The identifier: the directory of the dictionary and the value of the setting `language`.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ru => "ru",
            Lang::ZhCn => "zh-CN",
            Lang::Es => "es",
            Lang::PtBr => "pt-BR",
            Lang::De => "de",
            Lang::Fr => "fr",
            Lang::Ja => "ja",
            Lang::Ko => "ko",
            Lang::Th => "th",
        }
    }

    /// The name of the language in that language.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ru => "Русский",
            Lang::ZhCn => "简体中文",
            Lang::Es => "Español",
            Lang::PtBr => "Português (Brasil)",
            Lang::De => "Deutsch",
            Lang::Fr => "Français",
            Lang::Ja => "日本語",
            Lang::Ko => "한국어",
            Lang::Th => "ไทย",
        }
    }

    /// The language with this identifier (exactly, ignoring case).
    #[must_use]
    pub fn from_id(id: &str) -> Option<Lang> {
        Lang::ALL
            .into_iter()
            .find(|l| l.id().eq_ignore_ascii_case(id))
    }
}

/// A setting value is valid when it is `auto` or the identifier of a language.
#[must_use]
pub fn is_valid_setting(value: &str) -> bool {
    value == AUTO || Lang::ALL.iter().any(|l| l.id() == value)
}

/// The language of a tag: the exact identifier (`pt-BR`, `pt_br`), then the base subtag (`de-AT` is `de`,
/// `pt-PT` is `pt-BR`, `zh-TW` is `zh-CN`). Encoding suffixes (`de_DE.UTF-8`) and modifiers (`@euro`) are dropped.
#[must_use]
pub fn match_tag(tag: &str) -> Option<Lang> {
    let tag = tag.trim();
    let tag = tag.split(['.', '@']).next().unwrap_or("");
    let tag = tag.replace('_', "-");
    if tag.is_empty() {
        return None;
    }
    if let Some(l) = Lang::from_id(&tag) {
        return Some(l);
    }
    match tag
        .split('-')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "en" => Some(Lang::En),
        "ru" => Some(Lang::Ru),
        "zh" => Some(Lang::ZhCn),
        "es" => Some(Lang::Es),
        "pt" => Some(Lang::PtBr),
        "de" => Some(Lang::De),
        "fr" => Some(Lang::Fr),
        "ja" => Some(Lang::Ja),
        "ko" => Some(Lang::Ko),
        "th" => Some(Lang::Th),
        _ => None,
    }
}

/// The first supported language of a preference list, English when none is supported.
#[must_use]
pub fn match_tags<'a>(tags: impl IntoIterator<Item = &'a str>) -> Lang {
    tags.into_iter().find_map(match_tag).unwrap_or(Lang::En)
}

/// `Accept-Language: de-DE,de;q=0.9,en;q=0.8` becomes the tags by descending quality; `q=0` and `*` are dropped.
#[must_use]
pub fn parse_accept_language(header: &str) -> Vec<String> {
    let mut items: Vec<(String, f32, usize)> = header
        .split(',')
        .enumerate()
        .filter_map(|(i, part)| {
            let mut it = part.trim().split(';');
            let tag = it.next()?.trim();
            if tag.is_empty() || tag == "*" {
                return None;
            }
            let q = it
                .find_map(|a| {
                    a.trim()
                        .strip_prefix("q=")
                        .and_then(|v| v.trim().parse::<f32>().ok())
                })
                .unwrap_or(1.0);
            (q > 0.0).then(|| (tag.to_string(), q, i))
        })
        .collect();
    items.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.2.cmp(&b.2)));
    items.into_iter().map(|(t, _, _)| t).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_match_exactly_then_by_base() {
        assert_eq!(match_tag("de-DE"), Some(Lang::De));
        assert_eq!(match_tag("pt-PT"), Some(Lang::PtBr));
        assert_eq!(match_tag("pt_br"), Some(Lang::PtBr));
        assert_eq!(match_tag("zh-HK"), Some(Lang::ZhCn));
        assert_eq!(match_tag("de_DE.UTF-8"), Some(Lang::De));
        assert_eq!(match_tag("sr_RS@latin"), None);
        assert_eq!(match_tag("C"), None);
        assert_eq!(match_tag("POSIX"), None);
        assert_eq!(match_tag(""), None);
        assert_eq!(match_tags(["pl", "ja-JP"]), Lang::Ja);
        assert_eq!(match_tags(["pl"]), Lang::En);
    }

    #[test]
    fn accept_language_is_ordered_by_quality() {
        assert_eq!(
            parse_accept_language("en;q=0.5, fr-CH, fr;q=0.9, *;q=0.1, de;q=0"),
            ["fr-CH", "fr", "en"]
        );
        assert!(parse_accept_language("").is_empty());
    }

    #[test]
    fn settings_are_validated() {
        assert!(is_valid_setting("auto"));
        assert!(is_valid_setting("zh-CN"));
        assert!(!is_valid_setting("zh"));
        assert!(!is_valid_setting("xx"));
    }
}
