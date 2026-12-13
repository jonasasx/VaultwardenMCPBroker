//! Connecting agents through their CLIs (fake ones that record the calls) and wrapping other servers.

mod common;

use common::Fx;
use installer::agents::{self, AgentError, AgentId, Link, Outcome};
use installer::wrap;
use serde_json::json;

fn expected_add(exe: &std::path::Path) -> String {
    format!(
        "mcp add --scope user vaultwarden-mcp-broker -- {} mcp",
        exe.display()
    )
}

#[test]
fn connect_is_idempotent_and_disconnect_removes_only_the_brokers_entry() {
    let fx = Fx::new(&["claude"]);
    let exe = fx.exe();
    fx.write_claude_json(&json!({"mcpServers": {"playwright": {"type":"stdio","command":"npx","args":["@playwright/mcp@latest"],"env":{}}}}));

    let st = agents::status(&fx.cfg, AgentId::ClaudeCode, &exe);
    assert!(st.cli.is_some());
    assert_eq!(st.link, Ok(Link::NotConnected));

    let d = agents::connect(&fx.cfg, AgentId::ClaudeCode, &exe, false).unwrap();
    assert_eq!(d.outcome, Outcome::Changed);
    assert_eq!(fx.mcp_calls(), vec![expected_add(&exe)]);
    let j = fx.claude_json();
    assert_eq!(
        j["mcpServers"]["vaultwarden-mcp-broker"]["command"],
        exe.to_string_lossy().as_ref()
    );
    assert_eq!(
        j["mcpServers"]["vaultwarden-mcp-broker"]["args"],
        json!(["mcp"])
    );
    assert_eq!(
        agents::status(&fx.cfg, AgentId::ClaudeCode, &exe).link,
        Ok(Link::Connected)
    );

    // again: no CLI call, no change
    let d = agents::connect(&fx.cfg, AgentId::ClaudeCode, &exe, false).unwrap();
    assert_eq!(d.outcome, Outcome::Already);
    assert_eq!(
        fx.mcp_calls().len(),
        1,
        "a second connect must not call the CLI"
    );

    // disconnect removes the broker and leaves the other server alone
    let d = agents::disconnect(&fx.cfg, AgentId::ClaudeCode, false).unwrap();
    assert_eq!(d.outcome, Outcome::Changed);
    let j = fx.claude_json();
    assert!(j["mcpServers"].get("vaultwarden-mcp-broker").is_none());
    assert_eq!(j["mcpServers"]["playwright"]["command"], "npx");
    assert!(
        fx.mcp_calls()
            .last()
            .unwrap()
            .starts_with("mcp remove vaultwarden-mcp-broker")
    );
    let n = fx.mcp_calls().len();
    let d = agents::disconnect(&fx.cfg, AgentId::ClaudeCode, false).unwrap();
    assert_eq!(d.outcome, Outcome::Already);
    assert_eq!(fx.mcp_calls().len(), n);
}

#[test]
fn a_stale_entry_is_replaced() {
    let fx = Fx::new(&["claude"]);
    let old = std::path::PathBuf::from(r"C:\old\place\vaultwarden-mcp-broker.exe");
    agents::connect(&fx.cfg, AgentId::ClaudeCode, &old, false).unwrap();
    let exe = fx.exe();
    assert_eq!(
        agents::status(&fx.cfg, AgentId::ClaudeCode, &exe).link,
        Ok(Link::Stale)
    );
    let d = agents::connect(&fx.cfg, AgentId::ClaudeCode, &exe, false).unwrap();
    assert_eq!(d.outcome, Outcome::Repaired);
    let calls = fx.mcp_calls();
    assert!(
        calls[1].starts_with("mcp remove vaultwarden-mcp-broker"),
        "{calls:?}"
    );
    assert_eq!(calls[2], expected_add(&exe));
    assert_eq!(
        agents::status(&fx.cfg, AgentId::ClaudeCode, &exe).link,
        Ok(Link::Connected)
    );
}

