//! Where `http_request` may connect and which record URIs admit a request.
//!
//! Two rules live here.
//!
//! 1. **Host binding** ([`uri_binding_matches`]): a value goes only to an origin (scheme, host, effective port)
//!    that one of the record's URIs names. A URI without a scheme counts as `https`; the port of a URI is its
//!    explicit port or the default of its scheme; subdomains match only a URI that starts with `*.`. Host names are
//!    compared after URL normalisation (case, trailing dot, punycode, IPv4 and IPv6 spellings).
//! 2. **Destination filter** ([`ip_blocked`], [`resolve_checked`]): loopback, private, link-local, shared and
//!    metadata addresses are refused, except an endpoint (host and port) that the record's own URI spells out. The
//!    name is resolved here, the answer is checked, and the connection goes to the checked address, so that a DNS
//!    answer that changes between the check and the connection (rebinding) cannot reach another address.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use reqwest::Url;

/// What a record URI looks like after parsing.
struct UriOrigin {
    scheme: &'static str,
    /// Normalised host (no brackets, no trailing dot). With `wildcard` this is the part after `*.`.
    host: String,
    port: u16,
    wildcard: bool,
}

fn default_port(scheme: &str) -> u16 {
    if scheme == "http" { 80 } else { 443 }
}

fn norm_host(h: &str) -> String {
    h.trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_lowercase()
}

fn parse_uri(raw: &str) -> Option<UriOrigin> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let full = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("https://{raw}")
    };
    // `*.` in the host is not a valid URL host: cut it out before parsing
    let (full, wildcard) = match full.split_once("://") {
        Some((s, rest)) => match rest.strip_prefix("*.") {
            Some(r) => (format!("{s}://{r}"), true),
            None => (full.clone(), false),
        },
        None => (full.clone(), false),
    };
    let u = Url::parse(&full).ok()?;
    let scheme = match u.scheme() {
        "http" => "http",
        "https" => "https",
        _ => return None,
    };
    let host = norm_host(u.host_str()?);
    if host.is_empty() {
        return None;
    }
    Some(UriOrigin {
        scheme,
        host,
        port: u.port().unwrap_or_else(|| default_port(scheme)),
        wildcard,
    })
}

/// The parts of `scheme://host[:port]` the binding compares; `None` for anything that is not a plain origin
/// (user information, a path, an unknown scheme).
fn parse_request(scheme: &str, req_host: &str) -> Option<(String, u16)> {
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    if req_host.contains(['@', '/', '\\', '?', '#']) || req_host.is_empty() {
        return None;
    }
    let u = Url::parse(&format!("{scheme}://{req_host}/")).ok()?;
    if !u.username().is_empty() || u.password().is_some() {
        return None;
    }
    let host = norm_host(u.host_str()?);
    let port = u.port().unwrap_or_else(|| default_port(&scheme));
    Some((host, port))
}

fn matches(uris: &[String], scheme: &str, req_host: &str, wildcard_ok: bool) -> bool {
    let Some((host, port)) = parse_request(scheme, req_host) else {
        return false;
    };
    let scheme = if scheme.eq_ignore_ascii_case("http") {
        "http"
    } else {
        "https"
    };
    uris.iter().filter_map(|u| parse_uri(u)).any(|o| {
        if o.scheme != scheme || o.port != port {
            return false;
        }
        if o.wildcard {
            wildcard_ok
                && host.len() > o.host.len() + 1
                && host.ends_with(&o.host)
                && host.as_bytes()[host.len() - o.host.len() - 1] == b'.'
                && host.parse::<IpAddr>().is_err()
        } else {
            o.host == host
        }
    })
}

/// The record has URIs and none of them admits the request origin (what the approval card warns about,
/// whether or not the host binding is on).
#[must_use]
pub fn uri_binding_mismatch(uris: &[String], scheme: &str, req_host: &str) -> bool {
    !uris.iter().all(|u| u.trim().is_empty()) && !matches(uris, scheme, req_host, true)
}

/// Host names of the record's URIs for the approval card: normalised, without duplicates, at most three.
#[must_use]
pub fn uri_hosts(uris: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for o in uris.iter().filter_map(|u| parse_uri(u)) {
        let h = if o.wildcard {
            format!("*.{}", o.host)
        } else {
            o.host
        };
        if !out.contains(&h) {
            out.push(h);
        }
        if out.len() == 3 {
            break;
        }
    }
    out
}

