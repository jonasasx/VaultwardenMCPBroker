//! A deterministic MCP server on raw JSON lines, used by the wrap tests (port of `fakemcp_test.go`).
//!
//! Options: `--ignore-eof` keeps running after stdin closes. Environment: `VW_MCP_BROKER_FAKE_INSTR` (the `instructions`
//! text), `VW_MCP_BROKER_FAKE_ARGSFILE` (writes its arguments there), `VW_MCP_BROKER_FAKE_PIDFILE` (writes its pid there).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use engine::encode::hex;
use serde_json::{Value, json};

type Out = Arc<Mutex<std::io::BufWriter<std::io::Stdout>>>;

fn send(out: &Out, v: &Value) {
    let mut g = out.lock().unwrap();
    let _ = g.write_all(v.to_string().as_bytes());
    let _ = g.write_all(b"\n");
    let _ = g.flush();
}

fn reply(out: &Out, id: &Value, result: Value) {
    send(out, &json!({"jsonrpc": "2.0", "id": id, "result": result}));
}

fn txt(s: &str) -> Value {
    json!({"content": [{"type": "text", "text": s}]})
}

struct State {
    out: Out,
    calls: AtomicI64,
    sid: AtomicI64,
    waiters: Mutex<HashMap<String, Sender<Value>>>,
}

impl State {
    fn ask(&self, method: &str, params: &Value) -> Value {
        let id = format!("srv-{}", self.sid.fetch_add(1, Ordering::SeqCst) + 1);
        let (tx, rx) = channel();
        self.waiters.lock().unwrap().insert(id.clone(), tx);
        send(
            &self.out,
            &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
        );
        rx.recv_timeout(Duration::from_secs(10))
            .unwrap_or_else(|_| json!({"error": "timeout"}))
    }
}

fn call(st: &State, id: &Value, p: &Value) {
    let name = p["name"].as_str().unwrap_or("");
    let a = &p["arguments"];
    let sv = |k: &str| a[k].as_str().unwrap_or("").to_string();
    let out = &st.out;
    match name {
        "echo" | "args" => reply(out, id, txt(&a.to_string())),
        "len" => reply(out, id, txt(&sv("value").len().to_string())),
        "hash" => reply(out, id, txt(&hex(&engine::sha256(sv("value").as_bytes())))),
        "count" => reply(out, id, txt(&st.calls.load(Ordering::SeqCst).to_string())),
        "pid" => reply(out, id, txt(&std::process::id().to_string())),
        "chunks" => {
            let v = sv("value");
            let h = v.len() / 2;
            reply(
                out,
                id,
                json!({"content": [{"type": "text", "text": format!("A:{}", &v[..h])}, {"type": "text", "text": format!("{}:B", &v[h..])}]}),
            );
        }
        "big" => {
            let mb = a["mb"].as_f64().map_or(3, |f| f as usize);
            reply(
                out,
                id,
                txt(&format!("{}{}", "x".repeat(mb << 20), sv("tail"))),
            );
        }
        "slow" => {
            let ms = a["ms"].as_f64().map_or(10, |f| f as u64);
            std::thread::sleep(Duration::from_millis(ms));
            reply(out, id, txt(&format!("done {} {}", a["i"], sv("value"))));
        }
        "notify" => {
            let tok = &p["_meta"]["progressToken"];
            for i in 1..=3 {
                if !tok.is_null() {
                    send(
                        out,
                        &json!({"jsonrpc": "2.0", "method": "notifications/progress", "params": {"progressToken": tok, "progress": i, "total": 3, "message": format!("step {i} {}", sv("value"))}}),
                    );
                }
                send(
                    out,
                    &json!({"jsonrpc": "2.0", "method": "notifications/message", "params": {"level": "info", "data": format!("log {i} {}", sv("value"))}}),
                );
            }
            reply(out, id, txt("notified"));
        }
        "split-notify" => {
            let v = sv("value");
            let h = v.len() / 2;
            send(
                out,
                &json!({"jsonrpc": "2.0", "method": "notifications/message", "params": {"level": "info", "data": &v[..h]}}),
            );
            send(
                out,
                &json!({"jsonrpc": "2.0", "method": "notifications/message", "params": {"level": "info", "data": &v[h..]}}),
            );
            reply(out, id, txt("sent"));
        }
        "ask" => {
            let roots = st.ask("roots/list", &json!({}));
            let samp = st.ask(
                "sampling/createMessage",
                &json!({"messages": [], "maxTokens": 5, "note": sv("value")}),
            );
            reply(
                out,
                id,
                txt(&json!({"roots": roots["result"], "samp": samp["result"]}).to_string()),
            );
        }
        "img" => reply(
            out,
            id,
            json!({"content": [{"type": "text", "text": format!("shot of {}", sv("value"))}, {"type": "image", "data": "iVBORw0KGgo=", "mimeType": "image/png"}]}),
        ),
        "stderr" => {
            let v = sv("value");
            let h = v.len() / 2;
            eprint!("E:{}", &v[..h]);
            std::thread::sleep(Duration::from_millis(80));
            eprintln!("{}:E", &v[h..]);
            reply(out, id, txt("ok"));
        }
        "exit" => {
            eprintln!("fake-raw: exiting with 3");
            std::process::exit(3);
        }
        other => reply(
            out,
            id,
            json!({"isError": true, "content": [{"type": "text", "text": format!("unknown tool {other}")}]}),
        ),
    }
}

