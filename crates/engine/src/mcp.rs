//! MCP server over stdio: JSON-RPC lines, tools `http_request`, `exec`, `write_file`, `find_items`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio_util::sync::CancellationToken;

use crate::engine::Engine;
use crate::json::Json;

/// The `instructions` field of the `initialize` answer (at most 800 characters in English; the other languages stay within 1100, see the dictionary tests), in the language of the broker.
#[must_use]
pub fn instructions() -> String {
    i18n::t!("engine.mcp.instructions")
}

/// Protocol versions the server speaks, newest first. An unknown version gets the newest.
pub const SUPPORTED_VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// The `tools/list` answer: the four tools with their input schemas, described in the language of the broker.
#[must_use]
pub fn tools() -> serde_json::Value {
    let s = json!({"type": "string"});
    json!([
        {
            "name": "http_request",
            "description": i18n::t!("engine.mcp.httpRequest.description"),
            "inputSchema": {"type": "object", "required": ["method", "url"], "properties": {
                "method": {"type": "string", "enum": ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"]},
                "url": {"type": "string", "description": i18n::t!("engine.mcp.httpRequest.url")},
                "headers": {"type": "object", "additionalProperties": {"type": "string"}},
                "query": {"type": "object", "additionalProperties": {"type": "string"}, "description": i18n::t!("engine.mcp.httpRequest.query")},
                "body": {"type": "string", "description": i18n::t!("engine.mcp.httpRequest.body")},
                "json": {"type": "object", "description": i18n::t!("engine.mcp.httpRequest.json")},
                "basic_auth": {"type": "object", "required": ["username", "password"], "properties": {"username": s, "password": s}},
                "destination_item": {"type": "string", "description": i18n::t!("engine.mcp.httpRequest.destinationItem")},
                "timeout_ms": {"type": "integer", "description": i18n::t!("engine.mcp.httpRequest.timeoutMs")},
                "max_bytes": {"type": "integer", "description": i18n::t!("engine.mcp.httpRequest.maxBytes")}
            }}
        },
        {
            "name": "exec",
            "description": i18n::t!("engine.mcp.exec.description"),
            "inputSchema": {"type": "object", "required": ["command", "shell"], "properties": {
                "command": s,
                "shell": {"type": "string", "enum": ["bash", "powershell", "cmd"]},
                "cwd": s,
                "stdin": s,
                "timeout_ms": {"type": "integer", "description": i18n::t!("engine.mcp.exec.timeoutMs")},
                "max_bytes": {"type": "integer", "description": i18n::t!("engine.mcp.exec.maxBytes")}
            }}
        },
        {
            "name": "write_file",
            "description": i18n::t!("engine.mcp.writeFile.description"),
            "inputSchema": {"type": "object", "required": ["path", "template"], "properties": {
                "path": s,
                "template": s,
                "overwrite": {"type": "boolean", "description": i18n::t!("engine.mcp.writeFile.overwrite")}
            }}
        },
        {
            "name": "find_items",
            "description": i18n::t!("engine.mcp.findItems.description"),
            "annotations": {"readOnlyHint": true, "openWorldHint": false},
            "inputSchema": {"type": "object", "properties": {
                "query": {"type": "string", "description": i18n::t!("engine.mcp.findItems.query")},
                "limit": {"type": "integer", "minimum": 1, "maximum": 100, "description": i18n::t!("engine.mcp.findItems.limit")}
            }}
        }
    ])
}

/// An MCP server bound to an engine.
pub struct Server {
    /// The engine that runs the tools.
    pub engine: Arc<Engine>,
    /// `serverInfo.name` (default `vaultwarden-mcp-broker`).
    pub name: String,
    /// `serverInfo.version`.
    pub version: String,
}

type Writer = Arc<tokio::sync::Mutex<Box<dyn AsyncWrite + Send + Unpin>>>;
type Cancels = Arc<Mutex<HashMap<String, CancellationToken>>>;

async fn send(w: &Writer, mut line: Vec<u8>) {
    line.push(b'\n');
    let mut g = w.lock().await;
    let _ = g.write_all(&line).await;
    let _ = g.flush().await;
}

fn reply(id: &Json, result: &serde_json::Value) -> Vec<u8> {
    let mut out = br#"{"jsonrpc":"2.0","id":"#.to_vec();
    id.write(&mut out);
    out.extend_from_slice(br#","result":"#);
    out.extend_from_slice(result.to_string().as_bytes());
    out.push(b'}');
    out
}

fn rpc_error(id: &Json, code: i32, msg: &str) -> Vec<u8> {
    let mut out = br#"{"jsonrpc":"2.0","id":"#.to_vec();
    id.write(&mut out);
    out.extend_from_slice(br#","error":"#);
    out.extend_from_slice(json!({"code": code, "message": msg}).to_string().as_bytes());
    out.push(b'}');
    out
}

impl Server {
    /// A server with default name and the crate version.
    #[must_use]
    pub fn new(engine: Arc<Engine>) -> Self {
        Server {
            engine,
            name: "vaultwarden-mcp-broker".into(),
            version: env!("CARGO_PKG_VERSION").into(),
        }
    }

    /// Reads requests from `r`, writes answers to `w`; returns after EOF and after the running calls finish.
    ///
    /// # Errors
    /// A read error of `r`.
    pub async fn serve<R, W>(&self, r: R, w: W) -> std::io::Result<()>
    where
        R: AsyncRead + Unpin,
        W: AsyncWrite + Send + Unpin + 'static,
    {
        let writer: Writer = Arc::new(tokio::sync::Mutex::new(Box::new(w)));
        let cancels: Cancels = Arc::new(Mutex::new(HashMap::new()));
        let mut tasks = tokio::task::JoinSet::new();
        let mut rd = BufReader::with_capacity(1 << 20, r);
        let mut line = Vec::new();
        loop {
            line.clear();
            let n = rd.read_until(b'\n', &mut line).await?;
            let trimmed = line.trim_ascii();
            if !trimmed.is_empty()
                && let Some(msg) = Json::parse(trimmed)
            {
                self.dispatch(msg, &writer, &cancels, &mut tasks).await;
            }
            if n == 0 {
                break;
            }
        }
        while tasks.join_next().await.is_some() {}
        Ok(())
    }

    async fn dispatch(
        &self,
        m: Json,
        writer: &Writer,
        cancels: &Cancels,
        tasks: &mut tokio::task::JoinSet<()>,
    ) {
        let id = m.get("id").filter(|v| !v.is_null()).cloned();
        let method = m
            .get("method")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string();
        let params = m.get("params");
        match method.as_str() {
            "initialize" => {
                if let Some(n) = params
                    .and_then(|p| p.get("clientInfo"))
                    .and_then(|c| c.get("name"))
                    .and_then(Json::as_str)
                    && !n.is_empty()
                {
                    self.engine.set_client(n);
                }
                let asked = params
                    .and_then(|p| p.get("protocolVersion"))
                    .and_then(Json::as_str)
                    .unwrap_or("");
                let ver = SUPPORTED_VERSIONS
                    .iter()
                    .find(|v| **v == asked)
                    .copied()
                    .unwrap_or(SUPPORTED_VERSIONS[0]);
                if let Some(id) = &id {
                    let res = json!({
                        "protocolVersion": ver,
                        "capabilities": {"tools": {}},
                        "serverInfo": {"name": self.name, "version": self.version},
                        "instructions": instructions(),
                    });
                    send(writer, reply(id, &res)).await;
                }
            }
            "ping" => {
                if let Some(id) = &id {
                    send(writer, reply(id, &json!({}))).await;
                }
            }
            "tools/list" => {
                if let Some(id) = &id {
                    send(writer, reply(id, &json!({"tools": tools()}))).await;
                }
            }
            "notifications/cancelled" => {
                if let Some(rid) = params.and_then(|p| p.get("requestId")) {
                    let key = String::from_utf8_lossy(&rid.to_vec()).into_owned();
                    if let Some(tok) = cancels
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .get(&key)
                    {
                        tok.cancel();
                    }
                }
            }
            "tools/call" => {
                let Some(id) = id else { return };
                let name = params.and_then(|p| p.get("name")).and_then(Json::as_str);
                let Some(name) = name.filter(|_| matches!(params, Some(Json::Obj(_)))) else {
                    send(writer, rpc_error(&id, -32602, "invalid params")).await;
                    return;
                };
                if !matches!(name, "http_request" | "exec" | "write_file" | "find_items") {
                    send(writer, rpc_error(&id, -32602, "unknown tool")).await;
                    return;
                }
                let name = name.to_string();
                let args = params
                    .and_then(|p| p.get("arguments"))
                    .map(Json::to_vec)
                    .unwrap_or_default();
                let tok = CancellationToken::new();
                let key = String::from_utf8_lossy(&id.to_vec()).into_owned();
                cancels
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(key.clone(), tok.clone());
                let (engine, writer, cancels) = (
                    Arc::clone(&self.engine),
                    Arc::clone(writer),
                    Arc::clone(cancels),
                );
                tasks.spawn(async move {
                    let out = engine.call_tool_reply(&name, &args, &tok).await;
                    cancels
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .remove(&key);
                    let mut res = json!({"content": [{"type": "text", "text": out.text}]});
                    if out.is_error {
                        res["isError"] = json!(true);
                    }
                    // an error that has a code goes out as a structure too: the agent reads the code and the lists
                    if let Some(v) = out.structured {
                        res["structuredContent"] = v;
                    }
                    send(&writer, reply(&id, &res)).await;
                });
            }
            _ => {
                if let Some(id) = &id {
                    send(writer, rpc_error(id, -32601, "method not found")).await;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instructions_fit() {
        let ins = instructions();
        let n = ins.chars().count();
        assert!(n > 0 && n <= 800, "{n}");
        for w in [
            "{{vw:item}}",
            "http_request",
            "exec",
            "write_file",
            "username",
            "totp",
            "notes",
            "uri",
            "{{vw:item:name}}",
            "field:",
            "find_items",
        ] {
            assert!(ins.contains(w), "{w}");
        }
    }

    #[test]
    fn tools_list_size() {
        let t = tools();
        assert_eq!(t.as_array().unwrap().len(), 4);
        assert!(t.to_string().len() <= 7000, "{}", t.to_string().len());
    }

    #[test]
    fn find_items_is_read_only_and_described_in_every_language() {
        let t = tools();
        let f = &t[3];
        assert_eq!(f["name"], "find_items");
        assert_eq!(f["annotations"]["readOnlyHint"], true);
        let props = f["inputSchema"]["properties"].as_object().unwrap();
        assert_eq!(props.len(), 2);
        assert_eq!(props["query"]["type"], "string");
        assert_eq!(props["limit"]["type"], "integer");
        assert_eq!(props["limit"]["maximum"], 100);
        // nothing is required: no query lists the items
        assert!(f["inputSchema"].get("required").is_none());
        let en = i18n::tl!(i18n::Lang::En, "engine.mcp.findItems.description");
        for lang in i18n::Lang::ALL {
            for key in [
                "engine.mcp.findItems.description",
                "engine.mcp.findItems.query",
                "engine.mcp.findItems.limit",
            ] {
                assert!(!i18n::tl!(lang, key).is_empty(), "{} {key}", lang.id());
            }
            let d = i18n::tl!(lang, "engine.mcp.findItems.description");
            assert!(
                d.contains("{{vw:"),
                "{}: the placeholder forms are in the description",
                lang.id()
            );
            if lang != i18n::Lang::En {
                assert_ne!(d, en, "{} is not translated", lang.id());
            }
            // the agent is told, in every language, to look an item up before it writes a placeholder
            let ins = i18n::tl!(lang, "engine.mcp.instructions");
            assert!(ins.contains("find_items"), "{}: {ins}", lang.id());
        }
    }

    #[test]
    fn destination_item_is_in_the_schema_and_in_every_language() {
        let t = tools();
        let props = &t[0]["inputSchema"]["properties"];
        assert_eq!(props["destination_item"]["type"], "string");
        assert!(
            !props["destination_item"]["description"]
                .as_str()
                .unwrap()
                .is_empty()
        );
        // not a required argument, and only `http_request` has it
        assert!(
            !t[0]["inputSchema"]["required"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r == "destination_item")
        );
        assert!(!t[1]["inputSchema"]["properties"]["destination_item"].is_object());
        assert!(!t[2]["inputSchema"]["properties"]["destination_item"].is_object());
        // the text of every language names the parameter, keeps its placeholder literal and is not left in English
        let en_param = i18n::tl!(i18n::Lang::En, "engine.mcp.httpRequest.destinationItem");
        for lang in i18n::Lang::ALL {
            let desc = i18n::tl!(lang, "engine.mcp.httpRequest.description");
            assert!(desc.contains("destination_item"), "{}: {desc}", lang.id());
            let param = i18n::tl!(lang, "engine.mcp.httpRequest.destinationItem");
            assert!(!param.is_empty(), "{}", lang.id());
            if lang != i18n::Lang::En {
                assert_ne!(param, en_param, "{} is not translated", lang.id());
            }
            for key in [
                "engine.http.destinationNoUri",
                "engine.http.redirectNotAdmitted",
            ] {
                let m = i18n::tl!(lang, key);
                assert!(m.contains("destination_item"), "{} {key}: {m}", lang.id());
            }
        }
        assert!(t.to_string().len() <= 7000);
    }

    #[test]
    fn error_shape() {
        let e = rpc_error(&Json::Num("7".into()), -32601, "method not found");
        assert_eq!(
            String::from_utf8(e).unwrap(),
            r#"{"jsonrpc":"2.0","id":7,"error":{"code":-32601,"message":"method not found"}}"#
        );
    }
}
