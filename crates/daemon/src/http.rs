//! The local HTTP server of the management window: `127.0.0.1` only, Host and Origin checks, a one-time login
//! token exchanged for a session id that the page keeps in memory and sends in `X-Broker-Session` (no cookie: a
//! cookie is not bound to a port and would go to any other local server), JSON API with texts in the language of the daemon. Contract:
//! `docs/daemon-api.md`.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use engine::Decision;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::header::{CONTENT_TYPE, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{Notify, Semaphore};
use zeroize::Zeroizing;

use crate::app::{App, found_agents};
use crate::clock::parse_rfc3339;
use crate::settings::{Invalid, RETENTION_CHOICES, Settings, weakenings};
use crate::vault::{Factor, UnlockOutcome, UnlockRequest, VaultError};
use crate::verify::{Denied, Proof, Purpose, require_user, weakening_detail};
use crate::window::SessionInfo;

/// Largest request body.
pub const MAX_BODY: usize = 64 * 1024;
/// How much of a refused body is read and dropped so that the client gets the answer (see `read_body`).
const DRAIN_MAX: usize = 1024 * 1024;
/// The request header that carries the window session. A page of another origin cannot send a custom header
/// without a CORS preflight, which this server never allows.
pub const SESSION_HEADER: &str = "x-broker-session";

/// A request is answered within this time, whatever its body does.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);
/// The body of a request must arrive without a pause longer than this.
const BODY_IDLE: Duration = Duration::from_secs(15);
/// The port tried first.
pub const DEFAULT_PORT: u16 = 47_821;

pub(crate) type Resp = Response<Full<Bytes>>;

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Binds `127.0.0.1:preferred`, or a free port when it is taken.
///
/// # Errors
/// When no port can be bound.
pub async fn bind(preferred: u16) -> std::io::Result<TcpListener> {
    match TcpListener::bind(("127.0.0.1", preferred)).await {
        Ok(l) => Ok(l),
        Err(_) if preferred != 0 => TcpListener::bind(("127.0.0.1", 0)).await,
        Err(e) => Err(e),
    }
}

/// Serves the window until `stop` fires.
pub async fn serve(app: Arc<App>, listener: TcpListener, stop: Arc<Notify>) {
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let limit = Arc::new(Semaphore::new(64));
    let mut conns = tokio::task::JoinSet::new();
    loop {
        let (stream, peer) = tokio::select! {
            () = stop.notified() => {
                conns.abort_all();
                while conns.join_next().await.is_some() {}
                return;
            }
            Some(_) = conns.join_next(), if !conns.is_empty() => continue,
            r = listener.accept() => match r {
                Ok(x) => x,
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    continue;
                }
            },
        };
        if !peer.ip().is_loopback() {
            continue;
        }
        let Ok(permit) = Arc::clone(&limit).try_acquire_owned() else {
            continue;
        };
        let app = Arc::clone(&app);
        conns.spawn(async move {
            let svc = service_fn(move |req| {
                let app = Arc::clone(&app);
                async move {
                    let r = tokio::time::timeout(REQUEST_TIMEOUT, handle(app, port, req))
                        .await
                        .unwrap_or_else(|_| {
                            err(
                                StatusCode::REQUEST_TIMEOUT,
                                "timeout",
                                &i18n::t!("daemon.http.timeout"),
                            )
                        });
                    Ok::<_, Infallible>(r)
                }
            });
            let _ = http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(10))
                .serve_connection(TokioIo::new(stream), svc)
                .await;
            drop(permit);
        });
    }
}

fn with_headers(mut r: Resp) -> Resp {
    let h = r.headers_mut();
    h.insert("content-security-policy", HeaderValue::from_static(CSP));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    h.insert("cache-control", HeaderValue::from_static("no-store"));
    h.insert("x-frame-options", HeaderValue::from_static("DENY"));
    r
}

pub(crate) fn json_resp(status: StatusCode, v: &Value) -> Resp {
    let mut r = Response::new(Full::new(Bytes::from(v.to_string())));
    *r.status_mut() = status;
    r.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    with_headers(r)
}

pub(crate) fn err(status: StatusCode, code: &str, message: &str) -> Resp {
    json_resp(
        status,
        &json!({"error": {"code": code, "message": message}}),
    )
}

/// The answer to a refused verification: for a challenge the data (`id`, `mode`) are in `error.verify`, so that the
/// page can ask for the code and send the request again with `verify: {id, code}`. The code itself is never here.
pub(crate) fn verify_resp(d: &Denied) -> Resp {
    let status = match d {
        Denied::Required { .. } | Denied::WrongCode { .. } | Denied::Expired => {
            StatusCode::CONFLICT
        }
        Denied::Refused => StatusCode::FORBIDDEN,
        Denied::Busy => StatusCode::TOO_MANY_REQUESTS,
        Denied::TimedOut => StatusCode::GATEWAY_TIMEOUT,
        Denied::Unavailable
        | Denied::SessionDisconnected
        | Denied::SessionLocked
        | Denied::NoPrompt => StatusCode::SERVICE_UNAVAILABLE,
        Denied::Failed => StatusCode::INTERNAL_SERVER_ERROR,
    };
    json_resp(
        status,
        &json!({"error": {"code": d.code(), "message": d.text(), "verify": d.data()}}),
    )
}

