//! The `http_request` tool.
//!
//! Redirects are followed by hand: when a redirect leaves the origin, authorization headers and every header
//! that carried a placeholder are dropped, and a redirect that would replay a secret body to another origin is
//! not executed.

use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use reqwest::header::{HeaderName, HeaderValue};
use serde::Serialize;
use tokio::time::{Instant, timeout_at};
use zeroize::Zeroizing;

use crate::encode::{base64_std, hex, query_escape};
use crate::engine::{
    Engine, RenderMode, ToolErr, clamp_int, cut_utf8, decode_args, fail, marshal_indent, str_of,
};
use crate::json::Json;
use crate::netguard::{NetError, resolve_checked};
use crate::placeholder::{contains_placeholder, has_placeholder, parse_placeholders};
use crate::types::{ACTION_HTTP, CallDetails, Event};

const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
const SENSITIVE_HEADERS: [&str; 5] = [
    "authorization",
    "cookie",
    "proxy-authorization",
    "x-api-key",
    "x-auth-token",
];

/// Reads at most this much of a response; more is dropped and `truncated` is set.
const HARD_LIMIT: usize = 4 * 1024 * 1024;

/// Byte offset of the end of the authority part of a URL (first `/`, `\`, `?` or `#` after `://`; a URL parser
/// reads a backslash as a slash).
fn url_authority_end(s: &str) -> usize {
    let Some(i) = s.find("://") else {
        return s.len();
    };
    let j = i + 3;
    s[j..]
        .find(['/', '\\', '?', '#'])
        .map_or(s.len(), |k| j + k)
}

/// The path of a URL template as the agent typed it: from the end of the authority to the first `?` or `#` that
/// is not inside a placeholder. Placeholders stay unexpanded, so the journal and the approval card never see a
/// value that was substituted into the path.
fn path_template(url: &str, auth_end: usize) -> String {
    let phs = parse_placeholders(url);
    let mut end = url.len();
    for (i, c) in url.char_indices().skip_while(|(i, _)| *i < auth_end) {
        if (c == '?' || c == '#') && !phs.iter().any(|p| i >= p.start && i < p.end) {
            end = i;
            break;
        }
    }
    let p = &url[auth_end.min(end)..end];
    if p.is_empty() {
        "/".to_string()
    } else {
        p.to_string()
    }
}

/// The endpoint of a URL as `host:port` with the port always spelled out.
fn endpoint_of(u: &reqwest::Url) -> String {
    format!(
        "{}:{}",
        u.host_str().unwrap_or(""),
        u.port_or_known_default().unwrap_or(0)
    )
}

/// `scheme://host[:port]`.
fn origin_of(u: &reqwest::Url) -> String {
    format!("{}://{}", u.scheme(), host_port(u))
}

/// `host[:port]` (the port only when it is not the default of the scheme).
pub(crate) fn host_port(u: &reqwest::Url) -> String {
    let h = u.host_str().unwrap_or("");
    match u.port() {
        Some(p) => format!("{h}:{p}"),
        None => h.to_string(),
    }
}

/// Content types whose body is shown as text.
fn is_texty(ct: &str) -> bool {
    let ct = ct.to_lowercase();
    if ct.starts_with("text/") {
        return true;
    }
    if let Some(rest) = ct.strip_prefix("application/") {
        for k in [
            "json",
            "xml",
            "x-www-form-urlencoded",
            "javascript",
            "yaml",
            "graphql",
        ] {
            if rest.starts_with(k) {
                return true;
            }
        }
    }
    let head = ct.split(';').next().unwrap_or("");
    head.match_indices('+')
        .any(|(i, _)| head[i..].starts_with("+json") || head[i..].starts_with("+xml"))
}

fn arg_str(a: &Json, key: &str) -> Result<String, ToolErr> {
    match a.get(key) {
        None | Some(Json::Null) => Ok(String::new()),
        Some(Json::Str(s)) => Ok(s.clone()),
        Some(_) => Err(fail!("engine.err.argNotString", key = key)),
    }
}

fn arg_obj<'a>(a: &'a Json, key: &str) -> Result<Option<&'a [(String, Json)]>, ToolErr> {
    match a.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Obj(o)) => Ok(Some(o)),
        Some(_) => Err(fail!("engine.err.argNotObject", key = key)),
    }
}

fn sorted(o: &[(String, Json)]) -> Vec<&(String, Json)> {
    let mut v: Vec<&(String, Json)> = o.iter().collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v.dedup_by(|a, b| a.0 == b.0);
    v
}

