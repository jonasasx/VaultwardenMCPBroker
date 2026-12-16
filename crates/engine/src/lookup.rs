//! Finding an item by the reference an agent wrote, and explaining a miss.
//!
//! An agent writes `{{vw:name}}`, `{{vw:name:field}}`, `{{vw:id:<uuid>}}` or a bare `{{vw:<uuid>}}`. Only the
//! metadata of the items takes part here: names, ids, folders, field names and the addresses of the URIs. A
//! value of an item never does, so the texts built from it can be shown to the agent.
//!
//! The rules (the tests of this module are their specification):
//!
//! - an exact name wins; two items with the exact name are ambiguous;
//! - with no exact match, a name that equals one item after case folding, Unicode whitespace normalisation,
//!   dash normalisation and trimming is that item; two such items are ambiguous (the candidates are listed);
//! - an id (`id:<uuid>`, or a bare uuid that is not the exact name of an item) is a lookup by id;
//! - a name that is not found never selects an item by similarity: the closest names (at most three) and the id
//!   form go into the hint, and the agent decides.

use serde::{Deserialize, Serialize};

/// The longest list of candidates in an error.
pub const MAX_CANDIDATES: usize = 3;
/// The longest list of ambiguous items in an error.
pub const MAX_AMBIGUOUS: usize = 10;
/// Names are compared on this many characters (the fuzzy score is quadratic).
const FUZZY_CHARS: usize = 120;

/// What the lookup knows about an item. No value.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemMeta {
    /// Item id (UUID).
    pub id: String,
    /// Exact name.
    pub name: String,
    /// `login`, `note`, `card`, `identity`, `ssh_key` or `other`.
    #[serde(default)]
    pub kind: String,
    /// Folder name, if the item is in a folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Organization name, if the item belongs to one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org: Option<String>,
    /// Names that can follow the item in a placeholder (see [`vwclient`'s `ItemInfo::fields`]): the built-in
    /// fields that hold a value and the custom fields.
    #[serde(default)]
    pub fields: Vec<String>,
    /// The URIs of the item.
    #[serde(default)]
    pub uris: Vec<String>,
}

/// An item named in an error: enough to write the placeholder, nothing else.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    /// Item id.
    pub id: String,
    /// Exact name.
    pub name: String,
    /// Folder name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Organization name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org: Option<String>,
}

impl From<&ItemMeta> for Candidate {
    fn from(m: &ItemMeta) -> Self {
        Candidate {
            id: m.id.clone(),
            // control characters in a name (a line break) would make a line of the hint
            name: m
                .name
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect(),
            folder: m.folder.clone(),
            org: m.org.clone(),
        }
    }
}

/// What a failed lookup can tell the agent. Names, ids, field names and address origins: never a value.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LookupDetail {
    /// `item_not_found`: the closest items. `item_ambiguous`: the items that share the name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<Candidate>,
    /// The item that was found (`field_*` and `host_not_allowed`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<Candidate>,
    /// `field_*`: the fields the item has (see [`ItemMeta::fields`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<String>,
    /// `host_not_allowed`: `scheme://host[:port]` of the URIs of the item.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
    /// `item_not_found`: the reference looks like a shortened or truncated id.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shortened_id: bool,
    /// `item_not_found`: the reference is an id (`id:<uuid>` or a bare uuid) that no item has.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unknown_id: bool,
}

impl LookupDetail {
    /// No information at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == LookupDetail::default()
    }
}

/// How the text of a placeholder names an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reference<'a> {
    /// `id:<uuid>`: the id form.
    Id(&'a str),
    /// A name (it may also be a bare uuid: [`resolve`] tries the name first).
    Name(&'a str),
}

/// The prefix of the id form in `Ref::item`.
pub const ID_PREFIX: &str = "id:";

/// Reads the item part of a placeholder: `id:<uuid>` is the id form, anything else a name.
#[must_use]
pub fn reference(item: &str) -> Reference<'_> {
    let t = item.trim();
    if let Some(rest) = t.strip_prefix(ID_PREFIX)
        && is_uuid(rest)
    {
        return Reference::Id(rest);
    }
    Reference::Name(t)
}

/// The `item` of a `Ref` for an id: lower case, the form [`reference`] reads back.
#[must_use]
pub fn id_item(uuid: &str) -> String {
    format!("{ID_PREFIX}{}", uuid.to_ascii_lowercase())
}

