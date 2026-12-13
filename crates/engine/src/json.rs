//! A small order- and literal-preserving JSON model.
//!
//! The wrap shell rewrites JSON-RPC lines only when it has to. This model keeps object key order and number
//! literals, so a rewritten line differs from the original only where a value was replaced. Strings are decoded,
//! so a value is matched in its real form, not in its escaped wire form.

use std::fmt;

use zeroize::Zeroize;

const MAX_DEPTH: usize = 256;

/// A JSON value. Object members keep their order, numbers keep their literal text.
#[derive(Clone, PartialEq)]
pub enum Json {
    /// `null`
    Null,
    /// `true` / `false`
    Bool(bool),
    /// A number, as written.
    Num(String),
    /// A decoded string.
    Str(String),
    /// An array.
    Arr(Vec<Json>),
    /// An object; duplicate keys are kept.
    Obj(Vec<(String, Json)>),
}

impl fmt::Debug for Json {
    // Values of this type may carry substituted secrets: never print the content.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Json(..)")
    }
}

impl Json {
    /// Parses one complete JSON value (surrounding whitespace allowed). `None` on any syntax error.
    #[must_use]
    pub fn parse(b: &[u8]) -> Option<Json> {
        let mut p = Parser { b, i: 0 };
        p.ws();
        let v = p.value(0)?;
        p.ws();
        (p.i == b.len()).then_some(v)
    }

    /// Compact serialization.
    #[must_use]
    pub fn to_vec(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write(&mut out);
        out
    }

    /// Appends the compact serialization to `out`.
    pub fn write(&self, out: &mut Vec<u8>) {
        match self {
            Json::Null => out.extend_from_slice(b"null"),
            Json::Bool(true) => out.extend_from_slice(b"true"),
            Json::Bool(false) => out.extend_from_slice(b"false"),
            Json::Num(n) => out.extend_from_slice(n.as_bytes()),
            Json::Str(s) => write_str(s, out),
            Json::Arr(a) => {
                out.push(b'[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(b',');
                    }
                    v.write(out);
                }
                out.push(b']');
            }
            Json::Obj(o) => {
                out.push(b'{');
                for (i, (k, v)) in o.iter().enumerate() {
                    if i > 0 {
                        out.push(b',');
                    }
                    write_str(k, out);
                    out.push(b':');
                    v.write(out);
                }
                out.push(b'}');
            }
        }
    }

    /// The first member with this key.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(o) => o.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Mutable access to the first member with this key.
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Json> {
        match self {
            Json::Obj(o) => o.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The string, if this is one.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    /// True for `null`.
    #[must_use]
    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }

    /// Zeroes every string in the tree and empties it (used after a value with substituted secrets was sent).
    pub fn wipe(&mut self) {
        match self {
            Json::Str(s) | Json::Num(s) => s.zeroize(),
            Json::Arr(a) => a.iter_mut().for_each(Json::wipe),
            Json::Obj(o) => {
                for (k, v) in o.iter_mut() {
                    k.zeroize();
                    v.wipe();
                }
            }
            _ => {}
        }
        *self = Json::Null;
    }
}