#[test]
fn a_foreign_entry_with_the_name_is_not_touched() {
    let fx = Fx::new(&["claude"]);
    fx.write_claude_json(&json!({"mcpServers": {"vaultwarden-mcp-broker": {"type":"stdio","command":"npx","args":["other"],"env":{}}}}));
    let exe = fx.exe();
    assert_eq!(
        agents::connect(&fx.cfg, AgentId::ClaudeCode, &exe, false).unwrap_err(),
        AgentError::NameTaken
    );
    assert_eq!(
        agents::disconnect(&fx.cfg, AgentId::ClaudeCode, false).unwrap_err(),
        AgentError::NameTaken
    );
    assert!(fx.mcp_calls().is_empty(), "no CLI call for a foreign entry");
    assert_eq!(
        fx.claude_json()["mcpServers"]["vaultwarden-mcp-broker"]["command"],
        "npx"
    );
}

#[test]
fn a_missing_agent_is_a_status_not_a_failure() {
    let fx = Fx::new(&["claude"]);
    let exe = fx.exe();
    assert_eq!(
        agents::connect(&fx.cfg, AgentId::Codex, &exe, false).unwrap_err(),
        AgentError::NotInstalled
    );
    assert_eq!(
        agents::connect(&fx.cfg, AgentId::QwenCode, &exe, true).unwrap_err(),
        AgentError::NotInstalled
    );
    let st = agents::status(&fx.cfg, AgentId::Codex, &exe);
    assert!(st.cli.is_none());
    assert!(fx.calls().is_empty());
}

#[test]
fn a_failing_cli_gives_a_clean_error_and_changes_nothing() {
    let fx = Fx::new(&["claude"]);
    fx.flag("FAIL");
    let exe = fx.exe();
    let err = agents::connect(&fx.cfg, AgentId::ClaudeCode, &exe, false).unwrap_err();
    let AgentError::CliFailed(text) = &err else {
        panic!("{err:?}")
    };
    assert!(text.contains("boom"), "{text}");
    assert!(!text.contains('\u{1b}'), "escape sequences are cut: {text}");
    assert!(!text.contains('\n'));
    let shown = err.to_string();
    assert!(
        shown.starts_with("Команда агента завершилась с ошибкой"),
        "{shown}"
    );
    assert!(!fx.cfg.home.join(".claude.json").exists());

    // a CLI that reports success without registering anything is caught by the read-back
    fx.unflag("FAIL");
}

#[test]
fn dry_run_shows_the_commands_and_changes_nothing() {
    let fx = Fx::new(&["claude", "codex"]);
    let exe = fx.exe();
    let d = agents::connect(&fx.cfg, AgentId::ClaudeCode, &exe, true).unwrap();
    assert_eq!(d.outcome, Outcome::Changed);
    assert_eq!(d.commands, vec![format!("claude {}", expected_add(&exe))]);
    let d = agents::connect(&fx.cfg, AgentId::Codex, &exe, true).unwrap();
    assert_eq!(
        d.commands,
        vec![format!(
            "codex mcp add vaultwarden-mcp-broker -- {} mcp",
            exe.display()
        )]
    );
    assert!(fx.calls().is_empty(), "a dry run starts no CLI");
    assert!(!fx.cfg.home.join(".claude.json").exists());
}

#[test]
fn codex_and_qwen_are_connected_through_their_cli() {
    let fx = Fx::new(&["codex", "qwen"]);
    let exe = fx.exe();
    agents::connect(&fx.cfg, AgentId::Codex, &exe, false).unwrap();
    let t = fx.codex_toml();
    let e = &t["mcp_servers"]["vaultwarden-mcp-broker"];
    assert_eq!(e["command"].as_str().unwrap(), exe.to_string_lossy());
    assert_eq!(e["args"].as_array().unwrap().len(), 1);
    assert_eq!(
        agents::connect(&fx.cfg, AgentId::Codex, &exe, false)
            .unwrap()
            .outcome,
        Outcome::Already
    );

    agents::connect(&fx.cfg, AgentId::QwenCode, &exe, false).unwrap();
    assert_eq!(
        agents::status(&fx.cfg, AgentId::QwenCode, &exe).link,
        Ok(Link::Connected)
    );
    let calls = fx.mcp_calls();
    assert_eq!(
        calls[0],
        format!("mcp add vaultwarden-mcp-broker -- {} mcp", exe.display())
    );
    assert_eq!(
        calls[1],
        format!(
            "mcp add --scope user vaultwarden-mcp-broker {} mcp",
            exe.display()
        )
    );

    agents::disconnect(&fx.cfg, AgentId::Codex, false).unwrap();
    assert!(
        fx.codex_toml()["mcp_servers"]
            .as_table()
            .unwrap()
            .is_empty()
    );
    agents::disconnect(&fx.cfg, AgentId::QwenCode, false).unwrap();
    assert_eq!(
        agents::status(&fx.cfg, AgentId::QwenCode, &exe).link,
        Ok(Link::NotConnected)
    );
}

