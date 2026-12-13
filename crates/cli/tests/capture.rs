//! Terminal transcripts for the README (`scripts/terminal-svg.mjs` turns them into pictures). Not a check: the test is
//! ignored and does nothing unless it is asked to. It runs the real `unlock` and `watch` commands against a daemon
//! and a fake Vaultwarden with a scripted person at the keyboard, and writes what a terminal would show: the prompts,
//! what the person types (a password is not echoed) and the answers, with the colours of the real output.
//!
//! ```text
//! CAPTURE_DIR=<folder> cargo test -p cli --test capture -- --ignored
//! ```
//!
//! The only edits are the made-up address and account that stand in for the stand's loopback address and account.

#[path = "../../daemon/tests/common/mod.rs"]
mod common;

use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use cli::unlock::UnlockOpts;
use cli::watch::WatchOpts;
use cli::{Line, Term};
use common::{Env, Opts};
use daemon::sys::ProcInfo;
use daemon::{ClientConfig, DaemonClient};
use serde_json::json;
use vwclient::testkit::Item;
use zeroize::Zeroizing;

#[derive(Default)]
struct Tape {
    shown: String,
    keys: VecDeque<String>,
    secrets: VecDeque<String>,
    closed: bool,
}

/// A terminal that keeps a transcript, including the lines the person types.
#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Tape>>);

impl Recorder {
    fn tape(&self) -> std::sync::MutexGuard<'_, Tape> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn type_line(&self, s: &str) {
        self.tape().keys.push_back(s.to_string());
    }
    fn type_secret(&self, s: &str) {
        self.tape().secrets.push_back(s.to_string());
    }
    fn close(&self) {
        self.tape().closed = true;
    }
    fn shown(&self) -> String {
        self.tape().shown.clone()
    }
}

impl Term for Recorder {
    fn is_input_tty(&self) -> bool {
        true
    }
    fn is_output_tty(&self) -> bool {
        true
    }
    fn width(&self) -> usize {
        78
    }
    fn color(&self) -> bool {
        true
    }
    fn out(&mut self, text: &str) -> bool {
        self.tape().shown.push_str(text);
        true
    }
    fn err(&mut self, text: &str) {
        self.tape().shown.push_str(text);
    }
    fn read_line(&mut self, timeout: Option<Duration>) -> Line {
        {
            let mut t = self.tape();
            if let Some(k) = t.keys.pop_front() {
                t.shown.push_str(&k);
                t.shown.push('\n');
                return Line::Text(k);
            }
            if t.closed {
                return Line::Eof;
            }
        }
        match timeout {
            Some(d) => {
                std::thread::sleep(d.min(Duration::from_millis(20)));
                Line::Timeout
            }
            None => Line::Eof,
        }
    }
    fn read_secret(&mut self, prompt: &str) -> io::Result<Zeroizing<String>> {
        let mut t = self.tape();
        t.shown.push_str(prompt);
        // nothing is echoed while a password is typed
        t.shown.push('\n');
        Ok(Zeroizing::new(t.secrets.pop_front().unwrap_or_default()))
    }
    fn bell(&mut self) {}
}

async fn wait_for(r: &Recorder, needle: &str) {
    for _ in 0..600 {
        if r.shown().contains(needle) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("never shown: {needle:?}\n{}", r.shown());
}

fn client(e: &Env, hint: &str, arg: &str) -> Arc<DaemonClient> {
    DaemonClient::new(ClientConfig {
        endpoint: e.endpoint(),
        client_hint: hint.into(),
        args: vec![arg.into()],
        spawn: None,
        start_wait: Duration::ZERO,
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "writes the transcripts for the README; set CAPTURE_DIR"]
async fn capture_terminal_transcripts() {
    let Some(out) = std::env::var_os("CAPTURE_DIR").map(PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&out).unwrap();
    let e = Env::new(Opts {
        approval_timeout: Duration::from_secs(300),
        ..Opts::default()
    })
    .await;
    e.fake
        .add_item(&Item::login("GitHub token", "ghp_demo_not_a_real_token"));
    e.fake
        .add_item(&Item::login("CI deploy key", "deploy-demo-key"));
    // the test runs under an agent itself: the chain of the command is that of a person
    e.app().set_chain_override(Some(vec![ProcInfo {
        pid: 7,
        image: "bash".into(),
        args: String::new(),
    }]));
    let nice = |s: String| {
        s.replace(&e.fake.srv.url, "https://vault.example.com")
            .replace(&e.acct.email, "maria@example.com")
    };

    // unlock
    let human = client(&e, "", "cli");
    let mut term = Recorder::default();
    term.type_line(&e.fake.srv.url);
    term.type_line(&e.acct.email);
    term.type_line("");
    term.type_secret(common::PASSWORD);
    let code = cli::unlock::run(&human, &mut term, &UnlockOpts::default()).await;
    assert_eq!(code, cli::EXIT_OK, "{}", term.shown());
    std::fs::write(out.join("unlock.txt"), nice(term.shown())).unwrap();

    // watch: the first request is allowed once, the second is denied
    let agent = client(&e, "claude-code", "mcp");
    let watch = Recorder::default();
    let opts = WatchOpts {
        poll: Duration::from_millis(20),
        retry: Duration::from_millis(50),
        call_timeout: Duration::from_secs(5),
        max_polls: Some(8000),
    };
    let handle = {
        let (c, mut t) = (Arc::clone(&human), watch.clone());
        tokio::spawn(async move { cli::watch::run(&c, &mut t, &opts).await })
    };
    wait_for(&watch, "Слежу за запросами агентов").await;
    let a1 = {
        let c = Arc::clone(&agent);
        tokio::spawn(async move {
            c.call::<daemon::proto::ResolveResult>(
                "resolve",
                json!({"client": "claude-code", "item": "GitHub token", "field": "password", "call_id": 1,
                       "action": "http_request", "host": "api.github.com",
                       "details": {"scheme": "https", "method": "GET", "path": "/user"}}),
            )
            .await
        })
    };
    wait_for(&watch, "Разрешить: ").await;
    watch.type_line("о");
    wait_for(&watch, "Готово: разрешено один раз.").await;
    assert!(a1.await.unwrap().is_ok());
    let a2 = {
        let c = Arc::clone(&agent);
        tokio::spawn(async move {
            c.call::<daemon::proto::ResolveResult>(
                "resolve",
                json!({"client": "claude-code", "item": "CI deploy key", "field": "password", "call_id": 2,
                       "action": "exec", "host": "",
                       "details": {"command_preview": "curl -u deploy:{{vw:CI deploy key}} https://example.com/deploy"}}),
            )
            .await
        })
    };
    for _ in 0..600 {
        if watch.shown().matches("Разрешить: ").count() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    watch.type_line("з");
    wait_for(&watch, "Готово: запрещено.").await;
    assert!(a2.await.unwrap().is_err());
    watch.close();
    let _ = handle.await;
    std::fs::write(out.join("watch.txt"), nice(watch.shown())).unwrap();
}
