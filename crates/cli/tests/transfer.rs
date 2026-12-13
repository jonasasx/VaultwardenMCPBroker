//! `vaultwarden-mcp-broker send` and `receive` between two daemons (two data directories, one fake Vaultwarden): the
//! code of the exchange, a wrong code, a blob changed on the way, the refusals for an agent and for a pipe, and
//! the password that is nowhere.

#[path = "../../daemon/tests/common/mod.rs"]
mod common;

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use cli::fake::{FakeIo, FakeTerm};
use cli::transfer::{Kdf, ReceiveOpts, SendOpts, SshSpec};
use cli::{EXIT_FAIL, EXIT_HUMAN, EXIT_OK};
use common::{Env, Node, Opts};
use daemon::sys::ProcInfo;
use daemon::{ClientConfig, DaemonClient};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const FAST: Kdf = Kdf {
    m_kib: 64,
    t: 1,
    p: 1,
};

fn proc(image: &str) -> ProcInfo {
    ProcInfo {
        pid: 7,
        image: image.into(),
        args: String::new(),
    }
}

fn client_of(endpoint: String) -> Arc<DaemonClient> {
    DaemonClient::new(ClientConfig {
        endpoint,
        client_hint: String::new(),
        args: vec!["cli".into()],
        spawn: None,
        start_wait: Duration::ZERO,
    })
}

async fn laptop(opts: Opts, days: u32) -> Env {
    let e = Env::new(opts).await;
    e.fake.st().keep_refresh = true;
    let w = e.web_login().await;
    e.unlock(&w, days).await;
    e
}

fn recv_opts(days: Option<u32>) -> ReceiveOpts {
    ReceiveOpts { days, kdf: FAST }
}

/// The remote end in a task: `receive` over one half of a pipe.
fn start_receive(
    c: Arc<DaemonClient>,
    term: FakeTerm,
    pipe: tokio::io::DuplexStream,
    opts: ReceiveOpts,
) -> tokio::task::JoinHandle<i32> {
    tokio::spawn(async move {
        let mut t = term;
        let (r, mut w) = tokio::io::split(pipe);
        let mut r = BufReader::new(r);
        cli::transfer::receive(&c, &mut t, &mut r, &mut w, &opts).await
    })
}

