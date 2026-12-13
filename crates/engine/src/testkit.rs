//! Helpers for the tests of `engine` and `broker`: fake secrets, a scripted HTTP server, temporary directories,
//! a JSON-RPC client over a child process. Only compiled with the `testkit` feature; the values are made up.

#![allow(missing_docs, clippy::missing_panics_doc)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::encode::{base64, base64_std, hex, json_escape, query_escape, reverse_chars};
use crate::{
    Config, Decision, Engine, FakeApprover, FakeResolver, MemAuditor, MemDecisions, Settings,
    StaticSettings,
};

/// Made-up values (the tests hold no real secrets).
pub const T_PASSWORD: &str = "SPIKE-pw-12345";
pub const T_LOGIN: &str = "test-user";
pub const T_TOKEN: &str = "SPIKE-tok-AbC987xyz";
pub const T_SPECIAL: &str = "p&w|\"x^%y!<>$z'q";
pub const T_NOURI_PW: &str = "NOURI-pw-998877";
pub const T_NOURI_TOK: &str = "NOURI-tok-AbCdEf1";
pub const T_LOCKED_TOK: &str = "LOCKED-tok-77aa88bb";

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---------- temporary files ----------

/// Base directory for temporary files: `VW_MCP_BROKER_TMP`, or a folder in the system temporary directory.
#[must_use]
pub fn tmp_base() -> PathBuf {
    let d = std::env::var_os("VW_MCP_BROKER_TMP").map_or_else(
        || std::env::temp_dir().join("vaultwarden-mcp-broker-tests"),
        PathBuf::from,
    );
    std::fs::create_dir_all(&d).expect("create tmp base");
    dunce::canonicalize(&d).expect("canonicalize tmp base")
}

/// A directory removed on drop.
pub struct TmpDir(PathBuf);

impl TmpDir {
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }

    #[must_use]
    pub fn join(&self, p: impl AsRef<Path>) -> PathBuf {
        self.0.join(p)
    }
}

impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

