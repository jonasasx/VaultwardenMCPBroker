//! The embedded dictionaries.

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use crate::Lang;

/// A message: a string, or the forms of a plural (`other` is required).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    /// One form.
    Text(String),
    /// Forms by plural category.
    Plural(BTreeMap<String, String>),
}

macro_rules! files {
    ($($lang:literal),*) => {
        const FILES: &[(&str, &[(&str, &str)])] = &[$(
            ($lang, &[
                ("broker", include_str!(concat!("../locales/", $lang, "/broker.json"))),
                ("cli", include_str!(concat!("../locales/", $lang, "/cli.json"))),
                ("daemon", include_str!(concat!("../locales/", $lang, "/daemon.json"))),
                ("engine", include_str!(concat!("../locales/", $lang, "/engine.json"))),
                ("installer", include_str!(concat!("../locales/", $lang, "/installer.json"))),
            ]),
        )*];
    };
}

files!(
    "en", "ru", "zh-CN", "es", "pt-BR", "de", "fr", "ja", "ko", "th"
);

static DICTS: [OnceLock<HashMap<String, Msg>>; 10] = [const { OnceLock::new() }; 10];

fn parse(lang: Lang, namespace: &str, text: &str, into: &mut HashMap<String, Msg>) {
    let id = lang.id();
    let value: serde_json::Value = serde_json::from_str(text)
        .unwrap_or_else(|e| panic!("locales/{id}/{namespace}.json is not valid JSON: {e}"));
    let serde_json::Value::Object(map) = value else {
        panic!("locales/{id}/{namespace}.json is not an object");
    };
    for (key, v) in map {
        let msg = match v {
            serde_json::Value::String(s) => Msg::Text(s),
            serde_json::Value::Object(forms) => Msg::Plural(
                forms
                    .into_iter()
                    .map(|(cat, f)| {
                        let f = f.as_str().unwrap_or_else(|| {
                            panic!("locales/{id}/{namespace}.json: {key}.{cat} is not a string")
                        });
                        (cat, f.to_string())
                    })
                    .collect(),
            ),
            _ => panic!(
                "locales/{id}/{namespace}.json: {key} is neither a string nor a plural object"
            ),
        };
        assert!(
            into.insert(key.clone(), msg).is_none(),
            "locales/{id}: the key {key} is in two namespaces"
        );
    }
}

/// The dictionary of a language: every key of every namespace.
#[must_use]
pub fn dictionary(lang: Lang) -> &'static HashMap<String, Msg> {
    let idx = Lang::ALL.iter().position(|l| *l == lang).unwrap_or(0);
    DICTS[idx].get_or_init(|| {
        let mut map = HashMap::new();
        let files = FILES
            .iter()
            .find(|(id, _)| *id == lang.id())
            .map_or(&[][..], |(_, f)| *f);
        for (ns, text) in files {
            parse(lang, ns, text, &mut map);
        }
        map
    })
}

/// The plural category of a whole number in a language (the CLDR cardinal rules of these ten languages).
#[must_use]
pub(crate) fn plural_category(lang: Lang, n: u64) -> &'static str {
    match lang {
        Lang::En | Lang::De | Lang::Es => {
            if n == 1 {
                "one"
            } else {
                "other"
            }
        }
        Lang::Fr | Lang::PtBr => {
            if n <= 1 {
                "one"
            } else {
                "other"
            }
        }
        Lang::Ru => {
            let (m10, m100) = (n % 10, n % 100);
            if m10 == 1 && m100 != 11 {
                "one"
            } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                "few"
            } else {
                "many"
            }
        }
        Lang::ZhCn | Lang::Ja | Lang::Ko | Lang::Th => "other",
    }
}

/// The plural categories a language needs in every plural message (the dictionary tests check them).
#[must_use]
pub fn plural_categories(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::En | Lang::De | Lang::Es | Lang::Fr | Lang::PtBr => &["one", "other"],
        Lang::Ru => &["one", "few", "many", "other"],
        Lang::ZhCn | Lang::Ja | Lang::Ko | Lang::Th => &["other"],
    }
}

/// The names of the `{placeholders}` of a message, all forms together, sorted.
#[must_use]
pub fn placeholders(msg: &Msg) -> Vec<String> {
    let forms: Vec<&String> = match msg {
        Msg::Text(s) => vec![s],
        Msg::Plural(m) => m.values().collect(),
    };
    let mut names = std::collections::BTreeSet::new();
    for f in forms {
        let mut rest = f.as_str();
        while let Some(open) = rest.find('{') {
            let after = &rest[open + 1..];
            let len = after
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(after.len());
            if len > 0 && after[len..].starts_with('}') {
                names.insert(after[..len].to_string());
            }
            rest = after;
        }
    }
    names.into_iter().collect()
}
