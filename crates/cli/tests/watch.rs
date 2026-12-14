//! `vaultwarden-mcp-broker watch`: a request of an agent appears as a card in the terminal, rings the bell, and every way of
//! answering works; the terminal may be narrow, the connection may drop, the daemon may restart.

#[path = "../../daemon/tests/common/mod.rs"]
mod common;

use std::sync::Arc;
use std::time::Duration;

use cli::fake::{FakeIo, FakeTerm};
use cli::watch::WatchOpts;
use cli::{EXIT_HUMAN, EXIT_OK};
use common::{Env, Opts};
use daemon::proto::ResolveResult;
use daemon::sys::ProcInfo;
use daemon::{CallError, ClientConfig, DaemonClient};
use serde_json::{Value, json};

type Asked = tokio::task::JoinHandle<Result<ResolveResult, CallError>>;

fn client(e: &Env) -> Arc<DaemonClient> {
    DaemonClient::new(ClientConfig {
        endpoint: e.endpoint(),
        client_hint: String::new(),
        args: vec!["watch".into()],
        spawn: None,
        start_wait: Duration::ZERO,
    })
}

fn quick() -> WatchOpts {
    WatchOpts {
        poll: Duration::from_millis(20),
        retry: Duration::from_millis(50),
        call_timeout: Duration::from_secs(5),
        max_polls: Some(4000),
    }
}

fn start(c: &Arc<DaemonClient>, term: FakeTerm, opts: WatchOpts) -> tokio::task::JoinHandle<i32> {
    let c = Arc::clone(c);
    tokio::spawn(async move {
        let mut t = term;
        cli::watch::run(&c, &mut t, &opts).await
    })
}

async fn unlocked(opts: Opts) -> Env {
    let e = Env::new(opts).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    e
}

/// An agent asks for the password of a record to run a command.
fn ask_exec(agent: &Arc<DaemonClient>, call: u64, command: &str) -> Asked {
    let c = Arc::clone(agent);
    let command = command.to_string();
    tokio::spawn(async move {
        c.call(
            "resolve",
            json!({"client": "alpha", "item": "test-item", "field": "password", "call_id": call,
                   "action": "exec", "host": "", "details": {"command_preview": command}}),
        )
        .await
    })
}

/// An agent asks for a token of the record that has no address, to call a host.
fn ask_http(agent: &Arc<DaemonClient>, call: u64, host: &str) -> Asked {
    let c = Arc::clone(agent);
    let host = host.to_string();
    tokio::spawn(async move {
        c.call(
            "resolve",
            json!({"client": "alpha", "item": "with-item-key", "field": "api", "call_id": call,
                   "action": "http_request", "host": host,
                   "details": {"scheme": "https", "method": "GET", "path": "/v1/x"}}),
        )
        .await
    })
}

