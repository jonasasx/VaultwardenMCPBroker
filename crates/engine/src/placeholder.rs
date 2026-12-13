//! Placeholders `{{vw:record}}`, `{{vw:record:field}}`, `{{vw:record:field:name}}`.

use crate::json::{Json, visit_strings};
use crate::types::{DEFAULT_FIELD, Ref};

const OPEN: &str = "{{vw:";

/// One placeholder found in a string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placeholder {
    /// Byte offset of `{{`.
    pub start: usize,
    /// Byte offset after `}}`.
    pub end: usize,
    /// The reference it names.
    pub reference: Ref,
}

/// Cheap check before parsing.
#[must_use]
pub fn has_placeholder(s: &str) -> bool {
    s.contains(OPEN)
}

/// Finds all placeholders, left to right. Grammar: `{{vw:` item (`[^:}]+`), optionally `:` field (`[^}]+`), `}}`.
/// Record and field are trimmed; an empty field means `password`.
#[must_use]
pub fn parse_placeholders(s: &str) -> Vec<Placeholder> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(rel) = s[from..].find(OPEN) {
        let start = from + rel;
        match match_at(s, start) {
            Some(p) => {
                from = p.end;
                out.push(p);
            }
            None => from = start + 1,
        }
    }
    out
}

fn match_at(s: &str, start: usize) -> Option<Placeholder> {
    let b = s.as_bytes();
    let item_start = start + OPEN.len();
    let mut i = item_start;
    while i < b.len() && b[i] != b':' && b[i] != b'}' {
        i += 1;
    }
    if i == item_start || i >= b.len() {
        return None;
    }
    let item = s[item_start..i].trim();
    let mut field = DEFAULT_FIELD;
    if b[i] == b':' {
        let f_start = i + 1;
        let mut j = f_start;
        while j < b.len() && b[j] != b'}' {
            j += 1;
        }
        if j == f_start || j >= b.len() {
            return None;
        }
        let f = s[f_start..j].trim();
        if !f.is_empty() {
            field = f;
        }
        i = j;
    }
    if b.get(i) == Some(&b'}') && b.get(i + 1) == Some(&b'}') {
        Some(Placeholder {
            start,
            end: i + 2,
            reference: Ref::new(item, field),
        })
    } else {
        None
    }
}

/// True if any string value in the tree has a placeholder.
#[must_use]
pub fn contains_placeholder(v: &Json) -> bool {
    let mut found = false;
    visit_strings(v, "", &mut |s, _| found = found || has_placeholder(s));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::map_strings;

    #[test]
    fn parse_forms() {
        let cases = [
            ("{{vw:sample-item}}", "sample-item", "password", 1),
            (
                "Bearer {{vw:sample-item:token}} x",
                "sample-item",
                "token",
                1,
            ),
            (
                "{{vw:sample-item:field:Мой ключ}}",
                "sample-item",
                "field:Мой ключ",
                1,
            ),
            (
                "{{vw:Google Workspace — Example (a@b.c):username}}",
                "Google Workspace — Example (a@b.c)",
                "username",
                1,
            ),
            ("нет", "", "", 0),
        ];
        for (input, item, field, n) in cases {
            let p = parse_placeholders(input);
            assert_eq!(p.len(), n, "{input}");
            if n == 1 {
                assert_eq!(
                    (p[0].reference.item.as_str(), p[0].reference.field.as_str()),
                    (item, field)
                );
            }
        }
        assert_eq!(
            parse_placeholders("{{vw:a}} и {{vw:b:c}} и {{vw:a}}").len(),
            3
        );
    }

    #[test]
    fn broken_forms_are_not_placeholders() {
        for s in [
            "{{vw:}}",
            "{{vw:a",
            "{{vw:a:}}",
            "{{vw::f}}",
            "{{vw:a}",
            "{{vw:a:b}",
        ] {
            assert!(parse_placeholders(s).is_empty(), "{s}");
        }
        // an unfinished one does not hide the next one
        assert_eq!(parse_placeholders("{{vw:a {{vw:b}}").len(), 1);
    }

    #[test]
    fn walk_strings_nested() {
        let mut v = Json::parse(
            br#"{"a":["x{{vw:i}}",{"b":"{{vw:i:f}}","n":5.0,"k{{vw:i}}":"v"}],"z":null}"#,
        )
        .unwrap();
        map_strings::<()>(&mut v, "json", &mut |s, _| Ok(s.replace("{{vw:i}}", "P"))).unwrap();
        let a = match v.get("a").unwrap() {
            Json::Arr(a) => a,
            _ => panic!(),
        };
        assert_eq!(a[0], Json::Str("xP".into()));
        let inner = &a[1];
        assert_eq!(inner.get("b"), Some(&Json::Str("{{vw:i:f}}".into())));
        assert_eq!(inner.get("n"), Some(&Json::Num("5.0".into())));
        assert!(inner.get("k{{vw:i}}").is_some(), "keys must not change");
    }

    #[test]
    fn path_in_errors() {
        let v = Json::parse(br#"{"a":[{"b":"x"}]}"#).unwrap();
        let mut paths = Vec::new();
        visit_strings(&v, "json", &mut |_, w| paths.push(w.to_string()));
        assert_eq!(paths, ["json.a[0].b"]);
    }
}
