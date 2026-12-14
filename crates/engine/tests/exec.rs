//! `exec` in bash, PowerShell and cmd (port of `exec_test.go`).

use std::path::Path;
#[cfg(windows)]
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use engine::testkit::{
    T_PASSWORD, T_SPECIAL, T_TOKEN, TEnv, TOpt, fwd, require_no_leak, tmp_dir, trunc,
};
use engine::{ACTION_EXEC, Decision, DecisionStore, Settings};
use serde_json::json;

fn shells(x: &TEnv) -> Vec<&'static str> {
    let mut out = Vec::new();
    if x.engine
        .find_bash()
        .is_ok_and(|b| Path::new(&b).exists() || !cfg!(windows))
    {
        out.push("bash");
    }
    if cfg!(windows) {
        out.extend(["powershell", "cmd"]);
    }
    out
}

fn have_bash(x: &TEnv) -> bool {
    shells(x).contains(&"bash")
}

/// A command that writes the value of a placeholder to a file as is.
fn write_value_cmd(shell: &str, ph: &str, file: &Path) -> String {
    match shell {
        "bash" => format!("printf '%s' \"{ph}\" > \"{}\"", fwd(file)),
        "powershell" => format!("[IO.File]::WriteAllText(\"{}\", \"{ph}\")", file.display()),
        _ => format!("echo {ph}>\"{}\"", file.display()),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn special_value_arrives_intact() {
    let x = TEnv::new();
    let dir = tmp_dir();
    for sh in shells(&x) {
        for (field, want) in [
            ("special", T_SPECIAL),
            ("token", T_TOKEN),
            ("password", T_PASSWORD),
        ] {
            let file = dir.join(format!("{sh}-{field}.txt"));
            let cmd = write_value_cmd(sh, &format!("{{{{vw:sample-item:{field}}}}}"), &file);
            let (text, is_err) = x.call("exec", json!({"shell": sh, "command": cmd})).await;
            assert!(
                !is_err && text.contains(r#""exit_code": 0"#),
                "{sh}/{field}: {text}"
            );
            let got = std::fs::read_to_string(&file).unwrap_or_default();
            let got = if sh == "cmd" {
                got.trim_end_matches("\r\n").to_string()
            } else {
                got
            };
            assert_eq!(got, want, "{sh}/{field}: the value was altered");
            require_no_leak(&format!("{sh} answer"), &text);
        }
    }
    require_no_leak("audit", &x.audit_text());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn output_is_scrubbed() {
    let x = TEnv::new();
    for sh in shells(&x) {
        let cmd = match sh {
            "bash" => {
                r#"echo "{{vw:sample-item:token}}"; echo "{{vw:sample-item:token}}" | base64; echo "{{vw:sample-item:token}}" | od -An -tx1 | tr -d ' \n'; echo; env | grep BW_; echo "{{vw:sample-item:token}}" >&2"#
            }
            "powershell" => {
                r#""{{vw:sample-item:token}}"; [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes("{{vw:sample-item:token}}")); Get-ChildItem env: | Where-Object Name -like 'BW_*' | ForEach-Object { $_.Value }; [Console]::Error.WriteLine("{{vw:sample-item:token}}")"#
            }
            _ => "echo {{vw:sample-item:token}} & set BW_ & echo {{vw:sample-item:token}} 1>&2",
        };
        let (text, is_err) = x.call("exec", json!({"shell": sh, "command": cmd})).await;
        assert!(!is_err, "{sh}: {text}");
        require_no_leak(sh, &text);
        assert!(
            text.contains("[REDACTED:sample-item:token]"),
            "{sh}: no mask: {text}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn curl_in_three_shells() {
    let x = TEnv::new();
    if std::process::Command::new("curl")
        .arg("--version")
        .output()
        .is_err()
    {
        return; // no curl on this machine
    }
    let url = format!("{}/bearer", x.srv.a_url);
    for sh in shells(&x) {
        let cmd = match sh {
            "bash" => {
                format!(r#"curl -s -H "Authorization: Bearer {{{{vw:sample-item:token}}}}" {url}"#)
            }
            "powershell" => {
                format!(
                    r#"curl.exe -s -H "Authorization: Bearer {{{{vw:sample-item:token}}}}" {url}"#
                )
            }
            _ => {
                format!(r#"curl -s -H "Authorization: Bearer {{{{vw:sample-item:token}}}}" {url}"#)
            }
        };
        let (text, is_err) = x.call("exec", json!({"shell": sh, "command": cmd})).await;
        assert!(
            !is_err && text.contains(r#"{"ok":"bearer"}"#),
            "{sh}: {text}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn exit_code_cwd_stdin_limits() {
    let x = TEnv::new();
    if !have_bash(&x) {
        return;
    }
    let (text, _) = x
        .call("exec", json!({"shell": "bash", "command": "exit 7"}))
        .await;
    assert!(text.contains(r#""exit_code": 7"#), "{text}");
    let dir = tmp_dir();
    let (text, _) = x
        .call(
            "exec",
            json!({"shell": "bash", "command": "pwd", "cwd": dir.path()}),
        )
        .await;
    let leaf = dir
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_lowercase();
    assert!(text.to_lowercase().contains(&leaf), "cwd: {text}");
    let (_, e) = x
        .call(
            "exec",
            json!({"shell": "bash", "command": "pwd", "cwd": dir.join("нет")}),
        )
        .await;
    assert!(e, "a missing cwd must be refused");
    let (text, _) = x
        .call(
            "exec",
            json!({"shell": "bash", "command": "cat", "stdin": "tok={{vw:sample-item:token}}\n"}),
        )
        .await;
    require_no_leak("stdin", &text);
    assert!(
        text.contains("tok=[REDACTED:sample-item:token]"),
        "stdin: {text}"
    );
    // stdin really got the value: count its bytes
    let (text, _) = x
        .call(
            "exec",
            json!({"shell": "bash", "command": "wc -c", "stdin": "{{vw:sample-item:token}}"}),
        )
        .await;
    assert!(text.contains("19"), "stdin length: {text}");
    // output is limited
    let (text, _) = x
        .call("exec", json!({"shell": "bash", "command": "head -c 300000 /dev/zero | tr '\\0' 'a'", "max_bytes": 1000}))
        .await;
    assert!(
        text.contains(r#""stdout_truncated": true"#) && text.len() <= 2500,
        "max_bytes: {} {}",
        text.len(),
        trunc(&text, 100)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn single_quotes_and_bad_arguments() {
    let x = TEnv::new();
    if !have_bash(&x) {
        return;
    }
    let (text, is_err) = x
        .call(
            "exec",
            json!({"shell": "bash", "command": "echo '{{vw:sample-item:token}}'"}),
        )
        .await;
    assert!(
        is_err && text.contains("inside single quotes"),
        "single quotes: {text}"
    );
    // single-quoted neighbours do not matter when the placeholder is in double quotes
    let (text, is_err) = x
        .call(
            "exec",
            json!({"shell": "bash", "command": r#"echo 'a' "{{vw:sample-item:token}}" 'b'"#}),
        )
        .await;
    assert!(!is_err, "double quotes between single ones: {text}");
    assert!(
        x.call("exec", json!({"shell": "zsh", "command": "true"}))
            .await
            .1,
        "shell"
    );
    assert!(x.call("exec", json!({"shell": "bash"})).await.1, "command");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approvals() {
    let x = TEnv::new();
    if !have_bash(&x) {
        return;
    }
    let dir = tmp_dir();
    let marker = dir.join("marker");
    let args = json!({"shell": "bash", "command": format!("echo hi \"{{{{vw:sample-item:token}}}}\" > {}", fwd(&marker))});
    // deny: the command does not run
    x.approver.set_decision(Decision::Deny);
    let (text, is_err) = x.call("exec", args.clone()).await;
    assert!(
        is_err && text.contains("did not allow the use of the secret"),
        "deny: {text}"
    );
    assert!(!marker.exists(), "the command ran after a refusal");
    // "always" is not offered for exec: an answer "always" counts as "once", nothing is remembered and
    // every call asks again
    x.approver.set_decision(Decision::AllowAlways);
    x.approver.clear();
    for _ in 0..3 {
        let (text, is_err) = x.call("exec", args.clone()).await;
        assert!(!is_err, "{text}");
    }
    assert_eq!(x.approver.count(), 3, "exec asks every time");
    assert_eq!(
        x.decisions.get("test-agent", "sample-item", "exec"),
        None,
        "an exec decision must not be stored"
    );
    x.call(
        "exec",
        json!({"shell": "bash", "command": r#"true "{{vw:nouri:token}}""#}),
    )
    .await;
    assert_eq!(x.approver.count(), 4, "another record must be asked");
    let rq = &x.approver.requests()[0];
    assert!(
        rq.action == ACTION_EXEC && rq.item == "sample-item" && rq.host.is_empty(),
        "{rq:?}"
    );
    // the card shows the command as typed: the placeholder, not the value
    assert!(
        rq.details
            .command_preview
            .contains("{{vw:sample-item:token}}")
            && !rq
                .details
                .command_preview
                .contains(engine::testkit::T_TOKEN),
        "{rq:?}"
    );
    // no placeholders, no questions
    x.approver.clear();
    x.approver.set_decision(Decision::Deny);
    let (text, is_err) = x
        .call("exec", json!({"shell": "bash", "command": "echo plain"}))
        .await;
    assert!(!is_err && x.approver.count() == 0, "no secrets: {text}");
    // the "ask" setting switched off
    let y = TEnv::with(&TOpt {
        settings: Some(Settings {
            ask_on_first_use: false,
            bind_host: true,
            allow_all: false,
        }),
        no_uri: false,
        ..TOpt::default()
    });
    y.approver.set_decision(Decision::Deny);
    let (text, is_err) = y.call("exec", args).await;
    assert!(!is_err && y.approver.count() == 0, "ask off: {text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn concurrent_calls_each_ask_for_exec() {
    let x = Arc::new(TEnv::new());
    if !have_bash(&x) {
        return;
    }
    // exec has no "always": parallel calls each ask, and each answer "always" counts as "once"
    x.approver.set_decision(Decision::AllowAlways);
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let x = Arc::clone(&x);
        set.spawn(async move {
            x.call(
                "exec",
                json!({"shell": "bash", "command": r#"true "{{vw:sample-item:token}}""#}),
            )
            .await;
        });
    }
    while set.join_next().await.is_some() {}
    assert_eq!(x.approver.count(), 8, "every exec call asks");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn approval_timeout_is_a_refusal() {
    let x = TEnv::new();
    if !have_bash(&x) {
        return;
    }
    x.approver.set_block(true);
    x.engine.set_approval_timeout(Duration::from_millis(300));
    let t0 = Instant::now();
    let (text, is_err) = x
        .call(
            "exec",
            json!({"shell": "bash", "command": r#"true "{{vw:sample-item:token}}""#}),
        )
        .await;
    assert!(
        is_err
            && t0.elapsed() < Duration::from_secs(3)
            && text.contains("user confirmation is unavailable"),
        "approval timeout: {is_err} {text} {:?}",
        t0.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_answer_from_the_user_is_told_to_the_agent() {
    let x = TEnv::new();
    if !have_bash(&x) {
        return;
    }
    x.approver.set_fail(true);
    x.approver.set_no_answer(true);
    let (text, is_err) = x
        .call(
            "exec",
            json!({"shell": "bash", "command": r#"true "{{vw:sample-item:token}}""#}),
        )
        .await;
    assert!(
        is_err
            && text.contains("the user did not answer the request")
            && text.contains("5 minutes"),
        "{text}"
    );
    assert!(
        !text.contains("unavailable"),
        "not the 'unavailable' text: {text}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancelled_call_kills_the_child() {
    let x = TEnv::new();
    if !have_bash(&x) {
        return;
    }
    let tok = tokio_util::sync::CancellationToken::new();
    let t0 = Instant::now();
    let c = tok.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(700)).await;
        c.cancel();
    });
    let (text, is_err) = x
        .engine
        .call_tool_cancel(
            "exec",
            json!({"shell": "bash", "command": "sleep 30"})
                .to_string()
                .as_bytes(),
            &tok,
        )
        .await;
    assert!(
        is_err && text.contains("call canceled") && t0.elapsed() < Duration::from_secs(10),
        "{text} {:?}",
        t0.elapsed()
    );
}

// ---- Windows: process command lines and process trees ----

#[cfg(windows)]
fn snapshot(dir: &Path, name: &str) -> String {
    let script = dir.join(format!("{name}.ps1"));
    std::fs::write(
        &script,
        "param($out)\nGet-CimInstance Win32_Process | ForEach-Object { '{0}|{1}|{2}' -f $_.ProcessId, $_.Name, $_.CommandLine } | Set-Content -Encoding UTF8 $out\n",
    )
    .unwrap();
    let out = dir.join(format!("{name}.txt"));
    let r = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg(&out)
        .output()
        .expect("snapshot");
    assert!(
        r.status.success(),
        "snapshot failed: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    String::from_utf8_lossy(&std::fs::read(&out).unwrap()).into_owned()
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn value_is_not_in_process_command_lines() {
    let x = Arc::new(TEnv::new());
    let dir = tmp_dir();
    let cmds = [
        (
            "bash",
            r#"sleep 9; true "{{vw:sample-item:token}}" "{{vw:sample-item:special}}""#,
        ),
        (
            "powershell",
            r#"$x = "{{vw:sample-item:token}}"; $y = "{{vw:sample-item:special}}"; Start-Sleep 9"#,
        ),
        (
            "cmd",
            "ping -n 10 127.0.0.1 >nul & echo {{vw:sample-item:token}}>nul & echo {{vw:sample-item:special}}>nul",
        ),
    ];
    for sh in shells(&x) {
        let cmd = cmds.iter().find(|(s, _)| *s == sh).unwrap().1;
        let xc = Arc::clone(&x);
        let h = tokio::spawn(async move {
            xc.call(
                "exec",
                json!({"shell": sh, "command": cmd, "timeout_ms": 40000}),
            )
            .await
        });
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let snap = snapshot(dir.path(), &format!("snap-{sh}"));
        // control: the running command must be visible, or the check proves nothing
        assert!(
            ["BW_", "sleep", "ping", "EncodedCommand"]
                .iter()
                .any(|m| snap.contains(m)),
            "{sh}: the snapshot does not show the command process, the check is meaningless"
        );
        for v in [T_TOKEN, T_SPECIAL, "SPIKE-tok", "AbC987"] {
            assert!(
                !snap.contains(v),
                "{sh}: value {v:?} in the command lines of processes"
            );
        }
        for line in snap.lines() {
            if let Some(i) = line.find("-EncodedCommand ") {
                let b64 = line[i + "-EncodedCommand ".len()..]
                    .split_whitespace()
                    .next()
                    .unwrap_or("");
                if let Some(dec) = decode_utf16_b64(b64) {
                    assert!(
                        !dec.contains("SPIKE-tok") && !dec.contains(T_SPECIAL),
                        "value in the decoded PowerShell command"
                    );
                    if sh == "powershell" {
                        assert!(
                            dec.contains("${env:BW_"),
                            "PowerShell command without a variable reference: {dec}"
                        );
                    }
                }
            }
        }
        h.await.unwrap();
    }
}

#[cfg(windows)]
fn decode_utf16_b64(s: &str) -> Option<String> {
    // tiny decoder: standard base64 to bytes, bytes to UTF-16LE
    let mut bits = 0u32;
    let mut n = 0;
    let mut bytes = Vec::new();
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        bits = (bits << 6) | u32::from(v);
        n += 6;
        if n >= 8 {
            n -= 8;
            bytes.push(u8::try_from((bits >> n) & 0xff).ok()?);
        }
    }
    let u: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect();
    String::from_utf16(&u).ok()
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn timeout_kills_the_process_tree() {
    let x = TEnv::new();
    let dir = tmp_dir();
    let cmds = [
        ("bash", "sleep 4331 & sleep 4332 & (sleep 4333 &) ; wait"),
        (
            "powershell",
            "Start-Process ping -ArgumentList '-n','4334','127.0.0.1' -NoNewWindow; ping -n 4335 127.0.0.1 > $null",
        ),
        (
            "cmd",
            "start /b ping -n 4336 127.0.0.1 >nul & ping -n 4337 127.0.0.1 >nul",
        ),
    ];
    for sh in shells(&x) {
        let cmd = cmds.iter().find(|(s, _)| *s == sh).unwrap().1;
        let t0 = Instant::now();
        let (text, is_err) = x
            .call(
                "exec",
                json!({"shell": sh, "command": cmd, "timeout_ms": 3000}),
            )
            .await;
        let el = t0.elapsed();
        assert!(
            !is_err && text.contains(r#""timed_out": true"#),
            "{sh}: {is_err} {text}"
        );
        assert!(
            el < Duration::from_secs(6),
            "{sh}: answer after {el:?} with a 3 s timeout"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
        let snap = snapshot(dir.path(), &format!("after-{sh}"));
        // only the marker commands count (`sleep N` / `ping -n N`): any other process may carry the same
        // number in its command line (a port, an id), which is not a leftover of this test
        for mark in 4331..=4337 {
            let left: Vec<&str> = snap
                .lines()
                .filter(|l| {
                    let mut f = l.splitn(3, '|');
                    let (_pid, name, cmd) =
                        (f.next(), f.next().unwrap_or(""), f.next().unwrap_or(""));
                    let name = name.to_ascii_lowercase();
                    (name == "ping.exe" || name == "sleep.exe") && cmd.contains(&format!(" {mark}"))
                })
                .collect();
            assert!(
                left.is_empty(),
                "{sh}: a process with {mark} survived the timeout: {left:?}"
            );
        }
    }
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn snapshot_control() {
    let x = Arc::new(TEnv::new());
    if !have_bash(&x) {
        return;
    }
    let dir = tmp_dir();
    // The shell writes a marker file before it starts `sleep`: readiness is read from the process itself,
    // not guessed from a pause. The exec timeout is the hard upper bound of the whole check.
    const EXEC_TIMEOUT: Duration = Duration::from_secs(40);
    const WATCH_LIMIT: Duration = Duration::from_secs(30);
    let marker = dir.path().join("started.txt");
    let command = format!("echo up > '{}'; sleep 4339", fwd(&marker));
    let xc = Arc::clone(&x);
    let t0 = Instant::now();
    let h = tokio::spawn(async move {
        xc.call(
            "exec",
            json!({"shell": "bash", "command": command, "timeout_ms": u64::try_from(EXEC_TIMEOUT.as_millis()).unwrap()}),
        )
        .await
    });
    while !marker.exists() {
        assert!(
            t0.elapsed() < Duration::from_secs(20),
            "the shell did not start within 20 s (the machine is overloaded or bash is broken): no marker {}",
            marker.display()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // the marker is there; `sleep` follows at once, but a snapshot takes seconds under load: retry until the limit
    let mut seen = false;
    let mut tries = 0;
    while t0.elapsed() < WATCH_LIMIT {
        tries += 1;
        if snapshot(dir.path(), &format!("control{tries}")).contains(" 4339") {
            seen = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(
        seen,
        "a running process is not visible after {tries} snapshots in {:?} (exec timeout {EXEC_TIMEOUT:?}): snapshot checks would be falsely green",
        t0.elapsed()
    );
    h.await.unwrap();
    // the tree is killed with the call: look a few times in case the OS table lags
    let mut gone = false;
    for i in 0..5 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        if !snapshot(dir.path(), &format!("after{i}")).contains(" 4339") {
            gone = true;
            break;
        }
    }
    assert!(gone, "the process survived the timeout");
}