#[test]
fn the_cli_version_is_read() {
    let fx = Fx::new(&["claude", "codex", "qwen"]);
    for (id, v) in [
        (AgentId::ClaudeCode, "2.1.99"),
        (AgentId::Codex, "0.200.0"),
        (AgentId::QwenCode, "0.5.1"),
    ] {
        let cli = agents::find_cli(&fx.cfg, id).unwrap();
        assert_eq!(agents::cli_version(&fx.cfg, &cli).as_deref(), Some(v));
    }
}

// ---------- wrapping ----------

fn playwright() -> serde_json::Value {
    json!({"mcpServers": {
        "playwright": {"type":"stdio","command":"npx","args":["@playwright/mcp@latest","--token","hunter2"],"env":{"PW_HOME":"C:\\pw"}},
        "remote": {"type":"http","url":"https://example.org/mcp"}
    }})
}

#[test]
fn wrap_and_unwrap_restore_the_original_entry() {
    let fx = Fx::new(&["claude"]);
    fx.write_claude_json(&playwright());
    let exe = fx.exe();

    let list = wrap::candidates(&fx.cfg);
    assert_eq!(list.len(), 1, "only local servers: {list:?}");
    let c = &list[0];
    assert_eq!(c.id, "claude-code:playwright");
    assert_eq!(c.label, "Браузер агента");
    assert!(!c.wrapped && c.unsupported.is_none());
    assert!(
        !c.preview.contains("hunter2"),
        "secret-looking arguments are hidden: {}",
        c.preview
    );

    // dry run: the plan, no change
    let d = wrap::wrap(&fx.cfg, &c.id, &exe, true).unwrap();
    assert_eq!(d.commands.len(), 2);
    assert!(fx.calls().is_empty());
    assert!(
        !d.commands.join(" ").contains("C:\\pw"),
        "values of env are not shown"
    );

    let d = wrap::wrap(&fx.cfg, &c.id, &exe, false).unwrap();
    assert_eq!(d.outcome, Outcome::Changed);
    let j = fx.claude_json();
    let e = &j["mcpServers"]["playwright"];
    assert_eq!(e["command"], exe.to_string_lossy().as_ref());
    assert_eq!(
        e["args"],
        json!([
            "wrap",
            "--name",
            "playwright",
            "--",
            "npx",
            "@playwright/mcp@latest",
            "--token",
            "hunter2"
        ])
    );
    assert_eq!(e["env"]["PW_HOME"], "C:\\pw");
    assert!(
        j["mcpServers"].get("remote").is_some(),
        "the other entry stays"
    );
    // the backup is a private file in the data directory
    assert!(fx.cfg.data.dir.join("wrap-backups.json").exists());
    assert!(wrap::candidates(&fx.cfg)[0].wrapped);
    assert_eq!(wrap::wrapped_ids(&fx.cfg), vec!["claude-code:playwright"]);

    // wrapping again changes nothing
    let n = fx.calls().len();
    assert_eq!(
        wrap::wrap(&fx.cfg, &c.id, &exe, false).unwrap().outcome,
        Outcome::Already
    );
    assert_eq!(fx.calls().len(), n);

    // unwrap: byte-for-byte the same entry as before
    let d = wrap::unwrap(&fx.cfg, &c.id, &exe, false).unwrap();
    assert_eq!(d.outcome, Outcome::Changed);
    let j = fx.claude_json();
    let e = &j["mcpServers"]["playwright"];
    assert_eq!(e["command"], "npx");
    assert_eq!(
        e["args"],
        json!(["@playwright/mcp@latest", "--token", "hunter2"])
    );
    assert_eq!(e["env"]["PW_HOME"], "C:\\pw");
    assert!(!fx.cfg.data.dir.join("wrap-backups.json").exists());
    assert_eq!(
        wrap::unwrap(&fx.cfg, &c.id, &exe, false).unwrap().outcome,
        Outcome::Already
    );
    assert_eq!(
        wrap::unwrap(&fx.cfg, "claude-code:nothing", &exe, false).unwrap_err(),
        AgentError::NotFound
    );
}