/// The origins of the record's URIs as `scheme://host[:port]` (the port only when it is not the default of the
/// scheme; `*.` kept for a wildcard), without duplicates, in the order of the URIs. For the explanation of a
/// refused address and for `find_items`: no user name, path, query or fragment of a URI is in it. A URI that is
/// not an http(s) address is shown as `scheme://authority` when it has one; one that has none is left out.
#[must_use]
pub fn uri_origins(uris: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in uris {
        let shown = if let Some(o) = parse_uri(raw) {
            let wild = if o.wildcard { "*." } else { "" };
            let host = if o.host.contains(':') {
                format!("[{}]", o.host)
            } else {
                o.host.clone()
            };
            let port = if o.port == default_port(o.scheme) {
                String::new()
            } else {
                format!(":{}", o.port)
            };
            format!("{}://{wild}{host}{port}", o.scheme)
        } else if let Some((scheme, rest)) = raw.trim().split_once("://") {
            // not an http(s) address: show `scheme://host[:port]` only when it is plainly that. Anything before
            // the last `@` is user information (a password may hold `/`, `?` or `#`), so the host is what follows
            // the last `@`, cut at the first delimiter; a text that is not a host name is left out
            let after_user = rest.rsplit_once('@').map_or(rest, |(_, h)| h);
            let authority = after_user.split(['/', '?', '#']).next().unwrap_or("");
            let plain_scheme = scheme.bytes().enumerate().all(|(i, c)| {
                c.is_ascii_alphabetic()
                    || (i > 0 && (c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.')))
            });
            let plain_host = authority.bytes().all(|c| {
                c.is_ascii_alphanumeric()
                    || matches!(c, b'.' | b'-' | b'_' | b':' | b'[' | b']' | b'*')
            });
            if scheme.is_empty() || authority.is_empty() || !plain_scheme || !plain_host {
                continue;
            }
            format!(
                "{}://{}",
                scheme.to_ascii_lowercase(),
                authority.to_lowercase()
            )
        } else {
            continue;
        };
        if !out.contains(&shown) {
            out.push(shown);
        }
    }
    out
}

/// The request origin (`scheme`, `host[:port]`) is one the record's URIs admit.
#[must_use]
pub fn uri_binding_matches(uris: &[String], scheme: &str, req_host: &str) -> bool {
    matches(uris, scheme, req_host, true)
}

/// The request endpoint is spelled out by a record URI exactly (no wildcard): the only case in which a private
/// or loopback destination is allowed.
#[must_use]
pub fn uri_names_endpoint(uris: &[String], scheme: &str, req_host: &str) -> bool {
    matches(uris, scheme, req_host, false)
}

fn v4_blocked(a: Ipv4Addr) -> bool {
    let o = a.octets();
    a.is_loopback()
        || a.is_private()
        || a.is_link_local()
        || a.is_unspecified()
        || a.is_broadcast()
        || a.is_multicast()
        || a.is_documentation()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0xc0) == 64) // 100.64.0.0/10 shared (also 100.100.100.200)
        || (o[0] == 192 && o[1] == 0 && o[2] == 0) // 192.0.0.0/24 (also 192.0.0.192)
        || (o[0] == 198 && (o[1] & 0xfe) == 18) // 198.18.0.0/15 benchmarking
        || o[0] >= 240
}