/// `verify` of a request body.
#[derive(Deserialize)]
pub(crate) struct ProofBody {
    id: String,
    code: String,
}

impl ProofBody {
    pub(crate) fn proof(&self) -> Proof {
        Proof {
            id: self.id.clone(),
            code: self.code.clone(),
        }
    }
}

fn err_field(status: StatusCode, code: &str, field: &str, message: &str) -> Resp {
    json_resp(
        status,
        &json!({"error": {"code": code, "message": message, "field": field}}),
    )
}

fn static_resp(a: crate::assets::Asset) -> Resp {
    let mut r = Response::new(Full::new(Bytes::from(a.body)));
    r.headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static(a.content_type));
    with_headers(r)
}

fn invalid_resp(i: &Invalid) -> Resp {
    err_field(
        StatusCode::BAD_REQUEST,
        "invalid_field",
        i.field,
        &i.message,
    )
}

fn vault_err(e: &VaultError) -> Resp {
    match e {
        VaultError::Locked => err(
            StatusCode::CONFLICT,
            "locked",
            &i18n::t!("daemon.http.locked"),
        ),
        VaultError::AuthFailed => err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_credentials",
            &i18n::t!("daemon.msg.invalidCredentials"),
        ),
        VaultError::Unavailable => err(
            StatusCode::BAD_GATEWAY,
            "server_unreachable",
            &i18n::t!("daemon.msg.serverUnreachable"),
        ),
        VaultError::TwoFactorUnsupported(_) => err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "twofactor_unsupported",
            &i18n::t!("daemon.msg.twofactorUnsupported"),
        ),
        VaultError::NewDevice => err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "new_device",
            &i18n::t!("daemon.msg.newDevice"),
        ),
        VaultError::NoPending => err(
            StatusCode::CONFLICT,
            "no_pending_unlock",
            &i18n::t!("daemon.msg.noPendingUnlock"),
        ),
        VaultError::Invalid(i) => invalid_resp(i),
        VaultError::NotFound
        | VaultError::Ambiguous
        | VaultError::BadResponse
        | VaultError::Internal(_) => err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            &i18n::t!("daemon.msg.internalRetry"),
        ),
    }
}

fn forbidden() -> Resp {
    err(
        StatusCode::FORBIDDEN,
        "forbidden",
        &i18n::t!("daemon.http.forbidden"),
    )
}

fn allowed_hosts(port: u16) -> [String; 2] {
    [format!("127.0.0.1:{port}"), format!("localhost:{port}")]
}

fn header<'a>(req: &'a Request<Incoming>, name: &str) -> Option<&'a str> {
    req.headers().get(name).and_then(|v| v.to_str().ok())
}

/// Reads the rest of a refused body and drops it, within a bound. The body is already on its way: a server that
/// answers and closes with it unread makes the operating system reset the connection, and the client loses the
/// answer (a browser shows a network error instead of the 413).
async fn drain(mut body: Incoming) {
    let mut dropped = 0usize;
    while dropped < DRAIN_MAX
        && let Ok(Some(Ok(frame))) = tokio::time::timeout(BODY_IDLE, body.frame()).await
    {
        dropped += frame.into_data().map_or(0, |d| d.len());
    }
}

pub(crate) async fn read_body(req: Request<Incoming>) -> Result<Zeroizing<Vec<u8>>, Resp> {
    let too_large = || {
        err(
            StatusCode::PAYLOAD_TOO_LARGE,
            "too_large",
            &i18n::t!("daemon.http.tooLarge"),
        )
    };
    if let Some(n) = header(&req, "content-length").and_then(|v| v.parse::<usize>().ok())
        && n > MAX_BODY
    {
        drain(req.into_body()).await;
        return Err(too_large());
    }
    let mut body = req.into_body();
    let mut buf = Zeroizing::new(Vec::new());
    while let Ok(Some(frame)) = tokio::time::timeout(BODY_IDLE, body.frame()).await {
        let Ok(frame) = frame else {
            return Err(err(
                StatusCode::BAD_REQUEST,
                "bad_request",
                &i18n::t!("daemon.msg.badRequest"),
            ));
        };
        if let Ok(data) = frame.into_data() {
            if buf.len() + data.len() > MAX_BODY {
                drain(body).await;
                return Err(too_large());
            }
            buf.extend_from_slice(&data);
        }
    }
    Ok(buf)
}