#[must_use]
pub fn tmp_dir() -> TmpDir {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let d = tmp_base().join(format!("t{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).expect("create tmp dir");
    TmpDir(d)
}

/// `/` instead of `\`, for bash.
#[must_use]
pub fn fwd(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

#[must_use]
pub fn sha_hex(b: &[u8]) -> String {
    hex(&crate::sha256(b))
}

#[must_use]
pub fn trunc(s: &str, n: usize) -> String {
    if s.len() <= n {
        return s.to_string();
    }
    let mut k = n;
    while !s.is_char_boundary(k) {
        k -= 1;
    }
    format!("{}...", &s[..k])
}

// ---------- encodings of a value, as a server might echo it ----------

/// Nine encodings of `v`.
#[must_use]
pub fn encs(v: &str) -> Vec<(&'static str, String)> {
    vec![
        ("plain", v.to_string()),
        ("b64", base64_std(v.as_bytes())),
        ("b64url", base64(v.as_bytes(), true, false)),
        ("hex", hex(v.as_bytes())),
        ("url", query_escape(v)),
        ("upper", v.to_uppercase()),
        ("rev", reverse_chars(v)),
        ("json", json_escape(v)),
        (
            "spaced",
            v.chars().map(String::from).collect::<Vec<_>>().join(" "),
        ),
    ]
}

/// Plain, base64, hex, URL and reversed forms of every test value that is a secret.
#[must_use]
pub fn leak_check(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for v in [
        T_PASSWORD,
        T_TOKEN,
        T_SPECIAL,
        T_NOURI_PW,
        T_NOURI_TOK,
        T_LOCKED_TOK,
    ] {
        for (k, e) in [
            ("plain", v.to_string()),
            ("b64", base64_std(v.as_bytes())),
            ("hex", hex(v.as_bytes())),
            ("url", query_escape(v)),
            ("rev", reverse_chars(v)),
        ] {
            if e.len() >= 4 && text.contains(&e) {
                out.push(format!("{k}:{}", &v[..6]));
            }
        }
    }
    out
}

pub fn require_no_leak(what: &str, text: &str) {
    let l = leak_check(text);
    assert!(l.is_empty(), "{what}: leak {l:?} in {:?}", trunc(text, 300));
}

// ---------- scripted HTTP server (two origins, A and B) ----------

#[derive(Clone, Debug)]
pub struct ReqLog {
    pub who: &'static str,
    pub method: String,
    pub url: String,
    pub body: Vec<u8>,
    pub headers: Vec<(String, String)>,
}

impl ReqLog {
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

struct SrvShared {
    logs: Mutex<Vec<ReqLog>>,
    b_url: Mutex<String>,
}

pub struct TestSrv {
    pub a_url: String,
    pub b_url: String,
    shared: Arc<SrvShared>,
    rt: Option<tokio::runtime::Runtime>,
}

impl Drop for TestSrv {
    fn drop(&mut self) {
        if let Some(rt) = self.rt.take() {
            rt.shutdown_background();
        }
    }
}

impl TestSrv {
    #[must_use]
    pub fn new() -> Self {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("runtime");
        let shared = Arc::new(SrvShared {
            logs: Mutex::new(Vec::new()),
            b_url: Mutex::new(String::new()),
        });
        let mut urls = Vec::new();
        for who in ["A", "B"] {
            let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
            l.set_nonblocking(true).expect("nonblocking");
            urls.push(format!("http://{}", l.local_addr().expect("addr")));
            let sh = Arc::clone(&shared);
            rt.spawn(async move {
                let listener = TcpListener::from_std(l).expect("listener");
                loop {
                    let Ok((sock, _)) = listener.accept().await else {
                        break;
                    };
                    tokio::spawn(handle_conn(sock, who, Arc::clone(&sh)));
                }
            });
        }
        *lock(&shared.b_url) = urls[1].clone();
        TestSrv {
            a_url: urls[0].clone(),
            b_url: urls[1].clone(),
            shared,
            rt: Some(rt),
        }
    }

    #[must_use]
    pub fn log(&self) -> Vec<ReqLog> {
        lock(&self.shared.logs).clone()
    }

    #[must_use]
    pub fn log_for(&self, who: &str) -> usize {
        self.log().iter().filter(|l| l.who == who).count()
    }
}

impl Default for TestSrv {
    fn default() -> Self {
        Self::new()
    }
}

/// `host:port` of an `http://host:port` URL.
#[must_use]
pub fn host_of(url: &str) -> String {
    url.trim_start_matches("http://")
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or("")
        .to_string()
}

struct Resp {
    code: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        302 => "Found",
        307 => "Temporary Redirect",
        401 => "Unauthorized",
        404 => "Not Found",
        _ => "Status",
    }
}

fn jresp(code: u16, v: &Value, extra: &[(&str, String)]) -> Resp {
    let mut headers = vec![("Content-Type".to_string(), "application/json".to_string())];
    headers.extend(extra.iter().map(|(k, v)| ((*k).to_string(), v.clone())));
    let mut body = v.to_string().into_bytes();
    body.push(b'\n');
    Resp {
        code,
        headers,
        body,
    }
}

fn query_of(url: &str) -> (String, HashMap<String, String>) {
    let (path, q) = url.split_once('?').unwrap_or((url, ""));
    let mut m = HashMap::new();
    for kv in q.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
        m.insert(pct_decode(k), pct_decode(v));
    }
    (path.to_string(), m)
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 2;
                } else {
                    out.push(b'%');
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

async fn route(who: &'static str, log: &ReqLog, shared: &SrvShared) -> Resp {
    let (path, q) = query_of(&log.url);
    let auth = log.header("authorization").unwrap_or("").to_string();
    let body_text = String::from_utf8_lossy(&log.body).into_owned();
    match path.as_str() {
        "/bearer" => {
            if auth == format!("Bearer {T_TOKEN}") {
                jresp(200, &json!({"ok": "bearer"}), &[])
            } else {
                jresp(401, &json!({"error": "bad bearer", "got": auth}), &[])
            }
        }
        "/basic" => {
            if auth
                == format!(
                    "Basic {}",
                    base64_std(format!("{T_LOGIN}:{T_PASSWORD}").as_bytes())
                )
            {
                jresp(200, &json!({"ok": "basic"}), &[])
            } else {
                jresp(401, &json!({"error": "bad basic"}), &[])
            }
        }
        "/query" => {
            if q.get("token").map(String::as_str) == Some(T_TOKEN) {
                jresp(200, &json!({"ok": "query"}), &[])
            } else {
                jresp(
                    401,
                    &json!({"error": "bad query token", "got": q.get("token")}),
                    &[],
                )
            }
        }
        "/json" => {
            let j: Value = serde_json::from_slice(&log.body).unwrap_or(Value::Null);
            if j["password"] == json!(T_PASSWORD) {
                jresp(
                    200,
                    &json!({"ok": "json", "ct": log.header("content-type").unwrap_or("")}),
                    &[],
                )
            } else {
                jresp(401, &json!({"error": "bad json"}), &[])
            }
        }
        "/special" => {
            if log.header("x-v") == Some(T_SPECIAL) {
                jresp(200, &json!({"ok": "special"}), &[])
            } else {
                jresp(401, &json!({"error": "bad special"}), &[])
            }
        }
        "/echo" => {
            let enc = |v: &str| -> Value {
                Value::Object(
                    encs(v)
                        .into_iter()
                        .map(|(k, e)| (k.to_string(), Value::String(e)))
                        .collect(),
                )
            };
            jresp(
                200,
                &json!({
                    "received_auth": auth,
                    "received_query": log.url.split_once('?').map_or("", |x| x.1),
                    "received_body": body_text,
                    "echo": {"token": enc(T_TOKEN), "password": enc(T_PASSWORD)},
                    "text": format!("pw={T_PASSWORD} tok={T_TOKEN}"),
                }),
                &[
                    ("X-Echo-Token", T_TOKEN.to_string()),
                    ("X-Echo-B64", base64_std(T_TOKEN.as_bytes())),
                    ("Set-Cookie", format!("sid={T_TOKEN}; Path=/; HttpOnly")),
                    ("Set-Cookie", "other=plain1; Path=/".to_string()),
                ],
            )
        }
        "/redirect-other" => Resp {
            code: 302,
            headers: vec![("Location".into(), format!("{}/seen", lock(&shared.b_url)))],
            body: Vec::new(),
        },
        "/redirect-meta" => Resp {
            code: 302,
            headers: vec![(
                "Location".into(),
                "http://169.254.169.254/latest/meta-data/".into(),
            )],
            body: Vec::new(),
        },
        "/redirect-other-307" => Resp {
            code: 307,
            headers: vec![("Location".into(), format!("{}/seen", lock(&shared.b_url)))],
            body: Vec::new(),
        },
        "/redirect-same" => Resp {
            code: 302,
            headers: vec![("Location".into(), "/bearer".into())],
            body: Vec::new(),
        },
        "/seen" => {
            let hdr: String = log
                .headers
                .iter()
                .map(|(k, v)| format!("{k}:{v}\n"))
                .collect();
            let leaked = [
                T_TOKEN.to_string(),
                T_PASSWORD.to_string(),
                base64_std(T_TOKEN.as_bytes()),
            ]
            .iter()
            .any(|x| {
                hdr.contains(x.as_str())
                    || body_text.contains(x.as_str())
                    || log.url.contains(x.as_str())
            });
            jresp(
                200,
                &json!({
                    "who": who,
                    "has_authorization": !auth.is_empty(),
                    "has_x_api_key": log.header("x-api-key").is_some_and(|v| !v.is_empty()),
                    "has_cookie": log.header("cookie").is_some_and(|v| !v.is_empty()),
                    "method": log.method,
                    "body_len": log.body.len(),
                    "leaked": leaked,
                }),
                &[],
            )
        }
        "/big" => {
            let kb: usize = q
                .get("kb")
                .and_then(|s| s.parse().ok())
                .filter(|n| *n > 0)
                .unwrap_or(1024);
            let mut b = vec![b'A'; kb * 1024];
            let head = format!("{T_TOKEN}AAAA");
            b[..head.len()].copy_from_slice(head.as_bytes());
            Resp {
                code: 200,
                headers: vec![("Content-Type".into(), "text/plain".into())],
                body: b,
            }
        }
        "/bin" => Resp {
            code: 200,
            headers: vec![("Content-Type".into(), "application/octet-stream".into())],
            body: vec![0, 1, 2, 3, 255],
        },
        "/slow" => {
            let ms: u64 = q
                .get("ms")
                .and_then(|s| s.parse().ok())
                .filter(|n| *n > 0)
                .unwrap_or(5000);
            tokio::time::sleep(Duration::from_millis(ms)).await;
            jresp(200, &json!({"ok": "slow"}), &[])
        }
        "/n" => jresp(200, &json!({"n": q.get("i"), "auth": auth}), &[]),
        _ => jresp(404, &json!({"error": "not found"}), &[]),
    }
}

async fn handle_conn(mut sock: TcpStream, who: &'static str, shared: Arc<SrvShared>) {
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = vec![0u8; 64 * 1024];
    loop {
        // read the head
        let head_end = loop {
            if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break p;
            }
            match sock.read(&mut tmp).await {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&tmp[..n]),
            }
        };
        let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
        let mut lines = head.split("\r\n");
        let first = lines.next().unwrap_or("");
        let mut parts = first.split(' ');
        let method = parts.next().unwrap_or("").to_string();
        let url = parts.next().unwrap_or("/").to_string();
        let headers: Vec<(String, String)> = lines
            .filter_map(|l| {
                l.split_once(':')
                    .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
            })
            .collect();
        let clen: usize = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, v)| v.parse().ok())
            .unwrap_or(0);
        let chunked = headers.iter().any(|(k, v)| {
            k.eq_ignore_ascii_case("transfer-encoding") && v.to_lowercase().contains("chunked")
        });
        let body_start = head_end + 4;
        let body = if chunked {
            // minimal chunked decoder
            let mut out = Vec::new();
            let mut pos = body_start;
            loop {
                let line_end = loop {
                    if let Some(p) = buf[pos..].windows(2).position(|w| w == b"\r\n") {
                        break pos + p;
                    }
                    match sock.read(&mut tmp).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&tmp[..n]),
                    }
                };
                let size =
                    usize::from_str_radix(String::from_utf8_lossy(&buf[pos..line_end]).trim(), 16)
                        .unwrap_or(0);
                pos = line_end + 2;
                while buf.len() < pos + size + 2 {
                    match sock.read(&mut tmp).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&tmp[..n]),
                    }
                }
                out.extend_from_slice(&buf[pos..pos + size]);
                pos += size + 2;
                if size == 0 {
                    break;
                }
            }
            buf.drain(..pos);
            out
        } else {
            while buf.len() < body_start + clen {
                match sock.read(&mut tmp).await {
                    Ok(0) | Err(_) => return,
                    Ok(n) => buf.extend_from_slice(&tmp[..n]),
                }
            }
            let b = buf[body_start..body_start + clen].to_vec();
            buf.drain(..body_start + clen);
            b
        };
        let log = ReqLog {
            who,
            method,
            url,
            body,
            headers,
        };
        lock(&shared.logs).push(log.clone());
        let resp = route(who, &log, &shared).await;
        let mut out = format!("HTTP/1.1 {} {}\r\n", resp.code, reason(resp.code)).into_bytes();
        for (k, v) in &resp.headers {
            out.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
        }
        out.extend_from_slice(format!("Content-Length: {}\r\n\r\n", resp.body.len()).as_bytes());
        if log.method != "HEAD" {
            out.extend_from_slice(&resp.body);
        }
        if sock.write_all(&out).await.is_err() {
            return;
        }
    }
}