/// A canonical UUID: 8-4-4-4-12 hexadecimal digits.
#[must_use]
pub fn is_uuid(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 36 {
        return false;
    }
    b.iter().enumerate().all(|(i, c)| match i {
        8 | 13 | 18 | 23 => *c == b'-',
        _ => c.is_ascii_hexdigit(),
    })
}

/// The text of a placeholder that names this item by its name (`{{vw:name}}`), when a name can be written that
/// way: the grammar stops an item at `:` and at `}`, and trims it, so a name with such characters or with
/// white space at an edge has only the id form.
#[must_use]
pub fn name_placeholder(name: &str) -> Option<String> {
    let usable = !name.is_empty()
        && !name.contains([':', '}', '\n', '\r'])
        && name.trim() == name
        && !name.contains("{{vw:");
    usable.then(|| format!("{{{{vw:{name}}}}}"))
}

/// `{{vw:id:<uuid>}}`.
#[must_use]
pub fn id_placeholder(id: &str) -> String {
    format!("{{{{vw:{ID_PREFIX}{id}}}}}")
}

/// What an agent can type for a name that is not found because the vault holds a similar one: the form of a
/// name for the lenient comparison. Lower case, runs of Unicode white space as one space, every dash as a
/// hyphen, typographic quotes as plain ones, zero-width characters dropped, trimmed.
#[must_use]
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for c in s.chars() {
        if matches!(
            c,
            '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{2060}' | '\u{FEFF}'
        ) {
            continue;
        }
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        let c = match c {
            '\u{2010}'..='\u{2015}' | '\u{2212}' | '\u{FE58}' | '\u{FE63}' | '\u{FF0D}' => '-',
            '\u{2018}' | '\u{2019}' | '\u{201B}' | '\u{2032}' => '\'',
            '\u{201C}' | '\u{201D}' | '\u{201F}' | '\u{2033}' => '"',
            c => c,
        };
        out.extend(c.to_lowercase());
    }
    out
}

/// The reference minus a trailing ellipsis (`…`, `...`, `..`) that a shortened text leaves: `(core, had_ellipsis)`.
fn strip_ellipsis(s: &str) -> (&str, bool) {
    let t = s.trim();
    if let Some(c) = t.strip_suffix('\u{2026}') {
        return (c.trim_end(), true);
    }
    let dots = t.chars().rev().take_while(|c| *c == '.').count();
    if dots >= 2 {
        return (t[..t.len() - dots].trim_end(), true);
    }
    (t, false)
}

/// The leading hexadecimal digits and hyphens of a reference that look like the start of a UUID, lower case.
/// `None` when the text is not such a start.
fn id_prefix_of(reference: &str) -> Option<String> {
    let (core, ellipsis) = strip_ellipsis(reference);
    let core = core.strip_prefix(ID_PREFIX).unwrap_or(core).trim();
    if core.is_empty() || is_uuid(core) || core.len() > 35 {
        return None;
    }
    if !core.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-') {
        return None;
    }
    let hex = core.bytes().filter(u8::is_ascii_hexdigit).count();
    // `cafe` alone is a word; with an ellipsis or a dash it is the start of an id, and 8 digits are one whatever
    let looks = hex >= 8 || (hex >= 4 && ellipsis) || (hex >= 6 && core.contains('-'));
    if !looks || core.starts_with('-') {
        return None;
    }
    Some(core.to_ascii_lowercase())
}

/// How [`resolve`] found the item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// The name matched byte for byte.
    Exact,
    /// The name matched after normalisation, and no other item did.
    Lenient,
    /// By id.
    Id,
}

/// What [`resolve`] decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// One item, as the index into the list.
    Found(usize, Found),
    /// Several items match; the indexes.
    Ambiguous(Vec<usize>),
    /// No item matches.
    NotFound(LookupDetail),
}

