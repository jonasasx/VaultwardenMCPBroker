//! The life of the key: unlock (with and without a second factor), retention, restart without the password,
//! expiry on an injected clock, server-side revocation, damaged stored data, idle lock, file rights.

mod common;

use std::time::Duration;

use common::{Env, Opts};
use serde_json::json;

fn session_file(e: &Env) -> std::path::PathBuf {
    e.data_dir().join("session.bin")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlock_without_second_factor() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let st = w.status().await;
    assert_eq!(st["state"], "locked");
    assert_eq!(st["lock_reason"], "not_unlocked");
    assert!(!session_file(&e).exists());

    let v = e.unlock(&w, 7).await;
    assert_eq!(v["result"], "unlocked");
    assert_eq!(v["status"]["state"], "unlocked");
    assert_eq!(v["status"]["retention_days"], 7);
    assert_eq!(v["status"]["memory_only"], false);
    let until = v["status"]["expires_at"].as_str().unwrap();
    assert!(until > daemon::clock::rfc3339(e.clock_now()).as_str());
    assert!(session_file(&e).exists());
    // the server and the account are remembered for the next start
    let (_, s, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(s["settings"]["server"], e.fake.srv.url);
    assert_eq!(s["settings"]["email"], e.acct.email);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unlock_with_second_factor_in_two_calls() {
    let e = Env::new(Opts::default()).await;
    {
        let mut st = e.fake.st();
        st.totp_code = Some("123456".into());
        st.provider_list = Some("[0,1]".into());
    }
    let w = e.web_login().await;
    let body = json!({"server": e.fake.srv.url, "email": e.acct.email, "password": common::PASSWORD, "retention_days": 3});
    let (st, v, _) = w.req("POST", "/api/unlock", Some(body)).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["result"], "twofactor_required");
    assert_eq!(v["providers"], json!(["authenticator", "email"]));
    assert_eq!(v["attempt"], 1);
    assert_eq!(v["retry"], false);
    assert_eq!(w.status().await["state"], "locked");

    // the e-mail code is requested through its own call
    let (st, v, _) = w.req("POST", "/api/unlock/email", Some(json!({}))).await;
    assert_eq!((st, v["result"].as_str()), (200, Some("sent")));
    assert_eq!(e.fake.st().email_sent, 1);

    // a wrong code: asked again, marked as a retry; the password is not sent again
    let (st, v, _) = w
        .req(
            "POST",
            "/api/unlock",
            Some(json!({"twofactor": {"provider": "authenticator", "code": "000000"}})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["result"], "twofactor_required");
    assert_eq!(v["retry"], true);
    assert_eq!(v["attempt"], 2);

    let (st, v, _) = w
        .req(
            "POST",
            "/api/unlock",
            Some(json!({"twofactor": {"provider": "authenticator", "code": "123456"}})),
        )
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["result"], "unlocked");
    assert_eq!(v["status"]["retention_days"], 3);
    assert_eq!(
        e.fake.calls("/identity/accounts/prelogin"),
        1,
        "one KDF for the whole exchange"
    );

    // a code without a started unlock is refused with the reason
    let (st, v, _) = w
        .req(
            "POST",
            "/api/unlock",
            Some(json!({"twofactor": {"provider": "authenticator", "code": "123456"}})),
        )
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (409, Some("no_pending_unlock"))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wrong_password_and_unreachable_server() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let (st, v, _) = w
        .req(
            "POST",
            "/api/unlock",
            Some(json!({"server": e.fake.srv.url, "email": e.acct.email, "password": "not-it", "retention_days": 7})),
        )
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (422, Some("invalid_credentials"))
    );
    assert_eq!(
        v["error"]["message"],
        "Wrong vault password or verification code"
    );
    assert!(!v.to_string().contains("not-it"));
    let (st, v, _) = w
        .req(
            "POST",
            "/api/unlock",
            Some(json!({"server": "http://127.0.0.1:9", "email": e.acct.email, "password": "x", "retention_days": 7})),
        )
        .await;
    assert_eq!(
        (st, v["error"]["code"].as_str()),
        (502, Some("server_unreachable"))
    );
    let (st, v, _) = w
        .req(
            "POST",
            "/api/unlock",
            Some(json!({"server": "http://evil.example", "email": e.acct.email, "password": "x", "retention_days": 7})),
        )
        .await;
    assert_eq!((st, v["error"]["field"].as_str()), (400, Some("server")));
    assert_eq!(w.status().await["state"], "locked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn memory_only_leaves_no_file() {
    let mut e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let v = e.unlock(&w, 0).await;
    assert_eq!(v["status"]["memory_only"], true);
    assert!(v["status"]["expires_at"].is_null());
    assert!(!session_file(&e).exists());
    // a restart forgets everything: the key lived in memory only
    e.restart().await;
    let w = e.web_login().await;
    assert_eq!(w.status().await["state"], "locked");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn restart_restores_without_password() {
    let mut e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let first = e.unlock(&w, 7).await;
    let expires = first["status"]["expires_at"].clone();
    let prelogin = e.fake.calls("/identity/accounts/prelogin");
    let tokens = e.fake.calls("/identity/connect/token");
    assert_eq!(prelogin, 1);

    for how in ["graceful", "crash"] {
        if how == "graceful" {
            e.stop().await;
        } else {
            e.crash().await;
        }
        assert!(session_file(&e).exists(), "{how}: the stored key survives");
        e.start().await;
        let w = e.web_login().await;
        let st = w.status().await;
        assert_eq!(st["state"], "unlocked", "{how}: {st}");
        assert_eq!(
            st["expires_at"], expires,
            "{how}: the period counts from the password entry, not the restart"
        );
        // no password, no KDF: only a token refresh and a sync
        assert_eq!(
            e.fake.calls("/identity/accounts/prelogin"),
            prelogin,
            "{how}"
        );
        assert!(e.fake.calls("/identity/connect/token") > tokens, "{how}");
        // and the value is really reachable
        let item = e.app().vault.find_item("test-item").await.unwrap();
        let s = e.app().vault.field(&item, "password").unwrap();
        assert_eq!(s.expose(), b"pw-VALUE-1");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn expiry_wipes_memory_and_disk() {
    let mut e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 1).await;
    assert!(session_file(&e).exists());
    e.clock.advance(Duration::from_secs(11 * 3600));
    e.app().vault.tick().await;
    assert_eq!(w.status().await["state"], "unlocked");
    e.clock.advance(Duration::from_secs(14 * 3600));
    e.app().vault.tick().await;
    // the window session itself lives 12 hours: the page signs in again
    assert_eq!(w.req("GET", "/api/status", None).await.0, 401);
    let w = e.web_login().await;
    let st = w.status().await;
    assert_eq!(st["state"], "locked");
    assert_eq!(st["lock_reason"], "expired");
    assert!(!session_file(&e).exists(), "the stored key is gone");
    assert!(!e.data_dir().join("session.entropy").exists());
    assert!(matches!(
        e.app().vault.find_item("test-item").await,
        Err(daemon::vault::VaultError::Locked)
    ));

    // expiry is also enforced at the next start, without a tick
    let w = e.web_login().await;
    e.unlock(&w, 1).await;
    e.stop().await;
    e.clock.advance(Duration::from_secs(25 * 3600));
    e.start().await;
    let w = e.web_login().await;
    let st = w.status().await;
    assert_eq!(
        (st["state"].as_str(), st["lock_reason"].as_str()),
        (Some("locked"), Some("expired"))
    );
    assert!(!session_file(&e).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn expiry_applies_even_without_the_timer() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 1).await;
    e.clock.advance(Duration::from_secs(25 * 3600));
    // no tick: the first use notices
    assert!(matches!(
        e.app().vault.find_item("test-item").await,
        Err(daemon::vault::VaultError::Locked)
    ));
    assert!(!session_file(&e).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn master_password_changed_on_the_server_wipes_the_stored_key() {
    let mut e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    e.stop().await;
    // the server forgets every token (what a change of the master password does)
    {
        let mut st = e.fake.st();
        st.refresh = "rotated".into();
        st.access = "rotated".into();
    }
    e.start().await;
    let w = e.web_login().await;
    let st = w.status().await;
    assert_eq!(
        (st["state"].as_str(), st["lock_reason"].as_str()),
        (Some("locked"), Some("auth_failed"))
    );
    assert!(!session_file(&e).exists());
    assert!(!e.data_dir().join("session.entropy").exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn revocation_while_running_locks() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    {
        let mut st = e.fake.st();
        st.refresh = "rotated".into();
        st.access = "rotated".into();
    }
    // a record that is not there makes the daemon re-sync, and the server refuses
    e.clock.advance(Duration::from_secs(60));
    let r = e.app().vault.find_item("no-such-record").await;
    assert!(r.is_err());
    let st = w.status().await;
    assert_eq!(
        (st["state"].as_str(), st["lock_reason"].as_str()),
        (Some("locked"), Some("auth_failed"))
    );
    assert!(!session_file(&e).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unreachable_server_keeps_the_stored_key_and_retries() {
    let mut e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    e.stop().await;
    e.fake.srv.close().await;
    e.start().await;
    let w = e.web_login().await;
    let st = w.status().await;
    assert_eq!(
        (st["state"].as_str(), st["lock_reason"].as_str()),
        (Some("locked"), Some("server_unreachable"))
    );
    assert_eq!(st["restore_pending"], true);
    assert!(
        session_file(&e).exists(),
        "a network failure must not destroy the key"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn damaged_or_foreign_stored_data_is_refused_and_wiped() {
    let mut e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    e.stop().await;
    let good = std::fs::read(session_file(&e)).unwrap();

    // 1. bytes flipped inside the protected blob
    let mut bad = good.clone();
    let n = bad.len() / 2;
    bad[n] ^= 0xff;
    std::fs::write(session_file(&e), &bad).unwrap();
    e.start().await;
    let w = e.web_login().await;
    assert_eq!(w.status().await["lock_reason"], "tampered");
    assert!(!session_file(&e).exists());
    e.stop().await;

    // 2. the header lifetime pushed forward
    let w = {
        e.start().await;
        e.web_login().await
    };
    e.unlock(&w, 1).await;
    e.stop().await;
    let mut bad = std::fs::read(session_file(&e)).unwrap();
    bad[12] = bad[12].wrapping_add(1);
    std::fs::write(session_file(&e), &bad).unwrap();
    e.start().await;
    let w = e.web_login().await;
    assert_eq!(w.status().await["lock_reason"], "tampered");
    assert!(!session_file(&e).exists());
    e.stop().await;

    // 3. a blob made with other entropy (the entropy file replaced)
    e.start().await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    e.stop().await;
    #[cfg(windows)]
    std::fs::write(e.data_dir().join("session.entropy"), [9u8; 32]).unwrap();
    // elsewhere the key is in the key store, not in a file: another key is put there
    #[cfg(unix)]
    {
        use daemon::keystore::OsKeyStore;
        use daemon::protector::{KeyStore, Purpose};
        OsKeyStore::new(Purpose::Session, e.data_dir().join("session.devkey"))
            .set(&[9u8; 32])
            .unwrap();
    }
    e.start().await;
    let w = e.web_login().await;
    assert_eq!(w.status().await["lock_reason"], "tampered");
    assert!(!session_file(&e).exists());
    e.stop().await;

    // 4. garbage and an empty file
    for junk in [&b"garbage"[..], &b""[..]] {
        std::fs::write(session_file(&e), junk).unwrap();
        e.start().await;
        let w = e.web_login().await;
        assert_eq!(w.status().await["lock_reason"], "tampered");
        assert!(!session_file(&e).exists());
        e.stop().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lock_now_and_shorten() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    // shorten
    let (st, v, _) = w
        .req("PUT", "/api/retention", Some(json!({"days": 1})))
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["status"]["retention_days"], 1);
    // never extend
    let (st, v, _) = w
        .req("PUT", "/api/retention", Some(json!({"days": 3})))
        .await;
    assert_eq!((st, v["error"]["field"].as_str()), (400, Some("days")));
    // a value that is not on the list
    let (st, _, _) = w
        .req("PUT", "/api/retention", Some(json!({"days": 5})))
        .await;
    assert_eq!(st, 400);
    // the shortened lifetime is what the file holds: it ends in a day
    e.clock.advance(Duration::from_secs(25 * 3600));
    e.app().vault.tick().await;
    let w = e.web_login().await;
    assert_eq!(w.status().await["lock_reason"], "expired");

    e.unlock(&w, 3).await;
    let (st, v, _) = w
        .req("PUT", "/api/retention", Some(json!({"days": 0})))
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["status"]["memory_only"], true);
    assert!(!session_file(&e).exists());

    e.unlock(&w, 7).await;
    assert!(session_file(&e).exists());
    let (st, v, _) = w.req("POST", "/api/lock", Some(json!({}))).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["status"]["lock_reason"], "manual");
    assert!(!session_file(&e).exists());
    let (st, v, _) = w
        .req("PUT", "/api/retention", Some(json!({"days": 1})))
        .await;
    assert_eq!((st, v["error"]["code"].as_str()), (409, Some("locked")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn administrator_ceiling_limits_retention() {
    let e = Env::new(Opts {
        policy_json: Some(r#"{"max_retention_days": 7}"#.into()),
        ..Opts::default()
    })
    .await;
    let w = e.web_login().await;
    let (_, s, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(s["policy"]["choices"], json!([0, 1, 3, 7]));
    let (st, v, _) = w
        .req(
            "POST",
            "/api/unlock",
            Some(json!({"server": e.fake.srv.url, "email": e.acct.email, "password": common::PASSWORD, "retention_days": 14})),
        )
        .await;
    assert_eq!(
        (st, v["error"]["field"].as_str()),
        (400, Some("retention_days"))
    );
    let (st, v, _) = w
        .req("PUT", "/api/settings", Some(json!({"retention_days": 30})))
        .await;
    assert_eq!(
        (st, v["error"]["field"].as_str()),
        (400, Some("retention_days"))
    );
    assert_eq!(e.unlock(&w, 7).await["status"]["retention_days"], 7);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn broken_policy_file_fails_closed() {
    let e = Env::new(Opts {
        policy_json: Some("{ not json".into()),
        ..Opts::default()
    })
    .await;
    let w = e.web_login().await;
    let (_, s, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(s["policy"]["invalid"], true);
    assert_eq!(s["policy"]["choices"], json!([0]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn idle_lock_is_off_by_default_and_works_when_on() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    let (_, s, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(s["settings"]["idle_lock_minutes"], 0);
    assert_eq!(s["settings"]["ask_on_first_use"], true);
    assert_eq!(s["settings"]["bind_host"], true);
    e.unlock(&w, 7).await;
    e.clock.advance(Duration::from_secs(3 * 3600));
    e.app().vault.tick().await;
    assert_eq!(w.status().await["state"], "unlocked", "off: no idle lock");

    let (st, _, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"idle_lock_minutes": 10})),
        )
        .await;
    assert_eq!(st, 200);
    e.app().vault.touch();
    e.clock.advance(Duration::from_secs(5 * 60));
    e.app().vault.tick().await;
    assert_eq!(w.status().await["state"], "unlocked");
    e.clock.advance(Duration::from_secs(6 * 60));
    e.app().vault.tick().await;
    let st = w.status().await;
    assert_eq!(
        (st["state"].as_str(), st["lock_reason"].as_str()),
        (Some("locked"), Some("idle"))
    );
    assert!(!session_file(&e).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn second_daemon_is_refused() {
    let e = Env::new(Opts::default()).await;
    let r = daemon::Daemon::start(e.config()).await;
    assert!(
        matches!(r, Err(daemon::StartError::AlreadyRunning)),
        "{:?}",
        r.err()
    );
}

/// The installer writes the approval mode while no daemon runs, and the daemon starts right after it. The data
/// directory must be free the moment the writer returns, also while other threads of the process spawn processes
/// (a child forked at that moment holds a copy of the lock's descriptor until its `exec`).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_daemon_starts_right_after_the_offline_writer_while_processes_are_spawned() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    let mut e = Env::new(Opts::default()).await;
    e.stop().await;
    let paths = daemon::Paths::new(e.data_dir());
    let policy = e.dir.join("policy.json");
    let done = Arc::new(AtomicBool::new(false));
    let spawners: Vec<_> = (0..3)
        .map(|_| {
            let done = Arc::clone(&done);
            std::thread::spawn(move || {
                while !done.load(Ordering::Relaxed) {
                    #[cfg(unix)]
                    let mut c = std::process::Command::new("true");
                    #[cfg(windows)]
                    let mut c = {
                        let mut c = std::process::Command::new("cmd");
                        c.args(["/C", "exit"]);
                        c
                    };
                    let _ = c.status();
                }
            })
        })
        .collect();
    for i in 0..150 {
        let mode = if i % 2 == 0 {
            daemon::settings::ApprovalMode::Ask
        } else {
            daemon::settings::ApprovalMode::AllowAll
        };
        let r = daemon::daemon::set_approval_mode_offline(
            &paths,
            &policy,
            &daemon::clock::SystemClock,
            mode,
            None,
        );
        assert!(r.is_ok(), "round {i}: {r:?}");
        e.start().await;
        e.stop().await;
    }
    done.store(true, Ordering::Relaxed);
    for t in spawners {
        t.join().unwrap();
    }
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stored_files_are_for_the_owner_only() {
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    let who = {
        let o = std::process::Command::new("whoami").output().unwrap();
        String::from_utf8_lossy(&o.stdout).trim().to_lowercase()
    };
    for f in ["session.bin", "session.entropy", "settings.json"] {
        let p = e.data_dir().join(f);
        assert!(p.exists(), "{f}");
        let o = std::process::Command::new("icacls")
            .arg(&p)
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&o.stdout).to_lowercase();
        let entries: Vec<&str> = out
            .lines()
            .filter(|l| l.contains(":(") || l.contains(":)"))
            .collect();
        assert_eq!(entries.len(), 1, "{f}: {out}");
        assert!(
            entries[0].contains(&who) || entries[0].contains("s-1-5-21"),
            "{f}: {out}"
        );
        assert!(!out.contains("(i)"), "{f}: no inherited rights: {out}");
        for bad in ["everyone", "users", "authenticated users"] {
            assert!(!out.contains(&format!("{bad}:")), "{f}: {out}");
        }
    }
}

/// The key is gone from the store (a restart of a daemon whose keys live in memory, a logout that emptied the
/// kernel keyring): the saved session cannot be opened, which is not a forgery. The vault stays locked, quietly,
/// and the file is removed.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lost_key_leaves_the_vault_locked_without_a_tamper_warning() {
    use daemon::keystore::OsKeyStore;
    use daemon::protector::{KeyStore, Purpose};
    let mut e = Env::new(Opts::default()).await;
    let w = e.web_login().await;
    e.unlock(&w, 7).await;
    e.stop().await;
    assert!(session_file(&e).exists());
    OsKeyStore::new(Purpose::Session, e.data_dir().join("session.devkey")).delete();
    e.start().await;
    let w = e.web_login().await;
    let st = w.status().await;
    assert_eq!(st["state"], "locked", "{st}");
    assert_ne!(st["lock_reason"], "tampered", "{st}");
    assert!(st["tamper_notice"].is_null(), "{st}");
    assert!(!session_file(&e).exists());
    e.stop().await;
}
