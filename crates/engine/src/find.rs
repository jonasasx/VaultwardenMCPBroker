//! The tool `find_items`: the names, ids, field names and addresses of the items that match a query, and the
//! placeholders to copy. Read only, no value: an agent that sees the exact name does not have to guess it.

use serde_json::{Value, json};

use crate::engine::{Engine, ToolErr, clamp_int, decode_args, fail, str_of};
use crate::lookup::{id_placeholder, name_placeholder};
use crate::netguard::uri_origins;
use crate::types::{CallContext, ErrorKind, Event, ItemMeta, Ref, SecretError};

/// Items returned when the call gives no `limit`.
pub const DEFAULT_LIMIT: u64 = 20;
/// The most items one call returns.
pub const MAX_LIMIT: u64 = 100;
/// Longest query that is kept in the audit record, in characters.
const QUERY_AUDIT_CHARS: usize = 200;

/// One item as `find_items` shows it.
fn item_json(m: &ItemMeta) -> Value {
    let mut o = serde_json::Map::new();
    o.insert("name".into(), m.name.clone().into());
    o.insert("id".into(), m.id.clone().into());
    o.insert("type".into(), m.kind.clone().into());
    if let Some(f) = &m.folder {
        o.insert("folder".into(), f.clone().into());
    }
    if let Some(org) = &m.org {
        o.insert("organization".into(), org.clone().into());
    }
    o.insert("fields".into(), json!(m.fields));
    o.insert("uri_hosts".into(), json!(uri_origins(&m.uris)));
    let mut ph = serde_json::Map::new();
    // a name with `:` or `}` or a space at an edge cannot be written by name: only the id form is given
    if let Some(p) = name_placeholder(&m.name) {
        ph.insert("by_name".into(), p.into());
    }
    ph.insert("by_id".into(), id_placeholder(&m.id).into());
    o.insert("placeholders".into(), Value::Object(ph));
    Value::Object(o)
}

/// The text of a `find_items` answer.
#[must_use]
pub fn found_json(items: &[ItemMeta], matched: usize) -> String {
    let v = json!({
        "count": items.len(),
        "matched": matched,
        "items": items.iter().map(item_json).collect::<Vec<_>>(),
    });
    crate::engine::marshal_indent(&v)
}

impl Engine {
    pub(crate) async fn find_items(&self, raw: &[u8]) -> Result<String, ToolErr> {
        let a = decode_args(raw)?;
        let query = match a.get("query") {
            None | Some(crate::json::Json::Null) => String::new(),
            Some(crate::json::Json::Str(s)) => s.clone(),
            Some(crate::json::Json::Num(_) | crate::json::Json::Bool(_)) => {
                str_of(a.get("query").unwrap_or(&crate::json::Json::Null))
            }
            Some(_) => return Err(fail!("engine.err.argNotString", key = "query")),
        };
        let limit = usize::try_from(clamp_int(a.get("limit"), DEFAULT_LIMIT, MAX_LIMIT))
            .unwrap_or(DEFAULT_LIMIT as usize);
        let lease = self.lease();
        let ctx = CallContext {
            action: "find_items".into(),
            ..lease.context().clone()
        };
        let place = |e: SecretError| ToolErr::Placeholder {
            kind: e.kind,
            where_: "find_items".into(),
            reference: Ref::new("", ""),
            detail: e.detail,
        };
        let Some(res) = &self.resolver else {
            return Err(place(SecretError::new(ErrorKind::Unavailable)));
        };
        let (items, matched) = res.find_items(&query, limit, &ctx).await.map_err(place)?;
        let q: String = query.chars().take(QUERY_AUDIT_CHARS).collect();
        self.audit(Event {
            tool: "find_items".into(),
            query: q,
            status: "ok".into(),
            note: format!("{} of {matched}", items.len()),
            ..Event::default()
        });
        Ok(found_json(&items, matched))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_with_a_name_the_grammar_cannot_carry_has_only_the_id_form() {
        let m = ItemMeta {
            id: "1f6b009f-aaaa-4bbb-8ccc-000000000001".into(),
            name: "Git: example.test".into(),
            kind: "login".into(),
            ..ItemMeta::default()
        };
        let j = item_json(&m);
        assert!(j["placeholders"].get("by_name").is_none(), "{j}");
        assert_eq!(
            j["placeholders"]["by_id"],
            "{{vw:id:1f6b009f-aaaa-4bbb-8ccc-000000000001}}"
        );
    }
}