/// The code the remote end shows (on its standard error, which ssh brings to the laptop).
async fn shown_code(io: &FakeIo) -> String {
    for _ in 0..400 {
        let e = io.errors();
        if let Some(rest) = e.split("Код подтверждения: ").nth(1) {
            return rest.chars().take(9).collect();
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the code was not shown: {}", io.screen());
}

async fn send_with(
    c: &Arc<DaemonClient>,
    term: &mut FakeTerm,
    pipe: tokio::io::DuplexStream,
    days: Option<u32>,
) -> i32 {
    let (r, mut w) = tokio::io::split(pipe);
    let mut r = BufReader::new(r);
    cli::transfer::send(c, term, &mut r, &mut w, &SendOpts { days }).await
}

fn expiry_days(n: &Node, from: std::time::SystemTime) -> f64 {
    let s = n.app().vault.status();
    let at = daemon::clock::parse_rfc3339(&s.expires_at.expect("an end")).unwrap();
    at.duration_since(from).unwrap().as_secs_f64() / 86_400.0
}

fn on_disk(n: &Node) -> String {
    fn walk(dir: &std::path::Path, out: &mut String) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for f in rd.flatten() {
            let p = f.path();
            if p.is_dir() {
                walk(&p, out);
            } else if let Ok(b) = std::fs::read(&p) {
                out.push_str(&String::from_utf8_lossy(&b));
            }
        }
    }
    let mut all = String::new();
    walk(&n.data_dir(), &mut all);
    all
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_key_goes_with_the_code_and_the_remote_machine_unlocks_without_the_password() {
    let e = laptop(Opts::default(), 7).await;
    let n = e.node(None).await;
    let (a_pipe, b_pipe) = tokio::io::duplex(1 << 20);
    let (rt, rio) = FakeTerm::new();
    let rx = start_receive(client_of(n.endpoint.clone()), rt, b_pipe, recv_opts(None));
    let code = shown_code(&rio).await;
    assert!(
        rio.errors()
            .replace('\n', " ")
            .contains("vaultwarden-mcp-broker send"),
        "{}",
        rio.errors()
    );
    let (mut st, sio) = FakeTerm::new();
    sio.type_line(&code);
    let a = e.client();
    let sent = send_with(&a, &mut st, a_pipe, None).await;
    let got = rx.await.unwrap();
    assert_eq!(
        (sent, got),
        (EXIT_OK, EXIT_OK),
        "{}\n{}",
        sio.screen(),
        rio.screen()
    );
    assert!(
        sio.screen().contains("Хранилище разблокировано до"),
        "{}",
        sio.screen()
    );
    assert!(
        rio.errors().contains("Разблокировано до"),
        "{}",
        rio.errors()
    );
    assert!(n.app().vault.status().unlocked);
    let d = expiry_days(&n, e.clock_now());
    assert!((6.9..=7.1).contains(&d), "{d}");
    // the master password is on neither screen, nor disk, nor in the journal of either machine
    {
        let s = common::PASSWORD;
        assert!(!sio.screen().contains(s) && !rio.screen().contains(s));
        assert!(!on_disk(&n).contains(s));
        assert!(!format!("{:?}", n.app().audit.read(None, 1000)).contains(s));
        assert!(!format!("{:?}", e.app().audit.read(None, 1000)).contains(s));
    }
    // the code is not in the journals either
    let plain = code.replace(' ', "");
    assert!(!format!("{:?}", n.app().audit.read(None, 1000)).contains(&plain));
    assert!(!format!("{:?}", e.app().audit.read(None, 1000)).contains(&plain));
    let mut n = n;
    n.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_wrong_code_ends_the_exchange_and_nothing_is_unlocked() {
    let e = laptop(Opts::default(), 7).await;
    let n = e.node(None).await;
    let (a_pipe, b_pipe) = tokio::io::duplex(1 << 20);
    let (rt, rio) = FakeTerm::new();
    let rx = start_receive(client_of(n.endpoint.clone()), rt, b_pipe, recv_opts(None));
    let code = shown_code(&rio).await;
    let digits: Vec<char> = code.chars().filter(char::is_ascii_digit).collect();
    let mut wrong = digits.clone();
    wrong[7] = if wrong[7] == '0' { '1' } else { '0' };
    let (mut st, sio) = FakeTerm::new();
    sio.type_line(&wrong.iter().collect::<String>());
    let sent = send_with(&e.client(), &mut st, a_pipe, None).await;
    let got = rx.await.unwrap();
    assert_eq!((sent, got), (EXIT_FAIL, EXIT_FAIL));
    assert!(rio.errors().contains("Код не подошёл"), "{}", rio.errors());
    assert!(sio.errors().contains("не приняла"), "{}", sio.errors());
    assert!(!n.app().vault.status().unlocked);
    assert!(!n.app().vault.session_on_disk());
    // the code is typed with 8 digits only: letters and short codes are asked again, three times at most
    let (a_pipe, b_pipe) = tokio::io::duplex(1 << 20);
    let (rt, rio) = FakeTerm::new();
    let rx = start_receive(client_of(n.endpoint.clone()), rt, b_pipe, recv_opts(None));
    shown_code(&rio).await;
    let (mut st, sio) = FakeTerm::new();
    for bad in ["123", "abcdefgh", "1234567"] {
        sio.type_line(bad);
    }
    let sent = send_with(&e.client(), &mut st, a_pipe, None).await;
    assert_eq!(sent, cli::EXIT_USAGE, "{}", sio.screen());
    rx.abort();
    let mut n = n;
    n.stop().await;
}

/// A sender written by hand, to change what goes over the pipe.
async fn hand_sender(
    pipe: tokio::io::DuplexStream,
    rio: &FakeIo,
    mutate: impl FnOnce(&mut Value),
) -> String {
    let code = shown_code(rio).await.replace(' ', "");
    let (r, mut w) = tokio::io::split(pipe);
    let mut r = BufReader::new(r);
    let mut line = String::new();
    r.read_line(&mut line).await.unwrap();
    let hello: Value = serde_json::from_str(line.trim().strip_prefix("SBX1 ").unwrap()).unwrap();
    let salt = STANDARD.decode(hello["salt"].as_str().unwrap()).unwrap();
    let (nonce, ct) = cli::transfer::seal(&code, &salt, FAST, b"{\"v\":1}").unwrap();
    let mut msg =
        json!({"t": "blob", "v": 1, "nonce": STANDARD.encode(&nonce), "ct": STANDARD.encode(&ct)});
    mutate(&mut msg);
    w.write_all(format!("SBX1 {msg}\n").as_bytes())
        .await
        .unwrap();
    let mut res = String::new();
    r.read_line(&mut res).await.unwrap();
    res
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_blob_changed_on_the_way_or_of_another_version_is_not_taken() {
    let e = laptop(Opts::default(), 7).await;
    let n = e.node(None).await;
    type Edit = fn(&mut Value);
    let cases: [(&str, Edit); 3] = [
        ("a bit of the ciphertext", |m| {
            let mut ct = STANDARD.decode(m["ct"].as_str().unwrap()).unwrap();
            ct[0] ^= 1;
            m["ct"] = json!(STANDARD.encode(ct));
        }),
        ("another version", |m| m["v"] = json!(2)),
        ("not a blob", |m| m["t"] = json!("hello")),
    ];
    for (what, edit) in cases {
        let (a_pipe, b_pipe) = tokio::io::duplex(1 << 20);
        let (rt, rio) = FakeTerm::new();
        let rx = start_receive(client_of(n.endpoint.clone()), rt, b_pipe, recv_opts(None));
        let res = hand_sender(a_pipe, &rio, edit).await;
        assert_eq!(rx.await.unwrap(), EXIT_FAIL, "{what}");
        assert!(res.contains("\"ok\":false"), "{what}: {res}");
        assert!(!n.app().vault.status().unlocked, "{what}");
    }
    let mut n = n;
    n.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_receiver_keeps_the_key_by_its_own_rules() {
    let e = laptop(Opts::default(), 7).await;
    // the ceiling of the policy of the receiver, then its own --days
    for (policy, days, want) in [
        (Some(r#"{"max_retention_days": 2}"#), None, 2.0),
        (None, Some(1), 1.0),
    ] {
        let n = e.node(policy).await;
        let (a_pipe, b_pipe) = tokio::io::duplex(1 << 20);
        let (rt, rio) = FakeTerm::new();
        let rx = start_receive(client_of(n.endpoint.clone()), rt, b_pipe, recv_opts(days));
        let code = shown_code(&rio).await;
        let (mut st, sio) = FakeTerm::new();
        sio.type_line(&code);
        let sent = send_with(&e.client(), &mut st, a_pipe, None).await;
        assert_eq!(
            (sent, rx.await.unwrap()),
            (EXIT_OK, EXIT_OK),
            "{}",
            rio.screen()
        );
        let d = expiry_days(&n, e.clock_now());
        assert!((want - 0.1..=want + 0.1).contains(&d), "{d} for {want}");
        let mut n = n;
        n.stop().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_agent_cannot_send_or_receive_and_a_pipe_cannot_send() {
    let e = laptop(
        Opts {
            skip_agent_check: false,
            ..Opts::default()
        },
        7,
    )
    .await;
    // the laptop: a chain with an agent in it
    e.app()
        .set_chain_override(Some(vec![proc("node.exe"), proc("claude.exe")]));
    let (_a_pipe, b_pipe) = tokio::io::duplex(1 << 20);
    let (mut st, sio) = FakeTerm::new();
    let spec = SshSpec {
        program: "this-program-does-not-exist".into(),
        target: "me@host".into(),
        ssh_args: vec![],
        remote_bin: "vaultwarden-mcp-broker".into(),
        days: None,
    };
    let sent =
        cli::transfer::send_over_ssh(&e.client(), &mut st, &spec, &SendOpts { days: None }).await;
    assert_eq!(sent, EXIT_HUMAN, "{}", sio.screen());
    assert!(!sio.errors().contains("не найдена"), "ssh was not started");
    assert!(
        sio.errors().contains("Это действие выполняет человек"),
        "{}",
        sio.errors()
    );
    assert!(
        e.app()
            .audit
            .read(None, 1000)
            .iter()
            .any(|v| v["tool"] == "cli" && v["status"] == "denied")
    );
    drop(b_pipe);
    // the remote machine: `receive` started by an agent shows no code and takes nothing
    let n = e.node_with(None, false).await;
    n.app()
        .set_chain_override(Some(vec![proc("node.exe"), proc("codex.exe")]));
    let (_a, b_pipe) = tokio::io::duplex(1 << 20);
    let (rt, rio) = FakeTerm::new();
    let rx = start_receive(client_of(n.endpoint.clone()), rt, b_pipe, recv_opts(None));
    assert_eq!(rx.await.unwrap(), EXIT_HUMAN);
    assert!(
        !rio.screen().contains("Код подтверждения"),
        "{}",
        rio.screen()
    );
    assert!(!n.app().vault.status().unlocked);
    // with a person's chain, and no terminal: `send` refuses before it starts ssh
    e.app().set_chain_override(Some(vec![proc("bash")]));
    for (i, o) in [(false, true), (true, false)] {
        let (mut t, io) = FakeTerm::with(i, o, 80, false);
        let spec = SshSpec {
            program: "this-program-does-not-exist".into(),
            target: "me@host".into(),
            ssh_args: vec![],
            remote_bin: "vaultwarden-mcp-broker".into(),
            days: None,
        };
        let code =
            cli::transfer::send_over_ssh(&e.client(), &mut t, &spec, &SendOpts { days: None })
                .await;
        assert_eq!(code, EXIT_HUMAN, "stdin {i} stdout {o}");
        assert!(
            !io.errors().contains("не найдена"),
            "ssh was not started: {}",
            io.errors()
        );
    }
    let mut n = n;
    n.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_locked_laptop_has_nothing_to_send_and_a_remote_that_hangs_up_is_reported() {
    let e = Env::new(Opts::default()).await;
    let (mut t, io) = FakeTerm::new();
    let spec = SshSpec {
        program: "this-program-does-not-exist".into(),
        target: "me@host".into(),
        ssh_args: vec![],
        remote_bin: "vaultwarden-mcp-broker".into(),
        days: None,
    };
    let code =
        cli::transfer::send_over_ssh(&e.client(), &mut t, &spec, &SendOpts { days: None }).await;
    assert_eq!(code, EXIT_FAIL);
    assert!(io.errors().contains("заблокировано"), "{}", io.errors());
    // a remote that hangs up after the hello leaves the sender with a plain message
    let e = laptop(Opts::default(), 7).await;
    let (a_pipe, b_pipe) = tokio::io::duplex(1 << 20);
    drop(b_pipe);
    let (mut st, sio) = FakeTerm::new();
    let sent = send_with(&e.client(), &mut st, a_pipe, None).await;
    assert_eq!(sent, EXIT_FAIL);
    assert!(sio.errors().contains("не ответила"), "{}", sio.errors());
}
