//! The IPC server: verifies the client, then serves `hello`, `resolve`, `destination`, `find_items`, `approve`,
//! `audit`, `status`, `lock`, `open_window` (and, in a development build, `login_token`).
//!
//! The client is verified by the image of its process (see [`sys::check_image`]): the daemon's own program, or
//! that program renamed aside by an update. A client whose image cannot be read is not verified.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;
use tokio::sync::Notify;
use zeroize::Zeroizing;

use crate::agent::detect_agent;
use crate::app::{App, ClientInfo};
use crate::clock::rfc3339;
use crate::gate::{ApproveReq, ConnCtx, DestinationReq, FindReq, GateError, GateFail, ResolveReq};
use crate::ipc::{IoStream, Listener, PROTOCOL_VERSION, PeerInfo, read_frame, write_frame};
use crate::proto::{
    ApproveParams, ApproveResult, DestinationParams, DestinationResult, FindItemsParams,
    FindItemsResult, HelloParams, HelloResult, MAX_FIND_LIMIT, MAX_QUERY_CHARS, Request,
    ResolveParams, StatusResult, WireSettings, code, message,
};
use crate::sys;
use crate::sys::ProcInfo;

struct IpcError {
    code: &'static str,
    /// What goes in the `data` of the answer (the reason of a refusal and the names that explain it).
    data: Option<Value>,
}

impl IpcError {
    const fn of(code: &'static str) -> Self {
        IpcError { code, data: None }
    }

    /// A refusal of the gate: the class as the code (clients of an older version read only that), and the exact
    /// reason and the names of the lookup as `data`.
    fn gate(f: GateFail) -> Self {
        let code = gate_code(f.error);
        // `data` only where it says more than the code: the names of a lookup, or a reason the code does not give
        // (a missing field is `not_found` like a missing item)
        let field_level = matches!(
            f.reason,
            Some("field_not_found" | "field_empty" | "field_ambiguous")
        );
        let data = (f.detail.is_some() || field_level).then(|| {
            json!({
                "reason": f.reason,
                "detail": f.detail,
            })
        });
        IpcError { code, data }
    }
}

fn wire_settings(app: &App) -> WireSettings {
    let s = app.settings.get();
    WireSettings {
        ask_on_first_use: s.ask_on_first_use,
        bind_host: s.bind_host,
        allow_all: app.allow_all.is_on(),
    }
}

fn gate_code(e: GateError) -> &'static str {
    match e {
        GateError::Locked => code::LOCKED,
        GateError::NotFound => code::NOT_FOUND,
        GateError::Ambiguous => code::AMBIGUOUS,
        GateError::Unavailable => code::UNAVAILABLE,
        GateError::BadResponse => code::BAD_RESPONSE,
        GateError::Denied => code::DENIED,
        GateError::HostDenied => code::HOST_DENIED,
        GateError::ApprovalTimeout => code::APPROVAL_TIMEOUT,
        GateError::LockedHeadless => code::LOCKED_HEADLESS,
        GateError::NoViewer => code::APPROVAL_HEADLESS,
        GateError::Internal => code::INTERNAL,
    }
}

/// The most connections served at once; more are closed at once (a process of the user must not be able to
/// exhaust the daemon by opening connections).
pub const MAX_CONNECTIONS: usize = 64;