#[derive(Serialize)]
struct Meta {
    status: u16,
    status_text: String,
    final_url: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    redirects: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
    headers: BTreeMap<String, serde_json::Value>,
    bytes_read: usize,
    content_type: String,
    truncated: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    body_omitted: String,
}

impl Engine {
    pub(crate) async fn http_request(&self, raw: &[u8]) -> Result<String, ToolErr> {
        let a = decode_args(raw)?;
        let mut l = self.lease();
        let method = arg_str(&a, "method")?.to_uppercase();
        if !METHODS.contains(&method.as_str()) {
            return Err(fail!("engine.http.methodUnsupported"));
        }
        let url = arg_str(&a, "url")?;
        if url.is_empty() {
            return Err(fail!("engine.http.urlRequired"));
        }
        let dest_item = arg_str(&a, "destination_item")?.trim().to_string();
        let auth_end = url_authority_end(&url);
        if parse_placeholders(&url).iter().any(|p| p.start < auth_end) {
            return Err(fail!("engine.http.placeholderInHost"));
        }
        let path_tpl = path_template(&url, auth_end);
        if let Ok(origin) = reqwest::Url::parse(&url[..auth_end]) {
            if !origin.username().is_empty() || origin.password().is_some() {
                return Err(fail!("engine.http.urlCredentials"));
            }
            l.set_context(ACTION_HTTP, &host_port(&origin), "");
            l.set_details(CallDetails {
                scheme: origin.scheme().to_string(),
                method: method.clone(),
                path: path_tpl.clone(),
                ..CallDetails::default()
            });
        }
        if let Some(Json::Obj(h)) = a.get("headers")
            && h.iter().any(|(k, _)| k.trim().eq_ignore_ascii_case("host"))
        {
            return Err(fail!("engine.http.hostHeader"));
        }
        let rendered = l.render(&url, RenderMode::Url, "url").await?;
        let mut u = reqwest::Url::parse(&rendered).map_err(|_| fail!("engine.http.urlInvalid"))?;
        drop(rendered);
        if u.host_str().is_none_or(str::is_empty) {
            return Err(fail!("engine.http.urlInvalid"));
        }
        if !u.username().is_empty() || u.password().is_some() {
            return Err(fail!("engine.http.urlCredentials"));
        }
        if u.scheme() != "http" && u.scheme() != "https" {
            return Err(fail!("engine.http.schemeOnly"));
        }
        if !dest_item.is_empty() {
            // the address the policy sees is the one that will be called, not the one typed before substitution
            l.set_context(ACTION_HTTP, &host_port(&u), "");
            l.set_scheme(u.scheme());
            l.resolve_destination(&dest_item).await?;
        }

        if let Some(q) = arg_obj(&a, "query")?.filter(|q| !q.is_empty()) {
            let mut vals: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for (k, v) in u.query_pairs() {
                vals.entry(k.into_owned()).or_default().push(v.into_owned());
            }
            for (k, v) in sorted(q) {
                let r = l
                    .render(&str_of(v), RenderMode::Raw, &format!("query.{k}"))
                    .await?;
                vals.entry(k.clone()).or_default().push(r.to_string());
            }
            let mut enc = Zeroizing::new(String::new());
            for (k, vs) in &vals {
                for v in vs {
                    if !enc.is_empty() {
                        enc.push('&');
                    }
                    enc.push_str(&query_escape(k));
                    enc.push('=');
                    enc.push_str(&query_escape(v));
                }
            }
            u.set_query(Some(&enc));
        }

        let mut headers: Vec<(String, Zeroizing<String>)> = Vec::new();
        let mut secret_hdr: HashSet<String> = HashSet::new();
        if let Some(h) = arg_obj(&a, "headers")? {
            for (k, v) in sorted(h) {
                let orig = str_of(v);
                let r = l
                    .render(&orig, RenderMode::Raw, &format!("headers.{k}"))
                    .await?;
                let lk = k.to_lowercase();
                if has_placeholder(&orig) || SENSITIVE_HEADERS.contains(&lk.as_str()) {
                    secret_hdr.insert(lk);
                }
                if has_placeholder(&orig) {
                    let label = l.last_label();
                    l.track(&r, &label);
                }
                headers.push((k.clone(), r));
            }
        }
        let has_header = |hs: &[(String, Zeroizing<String>)], name: &str| {
            hs.iter().any(|(k, _)| k.eq_ignore_ascii_case(name))
        };
        if let Some(ba) = arg_obj(&a, "basic_auth")? {
            if has_header(&headers, "authorization") {
                return Err(fail!("engine.http.authConflict"));
            }
            let get = |k: &str| {
                ba.iter()
                    .find(|(n, _)| n == k)
                    .map(|(_, v)| str_of(v))
                    .unwrap_or_default()
            };
            let us = l
                .render(&get("username"), RenderMode::Raw, "basic_auth.username")
                .await?;
            let pw = l
                .render(&get("password"), RenderMode::Raw, "basic_auth.password")
                .await?;
            let mut pair = Zeroizing::new(Vec::with_capacity(us.len() + pw.len() + 1));
            pair.extend_from_slice(us.as_bytes());
            pair.push(b':');
            pair.extend_from_slice(pw.as_bytes());
            let b64 = Zeroizing::new(base64_std(&pair));
            l.track(&b64, "basic");
            let header = Zeroizing::new(format!("Basic {}", b64.as_str()));
            l.track(&header, "basic");
            headers.push(("Authorization".to_string(), header));
            secret_hdr.insert("authorization".to_string());
        }

        let body_v = a.get("body").filter(|v| !v.is_null());
        let json_v = a.get("json").filter(|v| !v.is_null());
        if body_v.is_some() && json_v.is_some() {
            return Err(fail!("engine.http.bodyAndJson"));
        }
        let body_secret =
            body_v.is_some_and(contains_placeholder) || json_v.is_some_and(contains_placeholder);
        let mut body: Option<Zeroizing<Vec<u8>>> = None;
        if let Some(b) = body_v {
            let Json::Str(bs) = b else {
                return Err(fail!("engine.http.bodyNotString"));
            };
            body = Some(l.render_bytes(bs, RenderMode::Raw, "body").await?);
        }
        if let Some(j) = json_v {
            let mut v = l.render_json(j, "json").await?;
            body = Some(Zeroizing::new(v.to_vec()));
            v.wipe();
            if !has_header(&headers, "content-type") {
                headers.push((
                    "Content-Type".to_string(),
                    Zeroizing::new("application/json".to_string()),
                ));
            }
        }

        let start_host = host_port(&u);
        let decision = match l.authorize(ACTION_HTTP, &start_host, "").await {
            Ok(d) => d,
            Err(err) => {
                if let Some(reason) = err.denied_reason() {
                    let mut ev = Event {
                        tool: ACTION_HTTP.into(),
                        method: method.clone(),
                        host: start_host.clone(),
                        path: path_tpl.clone(),
                        status: "denied".into(),
                        decision: "deny".into(),
                        error: format!("denied {reason}"),
                        code: err.code().to_string(),
                        ..Event::default()
                    };
                    l.tag(&mut ev);
                    self.audit(ev);
                }
                return Err(err);
            }
        };

        let timeout = Duration::from_millis(clamp_int(a.get("timeout_ms"), 30_000, 120_000));
        let max_bytes =
            usize::try_from(clamp_int(a.get("max_bytes"), 100_000, 1_000_000)).unwrap_or(100_000);
        let deadline = Instant::now() + timeout;

        let mut chain: Vec<String> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        let mut cur = u.clone();
        let mut m = method.clone();
        let mut h = headers;
        let mut b = body;
        let mut hop = 0;
        let mut clients: Vec<reqwest::Client> = Vec::new();
        let mut res = loop {
            let client = self
                .connect_checked(&l, &cur, deadline, &method, &start_host, &path_tpl)
                .await?;
            clients.push(client.clone());
            let http_method = reqwest::Method::from_bytes(m.as_bytes())
                .map_err(|_| fail!("engine.http.requestInvalid"))?;
            let mut req = client.request(http_method, cur.clone());
            for (k, v) in &h {
                let name = HeaderName::from_bytes(k.as_bytes())
                    .map_err(|_| fail!("engine.http.headerInvalid"))?;
                let mut value = HeaderValue::from_bytes(v.as_bytes())
                    .map_err(|_| fail!("engine.http.headerInvalid"))?;
                value.set_sensitive(true);
                req = req.header(name, value);
            }
            if let Some(bytes) = &b {
                req = req.body(bytes.to_vec());
            }
            let resp = match timeout_at(deadline, req.send()).await {
                Err(_) => return Err(self.http_timeout(&method, &start_host, timeout)),
                Ok(Err(e)) => return Err(self.http_fail(&e, &method, &start_host, timeout)),
                Ok(Ok(r)) => r,
            };
            let status = resp.status().as_u16();
            let loc = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned())
                .unwrap_or_default();
            if !matches!(status, 301 | 302 | 303 | 307 | 308) || loc.is_empty() || hop >= 5 {
                break resp;
            }
            let Ok(next) = cur.join(&loc) else { break resp };
            if !matches!(next.scheme(), "http" | "https")
                || !next.username().is_empty()
                || next.password().is_some()
            {
                notes.push(i18n::t!("engine.http.redirectBadAddress"));
                break resp;
            }
            if l.has_destination() && !l.destination_admits(next.scheme(), &host_port(&next)) {
                // the URIs of the `destination_item` record are the only authority: a header the agent typed
                // by hand (a token it got from the server) is not tracked, so it is never sent anywhere else
                notes.push(i18n::t!("engine.http.redirectNotAdmitted"));
                break resp;
            }
            chain.push(format!("{status} {}{}", origin_of(&next), next.path()));
            let cross = origin_of(&next) != origin_of(&cur);
            if matches!(status, 301..=303) && m != "GET" && m != "HEAD" {
                m = "GET".to_string();
                b = None;
                h.retain(|(k, _)| !k.to_lowercase().starts_with("content-"));
            }
            if cross {
                h.retain(|(k, _)| !secret_hdr.contains(&k.to_lowercase()));
                if b.is_some() && body_secret {
                    notes.push(i18n::t!("engine.http.redirectSecretBody"));
                    break resp;
                }
                if l.has_destination() {
                    // headers typed by hand (a token the server gave) are not tracked as secrets: none goes on
                    h.clear();
                }
                notes.push(i18n::t!("engine.http.redirectCrossOrigin"));
            }
            drop(resp);
            cur = next;
            hop += 1;
        };

