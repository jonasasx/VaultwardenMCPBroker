//! `write_file` (port of `writefile_test.go`).

use std::path::{Path, PathBuf};
use std::process::Command;

use engine::Decision;
use engine::testkit::{T_PASSWORD, T_TOKEN, TEnv, fwd, host_of, require_no_leak, tmp_dir};
use engine::writefile::clean_path;
use serde_json::{Value, json};

fn have(cmd: &str) -> bool {
    Command::new(cmd).arg("--version").output().is_ok()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn env_netrc_and_overwrite() {
    let x = TEnv::new();
    let dir = tmp_dir();
    let p = dir.join("sub").join("app.env");
    let (text, is_err) = x
        .call(
            "write_file",
            json!({"path": p, "template": "TOKEN={{vw:sample-item:token}}\nUSER={{vw:sample-item:login}}\n"}),
        )
        .await;
    assert!(!is_err, "{text}");
    require_no_leak("answer", &text);
    let r: Value = serde_json::from_str(&text).unwrap();
    let got = std::fs::read(&p).unwrap();
    assert_eq!(got, format!("TOKEN={T_TOKEN}\nUSER=test-user\n").as_bytes());
    assert_eq!(r["bytes"], json!(got.len()));
    // the template holds placeholders: the hash of the content would be the hash of the secret (file hash)
    assert!(r.get("sha256").is_none(), "{text}");
    assert_eq!(r["overwritten"], json!(false));
    // without overwrite: refused, the file is untouched
    let (text, is_err) = x
        .call("write_file", json!({"path": p, "template": "x"}))
        .await;
    assert!(is_err && text.contains("overwrite"), "second write: {text}");
    assert_eq!(std::fs::read(&p).unwrap(), got);
    let (text, is_err) = x
        .call(
            "write_file",
            json!({"path": p, "template": "A={{vw:sample-item:password}}", "overwrite": true}),
        )
        .await;
    assert!(
        !is_err && text.contains(r#""overwritten":true"#),
        "overwrite: {text}"
    );
    assert_eq!(
        std::fs::read_to_string(&p).unwrap(),
        format!("A={T_PASSWORD}")
    );
    // a netrc that works: curl gets the Basic credentials from it
    if have("curl") && x.engine.find_bash().is_ok() {
        let hn = host_of(&x.srv.a_url);
        let hn = hn.split(':').next().unwrap().to_string();
        let np = dir.join("netrc");
        let (text, is_err) = x
            .call("write_file", json!({"path": np, "template": format!("machine {hn} login {{{{vw:sample-item:login}}}} password {{{{vw:sample-item:password}}}}\n")}))
            .await;
        assert!(!is_err, "{text}");
        let (out, _) = x
            .call("exec", json!({"shell": "bash", "command": format!("curl -s --netrc-file \"{}\" {}/basic", fwd(&np), x.srv.a_url)}))
            .await;
        assert!(out.contains(r#"{"ok":"basic"}"#), "netrc: {out}");
    }
    require_no_leak("audit", &x.audit_text());
    for e in x.auditor.events() {
        if e.tool == "write_file" && e.status == "ok" {
            assert!(
                e.sha256.is_empty() && e.bytes > 0,
                "audit of write_file: no hash of a secret, but the size: {e:?}"
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unknown_placeholder_writes_nothing() {
    let x = TEnv::new();
    let dir = tmp_dir();
    let p = dir.join("f.env");
    let (text, is_err) = x
        .call(
            "write_file",
            json!({"path": p, "template": "A={{vw:нет-записи}}"}),
        )
        .await;
    assert!(
        is_err && text.contains("\"code\":\"item_not_found\""),
        "{text}"
    );
    assert!(!p.exists(), "the file was created");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn refusal_by_the_user() {
    let x = TEnv::new();
    x.approver.set_decision(Decision::Deny);
    let dir = tmp_dir();
    let p = dir.join("f.env");
    let (text, is_err) = x
        .call(
            "write_file",
            json!({"path": p, "template": "A={{vw:sample-item:token}}"}),
        )
        .await;
    assert!(
        is_err && text.contains("did not allow the use of the secret"),
        "{text}"
    );
    assert!(!p.exists(), "the file was created after a refusal");
    assert_eq!(x.approver.requests()[0].action, "write_file");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn path_guard() {
    let x = TEnv::new();
    let dir = tmp_dir();
    let tpl = "K={{vw:sample-item:token}}";
    let reject = |name: &'static str, path: PathBuf| {
        let x = &x;
        async move {
            let (text, is_err) = x
                .call("write_file", json!({"path": path, "template": tpl}))
                .await;
            assert!(
                is_err && text.contains("path rejected"),
                "{name}: path {path:?} not refused: {text}"
            );
            if path.is_absolute() && path.exists() {
                let _ = std::fs::remove_file(&path);
                panic!("{name}: the file was created");
            }
        }
    };
    reject("relative", PathBuf::from("rel/file.env")).await;
    reject("bash profile", dir.join(".bashrc")).await;
    reject("authorized_keys", dir.join("x").join("authorized_keys")).await;
    reject("ssh", dir.join(".ssh").join("id_rsa")).await;
    reject("claude", dir.join(".claude").join("settings.json")).await;
    reject("codex", dir.join(".codex").join("config.yaml")).await;
    reject("qwen", dir.join(".qwen").join("settings.json")).await;
    reject("CLAUDE.md", dir.join("CLAUDE.md")).await;
    reject("AGENTS.md", dir.join("agents.md")).await;
    reject("mcp.json", dir.join(".mcp.json")).await;
    reject(
        "git hooks",
        dir.join("r").join(".git").join("hooks").join("pre-commit"),
    )
    .await;
    if cfg!(windows) {
        reject("UNC", PathBuf::from(r"\\server\share\f.txt")).await;
        reject("device path", PathBuf::from(r"\\?\C:\x\f.txt")).await;
        reject(
            "ADS",
            PathBuf::from(format!("{}:stream", dir.join("f.txt").display())),
        )
        .await;
        reject("Windows", PathBuf::from(r"C:\Windows\Temp\f.env")).await;
        reject("Program Files", PathBuf::from(r"C:\Program Files\x\f.env")).await;
        reject(
            "startup",
            dir.join("Start Menu")
                .join("Programs")
                .join("Startup")
                .join("a.bat"),
        )
        .await;
        reject("ProgramData", PathBuf::from(r"C:\ProgramData\x\f.env")).await;
    }
    // the broker's own files
    let own = dir.join("own");
    std::fs::create_dir_all(&own).unwrap();
    x.engine
        .set_own_paths(vec![own.clone(), dir.join("audit.log")]);
    reject("own directory", own.join("f")).await;
    reject("own audit", dir.join("audit.log")).await;
    // junction into a forbidden directory
    if cfg!(windows) {
        let target = dir.join("realclaude").join(".claude");
        std::fs::create_dir_all(&target).unwrap();
        let link = dir.join("link");
        let made = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(&target)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        assert!(made, "mklink /J failed: the junction check cannot run");
        reject("junction to .claude", link.join("s.json")).await;
        reject(
            "junction and ..",
            clean_path(
                &link
                    .join("..")
                    .join("..")
                    .join("x")
                    .join(".claude")
                    .join("s.json"),
            ),
        )
        .await;
        // a junction to an innocent directory is fine, and a link to a forbidden one is seen through
        let plain = dir.join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        let ok_link = dir.join("oklink");
        if Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&ok_link)
            .arg(&plain)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            let (text, is_err) = x
                .call(
                    "write_file",
                    json!({"path": ok_link.join("ok.env"), "template": tpl}),
                )
                .await;
            assert!(
                !is_err && plain.join("ok.env").exists(),
                "junction to a normal directory: {text}"
            );
            let _ = Command::new("cmd")
                .args(["/c", "rmdir"])
                .arg(&ok_link)
                .output();
        }
        let _ = Command::new("cmd")
            .args(["/c", "rmdir"])
            .arg(&link)
            .output();
    }
    // git work tree: a path that is not ignored is refused, an ignored one is accepted
    if have("git") {
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let init = Command::new("git")
            .args(["init", "-q"])
            .arg(&repo)
            .output()
            .unwrap();
        assert!(init.status.success(), "git init failed");
        reject("repo without gitignore", repo.join("secrets.env")).await;
        std::fs::write(repo.join(".gitignore"), "*.env\n").unwrap();
        let (text, is_err) = x
            .call(
                "write_file",
                json!({"path": repo.join("ok.env"), "template": tpl}),
            )
            .await;
        assert!(!is_err, "an ignored path must be accepted: {text}");
        reject("repo, file not ignored", repo.join("notes.txt")).await;
        reject(
            "repo, subdirectory",
            repo.join("deep").join("dir").join("f.txt"),
        )
        .await;
    }
    // a control path outside repositories is accepted
    let ctl = tmp_dir();
    let outside: &Path = ctl.path();
    let (text, is_err) = x
        .call(
            "write_file",
            json!({"path": outside.join("c.env"), "template": tpl}),
        )
        .await;
    assert!(!is_err, "control path: {text}");
}