pub(crate) fn parse<T: for<'de> Deserialize<'de>>(b: &[u8]) -> Result<T, Resp> {
    serde_json::from_slice(b).map_err(|_| {
        err(
            StatusCode::BAD_REQUEST,
            "bad_request",
            &i18n::t!("daemon.msg.badRequest"),
        )
    })
}

async fn handle(app: Arc<App>, port: u16, req: Request<Incoming>) -> Resp {
    // DNS rebinding: a page from another name that resolves to 127.0.0.1 carries its own Host
    let hosts = allowed_hosts(port);
    let host = header(&req, "host").unwrap_or("").to_lowercase();
    if !hosts.contains(&host) {
        return err(
            StatusCode::FORBIDDEN,
            "forbidden_host",
            &if cfg!(windows) {
                i18n::t!("daemon.http.forbiddenHostWindows")
            } else {
                i18n::t!("daemon.http.forbiddenHostOther")
            },
        );
    }
    let method = req.method().clone();
    // CSRF: a state-changing request must come from our own page
    if let Some(origin) = header(&req, "origin") {
        let ok = hosts.iter().any(|h| origin == format!("http://{h}"));
        if !ok {
            return err(
                StatusCode::FORBIDDEN,
                "forbidden_origin",
                &i18n::t!("daemon.http.foreignPage"),
            );
        }
    } else if method != Method::GET && method != Method::HEAD {
        return err(
            StatusCode::FORBIDDEN,
            "forbidden_origin",
            &i18n::t!("daemon.http.noOrigin"),
        );
    }
    if let Some(site) = header(&req, "sec-fetch-site")
        && site != "same-origin"
        && site != "none"
    {
        return err(
            StatusCode::FORBIDDEN,
            "forbidden_origin",
            &i18n::t!("daemon.http.foreignPage"),
        );
    }
    let path = req.uri().path().to_string();
    let query = req.uri().query().unwrap_or("").to_string();

    if (method == Method::GET || method == Method::HEAD) && !path.starts_with("/api/") {
        // the interface: files, and `index.html` for client-side routes
        if let Some(a) = crate::assets::serve(&path) {
            return static_resp(a);
        }
    }
    if !path.starts_with("/api/") {
        return not_found();
    }
    if method != Method::GET && method != Method::DELETE {
        let ct = header(&req, "content-type").unwrap_or("");
        if !ct.starts_with("application/json") {
            return err(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "unsupported_media_type",
                &i18n::t!("daemon.http.jsonExpected"),
            );
        }
    }

    // the only call that needs no session: exchanging the one-time token
    if path == "/api/session" && method == Method::POST {
        let body = match read_body(req).await {
            Ok(b) => b,
            Err(r) => return r,
        };
        #[derive(Deserialize)]
        struct B {
            token: Zeroizing<String>,
        }
        let b: B = match parse(&body) {
            Ok(b) => b,
            Err(r) => return r,
        };
        return match app.window.redeem(&b.token) {
            Some(sid) => json_resp(StatusCode::OK, &json!({"result": "ok", "session": sid})),
            None => err(
                StatusCode::UNAUTHORIZED,
                "bad_token",
                &if cfg!(windows) {
                    i18n::t!("daemon.http.badTokenWindows")
                } else {
                    i18n::t!("daemon.http.badTokenOther")
                },
            ),
        };
    }

    let sid = header(&req, SESSION_HEADER).unwrap_or("").to_string();
    let Some(info) = (!sid.is_empty())
        .then(|| app.window.session(&sid))
        .flatten()
    else {
        return err(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            &i18n::t!(
                "daemon.http.signInRequired",
                menu = crate::proto::menu_path()
            ),
        );
    };

    let segs: Vec<&str> = path.trim_start_matches("/api/").split('/').collect();
    match (&method, segs.as_slice()) {
        (&Method::DELETE, ["session"]) => {
            app.window.end_session(&sid);
            json_resp(StatusCode::OK, &json!({"result": "ok"}))
        }
        (&Method::GET, ["status"]) => json_resp(StatusCode::OK, &status_json(&app, Some(&info))),
        (&Method::POST, ["unlock"]) => unlock(&app, req, &info).await,
        (&Method::POST, ["unlock", "email"]) => match app.vault.send_email_code().await {
            Ok(()) => json_resp(StatusCode::OK, &json!({"result": "sent"})),
            Err(e) => vault_err(&e),
        },
        (&Method::POST, ["server", "check"]) => server_check(&app, req).await,
        (&Method::POST, ["lock"]) => {
            app.vault.lock(crate::vault::LockReason::Manual);
            json_resp(
                StatusCode::OK,
                &json!({"result": "locked", "status": status_json(&app, Some(&info))}),
            )
        }
        (&Method::PUT, ["retention"]) => {
            let body = match read_body(req).await {
                Ok(b) => b,
                Err(r) => return r,
            };
            #[derive(Deserialize)]
            struct B {
                days: u32,
            }
            let b: B = match parse(&body) {
                Ok(b) => b,
                Err(r) => return r,
            };
            match app.vault.shorten_retention(b.days) {
                Ok(()) => json_resp(
                    StatusCode::OK,
                    &json!({"result": "ok", "status": status_json(&app, Some(&info))}),
                ),
                Err(e) => vault_err(&e),
            }
        }
        (&Method::GET, ["approvals"]) => {
            json_resp(StatusCode::OK, &json!({"approvals": app.approvals.list()}))
        }
        (&Method::POST, ["approvals", id]) => {
            let id = (*id).to_string();
            let body = match read_body(req).await {
                Ok(b) => b,
                Err(r) => return r,
            };
            #[derive(Deserialize)]
            struct B {
                decision: String,
                verify: Option<ProofBody>,
            }
            let b: B = match parse(&body) {
                Ok(b) => b,
                Err(r) => return r,
            };
            let d = match b.decision.as_str() {
                "allow_once" => Decision::AllowOnce,
                "allow_always" => {
                    // "always" exists for an HTTP request to a host only
                    if app
                        .approvals
                        .action_of(&id)
                        .is_some_and(|a| !engine::always_allowed(&a))
                    {
                        return err_field(
                            StatusCode::BAD_REQUEST,
                            "invalid_field",
                            "decision",
                            &i18n::t!("daemon.msg.alwaysUnavailable"),
                        );
                    }
                    Decision::AllowAlways
                }
                "deny" => Decision::Deny,
                _ => {
                    return err_field(
                        StatusCode::BAD_REQUEST,
                        "invalid_field",
                        "decision",
                        &i18n::t!("daemon.http.decisionValues"),
                    );
                }
            };
            // an answer that lets an agent in needs the person on the screen: "Allow once" once in a few minutes per window
            // session, "Always allow" every time (it outlives the session). A machine that cannot ask refuses it too
            // (docs/user-verification.md): the administrator's `policy.json` is the way out for a server
            // (with the strict mode off nothing is asked, and every answer is still journalled with its caller)
            if d != Decision::Deny
                && (!app.strict() || d == Decision::AllowAlways || !app.window.is_verified(&sid))
            {
                let proof = b.verify.as_ref().map(ProofBody::proof);
                let detail = approval_detail(&app, &id);
                match require_user(
                    &app,
                    Purpose::Approve,
                    &detail,
                    proof.as_ref(),
                    "window",
                    &format!("sid:{sid}"),
                    info.opened_by_agent.as_deref(),
                )
                .await
                {
                    // only a question that was really asked makes the session verified (with the strict mode off
                    // nothing was asked, and turning it on must not inherit that)
                    Ok(()) => {
                        if app.strict() {
                            app.window.mark_verified(&sid);
                        }
                    }
                    Err(d) => return verify_resp(&d),
                }
            }
            if app.approvals.decide(&id, d) {
                json_resp(StatusCode::OK, &json!({"result": "ok"}))
            } else {
                err(
                    StatusCode::NOT_FOUND,
                    "not_found",
                    &i18n::t!("daemon.msg.requestHandled"),
                )
            }
        }
        (&Method::GET, ["audit"]) => audit(&app, &query),
        (&Method::GET, ["settings"]) => json_resp(StatusCode::OK, &settings_json(&app)),
        (&Method::PUT, ["settings"]) => put_settings(&app, req, &sid, &info).await,
        (&Method::GET, ["decisions"]) => {
            json_resp(StatusCode::OK, &json!({"decisions": app.decisions.list()}))
        }
        (&Method::DELETE, ["decisions", id]) => {
            if app.decisions.revoke(id) {
                app.audit.daemon_event(
                    "approval",
                    &[
                        ("decision", json!("revoked")),
                        ("note", json!(id)),
                        ("via", json!("window")),
                        ("agent", json!(info.opened_by_agent)),
                    ],
                );
                json_resp(StatusCode::OK, &json!({"result": "ok"}))
            } else {
                err(
                    StatusCode::NOT_FOUND,
                    "not_found",
                    &i18n::t!("daemon.msg.noSuchDecision"),
                )
            }
        }
        (&Method::GET, ["connections"]) => {
            json_resp(StatusCode::OK, &json!({"connections": app.clients()}))
        }
        (_, ["update", ..]) => crate::updates::handle(&app, &method, &segs, req, &info).await,
        (_, ["clients", ..] | ["wrap"]) => {
            crate::http_integrations::handle(&app, &method, &segs, req).await
        }
        _ => not_found(),
    }
}