// ---------- engine fixture ----------

pub struct TEnv {
    pub engine: Arc<Engine>,
    pub resolver: Arc<FakeResolver>,
    pub approver: Arc<FakeApprover>,
    pub auditor: Arc<MemAuditor>,
    pub decisions: Arc<MemDecisions>,
    pub srv: TestSrv,
}

#[derive(Default)]
pub struct TOpt {
    pub settings: Option<Settings>,
    pub no_uri: bool,
    /// The two test servers are NOT put on the engine's list of reachable private endpoints (a call to a
    /// record without a URI is then refused as a loopback destination).
    pub strict_net: bool,
}

impl TEnv {
    #[must_use]
    pub fn new() -> Self {
        Self::with(&TOpt::default())
    }

    #[must_use]
    pub fn with(o: &TOpt) -> Self {
        let srv = TestSrv::new();
        let resolver = FakeResolver::new()
            .with_item(
                "sample-item",
                &[
                    ("password", T_PASSWORD),
                    ("login", T_LOGIN),
                    ("username", T_LOGIN),
                    ("token", T_TOKEN),
                    ("special", T_SPECIAL),
                    ("totp", "123456"),
                ],
            )
            .with_item("nouri", &[("password", T_NOURI_PW), ("token", T_NOURI_TOK)])
            .with_item("locked", &[("token", T_LOCKED_TOK)]);
        let resolver = if o.no_uri {
            resolver
        } else {
            resolver
                .with_uris("sample-item", &[srv.a_url.as_str(), srv.b_url.as_str()])
                .with_uris("locked", &["https://example.invalid/"])
        };
        let (resolver, approver, auditor, decisions) = (
            Arc::new(resolver),
            Arc::new(FakeApprover::new(Decision::AllowOnce)),
            Arc::new(MemAuditor::new()),
            Arc::new(MemDecisions::new()),
        );
        let mut cfg = Config {
            resolver: Some(resolver.clone()),
            approver: Some(approver.clone()),
            auditor: Some(auditor.clone()),
            decisions: Some(decisions.clone()),
            client: "test-agent".into(),
            approval_timeout: Some(Duration::from_secs(3)),
            allow_private_hosts: if o.strict_net {
                Vec::new()
            } else {
                // 127.0.0.1:1 is the dead endpoint of the connection-error test
                vec![
                    host_of(&srv.a_url),
                    host_of(&srv.b_url),
                    "127.0.0.1:1".into(),
                ]
            },
            ..Config::default()
        };
        if let Some(s) = o.settings {
            cfg.settings = Some(Arc::new(StaticSettings(s)));
        }
        TEnv {
            engine: Engine::new(cfg),
            resolver,
            approver,
            auditor,
            decisions,
            srv,
        }
    }

