//! Scrubbing of values in the encodings servers and agents produce (port of `scrub_test.go`).

use std::sync::Arc;

use engine::Scrubber;
use engine::encode::{
    base64, hex, html_escape, is_unreserved_component, is_unreserved_uri, json_escape_go,
    json_escape_serde, path_escape, pct_encode,
};
use engine::testkit::{T_PASSWORD, T_SPECIAL, T_TOKEN, encs};

fn scrubber(v: &str) -> Arc<Scrubber> {
    let s = Arc::new(Scrubber::new());
    s.add(v.as_bytes(), "rec:f0");
    s
}

fn chunks(s: &str, n: usize) -> Vec<String> {
    let r: Vec<char> = s.chars().collect();
    r.chunks(n).map(|c| c.iter().collect()).collect()
}

#[test]
fn five_values_in_many_forms() {
    for v in [
        T_TOKEN,
        T_PASSWORD,
        T_SPECIAL,
        "SPIKE-ru-пароль-777",
        "SPIKE/tok+en=ab&c<d>\"e'f\\g",
    ] {
        let s = scrubber(v);
        let mut forms: Vec<(String, String)> = encs(v)
            .into_iter()
            .map(|(k, e)| (k.to_string(), e))
            .collect();
        let r: Vec<char> = v.chars().collect();
        let half = r.len() / 2;
        forms.extend([
            ("lower".to_string(), v.to_lowercase()),
            (
                "pct-lower".to_string(),
                pct_encode(v, is_unreserved_component, false),
            ),
            (
                "plus".to_string(),
                pct_encode(v, is_unreserved_component, true).replace("%20", "+"),
            ),
            ("blocks".to_string(), chunks(v, 3).join("-")),
            (
                "halves".to_string(),
                format!(
                    "{} | {}",
                    r[..half].iter().collect::<String>(),
                    r[half..].iter().collect::<String>()
                ),
            ),
            (
                "lines".to_string(),
                v.chars().map(String::from).collect::<Vec<_>>().join("\n"),
            ),
            ("json-go".to_string(), json_escape_go(v)),
            ("json-serde".to_string(), json_escape_serde(v)),
            ("html".to_string(), html_escape(v)),
            ("uri".to_string(), pct_encode(v, is_unreserved_uri, true)),
            ("path".to_string(), path_escape(v)),
            ("hex-upper".to_string(), hex(v.as_bytes()).to_uppercase()),
            ("b64-pad".to_string(), base64(v.as_bytes(), false, true)),
            ("b64url-pad".to_string(), base64(v.as_bytes(), true, true)),
            ("b64-raw".to_string(), base64(v.as_bytes(), false, false)),
            (
                "js-literal".to_string(),
                v.replace('\\', "\\\\").replace('\'', "\\'"),
            ),
        ]);
        for (name, enc) in forms {
            if name == "lines" && v.contains('п') {
                continue; // byte-wise slicing of Cyrillic is not a meaningful encoding
            }
            let text = format!("before {enc} after");
            let out = s.scrub_string(&text);
            assert!(
                out.contains("[REDACTED:rec:f0]") && !out.contains(&enc),
                "{v:?} form {name} not scrubbed: {out:?}"
            );
        }
        // inside a word and twice
        let out = s.scrub_string(&format!("xx{v}yy / {v}"));
        assert_eq!(out.matches("[REDACTED:").count(), 2, "{v:?}: {out:?}");
        assert!(!out.contains(v), "{v:?}: {out:?}");
    }
}

#[test]
fn base64_embedded_after_unknown_bytes() {
    // a value in the middle of a base64 stream: the surrounding characters are not known
    let s = scrubber(T_TOKEN);
    for pad in 0..3 {
        let mut raw = vec![b'Q'; pad];
        raw.extend_from_slice(T_TOKEN.as_bytes());
        raw.extend_from_slice(b"tail");
        let enc = base64(&raw, false, true);
        let out = s.scrub_string(&enc);
        assert!(out.contains("[REDACTED:"), "pad {pad}: {out}");
    }
}

#[test]
fn utf8_values_are_scrubbed_in_unicode_case_forms() {
    let s = scrubber("Пароль-Секрет-123");
    assert!(s.scrub_string("ПАРОЛЬ-СЕКРЕТ-123").contains("[REDACTED"));
    assert!(s.scrub_string("пароль-секрет-123").contains("[REDACTED"));
}