fn not_found() -> Resp {
    err(
        StatusCode::NOT_FOUND,
        "not_found",
        &i18n::t!("daemon.http.notFound"),
    )
}

/// `POST /api/server/check`: is there a Vaultwarden at this address? Nothing secret is sent.
async fn server_check(app: &Arc<App>, req: Request<Incoming>) -> Resp {
    let body = match read_body(req).await {
        Ok(b) => b,
        Err(r) => return r,
    };
    #[derive(Deserialize)]
    struct B {
        server: String,
    }
    let b: B = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    if let Err(wait) = app.check_limiter.hit(app.clock.now()) {
        return err(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            &i18n::t!("daemon.msg.tooManyChecks", wait = wait),
        );
    }
    let server = b.server.trim().trim_end_matches('/').to_string();
    match app.vault.probe_server(&server).await {
        Ok(p) => {
            let (kind, message) = match p.kind {
                vwclient::ServerKind::Vaultwarden => {
                    ("vaultwarden", i18n::t!("daemon.msg.probeVaultwarden"))
                }
                vwclient::ServerKind::Bitwarden => {
                    ("bitwarden", i18n::t!("daemon.msg.probeBitwarden"))
                }
                vwclient::ServerKind::Unknown => ("unknown", i18n::t!("daemon.msg.probeUnknown")),
            };
            json_resp(
                StatusCode::OK,
                &json!({"result": "ok", "reachable": true, "kind": kind, "version": p.version, "message": message}),
            )
        }
        Err(VaultError::Unavailable) => json_resp(
            StatusCode::OK,
            &json!({
                "result": "ok", "reachable": false, "kind": null, "version": null,
                "message": i18n::t!("daemon.msg.probeUnreachable")
            }),
        ),
        Err(e) => vault_err(&e),
    }
}

