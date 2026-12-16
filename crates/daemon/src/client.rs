//! The daemon's client: what `vaultwarden-mcp-broker mcp`, `wrap`, `status`, `lock` and `open` use. It starts the daemon
//! when none runs, keeps a small pool of verified connections, and plugs into the engine as `Resolver`,
//! `Approver`, `Auditor`, `DecisionStore` and `SettingsSource`.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use engine::{
    ApprovalRequest, ApproveError, Approver, Auditor, CallContext, Decision, DecisionStore,
    ErrorKind, Event, ItemMeta, LookupDetail, Ref, Resolver, Secret, SecretBytes, SecretError,
    Settings, SettingsSource,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::{mpsc, oneshot};
use zeroize::Zeroizing;

use crate::gate::scope_of;
use crate::ipc::{self, IoStream, PROTOCOL_VERSION, read_frame, write_frame};
use crate::proto::{
    ApproveParams, ApproveResult, DestinationParams, DestinationResult, FindItemsParams,
    FindItemsResult, HelloParams, HelloResult, ResolveParams, ResolveResult, StatusResult,
    WireSettings,
};

/// How long a call may take: the approval wait plus a margin.
/// A call may wait for the user to answer an approval (5 minutes) and a little longer.
const CALL_TIMEOUT: Duration = Duration::from_secs(330);
const MAX_IDLE: usize = 8;
const GRANT_TTL: Duration = Duration::from_secs(600);

/// How to start the daemon.
#[derive(Clone, Debug)]
pub struct SpawnSpec {
    /// The program (normally this executable).
    pub exe: PathBuf,
    /// Its arguments (`daemon`).
    pub args: Vec<String>,
}

/// Client settings.
#[derive(Clone, Debug)]
pub struct ClientConfig {
    /// IPC endpoint.
    pub endpoint: String,
    /// Agent name from the command line, if any.
    pub client_hint: String,
    /// The client's own arguments, reported in `hello`.
    pub args: Vec<String>,
    /// Start the daemon when nothing listens.
    pub spawn: Option<SpawnSpec>,
    /// How long to wait for a started daemon.
    pub start_wait: Duration,
}

/// Why a call failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallError {
    /// The daemon answered with an error code (see [`crate::proto::code`]).
    Daemon(String),
    /// The daemon refused a command of the terminal (`cli_*`) and explained: code, text for the person and data
    /// (the phrase to type, the field with the error, ...).
    Detail {
        /// Error code.
        code: String,
        /// Text in Russian.
        message: String,
        /// Further fields of the answer (`null` when there are none).
        data: Value,
    },
    /// No daemon could be reached or started.
    NoDaemon,
    /// The connection broke or the answer was not understood.
    Io,
}

impl CallError {
    /// The error code the daemon gave, if it answered.
    #[must_use]
    pub fn code(&self) -> Option<&str> {
        match self {
            CallError::Daemon(c) | CallError::Detail { code: c, .. } => Some(c),
            CallError::NoDaemon | CallError::Io => None,
        }
    }

    /// The matching engine error class. An answer that names the exact reason (`data.reason`: a missing field is
    /// not a missing item) gives that; an older daemon gives the class only.
    #[must_use]
    pub fn kind(&self) -> ErrorKind {
        use crate::proto::code;
        if let CallError::Detail { data, .. } = self
            && let Some(k) = data
                .get("reason")
                .and_then(Value::as_str)
                .and_then(ErrorKind::from_code)
        {
            return k;
        }
        match self {
            CallError::Daemon(c) => match c.as_str() {
                code::LOCKED => ErrorKind::Locked,
                code::NOT_FOUND => ErrorKind::ItemNotFound,
                code::AMBIGUOUS => ErrorKind::ItemAmbiguous,
                code::BAD_RESPONSE => ErrorKind::BadResponse,
                code::DENIED => ErrorKind::Denied,
                code::HOST_DENIED => ErrorKind::HostDenied,
                code::APPROVAL_TIMEOUT => ErrorKind::ApprovalTimeout,
                code::LOCKED_HEADLESS => ErrorKind::LockedHeadless,
                code::APPROVAL_HEADLESS => ErrorKind::ApprovalHeadless,
                _ => ErrorKind::Unavailable,
            },
            CallError::Detail { code, .. } => CallError::Daemon(code.clone()).kind(),
            CallError::NoDaemon | CallError::Io => ErrorKind::Unavailable,
        }
    }