    pub async fn call(&self, tool: &str, args: Value) -> (String, bool) {
        self.engine
            .call_tool(tool, args.to_string().as_bytes())
            .await
    }

    #[must_use]
    pub fn audit_text(&self) -> String {
        serde_json::to_string(&self.auditor.events()).unwrap_or_default()
    }
}

impl Default for TEnv {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TEnv {
    fn drop(&mut self) {
        self.engine.close();
    }
}

/// `secrets.json` for the file provider (same records as [`TEnv`]).
#[must_use]
pub fn write_secrets_file(dir: &Path, srv: &TestSrv) -> PathBuf {
    let tbl = json!({
        "sample-item": {"password": T_PASSWORD, "login": T_LOGIN, "username": T_LOGIN, "token": T_TOKEN, "special": T_SPECIAL, "totp": "123456", "_uris": [srv.a_url, srv.b_url]},
        "nouri": {"password": T_NOURI_PW, "token": T_NOURI_TOK},
        "locked": {"token": T_LOCKED_TOK, "_hosts": ["example.invalid"]},
    });
    let p = dir.join("secrets.json");
    std::fs::write(&p, tbl.to_string()).expect("write secrets");
    p
}

// ---------- JSON-RPC client over a child process ----------

struct RpcShared {
    pend: Mutex<HashMap<String, mpsc::Sender<Vec<u8>>>>,
    lines: Mutex<Vec<Vec<u8>>>,
    lines_cv: Condvar,
    stderr: Mutex<Vec<u8>>,
    auto_reply: AtomicBool,
    done: AtomicBool,
}

pub struct RpcClient {
    child: Child,
    stdin: Arc<Mutex<Option<std::process::ChildStdin>>>,
    sh: Arc<RpcShared>,
    next_id: AtomicU64,
    pub exited: bool,
}

impl RpcClient {
    /// Starts `program args` with extra environment variables. `auto_reply`: answer the server's own requests
    /// (roots/list and the like) with an empty result.
    #[must_use]
    pub fn start(
        program: &Path,
        args: &[String],
        env: &[(String, String)],
        auto_reply: bool,
    ) -> RpcClient {
        Self::start_with(program, args, env, auto_reply, false)
    }