/// What a request of an agent says in the question that the system asks: the agent and the item.
fn approval_detail(app: &App, id: &str) -> String {
    app.approvals
        .list()
        .into_iter()
        .find(|a| a.id == id)
        .map(|a| {
            let who = a.agent.clone().unwrap_or_else(|| a.client.clone());
            format!("{who} → {} ({})", a.item, a.action)
        })
        .unwrap_or_default()
}

fn status_json(app: &App, session: Option<&SessionInfo>) -> Value {
    let v = app.vault.status();
    let s = app.settings.get();
    json!({
        // a hint for the strict mode only: in the default mode nothing refuses a window an agent opened, so the page
        // has nothing to warn about (the journal still names the agent)
        "window_opened_by_agent": session
            .filter(|_| app.strict())
            .and_then(|i| i.opened_by_agent.clone()),
        "mode": {
            "headless": app.window.is_headless(),
            "setting": s.headless.as_str(),
            "shows_ui": app.window.shows_ui(),
        },
        "tamper_notice": app.tamper_notice(),
        "language": s.language,
        "language_effective": crate::lang::effective(),
        "state": if v.unlocked { "unlocked" } else { "locked" },
        "lock_reason": v.lock_reason,
        "expires_at": v.expires_at,
        "retention_days": v.retention_days,
        "memory_only": v.memory_only,
        "key_store": crate::protector::key_store_json(),
        "restore_pending": v.restore_pending,
        "server": v.server,
        "email": v.email,
        "configured": !s.server.is_empty() && !s.email.is_empty(),
        "version": app.version,
        "pending_approvals": app.approvals.count(),
        "clients": app.clients().len(),
        "agents": found_agents(),
        "capabilities": app.capabilities(),
        "policy": policy_json(app),
        "window": {"port": app.window.port()},
        "protection": {"ask_on_first_use": s.ask_on_first_use, "bind_host": s.bind_host},
        "verification": app.verification_json(),
        "approval": app.allow_all.state_json(),
        "approval_default": crate::settings::DEFAULT_APPROVAL_MODE.as_str(),
    })
}

fn policy_json(app: &App) -> Value {
    json!({
        "max_retention_days": app.policy.max_retention_days,
        "choices": app.policy.choices(),
        "invalid": app.policy.invalid,
        "default_server": app.policy.default_server,
    })
}

fn settings_json(app: &App) -> Value {
    // a timed mode that has run out is closed first, so that the settings below say what is in force
    let _ = app.allow_all.is_on();
    let s = app.settings.get();
    json!({
        "settings": {
            "server": s.server,
            "email": s.email,
            "retention_days": s.retention_days,
            "ask_on_first_use": s.ask_on_first_use,
            "bind_host": s.bind_host,
            "idle_lock_minutes": s.idle_lock_minutes,
            "headless": s.headless.as_str(),
            "update_policy": s.update_policy.as_str(),
            "language": s.language,
            "approval_mode": s.approval_mode.as_str(),
            "allow_all_until": s.allow_all_until,
            "user_verification": s.user_verification.as_str(),
        },
        "approval": app.allow_all.state_json(),
        "verification": app.verification_json(),
        "policy": policy_json(app),
        "retention_choices": RETENTION_CHOICES,
    })
}