    /// The names that explain a refused lookup (`data.detail` of the answer).
    #[must_use]
    pub fn lookup_detail(&self) -> Option<LookupDetail> {
        match self {
            CallError::Detail { data, .. } => data
                .get("detail")
                .and_then(|d| serde_json::from_value(d.clone()).ok()),
            _ => None,
        }
    }

    /// The error of a [`Resolver`]: the class and the names.
    #[must_use]
    pub fn secret_error(&self) -> SecretError {
        match self.lookup_detail() {
            Some(d) => SecretError::with_detail(self.kind(), d),
            None => SecretError::new(self.kind()),
        }
    }
}

#[derive(Deserialize)]
struct ErrBody {
    code: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    data: Value,
}

#[derive(Deserialize)]
struct Envelope<T> {
    ok: bool,
    result: Option<T>,
    error: Option<ErrBody>,
}

/// Decisions the daemon already made for this process (the engine asks about them again after the fact).
#[derive(Default)]
struct LocalGrants {
    once: Mutex<HashMap<(String, String, String), Vec<Instant>>>,
    always: Mutex<HashSet<(String, String, String)>>,
}

impl LocalGrants {
    fn record(&self, key: (String, String, String), note: &str) {
        match note {
            "allow_once" => {
                let mut g = self.once.lock().unwrap_or_else(PoisonError::into_inner);
                let now = Instant::now();
                g.retain(|_, v| {
                    v.retain(|t| now.duration_since(*t) < GRANT_TTL);
                    !v.is_empty()
                });
                g.entry(key).or_default().push(now);
            }
            "allow_always" | "allow_always_stored" => {
                self.always
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(key);
            }
            _ => {}
        }
    }

    fn take_once(&self, key: &(String, String, String)) -> bool {
        let mut g = self.once.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(v) = g.get_mut(key) else {
            return false;
        };
        let now = Instant::now();
        v.retain(|t| now.duration_since(*t) < GRANT_TTL);
        let hit = v.pop().is_some();
        if v.is_empty() {
            g.remove(key);
        }
        hit
    }

    fn is_always(&self, key: &(String, String, String)) -> bool {
        self.always
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(key)
    }
}

/// Connection to the daemon.
pub struct DaemonClient {
    cfg: ClientConfig,
    pool: Mutex<Vec<Box<dyn IoStream>>>,
    next_id: AtomicU64,
    settings: RwLock<WireSettings>,
    grants: LocalGrants,
}

/// The variables a daemon started by a client keeps. The client is the agent's `vaultwarden-mcp-broker mcp`, and its
/// environment is whatever the agent's configuration says: a daemon that inherited it would take its library
/// paths, proxy, debug switches and data directory from the agent. Everything else is dropped.
const DAEMON_ENV: [&str; 30] = [
    "SystemRoot",
    "SystemDrive",
    "windir",
    "LOCALAPPDATA",
    "APPDATA",
    "USERPROFILE",
    "USERNAME",
    "USERDOMAIN",
    "HOMEDRIVE",
    "HOMEPATH",
    "TEMP",
    "TMP",
    "PATH",
    "PATHEXT",
    "ComSpec",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "ALLUSERSPROFILE",
    "PUBLIC",
    "COMPUTERNAME",
    "HOME",
    "USER",
    "XDG_DATA_HOME",
    "XDG_RUNTIME_DIR",
    "DBUS_SESSION_BUS_ADDRESS",
    "TMPDIR",
    "DISPLAY",
    "WAYLAND_DISPLAY",
];

