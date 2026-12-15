//! The real binary as a client of a daemon: a client that an update renamed aside (`<name>.old-<digits>`, still
//! running after the update) keeps working and is journalled as outdated; a program of another name or in another
//! folder is refused. The clients here are copies of the binary under other names, started from folders with
//! spaces and Cyrillic in their names.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use common::broker;
use daemon::{Daemon, DaemonConfig, Paths};
use engine::testkit::tmp_dir;

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn status_of(exe: &Path, data: &Path) -> Output {
    Command::new(exe)
        .args(["status", "--data-dir"])
        .arg(data)
        .env("VW_MCP_BROKER_LANG", "en")
        .env("VW_MCP_BROKER_NO_BROWSER", "1")
        .env("VW_MCP_BROKER_SKIP_AGENT_CHECK", "1")
        .env("VW_MCP_BROKER_SESSION", "screen")
        .env("VW_MCP_BROKER_KEY_STORE", "file")
        .stdin(Stdio::null())
        .output()
        .expect("the client starts")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_renamed_by_an_update_is_served_and_journalled_as_outdated() {
    let dir = tmp_dir();
    std::fs::write(dir.join("policy.json"), r#"{"allow_weak_kdf": true}"#).unwrap();
    let bin: PathBuf = dir.join("Папка установки с пробелами");
    std::fs::create_dir_all(bin.join("sub")).unwrap();
    let copy = |name: &str, folder: &Path| {
        let p = folder.join(name);
        std::fs::copy(broker(), &p).unwrap();
        p
    };
    let current = copy("secret-broker.exe", &bin);
    let outdated = copy("secret-broker.exe.old-1797153932746", &bin);
    let stranger = copy("other-broker.exe.old-1797153932746", &bin);
    let elsewhere = copy("secret-broker.exe.old-1797153932746", &bin.join("sub"));

    let mut c = DaemonConfig::new(Paths::new(dir.join("data")));
    c.policy_path = dir.join("policy.json");
    c.allowed_image = Some(current.clone());
    c.skip_agent_check = true;
    c.screen = Some(true);
    c.http_port = 0;
    c.tick_every = None;
    c.approval_timeout = Duration::from_secs(30);
    let d = Daemon::start(c).await.unwrap();
    let data = dir.join("data");

    // the program itself, and the same program renamed aside by an update
    for exe in [&current, &outdated] {
        let o = status_of(exe, &data);
        let so = text(&o.stdout);
        assert!(
            o.status.success() && so.contains("Broker: running"),
            "{}: {so} {}",
            exe.display(),
            text(&o.stderr)
        );
    }
    // another name, or the right name in another folder
    for exe in [&stranger, &elsewhere] {
        let o = status_of(exe, &data);
        assert!(
            !o.status.success(),
            "{}: {}",
            exe.display(),
            text(&o.stdout)
        );
        assert!(!text(&o.stdout).contains("Broker: running"));
    }

    let ev = d.app.audit.read(None, 1000);
    let outdated_events: Vec<_> = ev
        .iter()
        .filter(|v| v["tool"] == "ipc" && v["status"] == "ok")
        .collect();
    assert!(
        !outdated_events.is_empty()
            && outdated_events.iter().all(|v| {
                v["image"] == "secret-broker.exe.old-1797153932746"
                    && v["note"].as_str().is_some_and(|n| n.contains("outdated"))
            }),
        "only the renamed client is journalled as outdated: {outdated_events:?}"
    );
    let refused = ev
        .iter()
        .filter(|v| v["tool"] == "ipc" && v["error"] == "peer image mismatch")
        .count();
    assert!(refused >= 2, "both strangers are refused: {ev:?}");
    d.stop().await;
}
