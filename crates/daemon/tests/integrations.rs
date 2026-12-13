//! The window routes for agents and wrapping, over a fake `Integrations`.

mod common;

use std::sync::Arc;
use std::sync::Mutex;

use async_trait::async_trait;
use common::{Env, Opts};
use daemon::integrations::{
    ActionResult, ClientView, Fail, FailKind, Integrations, ManualEntry, WrapItem,
};
use serde_json::json;

#[derive(Default)]
struct Fake {
    calls: Mutex<Vec<String>>,
}

fn view(id: &str, connected: bool) -> ClientView {
    ClientView {
        id: id.into(),
        name: id.into(),
        installed: true,
        connected,
        version: Some("1.2.3".into()),
        reason: None,
        state: if connected {
            "connected"
        } else {
            "not_connected"
        }
        .into(),
        manual: None,
    }
}

#[async_trait]
impl Integrations for Fake {
    async fn clients(&self) -> Vec<ClientView> {
        let mut registry = view("agent-registry", false);
        registry.state = "manual".into();
        registry.manual = Some(ManualEntry {
            title: "t".into(),
            text: "{}".into(),
        });
        vec![view("claude-code", true), registry]
    }
    async fn connect(&self, id: &str) -> Result<(ActionResult, ClientView), Fail> {
        self.calls.lock().unwrap().push(format!("connect {id}"));
        match id {
            "claude-code" => Ok((
                ActionResult {
                    result: "connected".into(),
                    message: "ok".into(),
                },
                view(id, true),
            )),
            "codex" => Err(Fail {
                kind: FailKind::Failed,
                code: "cli_failed",
                message: "команда не сработала".into(),
            }),
            "qwen-code" => Err(Fail {
                kind: FailKind::Timeout,
                code: "cli_timeout",
                message: "долго".into(),
            }),
            "agent-registry" => Err(Fail {
                kind: FailKind::Conflict,
                code: "manual_required",
                message: "вручную".into(),
            }),
            _ => Err(Fail {
                kind: FailKind::NotFound,
                code: "unknown_client",
                message: "нет".into(),
            }),
        }
    }
    async fn disconnect(&self, id: &str) -> Result<(ActionResult, ClientView), Fail> {
        self.calls.lock().unwrap().push(format!("disconnect {id}"));
        Ok((
            ActionResult {
                result: "disconnected".into(),
                message: "ok".into(),
            },
            view(id, false),
        ))
    }
    async fn wrap_list(&self) -> Result<Vec<WrapItem>, Fail> {
        Ok(vec![WrapItem {
            id: "claude-code:playwright".into(),
            agent: "claude-code".into(),
            agent_name: "Claude Code".into(),
            name: "playwright".into(),
            label: "Playwright MCP (браузер)".into(),
            command: "npx @playwright/mcp@latest".into(),
            wrapped: false,
            supported: true,
            reason: None,
        }])
    }
    async fn wrap_set(&self, id: &str, enabled: bool) -> Result<ActionResult, Fail> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("wrap {id} {enabled}"));
        if id.contains("bad") {
            return Err(Fail {
                kind: FailKind::Invalid,
                code: "invalid",
                message: "плохо".into(),
            });
        }
        Ok(ActionResult {
            result: if enabled { "wrapped" } else { "unwrapped" }.into(),
            message: "ok".into(),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_integrations_the_routes_say_so_and_capabilities_are_off() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let st = w.status().await;
    assert_eq!(
        st["capabilities"],
        json!({"clients": false, "wrap": false, "updates": false})
    );
    for (m, p) in [
        ("GET", "/api/clients"),
        ("POST", "/api/clients/codex/connect"),
        ("GET", "/api/wrap"),
    ] {
        let (code, v, _) = w.req(m, p, Some(json!({}))).await;
        assert_eq!(code, 503, "{m} {p}");
        assert_eq!(v["error"]["code"], "unavailable");
    }
    // the connected processes moved to /api/connections
    let (code, v, _) = w.req("GET", "/api/connections", None).await;
    assert_eq!(code, 200);
    assert!(v["connections"].is_array());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn routes_map_results_and_failures() {
    let e = Env::new(Opts::default()).await;
    let fake = Arc::new(Fake::default());
    e.app().set_integrations(fake.clone());
    let w = e.web_login().await;
    assert_eq!(
        w.status().await["capabilities"],
        json!({"clients": true, "wrap": true, "updates": false})
    );

    let (code, v, _) = w.req("GET", "/api/clients", None).await;
    assert_eq!(code, 200);
    assert_eq!(v["clients"][0]["id"], "claude-code");
    assert_eq!(v["clients"][0]["connected"], true);
    assert_eq!(v["clients"][1]["state"], "manual");
    assert_eq!(v["clients"][1]["manual"]["text"], "{}");

    let (code, v, _) = w
        .req("POST", "/api/clients/claude-code/connect", Some(json!({})))
        .await;
    assert_eq!(code, 200);
    assert_eq!(v["result"], "connected");
    assert_eq!(v["client"]["connected"], true);

    for (id, status, ecode) in [
        ("codex", 502, "cli_failed"),
        ("qwen-code", 504, "cli_timeout"),
        ("agent-registry", 409, "manual_required"),
        ("nobody", 404, "unknown_client"),
    ] {
        let (code, v, _) = w
            .req(
                "POST",
                &format!("/api/clients/{id}/connect"),
                Some(json!({})),
            )
            .await;
        assert_eq!(code, status, "{id}");
        assert_eq!(v["error"]["code"], ecode, "{id}");
        assert!(v["error"]["message"].is_string());
    }

    let (code, v, _) = w
        .req("POST", "/api/clients/codex/disconnect", Some(json!({})))
        .await;
    assert_eq!((code, v["result"].as_str()), (200, Some("disconnected")));

    let (code, v, _) = w.req("GET", "/api/wrap", None).await;
    assert_eq!(code, 200);
    assert_eq!(v["servers"][0]["id"], "claude-code:playwright");
    assert_eq!(v["servers"][0]["wrapped"], false);

    let (code, v, _) = w
        .req(
            "POST",
            "/api/wrap",
            Some(json!({"id": "claude-code:playwright", "enabled": true})),
        )
        .await;
    assert_eq!((code, v["result"].as_str()), (200, Some("wrapped")));
    let (code, v, _) = w
        .req(
            "POST",
            "/api/wrap",
            Some(json!({"id": "claude-code:bad", "enabled": true})),
        )
        .await;
    assert_eq!((code, v["error"]["code"].as_str()), (400, Some("invalid")));
    // a body without the fields is a bad request, not a call
    let (code, _, _) = w.req("POST", "/api/wrap", Some(json!({"id": "x"}))).await;
    assert_eq!(code, 400);

    let calls = fake.calls.lock().unwrap().clone();
    assert!(calls.contains(&"wrap claude-code:playwright true".to_string()));
    assert!(!calls.iter().any(|c| c == "wrap x false"));
}