/// In the strict mode, the window that asks for a change that weakens the protection must not be one that an agent was
/// seen to open. This is a hint (a detached process is not seen); the authority is the verification of the person
/// (docs/user-verification.md). A refusal explains how to get a window of one's own. In the default mode it refuses
/// nobody: the agent is in the journal only.
fn require_user_window(app: &App, info: &SessionInfo) -> Result<(), Resp> {
    if app.strict() && info.opened_by_agent.is_some() {
        return Err(err(
            StatusCode::FORBIDDEN,
            "session_opened_by_agent",
            &i18n::t!(
                "daemon.http.agentWindowSettings",
                menu = crate::proto::menu_path()
            ),
        ));
    }
    Ok(())
}

/// Whether `new` puts the unattended mode on, or moves its end further away than `old` had it.
#[must_use]
pub fn allow_all_widened(old: &crate::settings::Settings, new: &crate::settings::Settings) -> bool {
    use crate::settings::ApprovalMode::AllowAll;
    if new.approval_mode != AllowAll {
        return false;
    }
    if old.approval_mode != AllowAll {
        return true;
    }
    let end = |s: &crate::settings::Settings| {
        s.allow_all_until
            .as_deref()
            .map(crate::clock::parse_rfc3339)
    };
    match (end(old), end(new)) {
        (Some(Some(a)), Some(Some(b))) => b > a,
        (None, None) | (None, Some(Some(_))) => false, // an end where there was none is narrower
        _ => true, // no end at all is the widest; an end that cannot be read is not trusted
    }
}

/// The body of `PUT /api/settings`.
#[derive(Deserialize, Default)]
#[serde(default)]
struct PutSettings {
    server: Option<String>,
    email: Option<String>,
    retention_days: Option<u32>,
    ask_on_first_use: Option<bool>,
    bind_host: Option<bool>,
    idle_lock_minutes: Option<u32>,
    headless: Option<String>,
    update_policy: Option<String>,
    language: Option<String>,
    approval_mode: Option<String>,
    allow_all_for: Option<String>,
    user_verification: Option<String>,
    confirm_server_change: Option<bool>,
    verify: Option<ProofBody>,
}

/// The settings that the body asks for, on top of `old`.
fn put_apply(app: &App, b: &PutSettings, old: &Settings) -> Result<Settings, Resp> {
    let mut s = old.clone();
    if let Some(v) = &b.server {
        s.server = v.trim().to_string();
    }
    if let Some(v) = &b.email {
        s.email = v.trim().to_string();
    }
    if let Some(v) = b.retention_days {
        s.retention_days = v;
    }
    if let Some(v) = b.ask_on_first_use {
        s.ask_on_first_use = v;
    }
    if let Some(v) = b.bind_host {
        s.bind_host = v;
    }
    if let Some(v) = b.idle_lock_minutes {
        s.idle_lock_minutes = v;
    }
    if let Some(v) = &b.headless {
        match crate::settings::HeadlessMode::parse(v) {
            Some(m) => s.headless = m,
            None => {
                return Err(invalid_resp(&Invalid {
                    field: "headless",
                    message: i18n::t!("daemon.http.headlessValues"),
                }));
            }
        }
    }
    if let Some(v) = &b.user_verification {
        match crate::settings::UserVerification::parse(v) {
            Some(m) => s.user_verification = m,
            None => {
                return Err(invalid_resp(&Invalid {
                    field: "user_verification",
                    message: i18n::t!("daemon.http.userVerificationValues"),
                }));
            }
        }
    }
    if let Some(v) = &b.update_policy {
        match crate::settings::UpdatePolicy::parse(v) {
            Some(m) => s.update_policy = m,
            None => {
                return Err(invalid_resp(&Invalid {
                    field: "update_policy",
                    message: i18n::t!("daemon.http.updatePolicyValues"),
                }));
            }
        }
    }
    if let Some(v) = &b.language {
        s.language = v.trim().to_string();
    }
    if let Some(v) = &b.approval_mode {
        match crate::settings::ApprovalMode::parse(v) {
            Some(crate::settings::ApprovalMode::AllowAll) => {
                let Ok(dur) =
                    crate::settings::parse_allow_all_for(b.allow_all_for.as_deref().unwrap_or(""))
                else {
                    return Err(invalid_resp(&Invalid {
                        field: "allow_all_for",
                        message: i18n::t!("daemon.http.allowAllForValues"),
                    }));
                };
                s.approval_mode = crate::settings::ApprovalMode::AllowAll;
                s.allow_all_until = dur.map(|d| app.allow_all.end_after(d));
            }
            Some(crate::settings::ApprovalMode::Ask) => {
                s.approval_mode = crate::settings::ApprovalMode::Ask;
                s.allow_all_until = None;
            }
            None => {
                return Err(invalid_resp(&Invalid {
                    field: "approval_mode",
                    message: i18n::t!("daemon.http.approvalModeValues"),
                }));
            }
        }
    }
    if let Err(i) = s.validate(&app.policy) {
        return Err(invalid_resp(&i));
    }
    Ok(s)
}

