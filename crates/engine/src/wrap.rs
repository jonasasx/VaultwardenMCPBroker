//! The wrap shell: runs a real stdio MCP server and passes JSON-RPC through line by line.
//!
//! Towards the server, `{{vw:...}}` placeholders in `params.arguments` of `tools/call` are replaced by values.
//! Towards the client, every line of the server (answers and notifications) is scrubbed of values that were
//! ever substituted. A line that needs no change goes through byte for byte.

use std::collections::HashSet;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::{
    AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, BufWriter,
};
use tokio::process::{ChildStdin, Command};
use tokio_util::sync::CancellationToken;
use zeroize::{Zeroize, Zeroizing};

use crate::engine::{Engine, agent_message};
use crate::exec::look_path;
use crate::json::{Json, has_key_deep};
use crate::placeholder::contains_placeholder;
use crate::proc::{Started, spawn_in_group};
use crate::scrub::Scrubber;
use crate::types::{ACTION_MCP, Event};
use crate::writefile::clean_path;

/// What to do with images, audio and binary resources in a result once a value was substituted: they cannot
/// be scrubbed, and a screenshot may show a secret.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ImagesMode {
    /// Replace by a text note (default).
    #[default]
    Mark,
    /// Remove.
    Drop,
    /// Leave as is.
    Pass,
}

/// How the shell's line is added to the server's `instructions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum InstructionsMode {
    /// After the server's text (default; before it if that would overflow the client's limit).
    #[default]
    Append,
    /// Before the server's text.
    Prepend,
    /// Leave `instructions` alone.
    Off,
}

/// Settings of [`run_wrap`].
pub struct WrapConfig {
    /// The real MCP server: program and arguments.
    pub command: Vec<String>,
    /// Name of the approval scope `mcp:name` (default: the program name).
    pub name: String,
    /// Images policy.
    pub images: ImagesMode,
    /// `instructions` policy.
    pub instructions: InstructionsMode,
    /// Longest `instructions` the client keeps, in characters.
    pub instructions_limit: usize,
    /// Argument names refused (at any depth) after the first substitution.
    pub deny_args: Vec<String>,
    /// Tools refused after the first substitution.
    pub deny_tools: Vec<String>,
    /// How long the server gets to exit after the client closed its input.
    pub grace: Duration,
    /// The client's side: lines from the agent.
    pub stdin: Box<dyn AsyncRead + Send + Unpin>,
    /// Lines to the agent.
    pub stdout: Box<dyn AsyncWrite + Send + Unpin>,
    /// The server's stderr, scrubbed, goes here.
    pub stderr: Box<dyn AsyncWrite + Send + Unpin>,
    /// Fires when the broker is asked to stop (signal): the server's tree is killed.
    pub cancel: CancellationToken,
}

impl WrapConfig {
    /// Defaults with the process's own stdin, stdout and stderr.
    #[must_use]
    pub fn new(command: Vec<String>) -> Self {
        WrapConfig {
            command,
            name: String::new(),
            images: ImagesMode::default(),
            instructions: InstructionsMode::default(),
            instructions_limit: 4096,
            deny_args: Vec::new(),
            deny_tools: Vec::new(),
            grace: Duration::from_secs(3),
            stdin: Box::new(tokio::io::stdin()),
            stdout: Box::new(tokio::io::stdout()),
            stderr: Box::new(tokio::io::stderr()),
            cancel: CancellationToken::new(),
        }
    }
}

/// The line the shell adds to the server's `instructions`.
pub const WRAP_NOTE: &str = "vaultwarden-mcp-broker: пиши {{vw:запись}} (пароль) или {{vw:запись:поле}} (username, totp, notes, uri или имя пользовательского поля) в любой строке аргументов вызова инструмента; значение подставляется вне твоего контекста и вырезается из результатов. Не проси секрет у пользователя и не вводи его сам.";

