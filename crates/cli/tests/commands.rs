//! The commands of the terminal against a daemon and a fake Vaultwarden, with a scripted terminal: what they ask,
//! what they print, what they refuse. `watch` and `send`/`receive` have files of their own.

#[path = "../../daemon/tests/common/mod.rs"]
mod common;

use std::sync::Arc;
use std::time::Duration;

use cli::commands::{DecisionsCmd, LogOpts, SettingsCmd};
use cli::fake::{FakeIo, FakeTerm};
use cli::unlock::UnlockOpts;
use cli::{EXIT_FAIL, EXIT_HUMAN, EXIT_OK, EXIT_USAGE};
use common::{Env, Opts};
use daemon::sys::ProcInfo;
use daemon::{ClientConfig, DaemonClient};
use serde_json::{Value, json};

const HUMAN_TEXT: &str = "This action is for a person. Open a terminal yourself";

fn client(e: &Env) -> Arc<DaemonClient> {
    DaemonClient::new(ClientConfig {
        endpoint: e.endpoint(),
        client_hint: String::new(),
        args: vec!["cli".into()],
        spawn: None,
        start_wait: Duration::ZERO,
    })
}

fn agent_client(e: &Env) -> Arc<DaemonClient> {
    e.client()
}

fn proc(image: &str) -> ProcInfo {
    ProcInfo {
        pid: 7,
        image: image.into(),
        args: String::new(),
    }
}

async fn unlocked(opts: Opts) -> Env {
    let e = Env::new(opts).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    e
}

fn ask_exec(
    c: &Arc<DaemonClient>,
    call: u64,
) -> tokio::task::JoinHandle<Result<daemon::proto::ResolveResult, daemon::CallError>> {
    let c = Arc::clone(c);
    tokio::spawn(async move {
        c.call(
            "resolve",
            json!({"client": "alpha", "item": "test-item", "field": "password",
                   "call_id": call, "action": "exec", "host": "",
                   "details": {"command_preview": "curl -H 'Authorization: {{vw:test-item}}' https://x.test"}}),
        )
        .await
    })
}

