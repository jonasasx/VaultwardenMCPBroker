//! The dictionaries: every language has exactly the keys of English with the same placeholders and the plural
//! forms its language needs; every literal key used in the sources exists.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use i18n::{Lang, Msg, dictionary, placeholders, plural_categories};

fn keys(lang: Lang) -> BTreeSet<String> {
    dictionary(lang).keys().cloned().collect()
}

#[test]
fn english_is_not_empty() {
    assert!(
        dictionary(Lang::En).len() > 50,
        "the English dictionary is the source of every text"
    );
}

#[test]
fn every_language_has_the_keys_of_english() {
    let en = keys(Lang::En);
    for lang in Lang::ALL {
        let have = keys(lang);
        let missing: Vec<_> = en.difference(&have).collect();
        let extra: Vec<_> = have.difference(&en).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "{}: missing {missing:?}, extra {extra:?}",
            lang.id()
        );
    }
}

#[test]
fn placeholders_and_plural_forms_match_english() {
    let en = dictionary(Lang::En);
    for lang in Lang::ALL {
        for (key, msg) in dictionary(lang) {
            let Some(src) = en.get(key) else { continue };
            assert_eq!(
                placeholders(msg),
                placeholders(src),
                "{}: placeholders of {key}",
                lang.id()
            );
            if let Msg::Plural(forms) = msg {
                assert!(
                    forms.contains_key("other"),
                    "{}: {key} has no `other`",
                    lang.id()
                );
                for cat in plural_categories(lang) {
                    assert!(
                        forms.contains_key(*cat),
                        "{}: plural {key} has no form `{cat}`",
                        lang.id()
                    );
                }
            }
            // a plural message is plural in every language, a text is text everywhere
            assert_eq!(
                matches!(msg, Msg::Plural(_)),
                matches!(src, Msg::Plural(_)),
                "{}: {key} differs from English in being plural",
                lang.id()
            );
        }
    }
}

#[test]
fn no_translation_is_empty_or_left_in_russian_in_english() {
    for lang in Lang::ALL {
        for (key, msg) in dictionary(lang) {
            let forms: Vec<&String> = match msg {
                Msg::Text(s) => vec![s],
                Msg::Plural(m) => m.values().collect(),
            };
            for f in forms {
                assert!(!f.trim().is_empty(), "{}: {key} is empty", lang.id());
                if lang == Lang::En {
                    assert!(
                        !f.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)),
                        "en: {key} contains Cyrillic: {f}"
                    );
                }
            }
        }
    }
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// The literal first argument of `t!(` and the second of `tl!(` in a source text.
fn used_keys(src: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (pat, skip_first) in [("t!(", false), ("tl!(", true)] {
        let mut from = 0;
        while let Some(i) = src[from..].find(pat) {
            let start = from + i;
            from = start + pat.len();
            let before = src[..start].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let mut rest = &src[from..];
            if skip_first {
                let Some(c) = rest.find(',') else { continue };
                rest = &rest[c + 1..];
            }
            let rest = rest.trim_start();
            if let Some(lit) = rest.strip_prefix('"')
                && let Some(end) = lit.find('"')
            {
                found.push(lit[..end].to_string());
            }
        }
    }
    found
}

#[test]
fn every_literal_key_used_in_the_sources_exists() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    rust_files(&crates, &mut files);
    let en = dictionary(Lang::En);
    let mut missing = Vec::new();
    for f in files {
        let rel = f.strip_prefix(&crates).unwrap_or(&f);
        if rel.starts_with("i18n") || rel.components().any(|c| c.as_os_str() == "target") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        for key in used_keys(&text) {
            if !en.contains_key(&key) {
                missing.push(format!("{}: {key}", f.display()));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "keys missing in the English dictionary:\n{}",
        missing.join("\n")
    );
}

/// The tests assert English texts. `.cargo/config.toml` pins `VW_MCP_BROKER_LANG=en` for every cargo run, so
/// the language of the machine (the Russian Windows of the author, a CI runner) never changes a result. A value
/// already in the environment wins over the file; this test tells whoever runs the tests that way.
#[test]
fn a_cargo_run_detects_english_whatever_the_machine_speaks() {
    assert_eq!(
        std::env::var("VW_MCP_BROKER_LANG").as_deref(),
        Ok("en"),
        "run the tests through cargo (it reads .cargo/config.toml) and without VW_MCP_BROKER_LANG set to another language"
    );
    assert_eq!(i18n::detect(), Lang::En);
}

/// The instructions of the MCP server go into the context of every agent session: English stays within 800
/// characters, a translation within 1100 (German and French are about a quarter longer than English).
#[test]
fn the_mcp_instructions_stay_short_in_every_language() {
    for lang in Lang::ALL {
        let Some(Msg::Text(text)) = dictionary(lang).get("engine.mcp.instructions") else {
            panic!("{}: engine.mcp.instructions is missing", lang.id());
        };
        let limit = if lang == Lang::En { 800 } else { 1100 };
        let n = text.chars().count();
        assert!(n > 0 && n <= limit, "{}: {n} characters", lang.id());
    }
}
