//! The terminal commands as the real binary runs them against a daemon and a fake Vaultwarden: `status`, `lock`,
//! `unlock --password-stdin` (the password is nowhere in the processes), a machine without a screen, and
//! `send` / `receive` between two daemons through a stand-in for ssh.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::broker;
use daemon::window::Opener;
use daemon::{Daemon, DaemonConfig, Paths};
use engine::testkit::{TmpDir, example_path, tmp_dir};
use vwclient::KdfParams;
use vwclient::testkit::{Account, Fake};
use zeroize::Zeroizing;

const EMAIL: &str = "Fake.User@example.test";
const MASTER: &str = "fake-master-pw-for-cli";

#[derive(Default)]
struct RecOpener(Mutex<Vec<String>>);

impl Opener for RecOpener {
    fn open(&self, url: &str) {
        self.0.lock().unwrap().push(url.to_string());
    }
}

struct Site {
    dir: TmpDir,
    daemon: Option<Daemon>,
    opener: Arc<RecOpener>,
    screen: bool,
}

impl Site {
    async fn new(fake: &Fake, screen: bool) -> Site {
        let dir = tmp_dir();
        // these tests were written for the strict mode (the default of the product is off)
        std::fs::write(
            dir.join("policy.json"),
            r#"{"allow_weak_kdf": true, "user_verification": "ask"}"#,
        )
        .unwrap();
        let opener = Arc::new(RecOpener::default());
        let mut c = DaemonConfig::new(Paths::new(dir.join("data")));
        c.policy_path = dir.join("policy.json");
        c.allowed_image = Some(broker());
        c.skip_agent_check = true;
        c.screen = Some(screen);
        c.verifier = Arc::new(daemon::verify::Scripted::new(
            Some(daemon::verify::Mode::System),
            daemon::verify::Outcome::Granted,
        ));
        c.opener = opener.clone();
        c.http_port = 0;
        c.tick_every = None;
        c.approval_timeout = Duration::from_secs(30);
        let daemon = Some(Daemon::start(c).await.unwrap());
        let _ = fake;
        Site {
            dir,
            daemon,
            opener,
            screen,
        }
    }

    fn data(&self) -> PathBuf {
        self.dir.join("data")
    }

    fn app(&self) -> &Arc<daemon::app::App> {
        &self.daemon.as_ref().unwrap().app
    }

    fn env(&self) -> Vec<(String, String)> {
        vec![
            ("VW_MCP_BROKER_NO_BROWSER".into(), "1".into()),
            ("VW_MCP_BROKER_LANG".into(), "en".into()),
            ("VW_MCP_BROKER_SKIP_AGENT_CHECK".into(), "1".into()),
            // the person at the screen says yes to every question of the system (the real dialogs never run in tests)
            ("VW_MCP_BROKER_VERIFIER".into(), "approve".into()),
            (
                "VW_MCP_BROKER_SESSION".into(),
                if self.screen { "screen" } else { "headless" }.into(),
            ),
            (
                "VW_MCP_BROKER_POLICY".into(),
                self.dir.join("policy.json").display().to_string(),
            ),
        ]
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(broker());
        c.args(args)
            .args(["--data-dir", &self.data().display().to_string()])
            .envs(self.env());
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).stdin(Stdio::null()).output().unwrap()
    }

    async fn unlock(&self, fake: &Fake) {
        let r = self
            .app()
            .vault
            .begin_unlock(daemon::vault::UnlockRequest {
                server: fake.srv.url.clone(),
                email: EMAIL.into(),
                password: Zeroizing::new(MASTER.to_string()),
                retention_days: 7,
            })
            .await;
        assert!(
            matches!(r, Ok(daemon::vault::UnlockOutcome::Unlocked { .. })),
            "{r:?}"
        );
    }

    async fn stop(&mut self) {
        if let Some(d) = self.daemon.take() {
            d.stop().await;
        }
    }
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

async fn fake() -> Fake {
    let f = Fake::start(Account::new(EMAIL, MASTER, KdfParams::pbkdf2(5000))).await;
    f.st().keep_refresh = true;
    f
}

/// The command lines of every process on the machine (Windows).
#[cfg(windows)]
fn all_command_lines() -> String {
    let o = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-CimInstance Win32_Process | ForEach-Object { $_.CommandLine }",
        ])
        .output()
        .expect("powershell");
    text(&o.stdout)
}