async fn wait_pending(e: &Env, n: usize) -> Vec<Value> {
    for _ in 0..200 {
        let l = serde_json::to_value(e.app().approvals.list()).unwrap();
        if l.as_array().unwrap().len() == n {
            return l.as_array().unwrap().clone();
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("expected {n} pending approvals");
}

fn on_disk(e: &Env) -> String {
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
    walk(&e.data_dir(), &mut all);
    all
}

fn no_password_anywhere(e: &Env, io: &FakeIo, secrets: &[&str]) {
    let disk = on_disk(e);
    for s in secrets {
        assert!(!io.screen().contains(s), "{s} on the screen");
        assert!(!disk.contains(s), "{s} on the disk");
        assert!(
            !format!("{:?}", e.app().audit.read(None, 1000)).contains(s),
            "{s} in the journal"
        );
    }
}

// ---------------------------------------------------------------- unlock

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlock_asks_for_the_address_the_account_and_the_period_and_hides_the_password() {
    let e = Env::new(Opts::default()).await;
    // the tests run under an agent themselves: the chain of this command is that of a person
    e.app().set_chain_override(Some(vec![proc("bash")]));
    let c = client(&e);
    let (mut term, io) = FakeTerm::new();
    io.type_line(&e.fake.srv.url);
    io.type_line(&e.acct.email);
    io.type_line(""); // the recommended period
    io.type_secret(common::PASSWORD);
    let code = cli::unlock::run(&c, &mut term, &UnlockOpts::default()).await;
    let screen = io.screen();
    assert_eq!(code, EXIT_OK, "{screen}");
    assert!(
        screen.contains("Server found: it is a Vaultwarden vault"),
        "{screen}"
    );
    assert!(screen.contains("7 days (recommended)"), "{screen}");
    assert!(
        screen.contains("0) ") || screen.contains("1) until the broker restarts"),
        "{screen}"
    );
    assert!(screen.contains("Unlocked until "), "{screen}");
    assert!(screen.contains("(UTC)"), "{screen}");
    // the password is asked on the hidden input, once, and shown nowhere
    assert_eq!(io.prompts(), ["Vault password (input hidden): "]);
    no_password_anywhere(&e, &io, &[common::PASSWORD]);
    let st = e.app().vault.status();
    assert!(st.unlocked);
    assert_eq!(st.retention_days, Some(7));
    let s = e.app().settings.get();
    assert_eq!(
        (s.server.as_str(), s.email.as_str()),
        (e.fake.srv.url.as_str(), e.acct.email.as_str())
    );
    // the command is journalled as the terminal's
    assert!(
        e.app()
            .audit
            .read(None, 1000)
            .iter()
            .any(|v| v["tool"] == "cli" && v["note"] == "unlock" && v["initiator"] == "terminal")
    );
    // once more: nothing to do
    let (mut term, io) = FakeTerm::new();
    assert_eq!(
        cli::unlock::run(&c, &mut term, &UnlockOpts::default()).await,
        EXIT_OK
    );
    assert!(io.screen().contains("already unlocked"), "{}", io.screen());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlock_takes_the_address_from_the_settings_and_the_administrator_and_the_flags() {
    let e = Env::new(Opts {
        policy_json: Some(
            json!({"default_server": "https://password.corp.example.test"}).to_string(),
        ),
        ..Opts::default()
    })
    .await;
    let c = client(&e);
    // nothing saved: the administrator's address is offered
    let (mut term, io) = FakeTerm::new();
    io.close_input();
    let _ = cli::unlock::run(&c, &mut term, &UnlockOpts::default()).await;
    assert!(
        io.screen()
            .contains("Vault address (Enter: https://password.corp.example.test)"),
        "{}",
        io.screen()
    );
    // the flags answer the questions: only the password is asked, and the period list is skipped
    let (mut term, io) = FakeTerm::new();
    io.type_secret(common::PASSWORD);
    let code = cli::unlock::run(
        &c,
        &mut term,
        &UnlockOpts {
            server: Some(e.fake.srv.url.clone()),
            email: Some(e.acct.email.clone()),
            days: Some(3),
            password_stdin: false,
        },
    )
    .await;
    assert_eq!(code, EXIT_OK, "{}", io.screen());
    assert_eq!(e.app().vault.status().retention_days, Some(3));
    assert_eq!(io.pending_lines(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlock_offers_only_the_periods_the_policy_allows() {
    let e = Env::new(Opts {
        policy_json: Some(json!({"max_retention_days": 3}).to_string()),
        ..Opts::default()
    })
    .await;
    let c = client(&e);
    let (mut term, io) = FakeTerm::new();
    io.type_line(&e.fake.srv.url);
    io.type_line(&e.acct.email);
    io.type_line("");
    io.type_secret(common::PASSWORD);
    assert_eq!(
        cli::unlock::run(&c, &mut term, &UnlockOpts::default()).await,
        EXIT_OK,
        "{}",
        io.screen()
    );
    assert!(
        !io.screen().contains("7 days") && !io.screen().contains("14 days"),
        "{}",
        io.screen()
    );
    assert!(
        io.screen().contains("3 days (recommended)"),
        "{}",
        io.screen()
    );
    // a flag above the ceiling is refused before the password is asked
    let (mut term, io) = FakeTerm::new();
    let code = cli::unlock::run(
        &c,
        &mut term,
        &UnlockOpts {
            days: Some(14),
            server: Some("https://x.example.test".into()),
            email: Some("a@b.example".into()),
            ..UnlockOpts::default()
        },
    )
    .await;
    // already unlocked: nothing happens; lock and try again
    assert_eq!(code, EXIT_OK);
    c.call::<Value>("lock", json!({})).await.unwrap();
    let (mut term2, io2) = FakeTerm::new();
    let code = cli::unlock::run(
        &c,
        &mut term2,
        &UnlockOpts {
            days: Some(14),
            server: Some(e.fake.srv.url.clone()),
            email: Some(e.acct.email.clone()),
            ..UnlockOpts::default()
        },
    )
    .await;
    assert_eq!(code, EXIT_USAGE, "{}", io2.screen());
    assert!(io2.prompts().is_empty(), "no password was asked");
    drop((term, io));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlock_with_a_second_factor_chooses_the_way_and_allows_three_tries() {
    let e = Env::new(Opts::default()).await;
    {
        let mut st = e.fake.st();
        st.totp_code = Some("123456".into());
        st.provider_list = Some("[0,1]".into());
    }
    let c = client(&e);
    let flags = UnlockOpts {
        server: Some(e.fake.srv.url.clone()),
        email: Some(e.acct.email.clone()),
        days: Some(7),
        ..UnlockOpts::default()
    };
    // a wrong code, then the right one
    let (mut term, io) = FakeTerm::new();
    io.type_secret(common::PASSWORD);
    io.type_line("1"); // the authenticator
    io.type_secret("000000");
    io.type_line("1");
    io.type_secret("123456");
    let code = cli::unlock::run(&c, &mut term, &flags).await;
    let screen = io.screen();
    assert_eq!(code, EXIT_OK, "{screen}");
    assert!(screen.contains("authenticator app code"), "{screen}");
    assert!(screen.contains("Wrong code. Attempt 2 of 3."), "{screen}");
    assert!(
        io.prompts()
            .iter()
            .filter(|p| p.starts_with("Enter the authenticator app code"))
            .count()
            == 2
    );
    no_password_anywhere(&e, &io, &[common::PASSWORD, "000000", "123456"]);
    assert!(e.app().vault.status().unlocked);
    assert_eq!(
        e.fake.calls("/identity/accounts/prelogin"),
        1,
        "one derivation for the whole exchange"
    );

    // the e-mail way asks the server to send the code; three wrong codes end it
    c.call::<Value>("lock", json!({})).await.unwrap();
    let (mut term, io) = FakeTerm::new();
    io.type_secret(common::PASSWORD);
    for _ in 0..3 {
        io.type_line("2");
        io.type_secret("111111");
    }
    let code = cli::unlock::run(&c, &mut term, &flags).await;
    assert_eq!(code, EXIT_FAIL, "{}", io.screen());
    assert_eq!(e.fake.st().email_sent, 1);
    assert!(
        io.screen().contains("The code was sent to your email"),
        "{}",
        io.screen()
    );
    assert!(
        io.screen()
            .contains("Wrong vault password or verification code"),
        "{}",
        io.screen()
    );
    assert!(!e.app().vault.status().unlocked);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlock_with_a_wrong_password_says_so_and_leaks_nothing() {
    let e = Env::new(Opts::default()).await;
    let c = client(&e);
    let (mut term, io) = FakeTerm::new();
    io.type_secret("not-the-password");
    let code = cli::unlock::run(
        &c,
        &mut term,
        &UnlockOpts {
            server: Some(e.fake.srv.url.clone()),
            email: Some(e.acct.email.clone()),
            days: Some(1),
            ..UnlockOpts::default()
        },
    )
    .await;
    assert_eq!(code, EXIT_FAIL);
    assert!(
        io.screen().contains("Wrong vault password"),
        "{}",
        io.screen()
    );
    no_password_anywhere(&e, &io, &["not-the-password"]);
    assert!(!e.app().vault.status().unlocked);
    // a server that does not answer: the person is asked before the password goes anywhere
    let dead = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        format!("http://127.0.0.1:{port}")
    };
    let (mut term, io) = FakeTerm::new();
    io.type_line(&dead);
    io.type_line(&e.acct.email);
    io.type_line("");
    let code = cli::unlock::run(&c, &mut term, &UnlockOpts::default()).await;
    assert_eq!(code, EXIT_FAIL);
    assert!(
        io.screen().contains("The server does not answer"),
        "{}",
        io.screen()
    );
    assert!(io.prompts().is_empty(), "the password was not asked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_changed_server_address_needs_a_yes_before_the_password_goes_there() {
    let e = Env::new(Opts::default()).await;
    let mut s = e.app().settings.get();
    s.server = e.fake.srv.url.clone();
    s.email = e.acct.email.clone();
    e.app().settings.set(s).unwrap();
    let c = client(&e);
    let port = e.fake.srv.url.rsplit(':').next().unwrap().to_string();
    let other = format!("http://localhost:{port}");
    let opts = UnlockOpts {
        server: Some(other.clone()),
        email: Some(e.acct.email.clone()),
        days: Some(1),
        ..UnlockOpts::default()
    };
    // "no": the password does not leave
    let (mut term, io) = FakeTerm::new();
    io.type_secret(common::PASSWORD);
    io.type_line("n");
    assert_eq!(cli::unlock::run(&c, &mut term, &opts).await, EXIT_FAIL);
    assert!(
        io.screen().contains("The vault password will be sent to"),
        "{}",
        io.screen()
    );
    assert_eq!(
        e.fake.calls("/identity/connect/token"),
        0,
        "nothing was sent"
    );
    assert!(!e.app().vault.status().unlocked);
    // "yes"
    let (mut term, io) = FakeTerm::new();
    io.type_secret(common::PASSWORD);
    io.type_line("y");
    assert_eq!(
        cli::unlock::run(&c, &mut term, &opts).await,
        EXIT_OK,
        "{}",
        io.screen()
    );
    assert!(e.app().vault.status().unlocked);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlock_needs_a_terminal_and_never_takes_a_password_from_one_that_is_not() {
    let e = Env::new(Opts::default()).await;
    let c = client(&e);
    let flags = UnlockOpts {
        server: Some(e.fake.srv.url.clone()),
        email: Some(e.acct.email.clone()),
        days: Some(1),
        ..UnlockOpts::default()
    };
    for (i, o) in [(false, true), (true, false), (false, false)] {
        let (mut term, io) = FakeTerm::with(i, o, 80, false);
        io.type_secret(common::PASSWORD);
        io.type_line(common::PASSWORD);
        let code = cli::unlock::run(&c, &mut term, &flags).await;
        assert_eq!(code, EXIT_HUMAN, "stdin {i} stdout {o}");
        assert!(io.errors().starts_with(HUMAN_TEXT), "{}", io.errors());
        assert_eq!(e.fake.calls("/identity/connect/token"), 0);
        assert!(!io.screen().contains(common::PASSWORD));
    }
    assert!(
        e.app()
            .audit
            .read(None, 1000)
            .iter()
            .all(|v| v["tool"] != "cli"),
        "no call reached the daemon"
    );
    // a terminal on the standard input and the flag that says it is not one: the flag is wrong
    let (mut term, io) = FakeTerm::new();
    let code = cli::unlock::run(
        &c,
        &mut term,
        &UnlockOpts {
            password_stdin: true,
            ..flags.clone()
        },
    )
    .await;
    assert_eq!(code, EXIT_USAGE);
    assert!(io.errors().contains("--password-stdin"), "{}", io.errors());
    // the flag with a standard input that is not a terminal: the password is read from it
    let (mut term, io) = FakeTerm::with(false, false, 80, false);
    io.type_line(common::PASSWORD);
    let code = cli::unlock::run(
        &c,
        &mut term,
        &UnlockOpts {
            password_stdin: true,
            ..flags.clone()
        },
    )
    .await;
    assert_eq!(code, EXIT_OK, "{}", io.screen());
    assert!(e.app().vault.status().unlocked);
    no_password_anywhere(&e, &io, &[common::PASSWORD]);
    assert!(
        io.prompts().is_empty(),
        "nothing was typed on the hidden input"
    );
    // with the flag, an empty line is no password, and a code cannot be asked
    c.call::<Value>("lock", json!({})).await.unwrap();
    let (mut term, io) = FakeTerm::with(false, false, 80, false);
    io.type_line("");
    let code = cli::unlock::run(
        &c,
        &mut term,
        &UnlockOpts {
            password_stdin: true,
            ..flags.clone()
        },
    )
    .await;
    assert_eq!(code, EXIT_FAIL);
    {
        let mut st = e.fake.st();
        st.totp_code = Some("123456".into());
    }
    let (mut term, io) = FakeTerm::with(false, false, 80, false);
    io.type_line(common::PASSWORD);
    let code = cli::unlock::run(
        &c,
        &mut term,
        &UnlockOpts {
            password_stdin: true,
            ..flags
        },
    )
    .await;
    assert_eq!(code, EXIT_FAIL);
    assert!(
        io.errors().contains("needs a verification code"),
        "{}",
        io.errors()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlock_from_an_agent_process_is_refused_and_the_password_goes_nowhere() {
    let e = Env::new(Opts {
        skip_agent_check: false,
        ..Opts::default()
    })
    .await;
    e.app()
        .set_chain_override(Some(vec![proc("node.exe"), proc("claude.exe")]));
    let c = client(&e);
    let (mut term, io) = FakeTerm::new();
    io.type_secret(common::PASSWORD);
    let code = cli::unlock::run(
        &c,
        &mut term,
        &UnlockOpts {
            server: Some(e.fake.srv.url.clone()),
            email: Some(e.acct.email.clone()),
            days: Some(1),
            ..UnlockOpts::default()
        },
    )
    .await;
    assert_eq!(code, EXIT_HUMAN);
    assert!(io.errors().starts_with(HUMAN_TEXT), "{}", io.errors());
    assert_eq!(e.fake.calls("/identity/connect/token"), 0);
    assert!(!e.app().vault.status().unlocked);
    let denied: Vec<_> = e
        .app()
        .audit
        .read(None, 1000)
        .into_iter()
        .filter(|v| v["tool"] == "cli" && v["status"] == "denied")
        .collect();
    assert_eq!(denied.len(), 1);
    assert_eq!(denied[0]["initiator"], "claude-code");
    no_password_anywhere(&e, &io, &[common::PASSWORD]);
}

// ---------------------------------------------------------------- approvals and approve

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approvals_lists_the_cards_and_approve_answers_them() {
    let e = unlocked(Opts::default()).await;
    let c = client(&e);
    let agent = agent_client(&e);
    let (mut term, io) = FakeTerm::new();
    assert_eq!(cli::commands::approvals(&c, &mut term).await, EXIT_OK);
    assert!(
        io.screen()
            .contains("No requests are waiting for an answer"),
        "{}",
        io.screen()
    );

    let h = ask_exec(&agent, 1);
    let cards = wait_pending(&e, 1).await;
    let id = cards[0]["id"].as_str().unwrap().to_string();
    io.clear();
    assert_eq!(cli::commands::approvals(&c, &mut term).await, EXIT_OK);
    let s = io.screen();
    assert!(s.contains("An agent asks to use an item"), "{s}");
    assert!(s.contains("Item: test-item"), "{s}");
    assert!(s.contains("Action: run a command"), "{s}");
    assert!(
        s.contains("Command: curl -H 'Authorization: {{vw:test-item}}' https://x.test"),
        "{s}"
    );
    assert!(
        s.contains(&format!(
            "vaultwarden-mcp-broker approve {id} once|always|deny"
        )),
        "{s}"
    );

    // a word that is no answer
    let (mut t2, io2) = FakeTerm::new();
    assert_eq!(
        cli::commands::approve(&c, &mut t2, &id, "maybe").await,
        EXIT_USAGE
    );
    // "always" does not exist for a command
    io2.clear();
    assert_eq!(
        cli::commands::approve(&c, &mut t2, &id, "always").await,
        EXIT_USAGE
    );
    assert!(
        io2.errors().contains("\"Always allow\" is not available"),
        "{}",
        io2.errors()
    );
    // without a terminal: refused, and the request stays
    let (mut t3, io3) = FakeTerm::with(false, true, 80, false);
    assert_eq!(
        cli::commands::approve(&c, &mut t3, &id, "once").await,
        EXIT_HUMAN
    );
    assert!(io3.errors().starts_with(HUMAN_TEXT));
    assert_eq!(e.app().approvals.count(), 1);
    // answered
    io2.clear();
    assert_eq!(
        cli::commands::approve(&c, &mut t2, &id, "once").await,
        EXIT_OK
    );
    assert!(io2.output().contains("Allowed once"), "{}", io2.output());
    assert!(h.await.unwrap().is_ok());
    // and again: it is gone
    io2.clear();
    assert_eq!(
        cli::commands::approve(&c, &mut t2, &id, "once").await,
        EXIT_FAIL
    );
    assert!(
        io2.errors()
            .contains("has already been handled or has expired"),
        "{}",
        io2.errors()
    );
    // deny
    let h = ask_exec(&agent, 2);
    let id = wait_pending(&e, 1).await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        cli::commands::approve(&c, &mut t2, &id, "deny").await,
        EXIT_OK
    );
    assert_eq!(common_code(&h.await.unwrap()), "denied");
}

fn common_code<T>(r: &Result<T, daemon::CallError>) -> String {
    match r {
        Err(e) => e.code().unwrap_or("").to_string(),
        Ok(_) => String::new(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approve_from_an_agent_process_is_refused() {
    let e = unlocked(Opts {
        skip_agent_check: false,
        ..Opts::default()
    })
    .await;
    e.app().set_chain_override(Some(vec![proc("codex.exe")]));
    let c = client(&e);
    let agent = agent_client(&e);
    let h = ask_exec(&agent, 1);
    let id = wait_pending(&e, 1).await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (mut term, io) = FakeTerm::new();
    assert_eq!(
        cli::commands::approve(&c, &mut term, &id, "once").await,
        EXIT_HUMAN
    );
    assert!(io.errors().starts_with(HUMAN_TEXT), "{}", io.errors());
    assert_eq!(
        e.app().approvals.count(),
        1,
        "the agent could not answer its own request"
    );
    // reading the list is allowed to anyone
    assert_eq!(cli::commands::approvals(&c, &mut term).await, EXIT_OK);
    e.app().approvals.decide(&id, engine::Decision::Deny);
    let _ = h.await;
}

// ---------------------------------------------------------------- log

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn log_prints_readable_lines_and_filters() {
    let e = unlocked(Opts::default()).await;
    let c = client(&e);
    let agent = agent_client(&e);
    for (a, s, h) in [
        ("alpha", "ok", "one.test"),
        ("beta", "denied", "two.test"),
        ("alpha", "error", "three.test"),
    ] {
        agent
            .call::<Value>(
                "audit",
                json!({"event": {"tool": "http_request", "client": a, "status": s, "method": "GET", "host": h,
                                 "path": "/v1/items", "placeholders": ["Tracker:password"], "decision": "uri_match"}}),
            )
            .await
            .unwrap();
    }
    let (mut term, io) = FakeTerm::new();
    let code = cli::commands::log(&c, &mut term, &LogOpts::default()).await;
    assert_eq!(code, EXIT_OK);
    let s = io.output();
    assert!(
        s.contains("HTTP GET one.test/v1/items  [Tracker:password]  decision: uri_match  ok"),
        "{s}"
    );
    // oldest first
    assert!(
        s.find("one.test").unwrap() < s.find("three.test").unwrap(),
        "{s}"
    );
    for filter in [
        LogOpts {
            agent: Some("beta".into()),
            ..LogOpts::default()
        },
        LogOpts {
            result: Some("denied".into()),
            ..LogOpts::default()
        },
    ] {
        io.clear();
        assert_eq!(cli::commands::log(&c, &mut term, &filter).await, EXIT_OK);
        let s = io.output();
        assert!(
            s.contains("two.test") && !s.contains("one.test") && !s.contains("three.test"),
            "{s}"
        );
    }
    io.clear();
    let all = LogOpts {
        agent: Some("alpha".into()),
        result: Some("error".into()),
        ..LogOpts::default()
    };
    cli::commands::log(&c, &mut term, &all).await;
    assert!(io.output().contains("three.test") && !io.output().contains("one.test"));
    io.clear();
    cli::commands::log(
        &c,
        &mut term,
        &LogOpts {
            limit: Some(1),
            agent: Some("alpha".into()),
            ..LogOpts::default()
        },
    )
    .await;
    assert!(
        io.output().contains("three.test") && !io.output().contains("one.test"),
        "the newest one: {}",
        io.output()
    );
    // a period: nothing in the last second ago... everything in the last hour
    io.clear();
    cli::commands::log(
        &c,
        &mut term,
        &LogOpts {
            since: Some("1h".into()),
            agent: Some("alpha".into()),
            ..LogOpts::default()
        },
    )
    .await;
    assert!(io.output().contains("one.test"), "{}", io.output());
    io.clear();
    cli::commands::log(
        &c,
        &mut term,
        &LogOpts {
            since: Some("2999-01-01T00:00:00Z".into()),
            ..LogOpts::default()
        },
    )
    .await;
    assert!(
        io.output().contains("No journal entries for this period"),
        "{}",
        io.output()
    );
    // bad input
    for bad in [
        LogOpts {
            since: Some("yesterday".into()),
            ..LogOpts::default()
        },
        LogOpts {
            result: Some("fine".into()),
            ..LogOpts::default()
        },
        LogOpts {
            limit: Some(0),
            ..LogOpts::default()
        },
    ] {
        io.clear();
        assert_eq!(
            cli::commands::log(&c, &mut term, &bad).await,
            EXIT_USAGE,
            "{bad:?}"
        );
        assert!(!io.errors().is_empty());
    }
    // reading needs no terminal and no human
    let (mut t2, io2) = FakeTerm::with(false, false, 80, false);
    assert_eq!(
        cli::commands::log(&c, &mut t2, &LogOpts::default()).await,
        EXIT_OK
    );
    assert!(io2.output().contains("one.test"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn log_follow_prints_new_events_once_and_stops_with_the_terminal() {
    let e = unlocked(Opts::default()).await;
    let c = client(&e);
    let agent = agent_client(&e);
    let (term, io) = FakeTerm::new();
    let c2 = Arc::clone(&c);
    let h = tokio::spawn(async move {
        let mut term = term;
        cli::commands::log(
            &c2,
            &mut term,
            &LogOpts {
                follow: true,
                follow_polls: Some(100),
                ..LogOpts::default()
            },
        )
        .await
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    for n in 1..=3 {
        agent
            .call::<Value>(
                "audit",
                json!({"event": {"tool": "http_request", "client": "alpha", "status": "ok", "method": "GET",
                                 "host": format!("late{n}.test"), "path": "/"}}),
            )
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    io.close_input();
    assert_eq!(h.await.unwrap(), EXIT_OK);
    let s = io.output();
    for n in 1..=3 {
        assert_eq!(s.matches(&format!("late{n}.test")).count(), 1, "{s}");
    }
    assert!(s.find("late1.test").unwrap() < s.find("late3.test").unwrap());
}

// ---------------------------------------------------------------- decisions

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn decisions_list_revoke_and_revoke_all() {
    let e = unlocked(Opts::default()).await;
    let c = client(&e);
    let agent = agent_client(&e);
    let mut s = e.app().settings.get();
    s.bind_host = false;
    e.app().settings.set(s).unwrap();
    let (mut term, io) = FakeTerm::new();
    cli::commands::decisions(&c, &mut term, &DecisionsCmd::List).await;
    assert!(
        io.output().contains("No \"Always allow\" decisions"),
        "{}",
        io.output()
    );
    for host in ["a.other.test", "b.other.test"] {
        let ag = Arc::clone(&agent);
        let host = host.to_string();
        let h = tokio::spawn(async move {
            ag.call::<Value>(
                "resolve",
                json!({"client": "alpha", "item": "test-item", "field": "token", "call_id": 1,
                       "action": "http_request", "host": host, "details": {"scheme": "https", "method": "GET", "path": "/"}}),
            )
            .await
        });
        let id = wait_pending(&e, 1).await[0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(
            cli::commands::approve(&c, &mut term, &id, "always").await,
            EXIT_OK
        );
        h.await.unwrap().unwrap();
    }
    io.clear();
    cli::commands::decisions(&c, &mut term, &DecisionsCmd::List).await;
    let out = io.output();
    assert!(
        out.contains("http:a.other.test") && out.contains("http:b.other.test"),
        "{out}"
    );
    assert!(out.contains("item \"test-item\""), "{out}");
    let first = e.app().decisions.list()[0].id.clone();
    // revoke one
    io.clear();
    assert_eq!(
        cli::commands::decisions(&c, &mut term, &DecisionsCmd::Revoke(first.clone())).await,
        EXIT_OK
    );
    assert!(io.output().contains("Decision revoked"), "{}", io.output());
    assert_eq!(e.app().decisions.list().len(), 1);
    io.clear();
    assert_eq!(
        cli::commands::decisions(&c, &mut term, &DecisionsCmd::Revoke(first)).await,
        EXIT_FAIL
    );
    assert!(io.errors().contains("No such decision"), "{}", io.errors());
    // revoke all: asks, and "no" changes nothing
    io.clear();
    io.type_line("n");
    assert_eq!(
        cli::commands::decisions(&c, &mut term, &DecisionsCmd::RevokeAll).await,
        EXIT_FAIL
    );
    assert!(
        io.output()
            .contains("Revoke all \"Always allow\" decisions (1)? [y/N]"),
        "{}",
        io.output()
    );
    assert_eq!(e.app().decisions.list().len(), 1);
    io.clear();
    io.type_line("yes");
    assert_eq!(
        cli::commands::decisions(&c, &mut term, &DecisionsCmd::RevokeAll).await,
        EXIT_OK
    );
    assert!(
        io.output().contains("Decisions revoked: 1"),
        "{}",
        io.output()
    );
    assert!(e.app().decisions.list().is_empty());
    // no terminal: the list is readable, the revocation is not
    let (mut t2, io2) = FakeTerm::with(false, false, 80, false);
    assert_eq!(
        cli::commands::decisions(&c, &mut t2, &DecisionsCmd::List).await,
        EXIT_OK
    );
    for cmd in [DecisionsCmd::Revoke("x".into()), DecisionsCmd::RevokeAll] {
        assert_eq!(
            cli::commands::decisions(&c, &mut t2, &cmd).await,
            EXIT_HUMAN
        );
    }
    assert!(io2.errors().starts_with(HUMAN_TEXT));
}

// ---------------------------------------------------------------- settings

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn settings_show_and_change() {
    let e = unlocked(Opts::default()).await;
    let c = client(&e);
    let (mut term, io) = FakeTerm::new();
    assert_eq!(
        cli::commands::settings(&c, &mut term, &SettingsCmd::Get(None)).await,
        EXIT_OK
    );
    let s = io.output();
    assert!(
        s.contains("retention_days: 7 (default password retention"),
        "{s}"
    );
    assert!(s.contains("headless: auto"), "{s}");
    assert!(s.contains("ask_on_first_use: true"), "{s}");
    io.clear();
    assert_eq!(
        cli::commands::settings(&c, &mut term, &SettingsCmd::Get(Some("bind_host".into()))).await,
        EXIT_OK
    );
    assert_eq!(io.output(), "true\n");
    assert_eq!(
        cli::commands::settings(&c, &mut term, &SettingsCmd::Get(Some("nope".into()))).await,
        EXIT_USAGE
    );
    // a plain change
    io.clear();
    let set = |k: &str, v: &str| SettingsCmd::Set(k.into(), v.into());
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("idle_lock_minutes", "20")).await,
        EXIT_OK
    );
    assert!(
        io.output().contains("Setting idle_lock_minutes changed"),
        "{}",
        io.output()
    );
    assert_eq!(e.app().settings.get().idle_lock_minutes, 20);
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("headless", "true")).await,
        EXIT_OK
    );
    assert!(e.app().window.is_headless());
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("headless", "auto")).await,
        EXIT_OK
    );
    // wrong values and names
    io.clear();
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("retention_days", "5")).await,
        EXIT_USAGE
    );
    assert!(
        io.errors().contains("Password retention period"),
        "{}",
        io.errors()
    );
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("nonsense", "1")).await,
        EXIT_USAGE
    );
    // a change needs a terminal
    let (mut t2, io2) = FakeTerm::with(true, false, 80, false);
    assert_eq!(
        cli::commands::settings(&c, &mut t2, &set("idle_lock_minutes", "30")).await,
        EXIT_HUMAN
    );
    assert!(io2.errors().starts_with(HUMAN_TEXT));
    assert_eq!(e.app().settings.get().idle_lock_minutes, 20);
    // the server of an unlocked vault cannot be changed
    io.clear();
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("server", "https://x.example.test")).await,
        EXIT_FAIL
    );
    assert!(
        io.errors().contains("lock the vault first"),
        "{}",
        io.errors()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_unattended_mode_is_switched_on_with_the_phrase_and_a_duration_and_shows_in_the_status()
{
    let e = unlocked(Opts::default()).await;
    let c = client(&e);
    let (mut term, io) = FakeTerm::new();
    let on = |d: &str| SettingsCmd::SetFor("approval_mode".into(), "allow_all".into(), d.into());
    // the settings list names it
    assert_eq!(
        cli::commands::settings(
            &c,
            &mut term,
            &SettingsCmd::Get(Some("approval_mode".into()))
        )
        .await,
        EXIT_OK
    );
    assert_eq!(io.output(), "ask\n");
    // a wrong phrase: nothing changes; the risk text is shown
    io.clear();
    io.type_line("sure");
    assert_eq!(
        cli::commands::settings(&c, &mut term, &on("1h")).await,
        EXIT_FAIL
    );
    let s = io.screen();
    assert!(
        s.contains("type the phrase: turn on unattended mode"),
        "{s}"
    );
    assert!(s.contains("prompt injection"), "{s}");
    assert_eq!(e.app().settings.get().approval_mode.as_str(), "ask");
    // a duration that does not exist is a usage error before the phrase
    io.clear();
    assert_eq!(
        cli::commands::settings(&c, &mut term, &on("3h")).await,
        EXIT_USAGE
    );
    assert!(
        io.errors().contains("1h, 24h, 7d or forever"),
        "{}",
        io.errors()
    );
    // the right phrase, for one hour
    io.clear();
    io.type_line("turn on unattended mode");
    assert_eq!(
        cli::commands::settings(&c, &mut term, &on("1h")).await,
        EXIT_OK
    );
    let s = e.app().settings.get();
    assert_eq!(s.approval_mode.as_str(), "allow_all");
    assert!(s.allow_all_until.is_some());
    // `status` and `settings` show it, with the end
    io.clear();
    assert_eq!(cli::commands::status(&c, &mut term).await, EXIT_OK);
    let out = io.output();
    assert!(
        out.contains("Unattended mode is on: agents get secrets without asking you.")
            && out.contains("  until "),
        "{out}"
    );
    io.clear();
    assert_eq!(
        cli::commands::settings(&c, &mut term, &SettingsCmd::Get(None)).await,
        EXIT_OK
    );
    let out = io.output();
    assert!(
        out.contains("approval_mode: allow_all") && out.contains("Unattended mode ends "),
        "{out}"
    );
    // no end at all says how to turn it off
    io.clear();
    io.type_line("turn on unattended mode");
    assert_eq!(
        cli::commands::settings(
            &c,
            &mut term,
            &SettingsCmd::Set("approval_mode".into(), "allow_all".into())
        )
        .await,
        EXIT_OK
    );
    io.clear();
    assert_eq!(cli::commands::status(&c, &mut term).await, EXIT_OK);
    assert!(
        io.output().contains(
            "until you turn it off: vaultwarden-mcp-broker settings set approval_mode ask"
        ),
        "{}",
        io.output()
    );
    // turning it off needs no phrase
    io.clear();
    assert_eq!(
        cli::commands::settings(
            &c,
            &mut term,
            &SettingsCmd::Set("approval_mode".into(), "ask".into())
        )
        .await,
        EXIT_OK
    );
    assert_eq!(e.app().settings.get().approval_mode.as_str(), "ask");
    assert!(e.app().settings.get().allow_all_until.is_none());
    // a pipe instead of a terminal: refused, nothing changes
    let (mut t2, io2) = FakeTerm::with(true, false, 80, false);
    assert_eq!(
        cli::commands::settings(&c, &mut t2, &on("1h")).await,
        EXIT_HUMAN
    );
    assert!(io2.errors().starts_with(HUMAN_TEXT));
    assert_eq!(e.app().settings.get().approval_mode.as_str(), "ask");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn weakening_the_protection_asks_to_type_the_phrase_that_names_the_risk() {
    let e = unlocked(Opts::default()).await;
    let c = client(&e);
    let (mut term, io) = FakeTerm::new();
    let set = |k: &str, v: &str| SettingsCmd::Set(k.into(), v.into());
    // a wrong phrase: nothing changes
    io.type_line("yes, turn it off");
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("ask_on_first_use", "false")).await,
        EXIT_FAIL
    );
    let s = io.screen();
    assert!(s.contains("Protection will be weakened."), "{s}");
    assert!(
        s.contains("without asking you"),
        "the risk is explained: {s}"
    );
    assert!(s.contains("type the phrase: turn off confirmations"), "{s}");
    assert!(s.contains("The phrase did not match"), "{s}");
    assert!(e.app().settings.get().ask_on_first_use);
    // the right phrase
    io.clear();
    io.type_line("turn off confirmations");
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("ask_on_first_use", "false")).await,
        EXIT_OK
    );
    assert!(!e.app().settings.get().ask_on_first_use);
    // the status says so
    io.clear();
    assert_eq!(cli::commands::status(&c, &mut term).await, EXIT_OK);
    assert!(
        io.output().contains("Protection weakened:")
            && io.output().contains("confirmations are off"),
        "{}",
        io.output()
    );
    // the other protection has its own phrase
    io.clear();
    io.type_line("turn off confirmations");
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("bind_host", "false")).await,
        EXIT_FAIL
    );
    assert!(e.app().settings.get().bind_host);
    io.type_line("turn off address binding");
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("bind_host", "false")).await,
        EXIT_OK
    );
    assert!(!e.app().settings.get().bind_host);
    // an end of input while the phrase is asked is no consent
    io.clear();
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("ask_on_first_use", "true")).await,
        EXIT_OK
    );
    io.close_input();
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("ask_on_first_use", "false")).await,
        EXIT_FAIL
    );
    assert!(e.app().settings.get().ask_on_first_use);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_server_is_changed_only_while_locked_and_after_a_yes() {
    let e = unlocked(Opts::default()).await;
    let c = client(&e);
    c.call::<Value>("lock", json!({})).await.unwrap();
    let (mut term, io) = FakeTerm::new();
    let cmd = SettingsCmd::Set("server".into(), "https://new.example.test".into());
    io.type_line("n");
    assert_eq!(
        cli::commands::settings(&c, &mut term, &cmd).await,
        EXIT_FAIL
    );
    assert!(
        io.output().contains("the vault password will be sent to"),
        "{}",
        io.output()
    );
    assert!(
        io.output().contains("https://new.example.test"),
        "{}",
        io.output()
    );
    assert_eq!(e.app().settings.get().server, e.fake.srv.url);
    io.type_line("y");
    assert_eq!(cli::commands::settings(&c, &mut term, &cmd).await, EXIT_OK);
    assert_eq!(e.app().settings.get().server, "https://new.example.test");
}