async fn put_settings(
    app: &Arc<App>,
    req: Request<Incoming>,
    sid: &str,
    info: &SessionInfo,
) -> Resp {
    let body = match read_body(req).await {
        Ok(b) => b,
        Err(r) => return r,
    };
    let b: PutSettings = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let confirm_server = b.confirm_server_change.unwrap_or(false);
    // a timed unattended mode that has run out is closed first, so that `old` is what is in force
    let _ = app.allow_all.is_on();
    let old = app.settings.get();
    let s = match put_apply(app, &b, &old) {
        Ok(s) => s,
        Err(r) => return r,
    };
    if (s.server != old.server || s.email != old.email) && app.vault.status().unlocked {
        return err(
            StatusCode::CONFLICT,
            "locked_required",
            &i18n::t!("daemon.http.lockFirst"),
        );
    }
    // a changed server address: the master password goes there from now on
    if !old.server.is_empty() && s.server != old.server {
        if let Err(r) = require_user_window(app, info) {
            return r;
        }
        if !confirm_server {
            return err_field(
                StatusCode::CONFLICT,
                "confirmation_required",
                "server",
                &i18n::t!("daemon.msg.serverChange", new = s.server, old = old.server),
            );
        }
    }
    // a change that takes protection away (the unattended mode counts too: turning it on, or moving its end
    // further away): the operating system asks the person on the screen. The page cannot answer for him: the
    // answer comes to the daemon, and a code, when there is one, is only in the dialog.
    let weak = weakenings(&old, &s);
    if !weak.is_empty() {
        if let Err(r) = require_user_window(app, info) {
            return r;
        }
        let proof = b.verify.as_ref().map(ProofBody::proof);
        if let Err(d) = require_user(
            app,
            Purpose::Settings,
            &weakening_detail(&weak, &s),
            proof.as_ref(),
            "window",
            &format!("sid:{sid}"),
            info.opened_by_agent.as_deref(),
        )
        .await
        {
            return verify_resp(&d);
        }
    }
    // read, change, save: one writer at a time (no `await` below)
    let txn = app.settings.txn();
    let cur = app.settings.get();
    let s = if cur == old {
        s
    } else {
        match put_apply(app, &b, &cur) {
            Ok(s) => s,
            Err(r) => return r,
        }
    };
    // the settings moved while the person was asked: what was verified must cover what is saved
    if !weakenings(&cur, &s).iter().all(|w| weak.contains(w)) {
        return err(
            StatusCode::CONFLICT,
            "conflict",
            &i18n::t!("daemon.msg.settingsChangedRetry"),
        );
    }
    let old = cur;
    if app.settings.set(s.clone()).is_err() {
        return err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            &i18n::t!("daemon.msg.saveFailed"),
        );
    }
    if s.language != old.language {
        crate::lang::apply_setting(&s.language);
    }
    if s.ask_on_first_use != old.ask_on_first_use || s.bind_host != old.bind_host {
        app.audit.daemon_event(
            "settings",
            &[(
                "note",
                json!(format!(
                    "ask_on_first_use={} bind_host={}",
                    s.ask_on_first_use, s.bind_host
                )),
            )],
        );
    }
    if s.update_policy != old.update_policy {
        app.audit.daemon_event(
            "settings",
            &[(
                "note",
                json!(format!("update_policy={}", s.update_policy.as_str())),
            )],
        );
    }
    if s.retention_days != old.retention_days {
        app.audit.daemon_event(
            "settings",
            &[(
                "note",
                json!(format!("retention_days={}", s.retention_days)),
            )],
        );
    }
    drop(txn);
    app.settings_changed(&old, &s, "window", info.opened_by_agent.as_deref());
    app.journal_settings_diff(&old, &s, "window", info.opened_by_agent.as_deref());
    json_resp(StatusCode::OK, &settings_json(app))
}