    /// Like [`RpcClient::start`]; with `clear_env` the child gets only `env` (a trimmed environment, as some MCP
    /// clients give).
    #[must_use]
    pub fn start_with(
        program: &Path,
        args: &[String],
        env: &[(String, String)],
        auto_reply: bool,
        clear_env: bool,
    ) -> RpcClient {
        let mut cmd = Command::new(program);
        if clear_env {
            cmd.env_clear();
        }
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("spawn child");
        let stdin = child.stdin.take();
        let out = child.stdout.take().expect("stdout");
        let err = child.stderr.take().expect("stderr");
        let sh = Arc::new(RpcShared {
            pend: Mutex::new(HashMap::new()),
            lines: Mutex::new(Vec::new()),
            lines_cv: Condvar::new(),
            stderr: Mutex::new(Vec::new()),
            auto_reply: AtomicBool::new(auto_reply),
            done: AtomicBool::new(false),
        });
        let client = RpcClient {
            child,
            stdin: Arc::new(Mutex::new(stdin)),
            sh: Arc::clone(&sh),
            next_id: AtomicU64::new(1),
            exited: false,
        };
        let sh2 = Arc::clone(&sh);
        let stdin_for_reply = Arc::clone(&client.stdin);
        std::thread::spawn(move || {
            let mut rd = BufReader::with_capacity(1 << 20, out);
            let mut line = Vec::new();
            loop {
                line.clear();
                match rd.read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                let raw: Vec<u8> = line.strip_suffix(b"\n").unwrap_or(&line).to_vec();
                lock(&sh2.lines).push(raw.clone());
                sh2.lines_cv.notify_all();
                let Ok(v) = serde_json::from_slice::<Value>(&raw) else {
                    continue;
                };
                let has_method = v.get("method").is_some();
                if let (Some(id), false) = (v.get("id"), has_method)
                    && let Some(tx) = lock(&sh2.pend).get(&id.to_string())
                {
                    let _ = tx.send(raw);
                    continue;
                }
                if has_method && v.get("id").is_some() && sh2.auto_reply.load(Ordering::SeqCst) {
                    let reply = format!(
                        r#"{{"jsonrpc":"2.0","id":{},"result":{{"roots":[]}}}}"#,
                        v["id"]
                    );
                    if let Some(w) = lock(&stdin_for_reply).as_mut() {
                        let _ = w.write_all(format!("{reply}\n").as_bytes());
                    }
                }
            }
            sh2.done.store(true, Ordering::SeqCst);
            sh2.lines_cv.notify_all();
        });
        let sh3 = Arc::clone(&sh);
        std::thread::spawn(move || {
            let mut rd = BufReader::new(err);
            let mut line = Vec::new();
            loop {
                line.clear();
                match rd.read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => lock(&sh3.stderr).extend_from_slice(&line),
                }
            }
        });
        client
    }