/// Whether a daemon started by a client receives this variable.
#[must_use]
pub fn daemon_env_allowed(name: &str) -> bool {
    if DAEMON_ENV.iter().any(|a| a.eq_ignore_ascii_case(name)) {
        return true;
    }
    // the debug switches of a development build (tests); a release build has none
    cfg!(any(test, feature = "dev-env")) && name.to_ascii_uppercase().starts_with("VW_MCP_BROKER_")
}

fn spawn_daemon(spec: &SpawnSpec) -> io::Result<()> {
    let mut cmd = std::process::Command::new(&spec.exe);
    cmd.env_clear();
    for (k, v) in std::env::vars_os() {
        if k.to_str().is_some_and(daemon_env_allowed) {
            cmd.env(k, v);
        }
    }
    cmd.args(&spec.args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW
        cmd.creation_flags(0x0000_0008 | 0x0000_0200 | 0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn().map(drop)
}

impl DaemonClient {
    /// A client; nothing connects until the first call.
    #[must_use]
    pub fn new(cfg: ClientConfig) -> Arc<DaemonClient> {
        Arc::new(DaemonClient {
            cfg,
            pool: Mutex::new(Vec::new()),
            next_id: AtomicU64::new(1),
            settings: RwLock::new(WireSettings {
                ask_on_first_use: true,
                bind_host: true,
                allow_all: false,
            }),
            grants: LocalGrants::default(),
        })
    }

    fn set_settings(&self, s: WireSettings) {
        *self
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner) = s;
    }

    async fn connect_raw(&self, may_spawn: bool) -> Result<Box<dyn IoStream>, CallError> {
        if let Ok(s) = ipc::connect(&self.cfg.endpoint).await {
            return Ok(s);
        }
        let Some(spec) = self.cfg.spawn.as_ref().filter(|_| may_spawn) else {
            return Err(CallError::NoDaemon);
        };
        if spawn_daemon(spec).is_err() {
            return Err(CallError::NoDaemon);
        }
        let deadline = Instant::now() + self.cfg.start_wait;
        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if let Ok(s) = ipc::connect(&self.cfg.endpoint).await {
                return Ok(s);
            }
            if Instant::now() >= deadline {
                return Err(CallError::NoDaemon);
            }
        }
    }

    async fn exchange<T: DeserializeOwned>(
        &self,
        stream: &mut Box<dyn IoStream>,
        method: &str,
        params: &Value,
    ) -> Result<T, CallError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let req = Zeroizing::new(
            serde_json::to_vec(&json!({"id": id, "method": method, "params": params}))
                .map_err(|_| CallError::Io)?,
        );
        write_frame(stream, &req).await.map_err(|_| CallError::Io)?;
        let frame = read_frame(stream)
            .await
            .map_err(|_| CallError::Io)?
            .ok_or(CallError::Io)?;
        let env: Envelope<T> = serde_json::from_slice(&frame).map_err(|_| CallError::Io)?;
        if env.ok {
            env.result.ok_or(CallError::Io)
        } else {
            Err(match env.error {
                Some(e) if !e.data.is_null() => CallError::Detail {
                    code: e.code,
                    message: e.message,
                    data: e.data,
                },
                Some(e) => CallError::Daemon(e.code),
                None => CallError::Daemon(String::new()),
            })
        }
    }

    async fn fresh(&self, may_spawn: bool) -> Result<Box<dyn IoStream>, CallError> {
        let mut s = self.connect_raw(may_spawn).await?;
        let hello: HelloResult = self
            .exchange(
                &mut s,
                "hello",
                &serde_json::to_value(HelloParams {
                    protocol: PROTOCOL_VERSION,
                    args: self.cfg.args.clone(),
                    client_hint: self.cfg.client_hint.clone(),
                })
                .unwrap_or_default(),
            )
            .await?;
        self.set_settings(hello.settings);
        Ok(s)
    }

    /// One request. A pooled connection that went stale (the daemon restarted) is replaced once. When no daemon
    /// runs and the client is configured to, it starts one.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn call<T: DeserializeOwned>(
        &self,
        method: &str,
        params: Value,
    ) -> Result<T, CallError> {
        self.call_with(method, &params).await
    }

    /// Like [`DaemonClient::call`] with parameters that stay with the caller, who can wipe them afterwards (a
    /// password, a key).
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn call_with<T: DeserializeOwned>(
        &self,
        method: &str,
        params: &Value,
    ) -> Result<T, CallError> {
        tokio::time::timeout(CALL_TIMEOUT, self.call_inner(method, params, true))
            .await
            .map_err(|_| CallError::Io)?
    }

    /// Like [`DaemonClient::call`] but never starts a daemon (the audit forwarder: an agent that exits must not
    /// bring a stopped daemon back).
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn call_no_spawn<T: DeserializeOwned>(
        &self,
        method: &str,
        params: Value,
    ) -> Result<T, CallError> {
        tokio::time::timeout(CALL_TIMEOUT, self.call_inner(method, &params, false))
            .await
            .map_err(|_| CallError::Io)?
    }

    async fn call_inner<T: DeserializeOwned>(
        &self,
        method: &str,
        params: &Value,
        may_spawn: bool,
    ) -> Result<T, CallError> {
        let pooled = self
            .pool
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop();
        let mut tried_fresh = pooled.is_none();
        let mut stream = match pooled {
            Some(s) => s,
            None => self.fresh(may_spawn).await?,
        };
        loop {
            match self.exchange::<T>(&mut stream, method, params).await {
                Ok(v) => {
                    let mut p = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
                    if p.len() < MAX_IDLE {
                        p.push(stream);
                    }
                    return Ok(v);
                }
                Err(CallError::Io) if !tried_fresh => {
                    tried_fresh = true;
                    stream = self.fresh(may_spawn).await?;
                }
                Err(e) => {
                    // a daemon-level error leaves the connection usable
                    if matches!(e, CallError::Daemon(_) | CallError::Detail { .. }) {
                        let mut p = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
                        if p.len() < MAX_IDLE {
                            p.push(stream);
                        }
                    }
                    return Err(e);
                }
            }
        }
    }

    /// `status`.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn status(&self) -> Result<StatusResult, CallError> {
        self.call("status", json!({})).await
    }

    /// `lock`.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn lock(&self) -> Result<(), CallError> {
        self.call::<Value>("lock", json!({})).await.map(drop)
    }

    /// Asks the daemon for the address that opens the window logged in (one use, thirty seconds). The caller
    /// starts the browser with it in its own session ([`crate::window::launch_browser`]) and shows it nowhere:
    /// the daemon opens nothing for this request, so it works whatever session the daemon runs in. A caller that
    /// has an agent among its parent processes is refused (`window_forbidden`); a caller whose session has no
    /// screen gets `headless`.
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn open_window(&self, view: &str) -> Result<Zeroizing<String>, CallError> {
        let v: Value = self.call("open_window", json!({"view": view})).await?;
        v.get("url")
            .and_then(Value::as_str)
            .map(|u| Zeroizing::new(u.to_string()))
            .ok_or(CallError::Io)
    }

    /// A URL that opens the window logged in. Only a development daemon answers (the IPC method `login_token`
    /// does not exist in a release build, so no caller can get a login token out of the daemon).
    ///
    /// # Errors
    /// See [`CallError`].
    pub async fn login_url(&self, view: &str) -> Result<String, CallError> {
        let v: Value = self.call("login_token", json!({"view": view})).await?;
        v.get("url")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or(CallError::Io)
    }

    fn key(client: &str, item: &str, scope: &str) -> (String, String, String) {
        (client.to_string(), item.to_string(), scope.to_string())
    }
}