/// Finds the item a reference names in the list of all items.
#[must_use]
pub fn resolve(items: &[ItemMeta], item_text: &str) -> Resolution {
    let by_id = |id: &str| items.iter().position(|m| m.id.eq_ignore_ascii_case(id));
    let name = match reference(item_text) {
        Reference::Id(id) => {
            return match by_id(id) {
                Some(i) => Resolution::Found(i, Found::Id),
                None => Resolution::NotFound(LookupDetail {
                    unknown_id: true,
                    ..LookupDetail::default()
                }),
            };
        }
        Reference::Name(n) => n,
    };
    let exact: Vec<usize> = (0..items.len())
        .filter(|i| items[*i].name == name)
        .collect();
    match exact.as_slice() {
        [i] => return Resolution::Found(*i, Found::Exact),
        [] => {}
        _ => return Resolution::Ambiguous(exact),
    }
    let wanted = normalize(name);
    if !wanted.is_empty() {
        let lenient: Vec<usize> = (0..items.len())
            .filter(|i| normalize(&items[*i].name) == wanted)
            .collect();
        match lenient.as_slice() {
            [i] => return Resolution::Found(*i, Found::Lenient),
            [] => {}
            _ => return Resolution::Ambiguous(lenient),
        }
    }
    if is_uuid(name) {
        return match by_id(name) {
            Some(i) => Resolution::Found(i, Found::Id),
            None => Resolution::NotFound(LookupDetail {
                unknown_id: true,
                ..LookupDetail::default()
            }),
        };
    }
    Resolution::NotFound(not_found_detail(items, name))
}

/// The detail of an `item_not_found`: an id prefix that one or more items have, else the closest names.
#[must_use]
pub fn not_found_detail(items: &[ItemMeta], name: &str) -> LookupDetail {
    if let Some(prefix) = id_prefix_of(name) {
        let hits: Vec<&ItemMeta> = items
            .iter()
            .filter(|m| m.id.to_ascii_lowercase().starts_with(&prefix))
            .collect();
        // text that only looks like the start of an id (a long number, a hexadecimal word) and matches none is
        // taken for a name: the closest names are looked for. An ellipsis or a dash says it is an id.
        let (_, ellipsis) = strip_ellipsis(name);
        if hits.is_empty() && !ellipsis && !prefix.contains('-') {
            return LookupDetail {
                candidates: suggest(items, name, MAX_CANDIDATES)
                    .into_iter()
                    .map(|i| Candidate::from(&items[i]))
                    .collect(),
                ..LookupDetail::default()
            };
        }
        // an id prefix that names nothing is still reported as a shortened id
        return LookupDetail {
            candidates: hits
                .iter()
                .take(MAX_CANDIDATES)
                .map(|m| Candidate::from(*m))
                .collect(),
            shortened_id: true,
            ..LookupDetail::default()
        };
    }
    LookupDetail {
        candidates: suggest(items, name, MAX_CANDIDATES)
            .into_iter()
            .map(|i| Candidate::from(&items[i]))
            .collect(),
        ..LookupDetail::default()
    }
}

/// The detail of an `item_ambiguous`.
#[must_use]
pub fn ambiguous_detail(items: &[ItemMeta], indexes: &[usize]) -> LookupDetail {
    LookupDetail {
        candidates: indexes
            .iter()
            .take(MAX_AMBIGUOUS)
            .map(|i| Candidate::from(&items[*i]))
            .collect(),
        ..LookupDetail::default()
    }
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn levenshtein(a: &[char], b: &[char]) -> usize {
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(ca != cb);
            cur[j + 1] = sub.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// How close a name is to a query, 0 to 1: the best of containment, the overlap of words and the edit
/// distance. Both texts are already normalised.
fn score(query: &str, name: &str) -> f64 {
    if query.is_empty() || name.is_empty() {
        return 0.0;
    }
    let mut best = 0.0f64;
    // one text inside the other: a truncated or an extended name; the longer the shorter text, the better
    let (short, long) = if query.len() <= name.len() {
        (query, name)
    } else {
        (name, query)
    };
    if long.contains(short) {
        let ratio = short.chars().count() as f64 / long.chars().count() as f64;
        let prefix = long.starts_with(short);
        best = best.max(if prefix {
            0.55 + 0.45 * ratio
        } else {
            0.4 + 0.5 * ratio
        });
    }
    let (qw, nw) = (words(query), words(name));
    if !qw.is_empty() && !nw.is_empty() {
        let common = qw.iter().filter(|w| nw.contains(w)).count();
        let union = qw.len() + nw.len() - common;
        best = best.max(0.9 * common as f64 / union as f64);
    }
    let qc: Vec<char> = query.chars().take(FUZZY_CHARS).collect();
    let nc: Vec<char> = name.chars().take(FUZZY_CHARS).collect();
    let longest = qc.len().max(nc.len());
    let sim = 1.0 - levenshtein(&qc, &nc) as f64 / longest as f64;
    best.max(sim)
}

/// The indexes of the items whose names are closest to `query`, best first, at most `limit`; only names that are
/// reasonably close.
#[must_use]
pub fn suggest(items: &[ItemMeta], query: &str, limit: usize) -> Vec<usize> {
    let (core, _) = strip_ellipsis(query);
    let q = normalize(core);
    let mut scored: Vec<(f64, usize)> = items
        .iter()
        .enumerate()
        .map(|(i, m)| (score(&q, &normalize(&m.name)), i))
        .filter(|(s, _)| *s >= 0.45)
        .collect();
    scored.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| items[a.1].name.cmp(&items[b.1].name))
            .then_with(|| items[a.1].id.cmp(&items[b.1].id))
    });
    scored.into_iter().take(limit).map(|(_, i)| i).collect()
}