async fn wait_screen(io: &FakeIo, needle: &str) {
    for _ in 0..400 {
        if io.screen().contains(needle) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("never on the screen: {needle:?}\n{}", io.screen());
}

async fn wait_count(io: &FakeIo, needle: &str, n: usize) {
    for _ in 0..400 {
        if io.screen().matches(needle).count() >= n {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("{needle:?} did not appear {n} times\n{}", io.screen());
}

fn visible(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for n in chars.by_ref() {
                if n.is_ascii_alphabetic() {
                    break;
                }
            }
        } else if c != '\x07' {
            out.push(c);
        }
    }
    out
}

fn code_of<T>(r: &Result<T, CallError>) -> String {
    r.as_ref()
        .err()
        .and_then(CallError::code)
        .unwrap_or("")
        .to_string()
}

async fn stop(io: &FakeIo, h: tokio::task::JoinHandle<i32>) -> i32 {
    io.close_input();
    h.await.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_request_is_a_card_with_a_bell_and_every_answer_works() {
    let e = unlocked(Opts::default()).await;
    let (c, agent) = (client(&e), e.client());
    let (term, io) = FakeTerm::new();
    let h = start(&c, term, quick());
    wait_screen(&io, "Watching for agent requests").await;

    // a command: once; the wrong letters first
    let a = ask_exec(
        &agent,
        1,
        "curl -H 'Authorization: {{vw:test-item}}' https://x.test/api",
    );
    wait_screen(&io, "An agent asks to use an item").await;
    let s = io.output();
    assert!(s.contains('\x07'), "the bell");
    assert!(s.contains("Agent: alpha"), "{s}");
    assert!(
        s.contains("Called itself \"alpha\", but the process check found \"test-agent\""),
        "{s}"
    );
    assert!(s.contains("Item: test-item"), "{s}");
    assert!(s.contains("Fields used: password"), "{s}");
    assert!(s.contains("Action: run a command"), "{s}");
    assert!(
        s.contains("Command: curl -H 'Authorization: {{vw:test-item}}' https://x.test/api"),
        "{s}"
    );
    assert!(s.contains("0:30 left of 0:30"), "{s}");
    assert!(
        s.contains("Reply: [o] Allow once  [d] Deny  [s] Skip > "),
        "no «always» for a command: {s}"
    );
    io.type_line("x");
    wait_screen(&io, "Not understood. Type one letter").await;
    io.type_line("a");
    wait_screen(&io, "\"Always allow\" is not available").await;
    assert_eq!(e.app().approvals.count(), 1, "still waiting");
    io.type_line("o");
    wait_screen(&io, "Allowed once.").await;
    assert!(a.await.unwrap().is_ok());

    // a command: deny
    let a = ask_exec(&agent, 2, "ls");
    wait_count(&io, "An agent asks to use an item", 2).await;
    io.type_line("D");
    wait_screen(&io, "Denied.").await;
    assert_eq!(code_of(&a.await.unwrap()), "denied");

    // a request to a host: always is offered and stored
    let a = ask_http(&agent, 3, "api.example.test");
    wait_count(&io, "An agent asks to use an item", 3).await;
    let s = io.output();
    assert!(s.contains("Host: api.example.test"), "{s}");
    assert!(s.contains("Request: GET /v1/x"), "{s}");
    assert!(s.contains("[a] Always allow"), "{s}");
    io.type_line("a");
    wait_screen(&io, "Always allowed.").await;
    assert!(a.await.unwrap().is_ok());
    assert_eq!(e.app().decisions.list().len(), 1);

    // skip: the request stays for the window and for `approve`
    let a = ask_exec(&agent, 4, "pwd");
    wait_count(&io, "An agent asks to use an item", 4).await;
    io.type_line("s");
    wait_screen(&io, "Skipped: the request stays in the queue").await;
    assert_eq!(e.app().approvals.count(), 1);
    // not asked again in this watch
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        io.screen().matches("An agent asks to use an item").count(),
        4
    );
    let id = e.app().approvals.list()[0].id.clone();
    e.app().approvals.decide(&id, engine::Decision::AllowOnce);
    assert!(a.await.unwrap().is_ok());

    assert_eq!(stop(&io, h).await, EXIT_OK);
    assert!(io.errors().contains("Terminal closed"), "{}", io.errors());
    // the daemon knew that somebody watched
    let ev = e.app().audit.read(None, 1000);
    assert_eq!(
        ev.iter()
            .filter(|v| v["tool"] == "cli" && v["note"] == "approve")
            .count(),
        3
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn requests_are_shown_one_by_one_in_the_order_they_came() {
    let e = unlocked(Opts::default()).await;
    let (c, agent) = (client(&e), e.client());
    let (term, io) = FakeTerm::new();
    let h = start(&c, term, quick());
    let a1 = ask_exec(&agent, 1, "first-command");
    wait_screen(&io, "first-command").await;
    let a2 = ask_exec(&agent, 2, "second-command");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        !io.screen().contains("second-command"),
        "the second waits for the first"
    );
    io.type_line("o");
    wait_screen(&io, "second-command").await;
    io.type_line("d");
    assert!(a1.await.unwrap().is_ok());
    assert_eq!(code_of(&a2.await.unwrap()), "denied");
    stop(&io, h).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_warnings_are_in_bold_and_colour_and_the_address_that_does_not_fit_takes_away_always() {
    let e = unlocked(Opts::default()).await;
    let (c, agent) = (client(&e), e.client());
    // the binding is off, so that an address that is not the record's asks
    let mut s = e.app().settings.get();
    s.bind_host = false;
    e.app().settings.set(s).unwrap();
    let (term, io) = FakeTerm::with(true, true, 80, true);
    let h = start(&c, term, quick());
    let a = {
        let c = Arc::clone(&agent);
        tokio::spawn(async move {
            c.call::<ResolveResult>(
                "resolve",
                json!({"client": "alpha", "item": "test-item", "field": "token", "call_id": 1,
                       "action": "http_request", "host": "evil.example.test",
                       "details": {"scheme": "https", "method": "POST", "path": "/steal"}}),
            )
            .await
        })
    };
    wait_screen(&io, "An agent asks to use an item").await;
    let s = io.output();
    assert!(
        s.contains("\x1b[1;31mThe request host does not match the item\'s host\x1b[0m"),
        "alarm: {s:?}"
    );
    assert!(
        s.contains(
            "\x1b[1;33mCalled itself \"alpha\", but the process check found \"test-agent\"\x1b[0m"
        ),
        "warning: {s:?}"
    );
    assert!(
        s.contains("Hosts saved in the item: app.example.test, other.example.test"),
        "{s}"
    );
    assert!(
        s.contains("\x1b[1mAn agent asks to use an item\x1b[0m"),
        "{s:?}"
    );
    // no «always» for it
    assert!(!visible(&s).contains("[a] Always allow"), "{s}");
    io.type_line("a");
    wait_screen(&io, "\"Always allow\" is not available").await;
    io.type_line("d");
    assert_eq!(code_of(&a.await.unwrap()), "denied");
    stop(&io, h).await;
    // without colour the same words come with no escape sequences
    let (term, io2) = FakeTerm::with(true, true, 80, false);
    let h = start(&c, term, quick());
    let a = ask_exec(&agent, 2, "ls");
    wait_screen(&io2, "An agent asks to use an item").await;
    assert!(!io2.output().contains('\x1b'));
    io2.type_line("d");
    let _ = a.await;
    stop(&io2, h).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_narrow_terminal_gets_lines_that_fit_and_no_panic() {
    let e = unlocked(Opts::default()).await;
    let (c, agent) = (client(&e), e.client());
    for width in [20usize, 24, 40] {
        let (term, io) = FakeTerm::with(true, true, width, false);
        let h = start(&c, term, quick());
        let long = format!(
            "curl https://example.test/{} --header X:{}",
            "p".repeat(200),
            "q".repeat(120)
        );
        let a = ask_exec(&agent, 1, &long);
        wait_screen(&io, "Reply:").await;
        io.type_line(&"й".repeat(5000)); // a long line that is no answer
        wait_screen(&io, "Not understood").await;
        for (i, line) in visible(&io.output()).lines().enumerate() {
            assert!(
                line.chars().count() <= width,
                "width {width}, line {i}: {line:?}"
            );
        }
        for (i, line) in visible(&io.errors()).lines().enumerate() {
            assert!(
                line.chars().count() <= width,
                "width {width}, error line {i}: {line:?}"
            );
        }
        io.type_line("d");
        let _ = a.await;
        stop(&io, h).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_timer_shows_the_last_seconds_and_a_request_that_ran_out_is_reported() {
    let e = unlocked(Opts {
        approval_timeout: Duration::from_secs(300),
        ..Opts::default()
    })
    .await;
    let (c, agent) = (client(&e), e.client());
    let (term, io) = FakeTerm::new();
    let h = start(&c, term, quick());
    let a = ask_exec(&agent, 1, "sleep 1000");
    wait_screen(&io, "5:00 left of 5:00").await;
    // the clock of the daemon runs on: 20 seconds are left
    e.clock.advance(Duration::from_secs(280));
    wait_screen(&io, "Auto-deny in 20 s").await;
    // answered in the window meanwhile
    let w = e.web_login().await;
    let id = e.app().approvals.list()[0].id.clone();
    let (st, v, _) = w
        .req(
            "POST",
            &format!("/api/approvals/{id}"),
            Some(json!({"decision": "deny"})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    wait_screen(&io, "The request has already been handled elsewhere.").await;
    assert!(!io.screen().contains("Time is up"), "{}", io.screen());
    assert_eq!(code_of(&a.await.unwrap()), "denied");
    stop(&io, h).await;

    // a request answered elsewhere long before its end
    let (term, io) = FakeTerm::new();
    let h = start(&c, term, quick());
    let a = ask_exec(&agent, 2, "uptime");
    wait_screen(&io, "uptime").await;
    let id = e.app().approvals.list()[0].id.clone();
    e.app().approvals.decide(&id, engine::Decision::AllowOnce);
    assert!(a.await.unwrap().is_ok());
    wait_screen(&io, "The request has already been handled elsewhere.").await;
    // a typed answer with no card is not taken for an answer to the next one
    io.type_line("o");
    wait_screen(&io, "There is no request to answer right now.").await;
    stop(&io, h).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_request_that_times_out_for_real_disappears_from_the_card() {
    let e = unlocked(Opts {
        approval_timeout: Duration::from_secs(2),
        ..Opts::default()
    })
    .await;
    let (c, agent) = (client(&e), e.client());
    let (term, io) = FakeTerm::new();
    let h = start(&c, term, quick());
    let a = ask_exec(&agent, 1, "never-answered");
    wait_screen(&io, "0:02 left of 0:02").await;
    // the clock of the daemon is a manual one: the seconds on the card run as the test turns it, the time
    // limit itself is real
    e.clock.advance(Duration::from_secs(2));
    wait_screen(&io, "Time is up: the request is closed").await;
    assert_eq!(code_of(&a.await.unwrap()), "approval_timeout");
    assert_eq!(e.app().approvals.count(), 0);
    stop(&io, h).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn when_the_terminal_goes_away_the_watch_ends_and_nothing_is_answered() {
    let e = unlocked(Opts::default()).await;
    let (c, agent) = (client(&e), e.client());
    // the output breaks while a card is on the screen
    let (term, io) = FakeTerm::new();
    let h = start(&c, term, quick());
    let a = ask_exec(&agent, 1, "important");
    wait_screen(&io, "important").await;
    io.disconnect();
    assert_eq!(h.await.unwrap(), EXIT_OK);
    assert_eq!(
        e.app().approvals.count(),
        1,
        "nobody answered for the person"
    );
    assert!(!a.is_finished());
    // the request is still there for the next watch (a reconnect after the ssh session dropped)
    let (term, io2) = FakeTerm::new();
    let h = start(&c, term, quick());
    wait_screen(&io2, "important").await;
    io2.type_line("o");
    assert!(a.await.unwrap().is_ok());
    stop(&io2, h).await;
    // the input ends: a message and a clean exit
    let (term, io3) = FakeTerm::new();
    let h = start(&c, term, quick());
    wait_screen(&io3, "Watching for agent requests").await;
    assert_eq!(stop(&io3, h).await, EXIT_OK);
    assert!(
        io3.errors().contains("Terminal closed: stopped watching"),
        "{}",
        io3.errors()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_watch_survives_a_restart_of_the_daemon() {
    let mut e = unlocked(Opts::default()).await;
    let (c, agent) = (client(&e), e.client());
    let (term, io) = FakeTerm::new();
    let h = start(&c, term, quick());
    wait_screen(&io, "Watching for agent requests").await;
    e.stop().await;
    wait_screen(
        &io,
        "No connection to the broker. Waiting and trying again.",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        io.screen().matches("No connection to the broker").count(),
        1,
        "said once"
    );
    e.start().await;
    wait_screen(&io, "Connection to the broker restored.").await;
    // the stored key came back with the daemon: a request is shown and answered
    let a = ask_exec(&agent, 1, "after-restart");
    wait_screen(&io, "after-restart").await;
    io.type_line("o");
    assert!(a.await.unwrap().is_ok());
    stop(&io, h).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_answer_that_cannot_be_delivered_leaves_the_card_for_the_next_try() {
    let mut e = unlocked(Opts::default()).await;
    let (c, agent) = (client(&e), e.client());
    let (term, io) = FakeTerm::new();
    let h = start(&c, term, quick());
    let a = ask_exec(&agent, 1, "in-flight");
    wait_screen(&io, "in-flight").await;
    // the daemon dies, the person answers into the void, the daemon comes back
    let crash_with_state = e.app().approvals.count();
    assert_eq!(crash_with_state, 1);
    e.stop().await;
    io.type_line("o");
    wait_screen(
        &io,
        "Answer not sent: no connection to the broker. The request is still queued.",
    )
    .await;
    // the agent's call died with the daemon: it is over before the daemon comes back, so that it does not
    // ask again of the new one
    let _ = a.await;
    e.start().await;
    wait_screen(
        &io,
        "Request closed: the connection to the broker was interrupted.",
    )
    .await;
    // the agent asks again; the watch is still on and shows the new card
    let a = ask_exec(&agent, 2, "second-try");
    wait_screen(&io, "second-try").await;
    io.type_line("d");
    assert_eq!(code_of(&a.await.unwrap()), "denied");
    stop(&io, h).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_watch_needs_a_terminal_and_not_an_agent() {
    let e = unlocked(Opts {
        skip_agent_check: false,
        ..Opts::default()
    })
    .await;
    let c = client(&e);
    // no terminal
    for (i, o) in [(false, true), (true, false), (false, false)] {
        let (term, io) = FakeTerm::with(i, o, 80, false);
        let h = start(&c, term, quick());
        assert_eq!(h.await.unwrap(), EXIT_HUMAN);
        assert!(
            io.errors()
                .starts_with("This action is for a person. Open a terminal yourself"),
            "{}",
            io.errors()
        );
        assert!(!io.screen().contains("Watching"), "nothing was started");
    }
    // an agent among the parents: the daemon refuses, and the terminal is not counted as a viewer
    e.app().set_chain_override(Some(vec![ProcInfo {
        pid: 9,
        image: "claude.exe".into(),
        args: String::new(),
    }]));
    let (term, io) = FakeTerm::new();
    let h = start(&c, term, quick());
    assert_eq!(h.await.unwrap(), EXIT_HUMAN);
    assert!(
        io.errors().starts_with("This action is for a person"),
        "{}",
        io.errors()
    );
    let s = c.call::<Value>("cli_status", json!({})).await.unwrap();
    assert_eq!(s["windows"]["terminals_watching"], false);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_locked_vault_is_said_once_and_the_watch_serves_a_machine_without_a_screen() {
    // a server answers its requests only with the administrator's policy: without it a machine that cannot ask refuses
    let e = Env::new(Opts {
        policy_json: Some(r#"{"user_verification": "off"}"#.into()),
        ..Opts::default()
    })
    .await;
    let c = client(&e);
    let (term, io) = FakeTerm::new();
    let h = start(&c, term, quick());
    wait_screen(
        &io,
        "The vault is locked: requests will appear after `vaultwarden-mcp-broker unlock`.",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(io.screen().matches("The vault is locked").count(), 1);
    // the machine has no screen: a request waits for this watch instead of failing
    let mut s = e.app().settings.get();
    s.headless = daemon::settings::HeadlessMode::On;
    e.app().settings.set(s).unwrap();
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    e.clock.advance(Duration::from_secs(60));
    let agent = e.client();
    let a = ask_exec(&agent, 1, "on-a-server");
    wait_screen(&io, "on-a-server").await;
    tokio::time::sleep(Duration::from_millis(600)).await; // longer than the grace period of the tests
    assert!(!a.is_finished(), "the agent waits: somebody watches");
    io.type_line("o");
    assert!(a.await.unwrap().is_ok());
    assert_eq!(e.opener.count(), 0, "no browser");
    stop(&io, h).await;
    // after the watch has ended, the next request is refused with the words for the agent
    e.clock.advance(Duration::from_secs(60));
    let r = ask_exec(&agent, 2, "nobody-watches").await.unwrap();
    assert_eq!(code_of(&r), "approval_headless");
}