/// The command lines of every process on the machine (macOS: no /proc, `ps` prints them whole).
#[cfg(target_os = "macos")]
fn all_command_lines() -> String {
    let o = Command::new("ps")
        .args(["-axww", "-o", "command="])
        .output()
        .expect("ps");
    text(&o.stdout)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn all_command_lines() -> String {
    let mut all = String::new();
    if let Ok(rd) = std::fs::read_dir("/proc") {
        for e in rd.flatten() {
            if let Ok(b) = std::fs::read(e.path().join("cmdline")) {
                all.push_str(&String::from_utf8_lossy(&b));
                all.push('\n');
            }
        }
    }
    all
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn status_and_lock_through_the_binary() {
    let f = fake().await;
    let mut s = Site::new(&f, true).await;
    let o = s.run(&["status"]);
    let so = text(&o.stdout);
    assert!(o.status.success(), "{so}{}", text(&o.stderr));
    assert!(so.contains("Vault: locked"), "{so}");
    assert!(so.contains("vaultwarden-mcp-broker unlock"), "{so}");
    assert!(so.contains("Mode: with a screen"), "{so}");
    s.unlock(&f).await;
    let so = text(&s.run(&["status"]).stdout);
    assert!(so.contains("Vault: unlocked until"), "{so}");
    assert!(so.contains("Key still valid for"), "{so}");
    let o = s.run(&["log", "--since", "1h"]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    let o = s.run(&["lock"]);
    assert!(text(&o.stdout).contains("The vault is locked"));
    assert!(!s.app().vault.status().unlocked);
    // an unknown command prints the usage with the terminal commands
    let o = s.run(&["nonsense"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(
        text(&o.stderr).contains("vaultwarden-mcp-broker watch"),
        "{}",
        text(&o.stderr)
    );
    s.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlock_takes_the_password_from_a_pipe_only_with_the_flag_and_it_is_nowhere() {
    let f = fake().await;
    let mut s = Site::new(&f, true).await;
    let url = f.srv.url.clone();
    let flags = [
        "unlock",
        "--server",
        url.as_str(),
        "--email",
        EMAIL,
        "--days",
        "1",
    ];
    // a pipe without the flag is not a terminal: refused before anything is read, exit 3
    let mut c = s.command(&flags);
    let mut child = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{MASTER}").ok();
    let o = child.wait_with_output().unwrap();
    assert_eq!(
        o.status.code(),
        Some(3),
        "{}{}",
        text(&o.stdout),
        text(&o.stderr)
    );
    assert!(
        text(&o.stderr).contains("This action is for a person"),
        "{}",
        text(&o.stderr)
    );
    assert!(!s.app().vault.status().unlocked);
    // with the flag the password comes on the standard input; while the command waits for it, no process on the
    // machine has it in its command line
    let mut args: Vec<&str> = flags.to_vec();
    args.push("--password-stdin");
    let mut child = s
        .command(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let lines = all_command_lines();
    assert!(!lines.contains(MASTER), "the password is in a command line");
    assert!(
        lines.contains("password-stdin"),
        "the scan sees the command itself: {}",
        lines.len()
    );
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, "{MASTER}").unwrap();
    drop(stdin);
    let o = child.wait_with_output().unwrap();
    let (so, se) = (text(&o.stdout), text(&o.stderr));
    assert!(o.status.success(), "{so}{se}");
    assert!(so.contains("Unlocked until"), "{so}");
    assert!(!so.contains(MASTER) && !se.contains(MASTER));
    assert!(s.app().vault.status().unlocked);
    assert!(!format!("{:?}", s.app().audit.read(None, 1000)).contains(MASTER));
    let cli_events: Vec<_> = s
        .app()
        .audit
        .read(None, 1000)
        .into_iter()
        .filter(|v| v["tool"] == "cli")
        .collect();
    assert!(
        cli_events
            .iter()
            .any(|v| v["note"] == "unlock" && v["status"] == "ok")
    );
    // a wrong password: a plain message, and the password is not in it
    let o = s.run(&["lock"]);
    assert!(o.status.success());
    let mut child = s
        .command(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "wrong-password-xyz").unwrap();
    let o = child.wait_with_output().unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(
        text(&o.stderr).contains("Wrong vault password"),
        "{}",
        text(&o.stderr)
    );
    assert!(!text(&o.stderr).contains("wrong-password-xyz"));
    s.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_machine_without_a_screen_opens_no_window_and_says_so() {
    let f = fake().await;
    let mut s = Site::new(&f, false).await;
    let o = s.run(&["open"]);
    assert_eq!(o.status.code(), Some(1));
    let se = text(&o.stderr);
    assert!(se.contains("This machine has no screen"), "{se}");
    assert!(se.contains("vaultwarden-mcp-broker unlock"), "{se}");
    assert!(s.opener.0.lock().unwrap().is_empty(), "no browser");
    let so = text(&s.run(&["status"]).stdout);
    assert!(so.contains("Mode: no screen"), "{so}");
    let so = text(&s.run(&["settings", "get", "headless"]).stdout);
    assert!(so.contains("auto"), "{so}");
    s.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn send_and_receive_move_the_key_between_two_daemons_through_ssh() {
    let f = fake().await;
    let mut a = Site::new(&f, true).await;
    let mut b = Site::new(&f, false).await;
    a.unlock(&f).await;
    let ssh = example_path("fakessh");
    assert!(
        ssh.exists(),
        "{} is missing: `cargo build --examples`",
        ssh.display()
    );
    // the data directory goes before `--`: what follows it is for ssh
    let data_a = a.data().display().to_string();
    let mut c = Command::new(broker());
    c.args([
        "send",
        "me@remote",
        "--days",
        "2",
        "--data-dir",
        &data_a,
        "--",
        "-p",
        "2222",
    ])
    .envs(a.env());
    c.env("VW_MCP_BROKER_SSH", &ssh)
        .env("VW_MCP_BROKER_ASSUME_TTY", "1")
        .env("FAKESSH_BIN", broker())
        .env("FAKESSH_DATA", b.data())
        .env("FAKESSH_ENV_VW_MCP_BROKER_SKIP_AGENT_CHECK", "1")
        .env("FAKESSH_ENV_VW_MCP_BROKER_SESSION", "headless")
        .env("FAKESSH_ENV_VW_MCP_BROKER_LANG", "en")
        .env(
            "FAKESSH_ENV_VW_MCP_BROKER_POLICY",
            b.dir.join("policy.json").display().to_string(),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().unwrap();
    let stderr = child.stderr.take().unwrap();
    // the code is shown by the other end on its standard error, which reaches the terminal of the sender
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        let mut r = BufReader::new(stderr);
        let mut all = String::new();
        loop {
            let mut line = String::new();
            if r.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            all.push_str(&line);
            if let Some(rest) = line.split("Confirmation code: ").nth(1) {
                let _ = tx.send(rest.trim().to_string());
            }
        }
        let _ = tx.send(format!("END:{all}"));
    });
    let code = rx
        .recv_timeout(Duration::from_secs(60))
        .expect("the remote end shows a code");
    assert!(
        !code.starts_with("END:"),
        "{code} A:{:?} B:{:?}",
        a.app().audit.read(None, 100),
        b.app().audit.read(None, 100)
    );
    // while the sender waits for the code, no process has the code or the password in its command line
    let lines = all_command_lines();
    assert!(!lines.contains(MASTER));
    assert!(!lines.contains(&code.replace(' ', "")) && !lines.contains(&code));
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, "{code}").unwrap();
    drop(stdin);
    let mut out = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    let status = child.wait().unwrap();
    let tail = rx.recv_timeout(Duration::from_secs(30)).unwrap_or_default();
    assert!(status.success(), "{out}\n{tail}");
    assert!(out.contains("Vault unlocked until"), "{out}");
    assert!(b.app().vault.status().unlocked);
    // two days were asked for: the other machine holds the key two days at most
    let exp = b.app().vault.status().expires_at.unwrap();
    let at = daemon::clock::parse_rfc3339(&exp).unwrap();
    let left = at.duration_since(std::time::SystemTime::now()).unwrap();
    assert!(left <= Duration::from_secs(2 * 86_400 + 120), "{left:?}");
    // the password and the code are in neither journal
    for site in [&a, &b] {
        let j = format!("{:?}", site.app().audit.read(None, 1000));
        assert!(
            !j.contains(MASTER) && !j.contains(&code.replace(' ', "")),
            "journal"
        );
    }
    assert!(
        b.app()
            .audit
            .read(None, 1000)
            .iter()
            .any(|v| v["tool"] == "cli" && v["note"] == "receive" && v["status"] == "ok")
    );
    a.stop().await;
    b.stop().await;
}
