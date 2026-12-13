//! Benchmarks (no external harness): scrubbing 1 MB, `http_request`, `exec` in bash, an MCP call directly and
//! through the wrap shell. Run: `cargo bench -p broker`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use engine::Scrubber;
use engine::testkit::{
    RpcClient, T_PASSWORD, T_SPECIAL, T_TOKEN, TEnv, example_path, tmp_dir, write_secrets_file,
};
use serde_json::json;

fn report(name: &str, iters: u32, total: Duration, bytes: Option<usize>) {
    let per = total.as_secs_f64() * 1000.0 / f64::from(iters);
    match bytes {
        Some(b) => println!(
            "{name:<28} {per:>9.3} ms/op  {:>8.1} MB/s  ({iters} iterations)",
            b as f64 / 1e6 / (per / 1000.0)
        ),
        None => println!("{name:<28} {per:>9.3} ms/op  ({iters} iterations)"),
    }
}

fn bench_scrub() {
    let s = Arc::new(Scrubber::new());
    for (i, v) in [T_TOKEN, T_PASSWORD, T_SPECIAL].iter().enumerate() {
        s.add(v.as_bytes(), &format!("rec:f{i}"));
    }
    let mut text = "lorem ipsum dolor sit amet ".repeat(40_000).into_bytes();
    text[500_000..500_000 + T_TOKEN.len()].copy_from_slice(T_TOKEN.as_bytes());
    for _ in 0..3 {
        let _ = s.scrub(&text);
    }
    let n = 30;
    let t0 = Instant::now();
    for _ in 0..n {
        std::hint::black_box(s.scrub(&text));
    }
    report("scrub 1 MB (3 values)", n, t0.elapsed(), Some(text.len()));
    // a clean text without any near-miss of the first characters
    let clean = vec![b'.'; 1_000_000];
    let t0 = Instant::now();
    for _ in 0..n {
        std::hint::black_box(s.scrub(&clean));
    }
    report(
        "scrub 1 MB (no candidates)",
        n,
        t0.elapsed(),
        Some(clean.len()),
    );
}

fn bench_engine_tools() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .unwrap();
    let x = TEnv::new();
    let http = json!({"method": "GET", "url": format!("{}/bearer", x.srv.a_url), "headers": {"Authorization": "Bearer {{vw:sample-item:token}}"}}).to_string();
    let n = 500;
    rt.block_on(async {
        for _ in 0..20 {
            x.engine.call_tool("http_request", http.as_bytes()).await;
        }
        let t0 = Instant::now();
        for _ in 0..n {
            x.engine.call_tool("http_request", http.as_bytes()).await;
        }
        report("http_request", n, t0.elapsed(), None);
        if x.engine
            .find_bash()
            .is_ok_and(|b| !cfg!(windows) || std::path::Path::new(&b).exists())
        {
            let exec = json!({"shell": "bash", "command": r#"true "{{vw:sample-item:token}}""#})
                .to_string();
            for _ in 0..3 {
                x.engine.call_tool("exec", exec.as_bytes()).await;
            }
            let n = 30;
            let t0 = Instant::now();
            for _ in 0..n {
                x.engine.call_tool("exec", exec.as_bytes()).await;
            }
            report("exec bash", n, t0.elapsed(), None);
        }
    });
}

fn bench_mcp(wrapped: bool) {
    let fake: PathBuf = example_path("fakemcp");
    if !fake.exists() {
        println!("fakemcp is not built (cargo build --examples): skipping MCP benchmarks");
        return;
    }
    let x = TEnv::new();
    let dir = tmp_dir();
    let (c, val) = if wrapped {
        let sec = write_secrets_file(dir.path(), &x.srv);
        let broker = PathBuf::from(env!("CARGO_BIN_EXE_vaultwarden-mcp-broker"));
        let args: Vec<String> = [
            "wrap",
            "--provider",
            &format!("file:{}", sec.display()),
            "--client",
            "bench",
            "--approve",
            "once",
            "--",
            &fake.display().to_string(),
        ]
        .iter()
        .map(ToString::to_string)
        .collect();
        (
            RpcClient::start(&broker, &args, &[], true),
            "{{vw:sample-item:token}}",
        )
    } else {
        (RpcClient::start(&fake, &[], &[], true), "plain")
    };
    c.initialize();
    for _ in 0..50 {
        c.call_tool("len", &json!({"value": val}));
    }
    let n = 1000;
    let t0 = Instant::now();
    for _ in 0..n {
        c.call_tool("len", &json!({"value": val}));
    }
    report(
        if wrapped {
            "MCP call via wrap"
        } else {
            "MCP call direct"
        },
        n,
        t0.elapsed(),
        None,
    );
}

fn main() {
    println!(
        "vaultwarden-mcp-broker benchmarks ({})",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
    );
    bench_scrub();
    bench_engine_tools();
    bench_mcp(false);
    bench_mcp(true);
}
