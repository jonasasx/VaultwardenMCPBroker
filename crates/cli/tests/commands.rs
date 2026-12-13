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

const HUMAN_TEXT: &str = "Это действие выполняет человек: откройте терминал сами";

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
            json!({"client": "alpha", "item": "spike-broker-test", "field": "password",
                   "call_id": call, "action": "exec", "host": "",
                   "details": {"command_preview": "curl -H 'Authorization: {{vw:spike-broker-test}}' https://x.test"}}),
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
        screen.contains("Сервер найден: это хранилище паролей Vaultwarden"),
        "{screen}"
    );
    assert!(screen.contains("7 дней (рекомендуем)"), "{screen}");
    assert!(
        screen.contains("0) ") || screen.contains("1) до перезапуска брокера"),
        "{screen}"
    );
    assert!(screen.contains("Разблокировано до "), "{screen}");
    assert!(screen.contains("(UTC)"), "{screen}");
    // the password is asked on the hidden input, once, and shown nowhere
    assert_eq!(io.prompts(), ["Пароль от хранилища (ввод не виден): "]);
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
    assert!(
        io.screen().contains("уже разблокировано"),
        "{}",
        io.screen()
    );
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
            .contains("Адрес хранилища (Enter: https://password.corp.example.test)"),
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
        !io.screen().contains("7 дней") && !io.screen().contains("14 дней"),
        "{}",
        io.screen()
    );
    assert!(
        io.screen().contains("3 дня (рекомендуем)"),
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
    assert!(
        screen.contains("код из приложения-аутентификатора"),
        "{screen}"
    );
    assert!(
        screen.contains("Код не подошёл. Попытка 2 из 3."),
        "{screen}"
    );
    assert!(
        io.prompts()
            .iter()
            .filter(|p| p.starts_with("Введите код из приложения"))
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
        io.screen().contains("Код отправлен на почту"),
        "{}",
        io.screen()
    );
    assert!(
        io.screen()
            .contains("Неверный пароль от хранилища или код подтверждения"),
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
        io.screen().contains("Неверный пароль от хранилища"),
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
        io.screen().contains("Сервер не отвечает"),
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
    io.type_line("н");
    assert_eq!(cli::unlock::run(&c, &mut term, &opts).await, EXIT_FAIL);
    assert!(
        io.screen()
            .contains("Пароль от хранилища будет отправлен на"),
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
    io.type_line("д");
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
        io.errors().contains("нужен код подтверждения"),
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
        io.screen().contains("Запросов, которые ждут ответа, нет"),
        "{}",
        io.screen()
    );

    let h = ask_exec(&agent, 1);
    let cards = wait_pending(&e, 1).await;
    let id = cards[0]["id"].as_str().unwrap().to_string();
    io.clear();
    assert_eq!(cli::commands::approvals(&c, &mut term).await, EXIT_OK);
    let s = io.screen();
    assert!(s.contains("Агент просит доступ к паролю"), "{s}");
    assert!(s.contains("Запись: spike-broker-test"), "{s}");
    assert!(s.contains("Действие: запуск команды"), "{s}");
    assert!(
        s.contains("Команда: curl -H 'Authorization: {{vw:spike-broker-test}}' https://x.test"),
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
        io2.errors().contains("«Всегда» недоступно"),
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
    assert!(
        io2.output().contains("Готово: разрешено один раз"),
        "{}",
        io2.output()
    );
    assert!(h.await.unwrap().is_ok());
    // and again: it is gone
    io2.clear();
    assert_eq!(
        cli::commands::approve(&c, &mut t2, &id, "once").await,
        EXIT_FAIL
    );
    assert!(
        io2.errors().contains("уже обработан или истёк"),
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
        s.contains("HTTP GET one.test/v1/items  [Tracker:password]  решение: uri_match  ok"),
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
        io.output().contains("Записей в журнале за этот период нет"),
        "{}",
        io.output()
    );
    // bad input
    for bad in [
        LogOpts {
            since: Some("вчера".into()),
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
        io.output().contains("Решений «Разрешать всегда» нет"),
        "{}",
        io.output()
    );
    for host in ["a.other.test", "b.other.test"] {
        let ag = Arc::clone(&agent);
        let host = host.to_string();
        let h = tokio::spawn(async move {
            ag.call::<Value>(
                "resolve",
                json!({"client": "alpha", "item": "spike-broker-test", "field": "token", "call_id": 1,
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
    assert!(out.contains("запись «spike-broker-test»"), "{out}");
    let first = e.app().decisions.list()[0].id.clone();
    // revoke one
    io.clear();
    assert_eq!(
        cli::commands::decisions(&c, &mut term, &DecisionsCmd::Revoke(first.clone())).await,
        EXIT_OK
    );
    assert!(io.output().contains("Решение отозвано"), "{}", io.output());
    assert_eq!(e.app().decisions.list().len(), 1);
    io.clear();
    assert_eq!(
        cli::commands::decisions(&c, &mut term, &DecisionsCmd::Revoke(first)).await,
        EXIT_FAIL
    );
    assert!(
        io.errors().contains("Такого решения нет"),
        "{}",
        io.errors()
    );
    // revoke all: asks, and "no" changes nothing
    io.clear();
    io.type_line("н");
    assert_eq!(
        cli::commands::decisions(&c, &mut term, &DecisionsCmd::RevokeAll).await,
        EXIT_FAIL
    );
    assert!(
        io.output()
            .contains("Отозвать все решения «Разрешать всегда» (1)? [д/Н]"),
        "{}",
        io.output()
    );
    assert_eq!(e.app().decisions.list().len(), 1);
    io.clear();
    io.type_line("да");
    assert_eq!(
        cli::commands::decisions(&c, &mut term, &DecisionsCmd::RevokeAll).await,
        EXIT_OK
    );
    assert!(
        io.output().contains("Отозвано решений: 1"),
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
        s.contains("retention_days: 7 (срок хранения пароля по умолчанию"),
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
        io.output().contains("Настройка idle_lock_minutes изменена"),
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
        io.errors().contains("Срок хранения пароля"),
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
        io.errors().contains("сначала заблокируйте хранилище"),
        "{}",
        io.errors()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn weakening_the_protection_asks_to_type_the_phrase_that_names_the_risk() {
    let e = unlocked(Opts::default()).await;
    let c = client(&e);
    let (mut term, io) = FakeTerm::new();
    let set = |k: &str, v: &str| SettingsCmd::Set(k.into(), v.into());
    // a wrong phrase: nothing changes
    io.type_line("да, отключай");
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("ask_on_first_use", "false")).await,
        EXIT_FAIL
    );
    let s = io.screen();
    assert!(s.contains("Защита будет ослаблена."), "{s}");
    assert!(
        s.contains("без вашего вопроса"),
        "the risk is explained: {s}"
    );
    assert!(s.contains("введите фразу: отключить подтверждения"), "{s}");
    assert!(s.contains("Фраза не совпала"), "{s}");
    assert!(e.app().settings.get().ask_on_first_use);
    // the right phrase
    io.clear();
    io.type_line("отключить подтверждения");
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("ask_on_first_use", "false")).await,
        EXIT_OK
    );
    assert!(!e.app().settings.get().ask_on_first_use);
    // the status says so
    io.clear();
    assert_eq!(cli::commands::status(&c, &mut term).await, EXIT_OK);
    assert!(
        io.output().contains("Защита ослаблена:")
            && io.output().contains("подтверждения отключены"),
        "{}",
        io.output()
    );
    // the other protection has its own phrase
    io.clear();
    io.type_line("отключить подтверждения");
    assert_eq!(
        cli::commands::settings(&c, &mut term, &set("bind_host", "false")).await,
        EXIT_FAIL
    );
    assert!(e.app().settings.get().bind_host);
    io.type_line("отключить привязку к адресу");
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
    io.type_line("н");
    assert_eq!(
        cli::commands::settings(&c, &mut term, &cmd).await,
        EXIT_FAIL
    );
    assert!(
        io.output()
            .contains("пароль от хранилища будет отправляться на"),
        "{}",
        io.output()
    );
    assert!(
        io.output().contains("https://new.example.test"),
        "{}",
        io.output()
    );
    assert_eq!(e.app().settings.get().server, e.fake.srv.url);
    io.type_line("д");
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
    assert!(s.contains("Хранилище: заблокировано"), "{s}");
    assert!(
        s.contains("Чтобы разблокировать: vaultwarden-mcp-broker unlock"),
        "{s}"
    );
    assert!(s.contains("Ожидают подтверждения: 0"), "{s}");
    assert!(s.contains("Режим:"), "{s}");

    let w = e.web_login().await;
    e.unlock(&w, 3).await;
    e.app()
        .set_tamper_notice("файл изменён не через брокер".into());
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
    assert!(s.contains("Хранилище: разблокировано до "), "{s}");
    assert!(s.contains("Ключ ещё действует:"), "{s}");
    assert!(
        s.contains("Режим: без экрана (настройка headless: true)"),
        "{s}"
    );
    assert!(s.contains("Окно в браузере: не открыто"), "{s}");
    assert!(s.contains("никто не следит"), "{s}");
    assert!(s.contains("Ожидают подтверждения: 1"), "{s}");
    assert!(s.contains("Внимание: файл изменён не через брокер"), "{s}");
    assert!(
        s.contains("Запросы ждут ответа: запустите `vaultwarden-mcp-broker watch`"),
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
    assert!(
        io.output().contains("следит за запросами"),
        "{}",
        io.output()
    );
    e.app()
        .approvals
        .decide(&e.app().approvals.list()[0].id, engine::Decision::Deny);
    let _ = h.await;
    // a daemon that does not run
    let mut e = e;
    e.stop().await;
    io.clear();
    assert_eq!(cli::commands::status(&c, &mut term).await, EXIT_FAIL);
    assert!(io.errors().contains("Брокер не запущен"), "{}", io.errors());
}