fn main() {
    let ignore_eof = std::env::args().skip(1).any(|a| a == "--ignore-eof");
    let instr = std::env::var("VW_MCP_BROKER_FAKE_INSTR")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ORIGINAL INSTRUCTIONS".into());
    let out: Out = Arc::new(Mutex::new(std::io::BufWriter::with_capacity(
        64 << 10,
        std::io::stdout(),
    )));
    eprintln!("fake-raw: started banner");
    if let Ok(p) = std::env::var("VW_MCP_BROKER_FAKE_ARGSFILE") {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let _ = std::fs::write(p, args.join("\n"));
    }
    if let Ok(p) = std::env::var("VW_MCP_BROKER_FAKE_PIDFILE") {
        let _ = std::fs::write(p, std::process::id().to_string());
    }
    let names = [
        "echo",
        "chunks",
        "big",
        "slow",
        "notify",
        "split-notify",
        "ask",
        "img",
        "exit",
        "len",
        "hash",
        "count",
        "stderr",
        "pid",
        "args",
    ];
    let tools: Vec<Value> = names
        .iter()
        .map(|n| json!({"name": n, "description": format!("t {n}"), "inputSchema": {"type": "object", "additionalProperties": true}}))
        .collect();
    let st = Arc::new(State {
        out: Arc::clone(&out),
        calls: AtomicI64::new(0),
        sid: AtomicI64::new(0),
        waiters: Mutex::new(HashMap::new()),
    });
    let mut rd = BufReader::with_capacity(1 << 20, std::io::stdin());
    let mut handles = Vec::new();
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = rd.read_until(b'\n', &mut line).unwrap_or(0);
        if n == 0 {
            break;
        }
        let Ok(m) = serde_json::from_slice::<Value>(line.trim_ascii()) else {
            continue;
        };
        let method = m["method"].as_str().unwrap_or("").to_string();
        let id = m.get("id").cloned().unwrap_or(Value::Null);
        if method.is_empty() && !id.is_null() {
            if let Some(tx) = id
                .as_str()
                .and_then(|s| st.waiters.lock().unwrap().get(s).cloned())
            {
                let _ = tx.send(m.clone());
            }
            continue;
        }
        if method.is_empty() || id.is_null() {
            continue;
        }
        match method.as_str() {
            "initialize" => {
                let ver = m["params"]["protocolVersion"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("2025-11-25")
                    .to_string();
                reply(
                    &out,
                    &id,
                    json!({"protocolVersion": ver, "capabilities": {"tools": {}}, "serverInfo": {"name": "fake-raw", "version": "1"}, "instructions": instr}),
                );
            }
            "ping" => reply(&out, &id, json!({})),
            "tools/list" => reply(&out, &id, json!({"tools": tools})),
            "tools/call" => {
                let p = m["params"].clone();
                if p["name"].as_str() != Some("count") {
                    st.calls.fetch_add(1, Ordering::SeqCst);
                }
                let st = Arc::clone(&st);
                handles.push(std::thread::spawn(move || call(&st, &id, &p)));
            }
            other => send(
                &out,
                &json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("Method not found: {other}")}}),
            ),
        }
    }
    if ignore_eof {
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    }
    for h in handles {
        let _ = h.join();
    }
}
