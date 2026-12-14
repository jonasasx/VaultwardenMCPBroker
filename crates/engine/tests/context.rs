//! `Resolver::resolve_in`: the engine tells the resolver what the call is for; refusal kinds of the source map to
//! the agent messages of a denied call.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use engine::{
    CallContext, Config, Engine, ErrorKind, MemAuditor, Ref, Resolver, Secret, SecretError,
};
use serde_json::json;

struct Spy {
    seen: Mutex<Vec<(String, CallContext)>>,
    fail: Option<ErrorKind>,
}

#[async_trait]
impl Resolver for Spy {
    async fn resolve(&self, _r: &Ref) -> Result<Secret, SecretError> {
        Err(SecretError(ErrorKind::Unavailable))
    }

    async fn resolve_in(&self, r: &Ref, ctx: &CallContext) -> Result<Secret, SecretError> {
        self.seen.lock().unwrap().push((r.to_string(), ctx.clone()));
        match self.fail {
            Some(k) => Err(SecretError(k)),
            None => Ok(Secret::new(b"ctx-secret-value".to_vec())),
        }
    }
}

fn engine(spy: &Arc<Spy>) -> (Arc<Engine>, Arc<MemAuditor>) {
    let aud = Arc::new(MemAuditor::new());
    let e = Engine::new(Config {
        resolver: Some(spy.clone()),
        auditor: Some(aud.clone()),
        client: "spy-agent".into(),
        ..Config::default()
    });
    (e, aud)
}

#[tokio::test]
async fn context_reaches_resolver() {
    let spy = Arc::new(Spy {
        seen: Mutex::new(Vec::new()),
        fail: None,
    });
    let (e, _) = engine(&spy);
    // the call itself fails later (nothing listens), only the context matters
    let _ = e
        .call_tool(
            "http_request",
            json!({"method":"GET","url":"http://127.0.0.1:9/x?a={{vw:rec:token}}"})
                .to_string()
                .as_bytes(),
        )
        .await;
    let _ = e
        .call_tool(
            "exec",
            json!({"shell":"bash","command":"true \"{{vw:rec2}}\""})
                .to_string()
                .as_bytes(),
        )
        .await;
    let seen = spy.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].0, "rec:token");
    assert_eq!(seen[0].1.action, "http_request");
    assert_eq!(seen[0].1.host, "127.0.0.1:9");
    assert_eq!(seen[0].1.client, "spy-agent");
    assert_eq!(seen[1].1.action, "exec");
    assert_eq!(seen[1].1.host, "");
    assert_ne!(seen[0].1.call_id, seen[1].1.call_id);
}

#[tokio::test]
async fn refusal_kinds_become_denied_messages() {
    for (kind, needle, status) in [
        (
            ErrorKind::Denied,
            "did not allow the use of the secret",
            "denied",
        ),
        (
            ErrorKind::HostDenied,
            "the address is not allowed for this item",
            "denied",
        ),
        (
            ErrorKind::ApprovalTimeout,
            "the user did not answer the request",
            "denied",
        ),
    ] {
        let spy = Arc::new(Spy {
            seen: Mutex::new(Vec::new()),
            fail: Some(kind),
        });
        let (e, aud) = engine(&spy);
        let (text, is_err) = e
            .call_tool(
                "exec",
                json!({"shell":"bash","command":"true {{vw:rec}}"})
                    .to_string()
                    .as_bytes(),
            )
            .await;
        assert!(is_err);
        assert!(text.contains(needle), "{kind:?}: {text}");
        let ev = aud.events();
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].status, status);
        assert_eq!(ev[0].decision, "deny");
    }
}