/// `find_items`: the items that match a query, best first, and how many matched in all. An empty query lists the
/// items by name. A query matches an item when every word of it is in the name, the folder, the organization, a
/// field name or a host of the item (case and dashes ignored); when nothing matches, the closest names are
/// returned.
#[must_use]
pub fn search(items: &[ItemMeta], query: &str, limit: usize) -> (Vec<usize>, usize) {
    let q = normalize(query);
    let mut hits: Vec<(u8, usize)> = Vec::new();
    if q.is_empty() {
        hits = (0..items.len()).map(|i| (0, i)).collect();
    } else {
        let tokens: Vec<&str> = q.split(' ').filter(|t| !t.is_empty()).collect();
        for (i, m) in items.iter().enumerate() {
            let name = normalize(&m.name);
            let mut hay = name.clone();
            for extra in m.folder.iter().chain(m.org.iter()).chain(m.fields.iter()) {
                hay.push(' ');
                hay.push_str(&normalize(extra));
            }
            for h in crate::netguard::uri_origins(&m.uris) {
                hay.push(' ');
                hay.push_str(&h.to_lowercase());
            }
            if tokens.iter().all(|t| hay.contains(t)) {
                // the exact name first, then a name that starts with the query, then the rest
                let rank = if name == q {
                    0
                } else if name.starts_with(&q) {
                    1
                } else if name.contains(&q) {
                    2
                } else {
                    3
                };
                hits.push((rank, i));
            }
        }
    }
    if hits.is_empty() {
        let near = suggest(items, query, limit.max(MAX_CANDIDATES));
        let n = near.len();
        return (near.into_iter().take(limit).collect(), n);
    }
    hits.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| {
                items[a.1]
                    .name
                    .to_lowercase()
                    .cmp(&items[b.1].name.to_lowercase())
            })
            .then_with(|| items[a.1].id.cmp(&items[b.1].id))
    });
    let total = hits.len();
    (
        hits.into_iter().take(limit).map(|(_, i)| i).collect(),
        total,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, name: &str) -> ItemMeta {
        ItemMeta {
            id: id.into(),
            name: name.into(),
            kind: "login".into(),
            ..ItemMeta::default()
        }
    }

    const ID1: &str = "1f6b009f-aaaa-4bbb-8ccc-000000000001";
    const ID2: &str = "2c7d11a0-aaaa-4bbb-8ccc-000000000002";
    const ID3: &str = "3d8e22b1-aaaa-4bbb-8ccc-000000000003";

    fn vault() -> Vec<ItemMeta> {
        vec![
            item(ID1, "ivolynkin sudo (Hetzner/corp servers)"),
            item(ID2, "Tracker \u{2014} Example (prod)"),
            item(ID3, "tracker-example-staging"),
            item("4e9f33c2-aaaa-4bbb-8ccc-000000000004", "Git: example.test"),
        ]
    }

    #[test]
    fn uuid_and_reference_forms() {
        assert!(is_uuid(ID1));
        assert!(is_uuid(&ID1.to_uppercase()));
        assert!(!is_uuid("1f6b009f"));
        assert!(!is_uuid("1f6b009f-aaaa-4bbb-8ccc-00000000000z"));
        assert_eq!(reference(&format!("id:{ID1}")), Reference::Id(ID1));
        assert_eq!(reference(&format!(" id:{ID1} ")), Reference::Id(ID1));
        // `id:` followed by something else is a name: an item called `id:backup` stays reachable
        assert_eq!(reference("id:backup"), Reference::Name("id:backup"));
        assert_eq!(reference(ID1), Reference::Name(ID1));
        assert_eq!(id_item(&ID1.to_uppercase()), format!("id:{ID1}"));
    }

    #[test]
    fn exact_name_wins_over_a_lenient_twin() {
        let mut v = vault();
        v.push(item(
            "5f0a44d3-aaaa-4bbb-8ccc-000000000005",
            "TRACKER-EXAMPLE-STAGING",
        ));
        assert_eq!(
            resolve(&v, "tracker-example-staging"),
            Resolution::Found(2, Found::Exact)
        );
    }

    #[test]
    fn two_exact_names_are_ambiguous() {
        let mut v = vault();
        v.push(item(
            "5f0a44d3-aaaa-4bbb-8ccc-000000000005",
            "tracker-example-staging",
        ));
        assert_eq!(
            resolve(&v, "tracker-example-staging"),
            Resolution::Ambiguous(vec![2, 4])
        );
    }

    #[test]
    fn lenient_name_needs_exactly_one_match() {
        let v = vault();
        // case, the em dash against the hyphen, a no-break space and edges
        assert_eq!(
            resolve(&v, "  tracker\u{00A0}-  example (PROD) "),
            Resolution::Found(1, Found::Lenient)
        );
        assert_eq!(
            resolve(&v, "Tracker \u{2013} Example (prod)"),
            Resolution::Found(1, Found::Lenient)
        );
        assert_eq!(
            resolve(&v, "TRACKER-EXAMPLE-STAGING"),
            Resolution::Found(2, Found::Lenient)
        );
        // two items equal after normalisation: ambiguous, never the first
        let mut w = vault();
        w.push(item(
            "5f0a44d3-aaaa-4bbb-8ccc-000000000005",
            "Tracker-Example-Staging",
        ));
        assert_eq!(
            resolve(&w, "TRACKER-example-STAGING"),
            Resolution::Ambiguous(vec![2, 4])
        );
    }

    #[test]
    fn similar_is_not_the_same() {
        let v = vault();
        // a missing word, a typo and a truncation are suggestions, not matches
        for typed in [
            "tracker-example-stagin",
            "tracker example",
            "ivolynkin sudo (Hetzner",
            "ivolynkin sudo (Hetzner\u{2026}",
        ] {
            assert!(
                matches!(resolve(&v, typed), Resolution::NotFound(_)),
                "{typed}"
            );
        }
    }

    #[test]
    fn closest_names_for_a_truncated_name() {
        let v = vault();
        let Resolution::NotFound(d) = resolve(&v, "ivolynkin sudo (Hetzner\u{2026}") else {
            panic!()
        };
        assert_eq!(d.candidates.len(), 1);
        assert_eq!(d.candidates[0].id, ID1);
        assert!(!d.shortened_id);
        let Resolution::NotFound(d) = resolve(&v, "tracker example") else {
            panic!()
        };
        let names: Vec<&str> = d.candidates.iter().map(|c| c.name.as_str()).collect();
        assert!(
            names.contains(&"Tracker \u{2014} Example (prod)"),
            "{names:?}"
        );
        assert!(names.contains(&"tracker-example-staging"), "{names:?}");
        assert!(d.candidates.len() <= MAX_CANDIDATES);
    }

    #[test]
    fn nothing_close_gives_no_candidates() {
        let v = vault();
        let Resolution::NotFound(d) = resolve(&v, "completely different thing") else {
            panic!()
        };
        assert!(d.candidates.is_empty(), "{d:?}");
        assert!(!d.shortened_id && !d.unknown_id);
    }

    #[test]
    fn a_shortened_id_is_recognised_and_resolved_to_the_full_one() {
        let v = vault();
        for typed in [
            "1f6b009f\u{2026}",
            "1f6b009f...",
            "1f6b009f-aaaa..",
            "1f6b009f",
            "1f6b009f-aaaa-4bbb",
            "id:1f6b009f",
        ] {
            let Resolution::NotFound(d) = resolve(&v, typed) else {
                panic!("{typed}")
            };
            assert!(d.shortened_id, "{typed}");
            assert_eq!(d.candidates.len(), 1, "{typed}");
            assert_eq!(d.candidates[0].id, ID1, "{typed}");
        }
        // a prefix that two items share lists both, picks neither
        let mut w = vault();
        w.push(item("1f6b009f-ffff-4bbb-8ccc-000000000009", "Other"));
        let Resolution::NotFound(d) = resolve(&w, "1f6b009f\u{2026}") else {
            panic!()
        };
        assert!(d.shortened_id);
        assert_eq!(d.candidates.len(), 2);
        // a prefix that nothing has is still reported as a shortened id
        let Resolution::NotFound(d) = resolve(&v, "deadbeef\u{2026}") else {
            panic!()
        };
        assert!(d.shortened_id && d.candidates.is_empty());
        // short words are words
        let Resolution::NotFound(d) = resolve(&v, "cafe") else {
            panic!()
        };
        assert!(!d.shortened_id);
    }

    #[test]
    fn ids_by_form_and_bare() {
        let v = vault();
        assert_eq!(
            resolve(&v, &format!("id:{ID2}")),
            Resolution::Found(1, Found::Id)
        );
        assert_eq!(
            resolve(&v, &format!("id:{}", ID2.to_uppercase())),
            Resolution::Found(1, Found::Id)
        );
        assert_eq!(resolve(&v, ID3), Resolution::Found(2, Found::Id));
        let Resolution::NotFound(d) = resolve(&v, "id:99999999-aaaa-4bbb-8ccc-000000000009") else {
            panic!()
        };
        assert!(d.unknown_id && d.candidates.is_empty());
        let Resolution::NotFound(d) = resolve(&v, "99999999-aaaa-4bbb-8ccc-000000000009") else {
            panic!()
        };
        assert!(d.unknown_id);
        // an item that is named like a uuid is found by its name first
        let w = vec![item(ID1, ID2), item(ID2, "other")];
        assert_eq!(resolve(&w, ID2), Resolution::Found(0, Found::Exact));
    }

    #[test]
    fn normalisation_rules() {
        assert_eq!(normalize("  A\u{00A0}\u{2003}B\t C "), "a b c");
        assert_eq!(normalize("a\u{2013}b\u{2014}c\u{2212}d"), "a-b-c-d");
        assert_eq!(normalize("It\u{2019}s"), "it's");
        assert_eq!(normalize("a\u{200B}b"), "ab");
        assert_eq!(normalize("ПРИВЕТ  Мир"), "привет мир");
        assert_eq!(normalize("   "), "");
    }

    #[test]
    fn placeholders_for_names() {
        assert_eq!(name_placeholder("Git").as_deref(), Some("{{vw:Git}}"));
        assert_eq!(
            name_placeholder("Tracker \u{2014} Example (prod)").as_deref(),
            Some("{{vw:Tracker \u{2014} Example (prod)}}")
        );
        // the grammar cannot carry these: the id form is the only way
        for n in ["Git: example.test", "a}b", " edge", "edge ", "", "x{{vw:y"] {
            assert_eq!(name_placeholder(n), None, "{n:?}");
        }
        assert_eq!(id_placeholder(ID1), format!("{{{{vw:id:{ID1}}}}}"));
    }

    #[test]
    fn search_ranks_and_falls_back() {
        let mut v = vault();
        v[1].fields = vec!["username".into(), "password".into(), "API key".into()];
        v[1].uris = vec!["https://tracker.example.test/login".into()];
        v[1].folder = Some("Work".into());
        // the exact name, the prefix, the substring, then the other fields
        let (hits, total) = search(&v, "tracker", 20);
        assert_eq!(total, hits.len());
        assert_eq!(hits, vec![1, 2]);
        // a name that starts with the query comes before a name that only contains it
        let (hits, _) = search(&v, "example", 20);
        assert_eq!(hits, vec![3, 1, 2]);
        let (hits, _) = search(&v, "ivolynkin sudo", 20);
        assert_eq!(hits, vec![0]);
        // by host, by folder, by field name
        assert_eq!(search(&v, "tracker.example.test", 20).0, vec![1]);
        assert_eq!(search(&v, "work", 20).0, vec![1]);
        assert_eq!(search(&v, "api key", 20).0, vec![1]);
        // every word has to be somewhere
        assert_eq!(search(&v, "tracker staging", 20).0, vec![2]);
        // an empty query lists by name, and the limit cuts the list but not the count
        let (all, total) = search(&v, "", 2);
        assert_eq!((all.len(), total), (2, 4));
        // nothing contains the query: the closest names
        let (near, _) = search(&v, "trackre example", 20);
        assert!(!near.is_empty());
        assert!(search(&v, "zzzzzzzz", 20).0.is_empty());
    }

    #[test]
    fn candidate_serialises_without_empty_parts() {
        let c = Candidate {
            id: "i".into(),
            name: "n".into(),
            ..Candidate::default()
        };
        assert_eq!(
            serde_json::to_string(&c).unwrap(),
            r#"{"id":"i","name":"n"}"#
        );
        let d = LookupDetail {
            hosts: vec!["https://a.example.test".into()],
            ..LookupDetail::default()
        };
        assert_eq!(
            serde_json::to_string(&d).unwrap(),
            r#"{"hosts":["https://a.example.test"]}"#
        );
        assert!(LookupDetail::default().is_empty());
    }
}