/// Whether the address is loopback, private, link-local, shared, multicast, unspecified or a cloud metadata
/// address (also when wrapped as IPv4-mapped, NAT64 or 6to4).
#[must_use]
pub fn ip_blocked(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => v4_blocked(a),
        IpAddr::V6(a) => {
            if let Some(v4) = a.to_ipv4_mapped() {
                return v4_blocked(v4);
            }
            let s = a.segments();
            // NAT64 64:ff9b::/96 and 6to4 2002::/16 carry an IPv4 address
            if s[0] == 0x0064 && s[1] == 0xff9b && s[2..6] == [0, 0, 0, 0] {
                let v4 = Ipv4Addr::new(
                    (s[6] >> 8) as u8,
                    (s[6] & 0xff) as u8,
                    (s[7] >> 8) as u8,
                    (s[7] & 0xff) as u8,
                );
                return v4_blocked(v4);
            }
            if s[0] == 0x2002 {
                let v4 = Ipv4Addr::new(
                    (s[1] >> 8) as u8,
                    (s[1] & 0xff) as u8,
                    (s[2] >> 8) as u8,
                    (s[2] & 0xff) as u8,
                );
                return v4_blocked(v4);
            }
            a.is_loopback()
                || a.is_unspecified()
                || a.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // fc00::/7 unique local (includes fd00::/8, fd00:ec2::254)
                || (s[0] & 0xffc0) == 0xfe80 // fe80::/10 link-local
                || (s[0] & 0xffc0) == 0xfec0 // fec0::/10 site-local
                || a == Ipv6Addr::LOCALHOST
        }
    }
}

/// Why a destination was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum NetError {
    /// Every address of the host is in a refused range.
    Blocked,
    /// The name did not resolve.
    NoHost,
}

/// Resolves the host of `u` and returns the addresses the connection may use. With `allow_private` no address is
/// refused. Literal IP hosts are checked without a lookup.
///
/// # Errors
/// [`NetError::Blocked`] when no allowed address is left, [`NetError::NoHost`] when the name does not resolve.
pub async fn resolve_checked(u: &Url, allow_private: bool) -> Result<Vec<SocketAddr>, NetError> {
    let port = u.port_or_known_default().unwrap_or(443);
    let addrs: Vec<SocketAddr> = match u.host() {
        Some(url::Host::Ipv4(a)) => vec![SocketAddr::new(IpAddr::V4(a), port)],
        Some(url::Host::Ipv6(a)) => vec![SocketAddr::new(IpAddr::V6(a), port)],
        Some(url::Host::Domain(d)) => {
            #[cfg(test)]
            if let Some(ips) = scripted_dns::answer(d) {
                return filter_addrs(
                    ips.into_iter()
                        .map(|ip| SocketAddr::new(ip, port))
                        .collect(),
                    allow_private,
                );
            }
            tokio::net::lookup_host((d, port))
                .await
                .map_err(|_| NetError::NoHost)?
                .collect()
        }
        None => return Err(NetError::NoHost),
    };
    filter_addrs(addrs, allow_private)
}

fn filter_addrs(addrs: Vec<SocketAddr>, allow_private: bool) -> Result<Vec<SocketAddr>, NetError> {
    if addrs.is_empty() {
        return Err(NetError::NoHost);
    }
    let ok: Vec<SocketAddr> = addrs
        .into_iter()
        .filter(|a| allow_private || !ip_blocked(a.ip()))
        .collect();
    if ok.is_empty() {
        Err(NetError::Blocked)
    } else {
        Ok(ok)
    }
}

/// Answers of a name server that the tests of the engine script: each lookup of a name takes the next answer, so a
/// test can make a name resolve to one address when it is checked and to another when it is used (DNS rebinding).
#[cfg(test)]
pub(crate) mod scripted_dns {
    use std::collections::HashMap;
    use std::net::IpAddr;
    use std::sync::{Mutex, PoisonError};

    #[derive(Default)]
    struct Script {
        answers: Vec<Vec<IpAddr>>,
        lookups: usize,
    }

    static SCRIPTS: Mutex<Option<HashMap<String, Script>>> = Mutex::new(None);

    /// The next answers for `name`; the last one repeats.
    pub(crate) fn script(name: &str, answers: Vec<Vec<IpAddr>>) {
        let mut g = SCRIPTS.lock().unwrap_or_else(PoisonError::into_inner);
        g.get_or_insert_with(HashMap::new).insert(
            name.to_string(),
            Script {
                answers,
                lookups: 0,
            },
        );
    }

    /// How many times the name was looked up.
    pub(crate) fn lookups(name: &str) -> usize {
        let g = SCRIPTS.lock().unwrap_or_else(PoisonError::into_inner);
        g.as_ref()
            .and_then(|m| m.get(name))
            .map_or(0, |s| s.lookups)
    }