/// `Resolver` over the daemon.
pub struct DaemonResolver(pub Arc<DaemonClient>);

#[async_trait]
impl Resolver for DaemonResolver {
    async fn resolve(&self, r: &Ref) -> Result<Secret, SecretError> {
        self.resolve_in(r, &CallContext::default()).await
    }

    async fn resolve_in(&self, r: &Ref, ctx: &CallContext) -> Result<Secret, SecretError> {
        let c = &self.0;
        let params = serde_json::to_value(ResolveParams {
            client: ctx.client.clone(),
            item: r.item.clone(),
            field: r.field.clone(),
            call_id: ctx.call_id,
            action: ctx.action.clone(),
            host: ctx.host.clone(),
            scope_name: ctx.scope_name.clone(),
            details: (&ctx.details).into(),
        })
        .map_err(|_| SecretError::new(ErrorKind::Unavailable))?;
        let res: ResolveResult = c.call("resolve", params).await.map_err(|e| {
            if matches!(e, CallError::NoDaemon) {
                eprintln!(
                    "{}",
                    i18n::t!(
                        "daemon.client.noDaemon",
                        seconds = c.cfg.start_wait.as_secs()
                    )
                );
            }
            e.secret_error()
        })?;
        c.set_settings(res.settings);
        let bytes = STANDARD
            .decode(res.value_b64.as_bytes())
            .map_err(|_| SecretError::new(ErrorKind::BadResponse))?;
        let scope = scope_of(&ctx.action, &ctx.host, &ctx.scope_name);
        c.grants
            .record(DaemonClient::key(&ctx.client, &r.item, &scope), &res.note);
        Ok(Secret {
            value: SecretBytes::new(bytes),
            uris: res.uris,
        })
    }