        let mut data: Vec<u8> = Vec::new();
        let mut capped = false;
        let mut read_timed_out = false;
        loop {
            match timeout_at(deadline, res.chunk()).await {
                Ok(Ok(Some(c))) => {
                    data.extend_from_slice(&c);
                    if data.len() > HARD_LIMIT {
                        data.truncate(HARD_LIMIT);
                        capped = true;
                        break;
                    }
                }
                Ok(Ok(None) | Err(_)) => break,
                Err(_) => {
                    read_timed_out = true;
                    break;
                }
            }
        }
        if read_timed_out && data.is_empty() && method != "HEAD" {
            return Err(self.http_timeout(&method, &start_host, timeout));
        }

        let ct = res
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned())
            .unwrap_or_default();
        let (mut body_out, mut omitted, mut truncated) = (String::new(), String::new(), false);
        if is_texty(&ct) || ct.is_empty() {
            let scrubbed = self.scrub.scrub(&data);
            let (s, tr) = cut_utf8(&String::from_utf8_lossy(&scrubbed), max_bytes);
            body_out = s;
            truncated = tr || capped;
        } else {
            omitted = i18n::t!("engine.http.nonText", sha256 = hex(&crate::sha256(&data)));
        }

        let mut hdrs: BTreeMap<String, serde_json::Value> = BTreeMap::new();
        for name in res.headers().keys() {
            let lk = name.as_str().to_lowercase();
            let values: Vec<String> = res
                .headers()
                .get_all(name)
                .iter()
                .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned())
                .collect();
            if lk == "set-cookie" {
                let hidden: Vec<serde_json::Value> = values
                    .iter()
                    .map(|c| match c.find(['=', ';']) {
                        Some(i) if i > 0 && c.as_bytes()[i] == b'=' => {
                            serde_json::Value::String(format!("{}=<hidden>", &c[..i]))
                        }
                        _ => serde_json::Value::String("<hidden>".into()),
                    })
                    .collect();
                hdrs.insert(lk, serde_json::Value::Array(hidden));
            } else {
                hdrs.insert(
                    lk,
                    serde_json::Value::String(self.scrub.scrub_string(&values.join(", "))),
                );
            }
        }
        let status = res.status();
        let meta = Meta {
            status: status.as_u16(),
            status_text: status.canonical_reason().unwrap_or("").to_string(),
            // without a redirect the path is the one the agent typed (a substituted value never comes back)
            final_url: if chain.is_empty() {
                format!("{}{}", origin_of(&cur), path_tpl)
            } else {
                self.scrub
                    .scrub_string(&format!("{}{}", origin_of(&cur), cur.path()))
            },
            redirects: chain.iter().map(|c| self.scrub.scrub_string(c)).collect(),
            notes,
            headers: hdrs,
            bytes_read: data.len(),
            content_type: ct,
            truncated,
            body_omitted: omitted,
        };
        let mut ev = Event {
            tool: ACTION_HTTP.into(),
            method: method.clone(),
            host: start_host,
            path: path_tpl.clone(),
            decision,
            status: "ok".into(),
            http_status: status.as_u16(),
            ..Event::default()
        };
        l.tag(&mut ev);
        self.audit(ev);
        Ok(format!(
            "{}\n--- body ---\n{}",
            marshal_indent(&meta),
            body_out
        ))
    }

    /// A client for one hop. The destination is checked first: the name is resolved here, loopback, private,
    /// link-local, shared and metadata addresses are refused unless the record's own URI names this very
    /// endpoint, and the connection is pinned to the checked addresses (no second lookup that could answer
    /// differently).
    async fn connect_checked(
        &self,
        l: &crate::engine::Lease<'_>,
        cur: &reqwest::Url,
        deadline: Instant,
        method: &str,
        start_host: &str,
        path: &str,
    ) -> Result<reqwest::Client, ToolErr> {
        let endpoint = endpoint_of(cur);
        let allow_private = l.endpoint_named_by_record(cur.scheme(), &endpoint)
            || self.private_host_allowed(&endpoint);
        let addrs = match timeout_at(deadline, resolve_checked(cur, allow_private)).await {
            Ok(Ok(a)) => a,
            Ok(Err(e)) => {
                let (error, key) = match e {
                    NetError::Blocked => ("denied destination", "engine.http.destinationClosed"),
                    NetError::NoHost => ("request failed", "engine.http.failedDns"),
                };
                let mut ev = Event {
                    tool: ACTION_HTTP.into(),
                    method: method.into(),
                    host: start_host.into(),
                    path: path.into(),
                    status: if e == NetError::Blocked {
                        "denied"
                    } else {
                        "error"
                    }
                    .into(),
                    decision: if e == NetError::Blocked { "deny" } else { "" }.into(),
                    error: error.into(),
                    ..Event::default()
                };
                l.tag(&mut ev);
                self.audit(ev);
                return Err(fail!(key));
            }
            Err(_) => return Err(fail!("engine.http.resolveTimeout")),
        };
        let mut b = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(15))
            .pool_max_idle_per_host(0);
        if let Some(url::Host::Domain(d)) = cur.host() {
            b = b.resolve_to_addrs(d, &addrs);
        }
        b.build()
            .map_err(|_| fail!("engine.http.clientUnavailable"))
    }

    fn http_timeout(&self, method: &str, host: &str, timeout: Duration) -> ToolErr {
        self.audit(Event {
            tool: ACTION_HTTP.into(),
            method: method.into(),
            host: host.into(),
            status: "timeout".into(),
            error: "timeout".into(),
            ..Event::default()
        });
        fail!("engine.http.timeout", ms = timeout.as_millis())
    }

    /// An error without the URL (its query may carry a secret): only a class of the failure is reported.
    fn http_fail(
        &self,
        e: &reqwest::Error,
        method: &str,
        host: &str,
        timeout: Duration,
    ) -> ToolErr {
        if e.is_timeout() {
            return self.http_timeout(method, host, timeout);
        }
        let mut chain = String::new();
        let mut src = std::error::Error::source(e);
        while let Some(s) = src {
            chain.push_str(&s.to_string().to_lowercase());
            chain.push(' ');
            src = s.source();
        }
        let key = if chain.contains("certificate")
            || chain.contains("tls")
            || chain.contains("handshake")
        {
            "engine.http.failedTls"
        } else if chain.contains("dns")
            || chain.contains("lookup address")
            || chain.contains("no such host")
            || chain.contains("name or service not known")
        {
            "engine.http.failedDns"
        } else if e.is_connect() {
            "engine.http.failedConnect"
        } else {
            "engine.http.failedConnection"
        };
        self.audit(Event {
            tool: ACTION_HTTP.into(),
            method: method.into(),
            host: host.into(),
            status: "error".into(),
            error: "request failed".into(),
            ..Event::default()
        });
        fail!(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authority_end() {
        assert_eq!(url_authority_end("http://h/p"), 8);
        assert_eq!(url_authority_end("http://h?x"), 8);
        assert_eq!(url_authority_end("noscheme"), 8);
    }

    #[test]
    fn texty() {
        for t in [
            "text/html; charset=utf-8",
            "application/json",
            "application/ld+json",
            "application/vnd.x+xml; a=b",
            "APPLICATION/YAML",
        ] {
            assert!(is_texty(t), "{t}");
        }
        for t in ["application/octet-stream", "image/png", "application/pdf"] {
            assert!(!is_texty(t), "{t}");
        }
    }
}