#[test]
fn a_failed_wrap_rolls_the_original_back() {
    let fx = Fx::new(&["claude"]);
    fx.write_claude_json(&playwright());
    fx.flag("FAIL_ADD_WRAP");
    let exe = fx.exe();
    let err = wrap::wrap(&fx.cfg, "claude-code:playwright", &exe, false).unwrap_err();
    let AgentError::CliFailed(t) = &err else {
        panic!("{err:?}")
    };
    assert!(t.contains("Исходная запись восстановлена"), "{t}");
    let j = fx.claude_json();
    let e = &j["mcpServers"]["playwright"];
    assert_eq!(e["command"], "npx");
    assert_eq!(
        e["args"],
        json!(["@playwright/mcp@latest", "--token", "hunter2"])
    );
    assert_eq!(e["env"]["PW_HOME"], "C:\\pw");
    assert!(
        !fx.cfg.data.dir.join("wrap-backups.json").exists(),
        "nothing is wrapped: no backup remains"
    );
    // the calls: remove, failed add of the wrapped server, remove, add of the original
    let calls = fx.mcp_calls();
    assert_eq!(calls.len(), 4, "{calls:?}");
    assert!(
        calls[3].contains("-- npx @playwright/mcp@latest --token hunter2"),
        "{calls:?}"
    );
}

#[test]
fn unwrap_works_without_the_backup_and_wrap_checks_its_input() {
    let fx = Fx::new(&["claude", "codex", "qwen"]);
    fx.write_claude_json(&playwright());
    let exe = fx.exe();
    wrap::wrap(&fx.cfg, "claude-code:playwright", &exe, false).unwrap();
    std::fs::remove_file(fx.cfg.data.dir.join("wrap-backups.json")).unwrap();
    wrap::unwrap(&fx.cfg, "claude-code:playwright", &exe, false).unwrap();
    assert_eq!(
        fx.claude_json()["mcpServers"]["playwright"]["command"],
        "npx"
    );

    for bad in [
        "nocolon",
        "claude-code:",
        "claude-code:a b",
        "nobody:x",
        "claude-code:a;b",
    ] {
        assert!(
            matches!(
                wrap::wrap(&fx.cfg, bad, &exe, false),
                Err(AgentError::Invalid(_))
            ),
            "{bad}"
        );
    }
    assert!(matches!(
        wrap::wrap(&fx.cfg, "claude-code:missing", &exe, false),
        Err(AgentError::NotFound)
    ));
    assert!(matches!(
        wrap::wrap(&fx.cfg, "claude-code:remote", &exe, false),
        Err(AgentError::NotFound | AgentError::Unsupported(_))
    ));
    assert!(matches!(
        wrap::wrap(&fx.cfg, "qwen-code:x", &exe, false),
        Err(AgentError::Unsupported(_))
    ));
    assert!(matches!(
        wrap::wrap(&fx.cfg, "claude-code:vaultwarden-mcp-broker", &exe, false),
        Err(AgentError::Invalid(_))
    ));
}

#[test]
fn codex_servers_are_wrapped_too() {
    let fx = Fx::new(&["codex"]);
    let exe = fx.exe();
    // register a server through the CLI the way a user would
    let cli = agents::find_cli(&fx.cfg, AgentId::Codex).unwrap();
    agents::run_cli(
        &fx.cfg,
        &cli,
        &agents::add_args(
            AgentId::Codex,
            "pw",
            "npx",
            &["@playwright/mcp@latest".into()],
            &std::collections::BTreeMap::from([("K".to_string(), "V".to_string())]),
        ),
    )
    .unwrap();
    assert_eq!(wrap::candidates(&fx.cfg).len(), 1);
    wrap::wrap(&fx.cfg, "codex:pw", &exe, false).unwrap();
    let t = fx.codex_toml();
    assert_eq!(
        t["mcp_servers"]["pw"]["args"].as_array().unwrap()[0].as_str(),
        Some("wrap")
    );
    assert_eq!(t["mcp_servers"]["pw"]["env"]["K"].as_str(), Some("V"));
    wrap::unwrap(&fx.cfg, "codex:pw", &exe, false).unwrap();
    assert_eq!(
        fx.codex_toml()["mcp_servers"]["pw"]["command"].as_str(),
        Some("npx")
    );
}