    async fn destination_uris(
        &self,
        item: &str,
        ctx: &CallContext,
    ) -> Result<Vec<String>, SecretError> {
        self.destination(item, ctx).await
    }

    async fn find_items(
        &self,
        query: &str,
        limit: usize,
        ctx: &CallContext,
    ) -> Result<(Vec<ItemMeta>, usize), SecretError> {
        let c = &self.0;
        let params = serde_json::to_value(FindItemsParams {
            client: ctx.client.clone(),
            query: query.to_string(),
            limit,
        })
        .map_err(|_| SecretError::new(ErrorKind::Unavailable))?;
        let res: FindItemsResult = c.call("find_items", params).await.map_err(|e| {
            if matches!(e, CallError::NoDaemon) {
                eprintln!(
                    "{}",
                    i18n::t!(
                        "daemon.client.noDaemon",
                        seconds = c.cfg.start_wait.as_secs()
                    )
                );
            }
            e.secret_error()
        })?;
        Ok((res.items, res.matched))
    }
}

impl DaemonResolver {
    /// `destination`: the URIs of a record for `http_request` with `destination_item`, no value.
    async fn destination(&self, item: &str, ctx: &CallContext) -> Result<Vec<String>, SecretError> {
        let c = &self.0;
        let params = serde_json::to_value(DestinationParams {
            client: ctx.client.clone(),
            item: item.to_string(),
            call_id: ctx.call_id,
            host: ctx.host.clone(),
            details: (&ctx.details).into(),
        })
        .map_err(|_| SecretError::new(ErrorKind::Unavailable))?;
        let res: DestinationResult = c.call("destination", params).await.map_err(|e| {
            if matches!(e, CallError::NoDaemon) {
                eprintln!(
                    "{}",
                    i18n::t!(
                        "daemon.client.noDaemon",
                        seconds = c.cfg.start_wait.as_secs()
                    )
                );
            }
            e.secret_error()
        })?;
        c.set_settings(res.settings);
        // the answer to a question the daemon asked is remembered like the one to a value: the engine asks the
        // approval window again after the fact and this answers it
        let scope = scope_of(&ctx.action, &ctx.host, &ctx.scope_name);
        c.grants
            .record(DaemonClient::key(&ctx.client, item, &scope), &res.note);
        Ok(res.uris)
    }
}

/// `Approver` over the daemon.
pub struct DaemonApprover(pub Arc<DaemonClient>);

