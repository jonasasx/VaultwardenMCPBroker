//! Shared helpers of the broker tests.
#![allow(dead_code)]

use std::path::PathBuf;

use engine::testkit::{RpcClient, TestSrv, TmpDir, example_path, tmp_dir, write_secrets_file};

/// The broker binary under test.
pub fn broker() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_vaultwarden-mcp-broker"))
}

/// The fake MCP server (built by `cargo test` as an example).
pub fn fake() -> PathBuf {
    let p = example_path("fakemcp");
    assert!(
        p.exists(),
        "{} is missing: run `cargo test` (it builds examples) or `cargo build --examples`",
        p.display()
    );
    p
}

pub fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(ToString::to_string).collect()
}

pub struct Started {
    pub client: RpcClient,
    pub audit: PathBuf,
    pub dir: TmpDir,
}

/// `vaultwarden-mcp-broker mcp` over the file provider.
pub fn mcp_client(srv: &TestSrv, extra: &[&str]) -> Started {
    mcp_client_with(&broker(), srv, extra)
}

/// Same with another binary.
pub fn mcp_client_with(bin: &std::path::Path, srv: &TestSrv, extra: &[&str]) -> Started {
    let dir = tmp_dir();
    let sec = write_secrets_file(dir.path(), srv);
    let audit = dir.join("audit.jsonl");
    let mut args = s(&["mcp", "--provider"]);
    args.push(format!("file:{}", sec.display()));
    args.extend(s(&["--audit"]));
    args.push(audit.display().to_string());
    args.extend(s(&["--client", "test-agent"]));
    args.extend(extra.iter().map(ToString::to_string));
    let client = RpcClient::start(bin, &args, &allow_env(srv), false);
    Started { client, audit, dir }
}

/// The loopback endpoints of the test servers, for the broker under test: `http_request` does not connect to
/// loopback addresses unless a record names them, and the tests' records without a URI need this switch (a
/// development build reads it; a release build does not).
pub fn allow_env(srv: &TestSrv) -> Vec<(String, String)> {
    vec![(
        "VW_MCP_BROKER_ALLOW_PRIVATE_HOSTS".to_string(),
        format!(
            "{},{}",
            engine::testkit::host_of(&srv.a_url),
            engine::testkit::host_of(&srv.b_url)
        ),
    )]
}

/// `vaultwarden-mcp-broker wrap ... -- fakemcp [child args]`.
pub fn wrap_client(
    srv: &TestSrv,
    env: &[(&str, &str)],
    flags: &[&str],
    child_args: &[&str],
) -> Started {
    wrap_client_with(&broker(), srv, env, flags, child_args)
}

/// Same with another binary.
pub fn wrap_client_with(
    bin: &std::path::Path,
    srv: &TestSrv,
    env: &[(&str, &str)],
    flags: &[&str],
    child_args: &[&str],
) -> Started {
    let dir = tmp_dir();
    let sec = write_secrets_file(dir.path(), srv);
    let audit = dir.join("audit.jsonl");
    let mut args = s(&["wrap", "--provider"]);
    args.push(format!("file:{}", sec.display()));
    args.push("--audit".into());
    args.push(audit.display().to_string());
    args.extend(s(&["--client", "test-agent", "--approve", "once"]));
    args.extend(flags.iter().map(ToString::to_string));
    args.push("--".into());
    args.push(fake().display().to_string());
    args.extend(child_args.iter().map(ToString::to_string));
    let mut envs = fake_env(env);
    envs.extend(allow_env(srv));
    let client = RpcClient::start(bin, &args, &envs, true);
    Started { client, audit, dir }
}

pub fn fake_env(extra: &[(&str, &str)]) -> Vec<(String, String)> {
    extra
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

/// The fake MCP directly, without the shell.
pub fn direct_fake(env: &[(&str, &str)], child_args: &[&str]) -> RpcClient {
    RpcClient::start(&fake(), &s(child_args), &fake_env(env), true)
}
