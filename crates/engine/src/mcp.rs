//! MCP server over stdio: JSON-RPC lines, tools `http_request`, `exec`, `write_file`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio_util::sync::CancellationToken;

use crate::engine::Engine;
use crate::json::Json;

/// The `instructions` field of the `initialize` answer (at most 800 characters).
pub const INSTRUCTIONS: &str = "Секреты применять только этими инструментами: значение агенту не видно. Пароль, токен, ключ не проси и не печатай, а пиши плейсхолдер {{vw:запись}} (пароль) или {{vw:запись:поле}} в строке аргумента; поле: username, totp, notes, uri; любое другое имя — пользовательское поле ({{vw:запись:имя}}), префикс field: нужен, только если оно названо как встроенное (field:notes). http_request вместо curl: запрос с токеном, Basic через basic_auth. exec вместо Bash/PowerShell, когда команде нужен секрет: плейсхолдер станет переменной окружения (в bash пиши в двойных кавычках). write_file вместо записи файла (.env, netrc, JSON) с секретом. Вывод очищается от значения. Обычный Bash с плейсхолдером выполнится буквально. Отказ или заблокированное хранилище: не повторяй вызов, сообщи пользователю.";

/// Protocol versions the server speaks, newest first. An unknown version gets the newest.
pub const SUPPORTED_VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// The `tools/list` answer: the three tools with their input schemas.
#[must_use]
pub fn tools() -> serde_json::Value {
    let s = json!({"type": "string"});
    json!([
        {
            "name": "http_request",
            "description": "HTTP-запрос с секретом вместо curl. Плейсхолдеры {{vw:запись[:поле]}} допустимы в url (кроме хоста), headers, query, body, json, basic_auth. Basic: basic_auth {username, password}, base64 считает брокер. Ответ: статус, заголовки (значения Set-Cookie скрыты), тело, очищенные от значения. Редирект на другой хост идёт без авторизационных заголовков и подставленных значений. Поле: username, totp, notes, uri или имя пользовательского поля (field:имя, если оно названо как встроенное).",
            "inputSchema": {"type": "object", "required": ["method", "url"], "properties": {
                "method": {"type": "string", "enum": ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"]},
                "url": {"type": "string", "description": "http(s) URL; значение в плейсхолдере кодируется как компонент URL"},
                "headers": {"type": "object", "additionalProperties": {"type": "string"}},
                "query": {"type": "object", "additionalProperties": {"type": "string"}, "description": "значения строками; кодируются брокером"},
                "body": {"type": "string", "description": "тело как есть"},
                "json": {"type": "object", "description": "тело JSON; плейсхолдеры в строковых значениях; Content-Type ставится сам"},
                "basic_auth": {"type": "object", "required": ["username", "password"], "properties": {"username": s, "password": s}},
                "timeout_ms": {"type": "integer", "description": "по умолчанию 30000, максимум 120000"},
                "max_bytes": {"type": "integer", "description": "предел тела в ответе, по умолчанию 100000, максимум 1000000"}
            }}
        },
        {
            "name": "exec",
            "description": "Команда оболочки с секретом вместо Bash/PowerShell. Плейсхолдер {{vw:запись[:поле]}} в command превращается в ссылку на переменную окружения процесса (${BW_n}, ${env:BW_n}, %BW_n%), значение в текст команды не попадает. В bash и powershell ставь плейсхолдер вне кавычек или в двойных. stdout и stderr очищаются от значения. Плейсхолдеры допустимы и в stdin. Поле: username, totp, notes, uri или имя пользовательского поля (field:имя, если оно названо как встроенное).",
            "inputSchema": {"type": "object", "required": ["command", "shell"], "properties": {
                "command": s,
                "shell": {"type": "string", "enum": ["bash", "powershell", "cmd"]},
                "cwd": s,
                "stdin": s,
                "timeout_ms": {"type": "integer", "description": "по умолчанию 60000, максимум 600000; по истечении дерево процессов убивается"},
                "max_bytes": {"type": "integer", "description": "предел stdout и stderr в ответе, по умолчанию 100000"}
            }}
        },
        {
            "name": "write_file",
            "description": "Запись файла из шаблона с секретом вместо ручной записи (.env, netrc, JSON). Плейсхолдеры {{vw:запись[:поле]}} подставляются как есть. Возвращает путь, размер и sha256, содержимое не возвращает. Путь абсолютный; файл в git-репозитории без .gitignore, в папке синхронизации, в конфигурации агента или рядом с брокером отклоняется. Поле: username, totp, notes, uri или имя пользовательского поля (field:имя, если оно названо как встроенное).",
            "inputSchema": {"type": "object", "required": ["path", "template"], "properties": {
                "path": s,
                "template": s,
                "overwrite": {"type": "boolean", "description": "по умолчанию false: существующий файл не перезаписывается"}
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
                        "instructions": INSTRUCTIONS,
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
                if !matches!(name, "http_request" | "exec" | "write_file") {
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
                    let (text, is_err) = engine.call_tool_cancel(&name, &args, &tok).await;
                    cancels
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .remove(&key);
                    let mut res = json!({"content": [{"type": "text", "text": text}]});
                    if is_err {
                        res["isError"] = json!(true);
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
        let n = INSTRUCTIONS.chars().count();
        assert!(n > 0 && n <= 800, "{n}");
        for w in [
            "{{vw:запись}}",
            "http_request",
            "exec",
            "write_file",
            "username",
            "totp",
            "notes",
            "uri",
            "{{vw:запись:имя}}",
            "field:",
        ] {
            assert!(INSTRUCTIONS.contains(w), "{w}");
        }
    }

    #[test]
    fn tools_list_size() {
        let t = tools();
        assert_eq!(t.as_array().unwrap().len(), 3);
        assert!(t.to_string().len() <= 6000);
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