fn audit(app: &App, query: &str) -> Resp {
    let mut since = None;
    let mut limit = 200usize;
    for (k, v) in query.split('&').filter_map(|p| p.split_once('=')) {
        match k {
            "since" if !v.is_empty() => {
                let decoded = v
                    .replace("%3A", ":")
                    .replace("%3a", ":")
                    .replace("%2B", "+")
                    .replace("%2b", "+");
                match parse_rfc3339(&decoded) {
                    Some(t) => since = Some(t),
                    None => {
                        return err_field(
                            StatusCode::BAD_REQUEST,
                            "invalid_field",
                            "since",
                            &i18n::t!("daemon.msg.sinceFormat"),
                        );
                    }
                }
            }
            "limit" => match v.parse::<usize>() {
                Ok(n) if n > 0 => limit = n.min(1000),
                _ => {
                    return err_field(
                        StatusCode::BAD_REQUEST,
                        "invalid_field",
                        "limit",
                        &i18n::t!("daemon.msg.limitRange"),
                    );
                }
            },
            _ => {}
        }
    }
    json_resp(
        StatusCode::OK,
        &json!({"events": app.audit.read(since, limit)}),
    )
}

async fn unlock(app: &Arc<App>, req: Request<Incoming>, info: &SessionInfo) -> Resp {
    let body = match read_body(req).await {
        Ok(b) => b,
        Err(r) => return r,
    };
    #[derive(Deserialize)]
    struct Tf {
        provider: String,
        code: Zeroizing<String>,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct B {
        server: String,
        email: String,
        password: Option<Zeroizing<String>>,
        twofactor: Option<Tf>,
        retention_days: Option<u32>,
        confirm_server_change: Option<bool>,
    }
    let b: B = match parse(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    drop(body);
    // an address other than the saved one gets the master password: the user confirms it, and an agent's window
    // cannot do that
    {
        let saved = app.settings.get().server;
        let given = b.server.trim().trim_end_matches('/').to_lowercase();
        if !given.is_empty()
            && !saved.is_empty()
            && given != saved.trim_end_matches('/').to_lowercase()
        {
            if app.strict() && info.opened_by_agent.is_some() {
                return require_user_window(app, info)
                    .err()
                    .unwrap_or_else(forbidden);
            }
            if !b.confirm_server_change.unwrap_or(false) {
                return err_field(
                    StatusCode::CONFLICT,
                    "confirmation_required",
                    "server",
                    &i18n::t!(
                        "daemon.msg.unlockServerChange",
                        given = b.server.trim(),
                        saved = saved
                    ),
                );
            }
        }
    }
    let tf = match b.twofactor {
        Some(t) => match Factor::parse(&t.provider) {
            Some(f) => Some((f, t.code)),
            None => {
                return err_field(
                    StatusCode::BAD_REQUEST,
                    "invalid_field",
                    "twofactor.provider",
                    &i18n::t!("daemon.msg.twofactorProvider"),
                );
            }
        },
        None => None,
    };
    let result = match b.password.filter(|p| !p.is_empty()) {
        Some(password) => {
            if let Err(wait) = app.unlock_limiter.hit(app.clock.now()) {
                let mut r = err(
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate_limited",
                    &i18n::t!("daemon.msg.tooManyUnlocks", wait = wait),
                );
                if let Ok(v) = HeaderValue::from_str(&wait.to_string()) {
                    r.headers_mut().insert("retry-after", v);
                }
                return r;
            }
            let s = app.settings.get();
            let server = if b.server.is_empty() {
                s.server
            } else {
                b.server
            };
            let email = if b.email.is_empty() { s.email } else { b.email };
            let retention_days = b.retention_days.unwrap_or(s.retention_days);
            let first = app
                .vault
                .begin_unlock(UnlockRequest {
                    server,
                    email,
                    password,
                    retention_days,
                })
                .await;
            match (first, tf) {
                (Ok(UnlockOutcome::TwoFactor { .. }), Some((f, code))) => {
                    app.vault.continue_unlock(f, code).await
                }
                (r, _) => r,
            }
        }
        None => match tf {
            Some((f, code)) => app.vault.continue_unlock(f, code).await,
            None => {
                return err_field(
                    StatusCode::BAD_REQUEST,
                    "invalid_field",
                    "password",
                    &i18n::t!("daemon.msg.passwordRequired"),
                );
            }
        },
    };
    match result {
        Ok(UnlockOutcome::Unlocked { warning }) => json_resp(
            StatusCode::OK,
            &json!({"result": "unlocked", "warning": warning, "status": status_json(app, Some(info))}),
        ),
        Ok(UnlockOutcome::TwoFactor {
            providers,
            attempt,
            retry,
        }) => json_resp(
            StatusCode::OK,
            &json!({
                "result": "twofactor_required",
                "providers": providers,
                "attempt": attempt,
                "retry": retry,
                "message": if retry { i18n::t!("daemon.msg.codeRetry") } else { i18n::t!("daemon.msg.codeNeeded") },
            }),
        ),
        Err(VaultError::AuthFailed) => {
            app.audit.daemon_event(
                "vault",
                &[("note", json!("unlock_failed")), ("status", json!("error"))],
            );
            vault_err(&VaultError::AuthFailed)
        }
        Err(e) => vault_err(&e),
    }
}