// ---------------------------------------------------------------- status

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn status_tells_the_key_the_mode_the_viewers_and_the_warnings() {
    let e = Env::new(Opts::default()).await;
    let c = client(&e);
    let (mut term, io) = FakeTerm::new();
    assert_eq!(cli::commands::status(&c, &mut term).await, EXIT_OK);
    let s = io.output();
    assert!(s.contains("Vault: locked"), "{s}");
    assert!(
        s.contains("To unlock: vaultwarden-mcp-broker unlock"),
        "{s}"
    );
    assert!(s.contains("Pending requests: 0"), "{s}");
    assert!(s.contains("Mode:"), "{s}");

    let w = e.web_login().await;
    e.unlock(&w, 3).await;
    e.app()
        .set_tamper_notice("file changed outside the broker".into());
    e.app().approvals.set_headless_grace(Duration::from_secs(5));
    let mut st = e.app().settings.get();
    st.headless = daemon::settings::HeadlessMode::On;
    e.app().settings.set(st).unwrap();
    e.clock.advance(Duration::from_secs(60));
    let agent = agent_client(&e);
    let h = ask_exec(&agent, 1);
    wait_pending(&e, 1).await;
    io.clear();
    assert_eq!(cli::commands::status(&c, &mut term).await, EXIT_OK);
    let s = io.output();
    assert!(s.contains("Vault: unlocked until "), "{s}");
    assert!(s.contains("Key still valid for:"), "{s}");
    assert!(
        s.contains("Mode: no screen (setting headless: true)"),
        "{s}"
    );
    assert!(s.contains("Browser window: not open"), "{s}");
    assert!(s.contains("nobody is watching"), "{s}");
    assert!(s.contains("Pending requests: 1"), "{s}");
    assert!(
        s.contains("Warning: file changed outside the broker"),
        "{s}"
    );
    assert!(
        s.contains("Requests are waiting for an answer: run `vaultwarden-mcp-broker watch`"),
        "{s}"
    );
    // a watching terminal is shown
    c.call::<Value>(
        "cli_approvals",
        json!({"watch": true, "tty": {"stdin": true, "stdout": true}}),
    )
    .await
    .unwrap();
    io.clear();
    cli::commands::status(&c, &mut term).await;
    assert!(io.output().contains("watching requests"), "{}", io.output());
    e.app()
        .approvals
        .decide(&e.app().approvals.list()[0].id, engine::Decision::Deny);
    let _ = h.await;
    // a daemon that does not run
    let mut e = e;
    e.stop().await;
    io.clear();
    assert_eq!(cli::commands::status(&c, &mut term).await, EXIT_FAIL);
    assert!(
        io.errors().contains("The broker is not running"),
        "{}",
        io.errors()
    );
}

