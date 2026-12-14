//! Routes of the window for agents and wrapping (`/api/clients…`, `/api/wrap`). Contract: `docs/daemon-api.md`.

use std::sync::Arc;

use hyper::body::Incoming;
use hyper::{Method, Request, StatusCode};
use serde::Deserialize;
use serde_json::json;

use crate::app::App;
use crate::http::{Resp, err, json_resp, parse, read_body};
use crate::integrations::{Fail, FailKind, Integrations};

fn fail(f: &Fail) -> Resp {
    let status = match f.kind {
        FailKind::NotFound => StatusCode::NOT_FOUND,
        FailKind::Conflict => StatusCode::CONFLICT,
        FailKind::Failed => StatusCode::BAD_GATEWAY,
        FailKind::Timeout => StatusCode::GATEWAY_TIMEOUT,
        FailKind::Invalid => StatusCode::BAD_REQUEST,
    };
    err(status, f.code, &f.message)
}

/// Serves one request; the session was checked by the caller.
pub async fn handle(
    app: &Arc<App>,
    method: &Method,
    segs: &[&str],
    req: Request<Incoming>,
) -> Resp {
    let Some(i) = app.integrations() else {
        return err(
            StatusCode::SERVICE_UNAVAILABLE,
            "unavailable",
            &i18n::t!("daemon.http.integrationsUnavailable"),
        );
    };
    run(&*i, method, segs, req).await
}

async fn run(i: &dyn Integrations, method: &Method, segs: &[&str], req: Request<Incoming>) -> Resp {
    match (method, segs) {
        (&Method::GET, ["clients"]) => {
            json_resp(StatusCode::OK, &json!({"clients": i.clients().await}))
        }
        (&Method::POST, ["clients", id, "connect"]) => match i.connect(id).await {
            Ok((r, c)) => json_resp(
                StatusCode::OK,
                &json!({"result": r.result, "message": r.message, "client": c}),
            ),
            Err(f) => fail(&f),
        },
        (&Method::POST, ["clients", id, "disconnect"]) => match i.disconnect(id).await {
            Ok((r, c)) => json_resp(
                StatusCode::OK,
                &json!({"result": r.result, "message": r.message, "client": c}),
            ),
            Err(f) => fail(&f),
        },
        (&Method::GET, ["wrap"]) => match i.wrap_list().await {
            Ok(v) => json_resp(StatusCode::OK, &json!({"servers": v})),
            Err(f) => fail(&f),
        },
        (&Method::POST, ["wrap"]) => {
            let body = match read_body(req).await {
                Ok(b) => b,
                Err(r) => return r,
            };
            #[derive(Deserialize)]
            struct B {
                id: String,
                enabled: bool,
            }
            let b: B = match parse(&body) {
                Ok(b) => b,
                Err(r) => return r,
            };
            match i.wrap_set(&b.id, b.enabled).await {
                Ok(r) => json_resp(
                    StatusCode::OK,
                    &json!({"result": r.result, "message": r.message}),
                ),
                Err(f) => fail(&f),
            }
        }
        _ => err(
            StatusCode::NOT_FOUND,
            "not_found",
            &i18n::t!("daemon.http.notFound"),
        ),
    }
}