/// Accepts connections until `stop` fires.
pub async fn serve(app: Arc<App>, mut listener: Listener, stop: Arc<Notify>) {
    // the connections belong to this task: when it stops (or is dropped) they end with it
    let mut conns = tokio::task::JoinSet::new();
    let limit = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    loop {
        tokio::select! {
            () = stop.notified() => {
                conns.abort_all();
                while conns.join_next().await.is_some() {}
                return;
            }
            Some(_) = conns.join_next(), if !conns.is_empty() => {}
            r = listener.accept() => match r {
                Ok((stream, peer)) => {
                    let Ok(permit) = Arc::clone(&limit).try_acquire_owned() else {
                        drop(stream);
                        continue;
                    };
                    let app = Arc::clone(&app);
                    conns.spawn(async move {
                        handle_conn(app, stream, peer).await;
                        drop(permit);
                    });
                }
                Err(e) => {
                    tracing::warn!("ipc accept failed: {e}");
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            }
        }
    }
}

fn answer_ok(id: u64, result: &[u8]) -> Zeroizing<Vec<u8>> {
    let mut out = Zeroizing::new(Vec::with_capacity(result.len() + 40));
    out.extend_from_slice(format!(r#"{{"id":{id},"ok":true,"result":"#).as_bytes());
    out.extend_from_slice(result);
    out.push(b'}');
    out
}

fn answer_err(id: u64, code: &str) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(
        json!({"id": id, "ok": false, "error": {"code": code, "message": message(code)}})
            .to_string()
            .into_bytes(),
    )
}

fn answer_err_data(id: u64, code: &str, data: Option<Value>) -> Zeroizing<Vec<u8>> {
    match data {
        None => answer_err(id, code),
        Some(d) => Zeroizing::new(
            json!({"id": id, "ok": false, "error": {"code": code, "message": message(code), "data": d}})
                .to_string()
                .into_bytes(),
        ),
    }
}

fn answer_cli_err(id: u64, f: &crate::cli_api::CliFail) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(
        json!({"id": id, "ok": false, "error": {"code": f.code, "message": f.message, "data": f.data}})
            .to_string()
            .into_bytes(),
    )
}

struct ConnState {
    ctx: Option<ConnCtx>,
}

async fn handle_conn(app: Arc<App>, stream: Box<dyn IoStream>, peer: PeerInfo) {
    let check = match &app.allowed_image {
        None => sys::ImageCheck::Current,
        Some(allowed) => sys::check_image(peer.image.as_deref(), allowed),
    };
    let verified = check.admitted();
    if check == sys::ImageCheck::Outdated {
        // a client started before an update keeps working; the journal says that it should be restarted
        app.audit.daemon_event(
            "ipc",
            &[
                ("status", json!("ok")),
                (
                    "note",
                    json!("client runs an outdated version of the program (renamed by an update)"),
                ),
                (
                    "image",
                    json!(
                        peer.image
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .map(|n| n.to_string_lossy().into_owned())
                    ),
                ),
                ("pid", json!(peer.pid)),
            ],
        );
    }
    let conn_id = app.next_conn_id();
    let (mut rd, mut wr) = tokio::io::split(stream);
    let mut st = ConnState { ctx: None };
    loop {
        let frame = match read_frame(&mut rd).await {
            Ok(Some(f)) => f,
            _ => break,
        };
        let req: Request = match serde_json::from_slice(&frame) {
            Ok(r) => r,
            Err(_) => {
                let _ = write_frame(&mut wr, &answer_err(0, code::BAD_REQUEST)).await;
                continue;
            }
        };
        drop(frame);
        if !verified {
            let _ = write_frame(&mut wr, &answer_err(req.id, code::FORBIDDEN)).await;
            app.audit.daemon_event(
                "ipc",
                &[
                    ("status", json!("denied")),
                    (
                        "error",
                        json!(if check == sys::ImageCheck::Unknown {
                            "peer image unknown"
                        } else {
                            "peer image mismatch"
                        }),
                    ),
                    (
                        "image",
                        json!(peer.image.as_ref().map(|p| p.display().to_string())),
                    ),
                    ("pid", json!(peer.pid)),
                ],
            );
            break;
        }
        // answer, but give up when the client goes away meanwhile (its pending approval is withdrawn)
        let mut probe = [0u8; 1];
        let out = {
            let fut = dispatch(&app, &mut st, &peer, conn_id, req);
            tokio::pin!(fut);
            tokio::select! {
                r = &mut fut => Some(r),
                _ = rd.read(&mut probe) => None,
            }
        };
        match out {
            Some(bytes) => {
                if write_frame(&mut wr, &bytes).await.is_err() {
                    break;
                }
            }
            None => break,
        }
    }
    app.remove_client(conn_id);
}

async fn dispatch(
    app: &Arc<App>,
    st: &mut ConnState,
    peer: &PeerInfo,
    conn_id: u64,
    mut req: Request,
) -> Zeroizing<Vec<u8>> {
    let id = req.id;
    if req.method != "hello" && st.ctx.is_none() {
        return answer_err(id, code::HELLO_REQUIRED);
    }
    app.touch_client(conn_id);
    let r: Result<Zeroizing<Vec<u8>>, IpcError> = match req.method.as_str() {
        "hello" => hello(app, st, peer, conn_id, &req.params),
        "resolve" => resolve(app, st, &req.params).await,
        "destination" => destination(app, st, &req.params).await,
        "find_items" => find_items(app, st, &req.params).await,
        "approve" => approve(app, st, &req.params).await,
        "audit" => audit(app, st, &req.params),
        "status" => status(app),
        "lock" => {
            app.vault.lock(crate::vault::LockReason::Manual);
            Ok(Zeroizing::new(b"{}".to_vec()))
        }
        "open_window" => open_window(app, peer, &req.params, false),
        m if m.starts_with("cli_") => {
            let params = std::mem::take(&mut req.params);
            return match crate::cli_api::handle(app, peer, m, params).await {
                Some(Ok(v)) => to_bytes(&v)
                    .map(|b| answer_ok(id, &b))
                    .unwrap_or_else(|e| answer_err(id, e.code)),
                Some(Err(f)) => answer_cli_err(id, &f),
                None => answer_err(id, code::NO_METHOD),
            };
        }
        // a development build only: tests need the address that a release build never gives to anyone
        #[cfg(any(test, feature = "dev-env"))]
        "login_token" => open_window(app, peer, &req.params, true),
        _ => Err(IpcError::of(code::NO_METHOD)),
    };
    match r {
        Ok(bytes) => answer_ok(id, &bytes),
        Err(e) => answer_err_data(id, e.code, e.data),
    }
}

/// Whether a caller with this chain of parent processes may have the window opened for it: not when an agent
/// is among its parents (the agent would approve its own requests). `Err` carries the agent.
///
/// # Errors
/// The id of the agent found in the chain.
pub fn window_open_allowed(chain: &[ProcInfo]) -> Result<(), String> {
    match detect_agent(chain) {
        Some(a) => Err(a),
        None => Ok(()),
    }
}

/// `open_window`: the person asked for the window (`vaultwarden-mcp-broker open`, the Start menu shortcut) and
/// the daemon answers with the address that logs the browser in once. The caller starts the browser itself in its
/// own session and prints the address nowhere: the daemon shows nothing on a screen for this request, and a
/// daemon in another session than the person's works the same. The refusals: an agent is among the parents of the
/// caller (it would approve its own requests), the caller's session has no screen, the server is not up.
/// `with_url` is the development method `login_token`: same answer, issued as `dev`, without the screen check.
fn open_window(
    app: &Arc<App>,
    peer: &PeerInfo,
    params: &Value,
    with_url: bool,
) -> Result<Zeroizing<Vec<u8>>, IpcError> {
    let view: String = params
        .get("view")
        .and_then(Value::as_str)
        .unwrap_or("status")
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(16)
        .collect();
    let chain = app.parent_chain_of(peer.pid);
    let agent_seen = window_open_allowed(&chain).err();
    // in the strict mode a caller with an agent among its parents gets no window (it would answer its own requests);
    // in the default mode the window opens for it and the journal names the agent
    if let Some(agent) = agent_seen.clone()
        && app.strict()
        && !app.skip_agent_check
    {
        {
            app.audit.daemon_event(
                "window",
                &[
                    (
                        "note",
                        json!("open refused: an agent is among the parent processes"),
                    ),
                    ("agent", json!(agent)),
                    ("via", json!(if with_url { "dev" } else { "open" })),
                    ("status", json!("denied")),
                    ("pid", json!(peer.pid)),
                ],
            );
            return Err(IpcError::of(code::WINDOW_FORBIDDEN));
        }
    }
    if !with_url && !app.window.caller_has_screen(peer.session) {
        return Err(IpcError::of(code::HEADLESS));
    }
    let url = if with_url {
        app.window.login_url_for(&view, None, "dev")
    } else {
        app.window
            .url_for_user(&view, agent_seen.as_deref().filter(|_| !app.strict()))
    };
    if !with_url {
        app.audit.daemon_event(
            "window",
            &[
                ("note", json!("open granted")),
                ("agent", json!(agent_seen)),
                ("pid", json!(peer.pid)),
                ("via", json!("open")),
                ("status", json!("ok")),
            ],
        );
    }
    match url {
        Some(url) => Ok(Zeroizing::new(json!({"url": url}).to_string().into_bytes())),
        None => Err(IpcError::of(code::UNAVAILABLE)),
    }
}

fn to_bytes<T: serde::Serialize>(v: &T) -> Result<Zeroizing<Vec<u8>>, IpcError> {
    serde_json::to_vec(v)
        .map(Zeroizing::new)
        .map_err(|_| IpcError::of(code::INTERNAL))
}

fn hello(
    app: &Arc<App>,
    st: &mut ConnState,
    peer: &PeerInfo,
    conn_id: u64,
    params: &Value,
) -> Result<Zeroizing<Vec<u8>>, IpcError> {
    let p: HelloParams =
        serde_json::from_value(params.clone()).map_err(|_| IpcError::of(code::BAD_REQUEST))?;
    let chain = peer
        .pid
        .map(|pid| sys::parent_chain(pid, 10))
        .unwrap_or_default();
    let agent = if p.client_hint.trim().is_empty() {
        detect_agent(&chain)
    } else {
        Some(p.client_hint.trim().chars().take(64).collect())
    };
    let now = rfc3339(app.clock.now());
    app.add_client(ClientInfo {
        id: conn_id,
        pid: peer.pid,
        image: peer
            .image
            .as_ref()
            .and_then(|i| i.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        agent: agent.clone(),
        parents: chain.iter().map(|c| c.image.clone()).collect(),
        args: p
            .args
            .iter()
            .take(8)
            .map(|a| a.chars().take(120).collect())
            .collect(),
        connected_at: now.clone(),
        last_request: now,
    });
    st.ctx = Some(ConnCtx {
        id: conn_id,
        agent: agent.clone(),
        pid: peer.pid,
    });
    to_bytes(&HelloResult {
        protocol: PROTOCOL_VERSION,
        daemon_version: app.version.to_string(),
        locked: !app.vault.is_unlocked(),
        settings: wire_settings(app),
        agent,
    })
}

async fn resolve(
    app: &Arc<App>,
    st: &ConnState,
    params: &Value,
) -> Result<Zeroizing<Vec<u8>>, IpcError> {
    let p: ResolveParams =
        serde_json::from_value(params.clone()).map_err(|_| IpcError::of(code::BAD_REQUEST))?;
    let Some(ctx) = st.ctx.as_ref() else {
        return Err(IpcError::of(code::HELLO_REQUIRED));
    };
    if p.item.is_empty() || p.field.is_empty() {
        return Err(IpcError::of(code::BAD_REQUEST));
    }
    let ok = app
        .gate
        .resolve(
            ctx,
            &ResolveReq {
                client: p.client,
                item: p.item,
                field: p.field,
                call_id: p.call_id,
                action: p.action,
                host: p.host,
                scope_name: p.scope_name,
                details: p.details,
            },
        )
        .await
        .map_err(IpcError::gate)?;
    let mut b64 = Zeroizing::new(String::with_capacity(ok.secret.len() * 4 / 3 + 4));
    STANDARD.encode_string(ok.secret.expose(), &mut b64);
    let s = wire_settings(app);
    // built by hand so that the value lives only in wiped buffers
    let mut out = Zeroizing::new(Vec::with_capacity(b64.len() + 256));
    out.extend_from_slice(br#"{"value_b64":""#);
    out.extend_from_slice(b64.as_bytes());
    out.extend_from_slice(br#"","uris":"#);
    out.extend_from_slice(&serde_json::to_vec(&ok.uris).unwrap_or_default());
    out.extend_from_slice(format!(r#","note":"{}","settings":"#, ok.note).as_bytes());
    out.extend_from_slice(&serde_json::to_vec(&s).unwrap_or_default());
    out.push(b'}');
    Ok(out)
}

async fn destination(
    app: &Arc<App>,
    st: &ConnState,
    params: &Value,
) -> Result<Zeroizing<Vec<u8>>, IpcError> {
    let p: DestinationParams =
        serde_json::from_value(params.clone()).map_err(|_| IpcError::of(code::BAD_REQUEST))?;
    let Some(ctx) = st.ctx.as_ref() else {
        return Err(IpcError::of(code::HELLO_REQUIRED));
    };
    if p.item.is_empty() {
        return Err(IpcError::of(code::BAD_REQUEST));
    }
    let ok = app
        .gate
        .destination(
            ctx,
            &DestinationReq {
                client: p.client,
                item: p.item,
                call_id: p.call_id,
                host: p.host,
                details: p.details,
            },
        )
        .await
        .map_err(IpcError::gate)?;
    to_bytes(&DestinationResult {
        uris: ok.uris,
        note: ok.note.to_string(),
        settings: wire_settings(app),
    })
}

/// `find_items`: the metadata of the items that match a query (names, ids, folders, field names, addresses).
async fn find_items(
    app: &Arc<App>,
    st: &ConnState,
    params: &Value,
) -> Result<Zeroizing<Vec<u8>>, IpcError> {
    let p: FindItemsParams =
        serde_json::from_value(params.clone()).map_err(|_| IpcError::of(code::BAD_REQUEST))?;
    let Some(ctx) = st.ctx.as_ref() else {
        return Err(IpcError::of(code::HELLO_REQUIRED));
    };
    let (items, matched) = app
        .gate
        .find_items(
            ctx,
            &FindReq {
                client: p.client,
                query: p.query.chars().take(MAX_QUERY_CHARS).collect(),
                limit: p.limit.clamp(1, MAX_FIND_LIMIT),
            },
        )
        .await
        .map_err(IpcError::gate)?;
    to_bytes(&FindItemsResult { items, matched })
}

async fn approve(
    app: &Arc<App>,
    st: &ConnState,
    params: &Value,
) -> Result<Zeroizing<Vec<u8>>, IpcError> {
    let p: ApproveParams =
        serde_json::from_value(params.clone()).map_err(|_| IpcError::of(code::BAD_REQUEST))?;
    let Some(ctx) = st.ctx.as_ref() else {
        return Err(IpcError::of(code::HELLO_REQUIRED));
    };
    let d = match app
        .gate
        .approve(
            ctx,
            &ApproveReq {
                client: p.client,
                item: p.item,
                fields: p.fields,
                host: p.host,
                action: p.action,
                scope: p.scope,
                details: p.details,
                host_mismatch: p.host_mismatch,
                record_hosts: p.record_hosts,
            },
        )
        .await
    {
        Ok(d) => d.as_str(),
        Err(f) if f.error == GateError::Denied => "deny",
        Err(e) => return Err(IpcError::gate(e)),
    };
    to_bytes(&ApproveResult {
        decision: d.to_string(),
        settings: wire_settings(app),
    })
}

fn audit(app: &Arc<App>, st: &ConnState, params: &Value) -> Result<Zeroizing<Vec<u8>>, IpcError> {
    let Some(mut ev) = params.get("event").cloned().filter(Value::is_object) else {
        return Err(IpcError::of(code::BAD_REQUEST));
    };
    if let Some(o) = ev.as_object_mut() {
        // the journal entries of the daemon itself cannot be written by a client: a client event that bears one
        // of their names is filed under a `client:` name
        const OWN: [&str; 12] = [
            "cli",
            "approval",
            "vault",
            "settings",
            "ipc",
            "daemon",
            "window",
            "integrity",
            "audit",
            // the verification of the person, the policy file and the updates are journalled by the daemon alone
            "verify",
            "policy",
            "update",
        ];
        if let Some(t) = o.get("tool").and_then(Value::as_str)
            && OWN.contains(&t)
        {
            let renamed = format!("client:{t}");
            o.insert("tool".into(), json!(renamed));
        }
        if let Some(ctx) = st.ctx.as_ref() {
            o.insert("agent".into(), json!(ctx.agent));
        }
    }
    app.audit.append(ev);
    Ok(Zeroizing::new(b"{}".to_vec()))
}

fn status(app: &Arc<App>) -> Result<Zeroizing<Vec<u8>>, IpcError> {
    let s = app.vault.status();
    to_bytes(&StatusResult {
        version: app.version.to_string(),
        unlocked: s.unlocked,
        lock_reason: s
            .lock_reason
            .and_then(|r| serde_json::to_value(r).ok())
            .and_then(|v| v.as_str().map(str::to_string)),
        expires_at: s.expires_at,
        pending_approvals: app.approvals.count(),
        window_port: app.window.port(),
        server: s.server,
        email: s.email,
        memory_only: s.unlocked && s.memory_only,
    })
}