    pub(super) fn answer(name: &str) -> Option<Vec<IpAddr>> {
        let mut g = SCRIPTS.lock().unwrap_or_else(PoisonError::into_inner);
        let s = g.as_mut()?.get_mut(name)?;
        let i = s.lookups.min(s.answers.len().saturating_sub(1));
        s.lookups += 1;
        s.answers.get(i).cloned()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn origins_show_scheme_host_and_port_and_never_user_information_a_path_or_a_query() {
        let o = |u: &[&str]| uri_origins(&u.iter().map(|s| (*s).to_string()).collect::<Vec<_>>());
        assert_eq!(
            o(&[
                "https://app.example.test:8443/login?x=SECRET-QUERY#frag",
                "https://user:SECRET-PW@other.example.test/x",
                "http://plain.example.test:80/",
                "*.wild.example.test",
                "https://app.example.test:8443/other",
            ]),
            [
                "https://app.example.test:8443",
                "https://other.example.test",
                "http://plain.example.test",
                "https://*.wild.example.test",
            ]
        );
        // a URI that is not an http(s) address: the host after the last `@`, whatever the password holds
        assert_eq!(
            o(&["postgres://app:pa#ss@db.example.test/prod"]),
            ["postgres://db.example.test"]
        );
        assert_eq!(
            o(&["postgres://app:pa/ss?x@db.example.test:5432/prod"]),
            ["postgres://db.example.test:5432"]
        );
        // what is not plainly a host name is left out, never cut and shown
        assert!(
            o(&[
                "foo bar://x",
                "ssh://us er@h ost/x",
                "otpauth://totp/a?secret=ABC",
                "ssh://@/x"
            ])
            .iter()
            .all(|s| !s.contains("secret"))
        );
        assert!(o(&["not a uri", ""]).is_empty());
        for shown in o(&[
            "https://user:SECRET-PW@other.example.test/x",
            "postgres://app:pa#ss@db.example.test/prod",
            "otpauth://totp/Name?secret=SECRET-SEED",
        ]) {
            assert!(
                !shown.contains("SECRET") && !shown.contains("pa#"),
                "{shown}"
            );
        }
    }

    use super::*;

    fn u(s: &str) -> Vec<String> {
        vec![s.to_string()]
    }

    #[test]
    fn binding_scheme_port_and_normalisation() {
        assert!(uri_binding_matches(
            &u("https://example.com/login"),
            "https",
            "example.com"
        ));
        assert!(uri_binding_matches(
            &u("https://example.com"),
            "https",
            "EXAMPLE.com"
        ));
        assert!(uri_binding_matches(
            &u("https://example.com"),
            "https",
            "example.com."
        ));
        assert!(uri_binding_matches(
            &u("https://example.com"),
            "https",
            "example.com:443"
        ));
        assert!(uri_binding_matches(
            &u("https://example.com:8443"),
            "https",
            "example.com:8443"
        ));
        assert!(uri_binding_matches(
            &u("example.com"),
            "https",
            "example.com"
        ));
        assert!(uri_binding_matches(
            &u("http://127.0.0.1:5000"),
            "http",
            "127.0.0.1:5000"
        ));
        assert!(uri_binding_matches(
            &u("https://[::1]:8080"),
            "https",
            "[::1]:8080"
        ));
        // IDN: both spellings meet in punycode
        assert!(uri_binding_matches(
            &u("https://пример.рф"),
            "https",
            "xn--e1afmkfd.xn--p1ai"
        ));
        assert!(uri_binding_matches(
            &u("https://xn--e1afmkfd.xn--p1ai"),
            "https",
            "пример.рф"
        ));
        // a different scheme, port or host
        assert!(!uri_binding_matches(
            &u("https://example.com"),
            "http",
            "example.com"
        ));
        assert!(!uri_binding_matches(
            &u("https://example.com"),
            "https",
            "example.com:8443"
        ));
        assert!(!uri_binding_matches(
            &u("https://example.com"),
            "https",
            "example.com:80"
        ));
        assert!(!uri_binding_matches(
            &u("https://example.com:8443"),
            "https",
            "example.com:9000"
        ));
        assert!(!uri_binding_matches(
            &u("https://example.com"),
            "https",
            "evil.example.org"
        ));
        assert!(!uri_binding_matches(
            &u("ssh://example.com"),
            "https",
            "example.com"
        ));
        // a bare host admits https only
        assert!(!uri_binding_matches(
            &u("example.com"),
            "http",
            "example.com"
        ));
        // no subdomains without a wildcard, no look-alikes
        assert!(!uri_binding_matches(
            &u("https://example.com"),
            "https",
            "a.example.com"
        ));
        assert!(!uri_binding_matches(
            &u("https://example.com"),
            "https",
            "example.com.evil.io"
        ));
        assert!(!uri_binding_matches(
            &u("https://example.com"),
            "https",
            "evilexample.com"
        ));
        // user information and path characters in the request host never match
        assert!(!uri_binding_matches(
            &u("https://example.com"),
            "https",
            "example.com@evil.io"
        ));
        assert!(!uri_binding_matches(
            &u("https://example.com"),
            "https",
            "evil.io@example.com"
        ));
        assert!(!uri_binding_matches(
            &u("https://example.com"),
            "https",
            "example.com\\@evil.io"
        ));
        // wildcard: subdomains only, never the base itself, never a look-alike
        assert!(uri_binding_matches(
            &u("https://*.example.com"),
            "https",
            "a.example.com"
        ));
        assert!(uri_binding_matches(
            &u("https://*.example.com"),
            "https",
            "b.a.example.com"
        ));
        assert!(!uri_binding_matches(
            &u("https://*.example.com"),
            "https",
            "example.com"
        ));
        assert!(!uri_binding_matches(
            &u("https://*.example.com"),
            "https",
            "evilexample.com"
        ));
        assert!(!uri_binding_matches(
            &u("https://*.example.com"),
            "http",
            "a.example.com"
        ));
        // decimal and hex IPv4 spellings are normalised before the comparison
        assert!(uri_binding_matches(
            &u("http://127.0.0.1:80"),
            "http",
            "2130706433"
        ));
    }

    #[test]
    fn endpoint_exception_is_exact() {
        assert!(uri_names_endpoint(
            &u("http://127.0.0.1:60277/"),
            "http",
            "127.0.0.1:60277"
        ));
        assert!(!uri_names_endpoint(
            &u("http://127.0.0.1:60277/"),
            "http",
            "127.0.0.1:60278"
        ));
        assert!(!uri_names_endpoint(
            &u("http://127.0.0.1:60277/"),
            "http",
            "localhost:60277"
        ));
        assert!(!uri_names_endpoint(
            &u("https://*.corp.example"),
            "https",
            "a.corp.example"
        ));
    }

    #[test]
    fn blocked_ranges() {
        for s in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "100.100.100.200",
            "192.0.0.192",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "::",
            "fe80::1",
            "fd00:ec2::254",
            "fd12::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
            "64:ff9b::7f00:1",
            "2002:7f00:1::1",
        ] {
            assert!(ip_blocked(s.parse().unwrap()), "{s}");
        }
        for s in [
            "8.8.8.8",
            "93.184.216.34",
            "172.32.0.1",
            "2606:4700::1111",
            "::ffff:8.8.8.8",
        ] {
            assert!(!ip_blocked(s.parse().unwrap()), "{s}");
        }
    }

    #[tokio::test]
    async fn literal_hosts_are_filtered_without_lookup() {
        let loop_u = Url::parse("http://127.0.0.1:9/").unwrap();
        assert_eq!(
            resolve_checked(&loop_u, false).await,
            Err(NetError::Blocked)
        );
        assert!(resolve_checked(&loop_u, true).await.is_ok());
        let meta = Url::parse("http://169.254.169.254/latest").unwrap();
        assert_eq!(resolve_checked(&meta, false).await, Err(NetError::Blocked));
        let v6 = Url::parse("http://[fd00:ec2::254]/").unwrap();
        assert_eq!(resolve_checked(&v6, false).await, Err(NetError::Blocked));
        let dec = Url::parse("http://2130706433/").unwrap();
        assert_eq!(resolve_checked(&dec, false).await, Err(NetError::Blocked));
    }

    #[tokio::test]
    async fn localhost_name_is_filtered_after_lookup() {
        let u = Url::parse("http://localhost:9/").unwrap();
        assert_eq!(resolve_checked(&u, false).await, Err(NetError::Blocked));
    }
}