/// Writes a JSON string like Go's `encoding/json` without HTML escaping.
pub fn write_str(s: &str, out: &mut Vec<u8>) {
    out.push(b'"');
    for c in s.chars() {
        match c {
            '"' => out.extend_from_slice(b"\\\""),
            '\\' => out.extend_from_slice(b"\\\\"),
            '\n' => out.extend_from_slice(b"\\n"),
            '\r' => out.extend_from_slice(b"\\r"),
            '\t' => out.extend_from_slice(b"\\t"),
            '\u{2028}' => out.extend_from_slice(b"\\u2028"),
            '\u{2029}' => out.extend_from_slice(b"\\u2029"),
            c if (c as u32) < 0x20 => {
                out.extend_from_slice(b"\\u00");
                out.push(b"0123456789abcdef"[(c as usize) >> 4]);
                out.push(b"0123456789abcdef"[(c as usize) & 15]);
            }
            c => {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    out.push(b'"');
}

/// Calls `f(string, path)` for every string value (object keys are not visited). The path is `where_` plus
/// `.key` / `[index]`, for messages like `json.a[0].b`.
pub fn visit_strings(v: &Json, where_: &str, f: &mut dyn FnMut(&str, &str)) {
    match v {
        Json::Str(s) => f(s, where_),
        Json::Arr(a) => {
            for (i, it) in a.iter().enumerate() {
                visit_strings(it, &format!("{where_}[{i}]"), f);
            }
        }
        Json::Obj(o) => {
            for (k, it) in o {
                visit_strings(it, &format!("{where_}.{k}"), f);
            }
        }
        _ => {}
    }
}

/// Replaces every string value in place with `f(string, path)`; object keys are left alone.
///
/// # Errors
/// The first error returned by `f`.
pub fn map_strings<E>(
    v: &mut Json,
    where_: &str,
    f: &mut dyn FnMut(&str, &str) -> Result<String, E>,
) -> Result<(), E> {
    match v {
        Json::Str(s) => {
            let r = f(s, where_)?;
            s.zeroize();
            *s = r;
        }
        Json::Arr(a) => {
            for (i, it) in a.iter_mut().enumerate() {
                map_strings(it, &format!("{where_}[{i}]"), f)?;
            }
        }
        Json::Obj(o) => {
            for (k, it) in o.iter_mut() {
                let path = format!("{where_}.{k}");
                map_strings(it, &path, f)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// First key from `keys` found at any depth (object keys only).
#[must_use]
pub fn has_key_deep<'a>(v: &Json, keys: &'a [String]) -> Option<&'a str> {
    match v {
        Json::Obj(o) => {
            for (k, it) in o {
                if let Some(d) = keys.iter().find(|d| *d == k) {
                    return Some(d);
                }
                if let Some(r) = has_key_deep(it, keys) {
                    return Some(r);
                }
            }
            None
        }
        Json::Arr(a) => a.iter().find_map(|it| has_key_deep(it, keys)),
        _ => None,
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while matches!(self.b.get(self.i), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i += 1;
        }
    }

    fn lit(&mut self, s: &[u8]) -> Option<()> {
        if self.b[self.i..].starts_with(s) {
            self.i += s.len();
            Some(())
        } else {
            None
        }
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        if depth > MAX_DEPTH {
            return None;
        }
        match *self.b.get(self.i)? {
            b'n' => self.lit(b"null").map(|()| Json::Null),
            b't' => self.lit(b"true").map(|()| Json::Bool(true)),
            b'f' => self.lit(b"false").map(|()| Json::Bool(false)),
            b'"' => self.string().map(Json::Str),
            b'[' => {
                self.i += 1;
                let mut a = Vec::new();
                self.ws();
                if self.b.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Some(Json::Arr(a));
                }
                loop {
                    self.ws();
                    a.push(self.value(depth + 1)?);
                    self.ws();
                    match self.b.get(self.i)? {
                        b',' => self.i += 1,
                        b']' => {
                            self.i += 1;
                            return Some(Json::Arr(a));
                        }
                        _ => return None,
                    }
                }
            }
            b'{' => {
                self.i += 1;
                let mut o = Vec::new();
                self.ws();
                if self.b.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Some(Json::Obj(o));
                }
                loop {
                    self.ws();
                    if self.b.get(self.i) != Some(&b'"') {
                        return None;
                    }
                    let k = self.string()?;
                    self.ws();
                    if self.b.get(self.i) != Some(&b':') {
                        return None;
                    }
                    self.i += 1;
                    self.ws();
                    o.push((k, self.value(depth + 1)?));
                    self.ws();
                    match self.b.get(self.i)? {
                        b',' => self.i += 1,
                        b'}' => {
                            self.i += 1;
                            return Some(Json::Obj(o));
                        }
                        _ => return None,
                    }
                }
            }
            b'-' | b'0'..=b'9' => self.number(),
            _ => None,
        }
    }

    fn number(&mut self) -> Option<Json> {
        let start = self.i;
        if self.b.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        match self.b.get(self.i)? {
            b'0' => self.i += 1,
            b'1'..=b'9' => self.digits(),
            _ => return None,
        }
        if self.b.get(self.i) == Some(&b'.') {
            self.i += 1;
            if !self.b.get(self.i)?.is_ascii_digit() {
                return None;
            }
            self.digits();
        }
        if matches!(self.b.get(self.i), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.b.get(self.i), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if !self.b.get(self.i)?.is_ascii_digit() {
                return None;
            }
            self.digits();
        }
        // The literal is ASCII by construction.
        Some(Json::Num(
            String::from_utf8_lossy(&self.b[start..self.i]).into_owned(),
        ))
    }

    fn digits(&mut self) {
        while self.b.get(self.i).is_some_and(u8::is_ascii_digit) {
            self.i += 1;
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let h = self.b.get(self.i..self.i + 4)?;
        let mut n = 0u32;
        for c in h {
            n = n * 16 + (*c as char).to_digit(16)?;
        }
        self.i += 4;
        Some(n)
    }

    fn string(&mut self) -> Option<String> {
        self.i += 1; // opening quote
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = *self.b.get(self.i)?;
            match c {
                b'"' => {
                    self.i += 1;
                    return Some(match String::from_utf8(out) {
                        Ok(s) => s,
                        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
                    });
                }
                b'\\' => {
                    self.i += 1;
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    match e {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'/' => out.push(b'/'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let mut cp = self.hex4()?;
                            if (0xD800..0xDC00).contains(&cp) {
                                // a high surrogate must be followed by a low one, otherwise U+FFFD
                                if self.b[self.i..].starts_with(b"\\u") {
                                    let save = self.i;
                                    self.i += 2;
                                    match self.hex4() {
                                        Some(lo) if (0xDC00..0xE000).contains(&lo) => {
                                            cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                                        }
                                        _ => {
                                            self.i = save;
                                            cp = 0xFFFD;
                                        }
                                    }
                                } else {
                                    cp = 0xFFFD;
                                }
                            } else if (0xDC00..0xE000).contains(&cp) {
                                cp = 0xFFFD;
                            }
                            let ch = char::from_u32(cp).unwrap_or('\u{FFFD}');
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                        }
                        _ => return None,
                    }
                }
                c if c < 0x20 => return None,
                c => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_preserves_order_and_numbers() {
        let src =
            r#"{"b":1,"a":[1.0,12345678901234567890,1e3,"\u00e9\ud83d\ude00","<&>"],"z":null}"#
                .as_bytes();
        let v = Json::parse(src).unwrap();
        assert_eq!(
            String::from_utf8(v.to_vec()).unwrap(),
            r#"{"b":1,"a":[1.0,12345678901234567890,1e3,"é😀","<&>"],"z":null}"#
        );
    }

    #[test]
    fn rejects_garbage() {
        for bad in [
            "", "not json", "{", "[1,]", "{\"a\":}", "01", "1.", "\"a\nb\"", "{} x",
        ] {
            assert!(Json::parse(bad.as_bytes()).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn debug_is_opaque() {
        assert_eq!(format!("{:?}", Json::Str("secret".into())), "Json(..)");
    }
}