#[async_trait]
impl Approver for DaemonApprover {
    async fn approve(&self, req: &ApprovalRequest) -> Result<Decision, ApproveError> {
        let c = &self.0;
        let key = DaemonClient::key(&req.client, &req.item, &req.scope);
        if c.grants.take_once(&key) {
            return Ok(Decision::AllowOnce);
        }
        let params = serde_json::to_value(ApproveParams {
            client: req.client.clone(),
            item: req.item.clone(),
            fields: req.fields.clone(),
            host: req.host.clone(),
            action: req.action.clone(),
            scope: req.scope.clone(),
            details: (&req.details).into(),
            host_mismatch: req.host_mismatch,
            record_hosts: req.record_hosts.clone(),
        })
        .map_err(|_| ApproveError::default())?;
        let res: ApproveResult = c.call("approve", params).await.map_err(|e| ApproveError {
            no_answer: e.kind() == ErrorKind::ApprovalTimeout,
        })?;
        c.set_settings(res.settings);
        match res.decision.as_str() {
            "allow_once" => Ok(Decision::AllowOnce),
            "allow_always" => Ok(Decision::AllowAlways),
            _ => Ok(Decision::Deny),
        }
    }
}

/// `DecisionStore` over what the daemon already answered; the daemon keeps the real store.
pub struct DaemonDecisions(pub Arc<DaemonClient>);

impl DecisionStore for DaemonDecisions {
    fn get(&self, client: &str, item: &str, scope: &str) -> Option<Decision> {
        self.0
            .grants
            .is_always(&DaemonClient::key(client, item, scope))
            .then_some(Decision::AllowAlways)
    }

    fn put(&self, client: &str, item: &str, scope: &str, d: Decision) {
        if d == Decision::AllowAlways {
            self.0
                .grants
                .record(DaemonClient::key(client, item, scope), "allow_always");
        }
    }
}

/// `SettingsSource` over the settings the daemon reported last.
pub struct DaemonSettings(pub Arc<DaemonClient>);

impl SettingsSource for DaemonSettings {
    fn settings(&self) -> Settings {
        let s = *self
            .0
            .settings
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        Settings {
            ask_on_first_use: s.ask_on_first_use,
            bind_host: s.bind_host,
            allow_all: s.allow_all,
        }
    }
}

enum AuditMsg {
    Event(Value),
    Flush(oneshot::Sender<()>),
}

/// `Auditor` that forwards events to the daemon from a background task.
pub struct DaemonAuditor {
    tx: mpsc::UnboundedSender<AuditMsg>,
}

impl DaemonAuditor {
    /// Starts the forwarding task on the current runtime.
    #[must_use]
    pub fn new(client: Arc<DaemonClient>) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<AuditMsg>();
        tokio::spawn(async move {
            let mut backlog: Vec<Value> = Vec::new();
            while let Some(m) = rx.recv().await {
                let flush = match m {
                    AuditMsg::Event(v) => {
                        backlog.push(v);
                        None
                    }
                    AuditMsg::Flush(done) => Some(done),
                };
                while let Some(v) = backlog.first() {
                    if client
                        .call_no_spawn::<Value>("audit", json!({"event": v}))
                        .await
                        .is_err()
                    {
                        break;
                    }
                    backlog.remove(0);
                }
                if backlog.len() > 1000 {
                    backlog.drain(..backlog.len() - 1000);
                }
                if let Some(done) = flush {
                    let _ = done.send(());
                }
            }
        });
        DaemonAuditor { tx }
    }

    /// Waits until every event given so far has reached the daemon (or the daemon cannot be reached).
    pub async fn flush(&self) {
        let (done, wait) = oneshot::channel();
        if self.tx.send(AuditMsg::Flush(done)).is_ok() {
            let _ = tokio::time::timeout(Duration::from_secs(5), wait).await;
        }
    }
}

impl Auditor for DaemonAuditor {
    fn audit(&self, ev: Event) {
        if let Ok(v) = serde_json::to_value(&ev) {
            let _ = self.tx.send(AuditMsg::Event(v));
        }
    }
}