    #[must_use]
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn send_raw(&self, b: &[u8]) {
        if let Some(w) = lock(&self.stdin).as_mut() {
            let mut line = b.to_vec();
            line.push(b'\n');
            let _ = w.write_all(&line);
            let _ = w.flush();
        }
    }

    /// Registers a pending id for a request sent with [`RpcClient::send_raw`].
    #[must_use]
    pub fn expect(&self, id: &str) -> mpsc::Receiver<Vec<u8>> {
        let (tx, rx) = mpsc::channel();
        lock(&self.sh.pend).insert(id.to_string(), tx);
        rx
    }

    pub fn request(&self, method: &str, params: &Value) -> String {
        self.request_timeout(Duration::from_secs(60), method, params)
    }

    pub fn request_timeout(&self, d: Duration, method: &str, params: &Value) -> String {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let rx = self.expect(&id.to_string());
        let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        self.send_raw(msg.to_string().as_bytes());
        match rx.recv_timeout(d) {
            Ok(r) => String::from_utf8_lossy(&r).into_owned(),
            Err(_) => panic!("no answer to {method} in {d:?}; stderr: {}", self.stderr()),
        }
    }

    pub fn initialize(&self) -> Value {
        let r = self.request(
            "initialize",
            &json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test-agent", "version": "1"}}),
        );
        self.send_raw(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        serde_json::from_str::<Value>(&r)
            .map(|v| v["result"].clone())
            .unwrap_or(Value::Null)
    }

    /// Text of the result and the error flag.
    pub fn call_tool(&self, name: &str, args: &Value) -> (String, bool) {
        parse_tool_result(&self.request("tools/call", &json!({"name": name, "arguments": args})))
    }

    pub fn wait_lines(&self, n: usize) {
        let dl = Instant::now() + Duration::from_secs(30);
        let mut g = lock(&self.sh.lines);
        while g.len() < n {
            let left = dl.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero(),
                "expected {n} lines, got {}; stderr: {}",
                g.len(),
                self.stderr()
            );
            g = self
                .sh
                .lines_cv
                .wait_timeout(g, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    #[must_use]
    pub fn all_lines(&self) -> Vec<Vec<u8>> {
        lock(&self.sh.lines).clone()
    }

    #[must_use]
    pub fn stderr(&self) -> String {
        String::from_utf8_lossy(&lock(&self.sh.stderr)).into_owned()
    }

    /// Closes stdin, waits for the process (20 s at most) and returns its exit code.
    pub fn exit_code(&mut self) -> i32 {
        *lock(&self.stdin) = None;
        let dl = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(st) = self.child.try_wait().expect("try_wait") {
                self.exited = true;
                // let the reader threads drain
                let t0 = Instant::now();
                while !self.sh.done.load(Ordering::SeqCst) && t0.elapsed() < Duration::from_secs(2)
                {
                    std::thread::sleep(Duration::from_millis(10));
                }
                return st.code().unwrap_or(-1);
            }
            assert!(Instant::now() < dl, "process did not exit in 20 s");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Kills the process hard (no chance to clean up).
    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.exited = true;
    }
}

impl Drop for RpcClient {
    fn drop(&mut self) {
        if self.exited {
            return;
        }
        *lock(&self.stdin) = None;
        let dl = Instant::now() + Duration::from_secs(5);
        while Instant::now() < dl {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Joined text of a tool result (`rpc-error: ...` for a JSON-RPC error) and the error flag.
#[must_use]
pub fn parse_tool_result(raw: &str) -> (String, bool) {
    let v: Value =
        serde_json::from_str(raw).unwrap_or_else(|e| panic!("not JSON: {e}: {}", trunc(raw, 200)));
    if let Some(e) = v.get("error") {
        return (
            format!("rpc-error: {}", e["message"].as_str().unwrap_or("")),
            true,
        );
    }
    let text: String = v["result"]["content"]
        .as_array()
        .map(|a| a.iter().filter_map(|c| c["text"].as_str()).collect())
        .unwrap_or_default();
    (text, v["result"]["isError"].as_bool().unwrap_or(false))
}

/// Path of an example binary built next to the test binary (`target/debug/examples/<name>`).
#[must_use]
pub fn example_path(name: &str) -> PathBuf {
    let exe = std::env::current_exe().expect("current_exe");
    let dir = exe.parent().and_then(Path::parent).expect("target dir");
    let mut p = dir.join("examples").join(name);
    if cfg!(windows) {
        p.set_extension("exe");
    }
    p
}