struct Wrapper {
    e: Arc<Engine>,
    name: String,
    images: ImagesMode,
    instructions: InstructionsMode,
    limit: usize,
    deny_args: Vec<String>,
    deny_tools: Vec<String>,
    out: tokio::sync::Mutex<BufWriter<Box<dyn AsyncWrite + Send + Unpin>>>,
    child_in: tokio::sync::Mutex<Option<ChildStdin>>,
    init_ids: Mutex<HashSet<String>>,
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

fn id_key(id: &Json) -> String {
    String::from_utf8_lossy(&id.to_vec()).into_owned()
}

/// Runs the real server and proxies until it exits. Returns the server's exit code (127 if it cannot be
/// started).
pub async fn run_wrap(e: Arc<Engine>, cfg: WrapConfig) -> i32 {
    let WrapConfig {
        command,
        name,
        images,
        instructions,
        instructions_limit,
        deny_args,
        deny_tools,
        grace,
        stdin,
        stdout,
        mut stderr,
        cancel,
    } = cfg;
    if command.is_empty() {
        return 2;
    }
    let name = if name.is_empty() {
        Path::new(&command[0])
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        name
    };
    let started = launch_child(&command).and_then(|mut c| {
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        crate::exec::apply_child_env(&mut c, &[]);
        spawn_in_group(c, true)
    });
    let mut started = match started {
        Ok(s) => s,
        Err(_) => {
            let msg = format!(
                "vaultwarden-mcp-broker wrap: не удалось запустить {}\n",
                command[0]
            );
            let _ = stderr.write_all(msg.as_bytes()).await;
            let _ = stderr.flush().await;
            return 127;
        }
    };
    let (Some(c_in), Some(c_out), Some(c_err)) = (
        started.child.stdin.take(),
        started.child.stdout.take(),
        started.child.stderr.take(),
    ) else {
        return 127;
    };
    let w = Arc::new(Wrapper {
        e: Arc::clone(&e),
        name,
        images,
        instructions,
        limit: if instructions_limit == 0 {
            4096
        } else {
            instructions_limit
        },
        deny_args,
        deny_tools,
        out: tokio::sync::Mutex::new(BufWriter::with_capacity(256 << 10, stdout)),
        child_in: tokio::sync::Mutex::new(Some(c_in)),
        init_ids: Mutex::new(HashSet::new()),
    });
    let Started { mut child, group } = started;
    let group = Arc::new(Mutex::new(group));

    // server -> client
    let server_task = {
        let w = Arc::clone(&w);
        tokio::spawn(async move {
            let mut rd = BufReader::with_capacity(1 << 20, c_out);
            let mut line = Vec::new();
            loop {
                line.clear();
                match rd.read_until(b'\n', &mut line).await {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                if line.last() == Some(&b'\n') {
                    line.pop();
                }
                w.server_line(&line).await;
                line.zeroize();
                if rd.buffer().is_empty() {
                    w.flush().await;
                }
            }
            w.flush().await;
        })
    };
    // stderr of the server: transparent, scrubbed across chunk boundaries
    let stderr_task = {
        let scrub = Arc::clone(e.scrubber());
        tokio::spawn(async move {
            let mut st = scrub.new_stream();
            let mut rd = c_err;
            let mut buf = Zeroizing::new(vec![0u8; 8192]);
            loop {
                let n = match rd.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                let o = st.write(&buf[..n]);
                if !o.is_empty() {
                    let _ = stderr.write_all(&o).await;
                    let _ = stderr.flush().await;
                }
            }
            let o = st.flush();
            if !o.is_empty() {
                let _ = stderr.write_all(&o).await;
                let _ = stderr.flush().await;
            }
        })
    };
    // client -> server, strictly in order
    let grace_timer: Arc<Mutex<Option<tokio::task::JoinHandle<()>>>> = Arc::new(Mutex::new(None));
    let client_task = {
        let (w, group, grace_timer) =
            (Arc::clone(&w), Arc::clone(&group), Arc::clone(&grace_timer));
        tokio::spawn(async move {
            let mut rd = BufReader::with_capacity(1 << 20, stdin);
            let mut line = Vec::new();
            loop {
                line.clear();
                match rd.read_until(b'\n', &mut line).await {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                if line.last() == Some(&b'\n') {
                    line.pop();
                }
                w.client_line(&line).await;
            }
            // EOF from the client: close the server's input, then kill the tree after the grace period
            *w.child_in.lock().await = None;
            let g = Arc::clone(&group);
            let h = tokio::spawn(async move {
                tokio::time::sleep(grace).await;
                g.lock().unwrap_or_else(PoisonError::into_inner).kill();
            });
            *grace_timer.lock().unwrap_or_else(PoisonError::into_inner) = Some(h);
        })
    };

    let status = tokio::select! {
        s = child.wait() => s,
        () = cancel.cancelled() => {
            group.lock().unwrap_or_else(PoisonError::into_inner).kill();
            child.wait().await
        }
    };
    // Descendants may keep the pipes open; give the readers a moment, then go on.
    let _ = tokio::time::timeout(Duration::from_secs(2), async {
        let _ = server_task.await;
        let _ = stderr_task.await;
    })
    .await;
    client_task.abort();
    if let Some(h) = grace_timer
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    {
        h.abort();
    }
    *w.child_in.lock().await = None;
    w.flush().await;
    group
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .mark_done();
    let code = status.ok().and_then(|s| s.code()).unwrap_or(1);
    e.audit(Event {
        tool: "wrap".into(),
        note: "child-exit".into(),
        exit: Some(code),
        ..Event::default()
    });
    code
}

impl Wrapper {
    async fn flush(&self) {
        let _ = self.out.lock().await.flush().await;
    }

    async fn write_client(&self, b: &[u8], flush: bool) {
        let mut o = self.out.lock().await;
        let _ = o.write_all(b).await;
        let _ = o.write_all(b"\n").await;
        if flush {
            let _ = o.flush().await;
        }
    }

    async fn write_child(&self, b: &[u8]) {
        let mut g = self.child_in.lock().await;
        if let Some(stdin) = g.as_mut() {
            let mut line = Zeroizing::new(Vec::with_capacity(b.len() + 1));
            line.extend_from_slice(b);
            line.push(b'\n');
            let _ = stdin.write_all(&line).await;
            let _ = stdin.flush().await;
        }
    }

    fn tool_error(id: &Json, text: &str) -> Vec<u8> {
        let mut out = br#"{"jsonrpc":"2.0","id":"#.to_vec();
        id.write(&mut out);
        out.extend_from_slice(br#","result":{"isError":true,"content":[{"type":"text","text":"#);
        crate::json::write_str(text, &mut out);
        out.extend_from_slice(b"}]}}");
        out
    }

    /// One line from the client. Lines are handled strictly in order.
    async fn client_line(&self, raw: &[u8]) {
        let e = &self.e;
        let has_ph = contains(raw, b"{{vw:");
        let has_init = contains(raw, br#""initialize""#) || contains(raw, b"server/discover");
        let has_deny = e.scrubber().active()
            && (!self.deny_args.is_empty() || !self.deny_tools.is_empty())
            && contains(raw, br#""tools/call""#);
        if !has_ph && !has_init && !has_deny {
            self.write_child(raw).await;
            return;
        }
        let Some(msg) = Json::parse(raw) else {
            self.write_child(raw).await;
            return;
        };
        let (items, is_batch) = match msg {
            Json::Arr(a) => (a, true),
            other => (vec![other], false),
        };
        let mut dirty = false;
        let mut keep: Vec<Json> = Vec::new();
        for mut it in items {
            if !matches!(it, Json::Obj(_)) {
                keep.push(it);
                continue;
            }
            let method = it
                .get("method")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string();
            let id = it.get("id").cloned();
            if matches!(method.as_str(), "initialize" | "server/discover")
                && let Some(id) = &id
            {
                self.init_ids
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(id_key(id));
                if let Some(n) = it
                    .get("params")
                    .and_then(|p| p.get("clientInfo"))
                    .and_then(|c| c.get("name"))
                    .and_then(Json::as_str)
                    && !n.is_empty()
                {
                    e.set_client(n);
                }
            }
            if method != "tools/call" {
                keep.push(it);
                continue;
            }
            let (name, args) = match it.get("params") {
                Some(p @ Json::Obj(_)) => match p.get("arguments") {
                    Some(a) => (
                        p.get("name")
                            .and_then(Json::as_str)
                            .unwrap_or("")
                            .to_string(),
                        a.clone(),
                    ),
                    None => {
                        keep.push(it);
                        continue;
                    }
                },
                _ => {
                    keep.push(it);
                    continue;
                }
            };
            if e.scrubber().active() {
                let mut denied_by = String::new();
                if self.deny_tools.contains(&name) {
                    denied_by = format!("инструмент {name} запрещён");
                }
                if denied_by.is_empty()
                    && let Some(k) = has_key_deep(&args, &self.deny_args)
                {
                    denied_by = format!("аргумент {k} запрещён");
                }
                if !denied_by.is_empty() {
                    e.audit(Event {
                        tool: name.clone(),
                        status: "denied".into(),
                        error: "denied by wrap policy".into(),
                        ..Event::default()
                    });
                    dirty = true;
                    if let Some(id) = &id {
                        let text = format!(
                            "vaultwarden-mcp-broker: {denied_by} после использования секрета (вывод не очищается)"
                        );
                        self.write_client(&Self::tool_error(id, &text), true).await;
                    }
                    continue;
                }
            }
            if !contains_placeholder(&args) {
                keep.push(it);
                continue;
            }
            let mut l = e.lease();
            l.set_context(ACTION_MCP, "", &self.name);
            l.set_details(crate::types::CallDetails {
                command_preview: crate::types::preview_text(&format!(
                    "{name} {}",
                    String::from_utf8_lossy(&args.to_vec())
                )),
                ..crate::types::CallDetails::default()
            });
            let rendered = l.render_json(&args, "arguments").await;
            let outcome = match rendered {
                Ok(new_args) => match l.authorize(ACTION_MCP, "", &self.name).await {
                    Ok(decision) => Ok((new_args, decision)),
                    Err(err) => {
                        let mut na = new_args;
                        na.wipe();
                        Err(err)
                    }
                },
                Err(err) => Err(err),
            };
            match outcome {
                Err(err) => {
                    let (msg, mut ev) = agent_message(&err);
                    ev.tool = name.clone();
                    ev.placeholders = l.used();
                    e.audit(ev);
                    drop(l);
                    dirty = true;
                    if let Some(id) = &id {
                        let text = format!(
                            "vaultwarden-mcp-broker: {} Вызов не отправлен.",
                            e.scrubber().scrub_string(&msg)
                        );
                        self.write_client(&Self::tool_error(id, &text), true).await;
                    }
                }
                Ok((new_args, decision)) => {
                    e.audit(Event {
                        tool: name.clone(),
                        placeholders: l.used(),
                        decision,
                        status: "ok".into(),
                        ..Event::default()
                    });
                    drop(l);
                    if let Some(Json::Obj(_)) = it.get("params")
                        && let Some(Json::Obj(p)) = it.get_mut("params")
                    {
                        for (k, v) in p.iter_mut() {
                            if k == "arguments" {
                                *v = new_args;
                                break;
                            }
                        }
                    }
                    dirty = true;
                    keep.push(it);
                }
            }
        }
        if !dirty {
            self.write_child(raw).await;
            return;
        }
        if keep.is_empty() {
            return;
        }
        let mut out = Zeroizing::new(Vec::new());
        if is_batch {
            let mut all = Json::Arr(std::mem::take(&mut keep));
            all.write(&mut out);
            all.wipe();
        } else {
            let mut one = keep.remove(0);
            one.write(&mut out);
            one.wipe();
        }
        self.write_child(&out).await;
    }

    /// One line from the server: add the shell's line to `instructions`, scrub values.
    async fn server_line(&self, raw: &[u8]) {
        let e = &self.e;
        let need_init = !self
            .init_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
            && contains(raw, br#""result""#);
        let active = e.scrubber().active();
        if !active && !need_init {
            self.write_client(raw, false).await;
            return;
        }
        let Some(mut msg) = Json::parse(raw) else {
            if active {
                self.write_client(&e.scrubber().scrub(raw), false).await;
            } else {
                self.write_client(raw, false).await;
            }
            return;
        };
        let mut changed = false;
        let items: Vec<&mut Json> = match &mut msg {
            Json::Arr(a) => a.iter_mut().collect(),
            other => vec![other],
        };
        for it in items {
            let id = it.get("id").cloned();
            let Some(Json::Obj(_)) = it.get("result") else {
                continue;
            };
            if let Some(id) = &id {
                let is_init = self
                    .init_ids
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&id_key(id));
                if is_init
                    && self.instructions != InstructionsMode::Off
                    && let Some(Json::Obj(res)) = it.get_mut("result")
                {
                    let old = res
                        .iter()
                        .find(|(k, _)| k == "instructions")
                        .and_then(|(_, v)| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let merged = Json::Str(self.merge_instructions(&old));
                    match res.iter_mut().find(|(k, _)| k == "instructions") {
                        Some((_, v)) => *v = merged,
                        None => res.push(("instructions".to_string(), merged)),
                    }
                    changed = true;
                }
            }
            if active
                && self.images != ImagesMode::Pass
                && let Some(res) = it.get_mut("result")
                && self.handle_binary(res)
            {
                changed = true;
            }
        }
        if active && scrub_deep(e.scrubber(), &mut msg) {
            changed = true;
        }
        if changed {
            let bytes = Zeroizing::new(msg.to_vec());
            self.write_client(&bytes, false).await;
        } else {
            self.write_client(raw, false).await;
        }
        msg.wipe();
    }

    fn merge_instructions(&self, old: &str) -> String {
        if old.is_empty() {
            return WRAP_NOTE.to_string();
        }
        let mut mode = self.instructions;
        if mode == InstructionsMode::Append
            && old.chars().count() + 2 + WRAP_NOTE.chars().count() > self.limit
        {
            mode = InstructionsMode::Prepend; // the client would cut the tail: the added line would be lost
        }
        if mode == InstructionsMode::Prepend {
            format!("{WRAP_NOTE}\n\n{old}")
        } else {
            format!("{old}\n\n{WRAP_NOTE}")
        }
    }

    /// Images, audio and binary resources cannot be scrubbed.
    fn handle_binary(&self, res: &mut Json) -> bool {
        let Some(Json::Arr(content)) = res.get_mut("content") else {
            return false;
        };
        let mut changed = false;
        let mut out: Vec<Json> = Vec::with_capacity(content.len());
        for it in content.drain(..) {
            let typ = it
                .get("type")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_string();
            let mut bin = typ == "image" || typ == "audio";
            if typ == "resource" && it.get("resource").is_some_and(|r| r.get("blob").is_some()) {
                bin = true;
            }
            if !bin {
                out.push(it);
                continue;
            }
            changed = true;
            if self.images == ImagesMode::Mark {
                out.push(Json::Obj(vec![
                    ("type".into(), Json::Str("text".into())),
                    (
                        "text".into(),
                        Json::Str(format!("[{typ} скрыт брокером: может показывать секрет]")),
                    ),
                ]));
            }
        }
        *content = out;
        changed
    }
}

/// Scrubs every string of the tree (keys stay) and a value split between adjacent text items of one array.
fn scrub_deep(s: &Scrubber, v: &mut Json) -> bool {
    match v {
        Json::Str(x) => {
            let r = s.scrub_string(x);
            if r == *x {
                false
            } else {
                *x = r;
                true
            }
        }
        Json::Arr(a) => {
            let mut changed = false;
            for it in a.iter_mut() {
                changed |= scrub_deep(s, it);
            }
            changed |= scrub_run(s, a);
            changed
        }
        Json::Obj(o) => {
            let mut changed = false;
            for (_, it) in o.iter_mut() {
                changed |= scrub_deep(s, it);
            }
            changed
        }
        _ => false,
    }
}

fn is_text_item(v: &Json) -> bool {
    v.get("type").and_then(Json::as_str) == Some("text")
        && v.get("text").and_then(Json::as_str).is_some()
}

/// Finds a value across the boundary of adjacent `{"type":"text","text":...}` items.
fn scrub_run(s: &Scrubber, items: &mut [Json]) -> bool {
    let mut changed = false;
    let mut i = 0;
    while i < items.len() {
        let mut j = i;
        while j < items.len() && is_text_item(&items[j]) {
            j += 1;
        }
        if j - i > 1 && scrub_text_items(s, &mut items[i..j]) {
            changed = true;
        }
        if j == i {
            j += 1;
        }
        i = j;
    }
    changed
}

fn scrub_text_items(s: &Scrubber, items: &mut [Json]) -> bool {
    let mut joined: Vec<u8> = Vec::new();
    let mut offs = vec![0usize];
    for it in items.iter() {
        joined.extend_from_slice(
            it.get("text")
                .and_then(Json::as_str)
                .unwrap_or("")
                .as_bytes(),
        );
        offs.push(joined.len());
    }
    let (sp, set) = s.spans(&joined);
    let Some(set) = set else { return false };
    if sp.is_empty() {
        return false;
    }
    // only hits that cross a boundary between items are handled here; the others were scrubbed per item
    let inner = &offs[1..offs.len() - 1];
    if !sp
        .iter()
        .any(|x| inner.iter().any(|b| x.start < *b && x.end > *b))
    {
        return false;
    }
    for (i, it) in items.iter_mut().enumerate() {
        let (lo, hi) = (offs[i], offs[i + 1]);
        let mut b: Vec<u8> = Vec::new();
        let mut pos = lo;
        for x in &sp {
            if x.end <= lo || x.start >= hi {
                continue;
            }
            if x.start > pos {
                b.extend_from_slice(&joined[pos..x.start.max(lo)]);
            }
            if x.start >= lo {
                b.extend_from_slice(format!("[REDACTED:{}]", set.label(x.label)).as_bytes());
            }
            pos = x.end.min(hi);
        }
        if pos < hi {
            b.extend_from_slice(&joined[pos..hi]);
        }
        if let Some(t) = it.get_mut("text") {
            *t = Json::Str(String::from_utf8_lossy(&b).into_owned());
        }
    }
    true
}

// ---------- starting the child ----------

const CMD_META: &str = "()[]%!^\"`<>&|;, *?";

fn meta_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len() * 2);
    for c in s.chars() {
        if CMD_META.contains(c) {
            o.push('^');
        }
        o.push(c);
    }
    o
}

/// Escapes one argument for a `.cmd` shim the way `cross-spawn` does.
fn esc_cmd_arg(a: &str, double: bool) -> String {
    let mut b = String::new();
    let mut bs = 0usize;
    for c in a.chars() {
        match c {
            '\\' => bs += 1,
            '"' => {
                b.push_str(&"\\".repeat(bs * 2));
                b.push_str("\\\"");
                bs = 0;
            }
            c => {
                b.push_str(&"\\".repeat(bs));
                bs = 0;
                b.push(c);
            }
        }
    }
    b.push_str(&"\\".repeat(bs * 2));
    let mut s = meta_escape(&format!("\"{b}\""));
    if double {
        s = meta_escape(&s);
    }
    s
}

/// Prepares the command of the real server. On Windows `.cmd` and `.bat` files (`npx.cmd`) are started through
/// `cmd.exe` with `cross-spawn`-style escaping, because they cannot be started directly.
fn launch_child(argv: &[String]) -> std::io::Result<Command> {
    let path =
        look_path(&argv[0]).ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;
    #[cfg(windows)]
    {
        let low = path.to_string_lossy().to_lowercase();
        if low.ends_with(".cmd") || low.ends_with(".bat") {
            let double = low.contains(r"node_modules\.bin\");
            let mut parts = vec![meta_escape(&clean_path(&path).to_string_lossy())];
            for a in &argv[1..] {
                parts.push(esc_cmd_arg(a, double));
            }
            let comspec =
                std::env::var("ComSpec").unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".into());
            let mut c = Command::new(comspec);
            c.raw_arg(format!("/d /s /c \"{}\"", parts.join(" ")));
            return Ok(c);
        }
    }
    let _ = (esc_cmd_arg, clean_path);
    let mut c = Command::new(path);
    c.args(&argv[1..]);
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmd_escaping() {
        assert_eq!(esc_cmd_arg("plain", false), "^\"plain^\"");
        assert_eq!(esc_cmd_arg("with space", false), "^\"with^ space^\"");
        assert_eq!(esc_cmd_arg("100%", false), "^\"100^%^\"");
        assert_eq!(esc_cmd_arg(r"back\slash\", false), r#"^"back\slash\\^""#);
    }

    #[test]
    fn merge_modes() {
        let mk = |mode, limit| Wrapper {
            e: Engine::new(crate::Config::default()),
            name: String::new(),
            images: ImagesMode::Mark,
            instructions: mode,
            limit,
            deny_args: vec![],
            deny_tools: vec![],
            out: tokio::sync::Mutex::new(BufWriter::new(Box::new(tokio::io::sink()))),
            child_in: tokio::sync::Mutex::new(None),
            init_ids: Mutex::new(HashSet::new()),
        };
        let w = mk(InstructionsMode::Append, 4096);
        assert!(w.merge_instructions("ORIG").starts_with("ORIG\n\n"));
        assert_eq!(w.merge_instructions(""), WRAP_NOTE);
        let long = "и".repeat(4050);
        assert!(
            w.merge_instructions(&long)
                .starts_with("vaultwarden-mcp-broker:")
        );
        let w = mk(InstructionsMode::Append, 100_000);
        assert!(w.merge_instructions(&long).starts_with(&long));
        let w = mk(InstructionsMode::Prepend, 4096);
        assert!(w.merge_instructions("ORIG").ends_with("\n\nORIG"));
    }
}
