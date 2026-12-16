//! Placeholders `{{vw:record}}`, `{{vw:record:field}}`, `{{vw:record:field:name}}` and the id form
//! `{{vw:id:<uuid>}}`, `{{vw:id:<uuid>:field}}`.

use crate::json::{Json, visit_strings};
use crate::lookup::{id_item, is_uuid};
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
///
/// The id form: when the item is `id` and the field starts with a UUID (`{{vw:id:1f6b009f-...-...}}` or
/// `{{vw:id:<uuid>:field}}`), the reference is the item with that id: its `item` is `id:<uuid>` (lower case,
/// see [`crate::lookup::reference`]) and the rest is the field. `id:` followed by anything else is an item named
/// `id` as before. A name that holds `:` or `}` cannot be written by name; the id form is the way to name it.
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
    let mut item = s[item_start..i].trim().to_string();
    let mut field = DEFAULT_FIELD.to_string();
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
        let (first, rest) = f
            .split_once(':')
            .map_or((f, ""), |(a, b)| (a.trim(), b.trim()));
        if item.eq_ignore_ascii_case("id") && is_uuid(first) {
            item = id_item(first);
            if !rest.is_empty() {
                field = rest.to_string();
            }
        } else if !f.is_empty() {
            field = f.to_string();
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
    fn the_id_form() {
        let id = "1f6b009f-aaaa-4bbb-8ccc-000000000001";
        let up = id.to_uppercase();
        let one = |t: &str| {
            let p = parse_placeholders(t);
            assert_eq!(p.len(), 1, "{t}");
            (p[0].reference.item.clone(), p[0].reference.field.clone())
        };
        assert_eq!(
            one(&format!("{{{{vw:id:{id}}}}}")),
            (format!("id:{id}"), "password".into())
        );
        assert_eq!(
            one(&format!("{{{{vw:id:{id}:token}}}}")),
            (format!("id:{id}"), "token".into())
        );
        // the field keeps its own colons, like a name does
        assert_eq!(
            one(&format!("{{{{vw:id:{id}:field:API key}}}}")),
            (format!("id:{id}"), "field:API key".into())
        );
        // spaces, an upper-case id and `ID` are read alike; an empty field is the password
        assert_eq!(
            one(&format!("{{{{vw: ID : {up} : totp }}}}")),
            (format!("id:{id}"), "totp".into())
        );
        assert_eq!(
            one(&format!("{{{{vw:id:{id}:}}}}")),
            (format!("id:{id}"), "password".into())
        );
        // not a uuid after `id`: the item is named `id`, as before the id form existed
        assert_eq!(one("{{vw:id:token}}"), ("id".into(), "token".into()));
        assert_eq!(one("{{vw:id:1f6b009f}}"), ("id".into(), "1f6b009f".into()));
        // a bare uuid is an item name: the lookup decides (the name first, then the id)
        assert_eq!(
            one(&format!("{{{{vw:{id}}}}}")),
            (id.into(), "password".into())
        );
        assert_eq!(
            one(&format!("{{{{vw:{id}:notes}}}}")),
            (id.into(), "notes".into())
        );
        // two in a row, and the id form next to a name
        let p = parse_placeholders(&format!("{{{{vw:id:{id}}}}} {{{{vw:Git:token}}}}"));
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].reference.item, "Git");
    }

    #[test]
    fn a_name_with_a_colon_cannot_be_written_by_name() {
        // `Git: example` is the item `Git` with the field `example`: the id form is the way to name the other
        let p = parse_placeholders("{{vw:Git: example}}");
        assert_eq!(p[0].reference.item, "Git");
        assert_eq!(p[0].reference.field, "example");
        // a `}` ends the item: `{{vw:a}b}}` is the item `a}b`? no: it never parses as one placeholder with it
        let p = parse_placeholders("{{vw:a}b}}");
        assert!(p.is_empty(), "{p:?}");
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