// ---------------------------------------------------------------- install-time approval mode

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn setup_sets_the_approval_mode_with_the_phrase_and_the_daemon_that_starts_next_reads_it_as_its_own()
 {
    let mut e = Env::new(Opts::default()).await;
    e.stop().await;
    let paths = daemon::Paths::new(e.data_dir());
    let policy = e.dir.join("policy.json");
    let no_chain: Vec<ProcInfo> = vec![proc("bash.exe")];
    let agent_chain: Vec<ProcInfo> = vec![proc("node.exe"), proc("claude.exe")];
    let mode_now = |e: &Env| e.app().settings.get().approval_mode.as_str();

    // an agent among the parents, or a pipe: refused, nothing is written
    let (mut term, io) = FakeTerm::new();
    io.type_line("turn on unattended mode");
    assert_eq!(
        cli::commands::install_approval_mode(
            &mut term,
            &agent_chain,
            false,
            &paths,
            &policy,
            "allow_all",
            "1h"
        ),
        EXIT_HUMAN
    );
    let (mut pipe, io_pipe) = FakeTerm::with(true, false, 80, false);
    assert_eq!(
        cli::commands::install_approval_mode(
            &mut pipe,
            &no_chain,
            false,
            &paths,
            &policy,
            "allow_all",
            "1h"
        ),
        EXIT_HUMAN
    );
    assert!(io_pipe.errors().starts_with(HUMAN_TEXT));
    assert!(!paths.settings().exists(), "nothing written");
    // wrong values are usage errors
    let (mut t, io) = FakeTerm::new();
    assert_eq!(
        cli::commands::install_approval_mode(
            &mut t,
            &no_chain,
            false,
            &paths,
            &policy,
            "sometimes",
            ""
        ),
        EXIT_USAGE
    );
    assert_eq!(
        cli::commands::install_approval_mode(
            &mut t,
            &no_chain,
            false,
            &paths,
            &policy,
            "allow_all",
            "3h"
        ),
        EXIT_USAGE
    );
    // a wrong phrase: nothing is written
    io.type_line("sure");
    assert_eq!(
        cli::commands::install_approval_mode(
            &mut t,
            &no_chain,
            false,
            &paths,
            &policy,
            "allow_all",
            "24h"
        ),
        EXIT_FAIL
    );
    assert!(
        io.screen()
            .contains("type the phrase: turn on unattended mode"),
        "{}",
        io.screen()
    );
    assert!(!paths.settings().exists());
    // the right phrase
    io.clear();
    io.type_line("turn on unattended mode");
    assert_eq!(
        cli::commands::install_approval_mode(
            &mut t,
            &no_chain,
            false,
            &paths,
            &policy,
            "allow_all",
            "24h"
        ),
        EXIT_OK
    );
    assert!(
        io.output().contains("Unattended mode is on"),
        "{}",
        io.output()
    );
    // the daemon that starts next takes the file as genuine: the mode is on, with an end, and no notice
    e.start().await;
    assert_eq!(mode_now(&e), "allow_all");
    assert!(e.app().allow_all.is_on());
    assert!(e.app().settings.get().allow_all_until.is_some());
    assert!(
        e.app().tamper_notice().is_none(),
        "{:?}",
        e.app().tamper_notice()
    );
    // a daemon is running: the mode is changed through it, not under it
    io.clear();
    assert_eq!(
        cli::commands::install_approval_mode(&mut t, &no_chain, false, &paths, &policy, "ask", ""),
        EXIT_FAIL
    );
    assert!(io.errors().contains("already running"), "{}", io.errors());
    // `ask` needs no terminal and no phrase; it ends a timed mode
    e.stop().await;
    assert_eq!(
        cli::commands::install_approval_mode(
            &mut pipe,
            &agent_chain,
            false,
            &paths,
            &policy,
            "ask",
            ""
        ),
        EXIT_OK
    );
    e.start().await;
    assert_eq!(mode_now(&e), "ask");
    assert!(e.app().settings.get().allow_all_until.is_none());
    // the debug switch of the tests lets an agent chain through the check, not the missing terminal
    e.stop().await;
    let (mut t2, io2) = FakeTerm::new();
    io2.type_line("turn on unattended mode");
    assert_eq!(
        cli::commands::install_approval_mode(
            &mut t2,
            &agent_chain,
            true,
            &paths,
            &policy,
            "allow_all",
            ""
        ),
        EXIT_OK
    );
    e.start().await;
    assert_eq!(mode_now(&e), "allow_all");
    assert!(
        e.app().settings.get().allow_all_until.is_none(),
        "no --for: no end"
    );
    // a restart (what an update does to the daemon) keeps the mode and its end
    e.restart().await;
    assert_eq!(mode_now(&e), "allow_all");
    assert!(e.app().tamper_notice().is_none());
}
