//! Agent Hub: its state is read from a fake state directory (a temporary folder with a fake registry cache); the
//! real hub and the home directory of the user are never touched, and nothing is written to the hub's folder.

mod common;

use std::path::{Path, PathBuf};

use common::Fx;
use daemon::integrations::Integrations;
use installer::hub::{self, Cache, HubLink, Stale, View};
use installer::{Manager, lifecycle};
use serde_json::{Value, json};

fn hub_dir(fx: &Fx) -> PathBuf {
    fx.cfg.hub_dir.clone().expect("the sandbox has a hub dir")
}

/// A snapshot as the hub's agent writes it (`<state dir>/mcp-registry.json`), with one server of the broker.
fn snapshot(enabled_registry: bool, servers: Vec<Value>) -> Value {
    json!({
        "protocol": "1.13",
        "revision": 7,
        "generatedAt": 1_760_000_000_000_u64,
        "registryEnabled": enabled_registry,
        "servers": servers
    })
}

fn server(name: &str, command: &str, args: &[&str], mode: &str, enabled: bool) -> Value {
    json!({
        "id": "6f1c2d5e-3b0a-4c7e-9d11-0a1b2c3d4e5f",
        "name": name,
        "enabled": enabled,
        "transport": "stdio",
        "mode": mode,
        "command": command,
        "args": args,
        "secrets": [],
        "machineScope": {"allMachines": false, "machineIds": ["m-1"]},
        "projectIds": [],
        "revision": 1
    })
}

fn write_cache(fx: &Fx, v: &Value) {
    let d = hub_dir(fx);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join(hub::CACHE_FILE), serde_json::to_vec(v).unwrap()).unwrap();
}

fn broker(fx: &Fx, args: &[&str], mode: &str, enabled: bool) -> Value {
    server(
        "vaultwarden-mcp-broker",
        &fx.exe().to_string_lossy(),
        args,
        mode,
        enabled,
    )
}

fn tree(root: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let md = e.metadata().unwrap();
            if md.is_dir() {
                stack.push(p.clone());
            }
            out.push((p, md.len()));
        }
    }
    out.sort();
    out
}

#[test]
fn the_state_follows_the_registry_cache() {
    let fx = Fx::new(&[]);
    let exe = fx.exe();

    // no state directory: the hub is not here
    let s = hub::status(&fx.cfg, &exe);
    assert_eq!(s.view(), View::NotFound);
    assert!(!s.installed && !s.wants_entry());
    assert!(s.reason().unwrap().contains("not found"));

    // the directory, no cache yet (the agent has not received a registry): a manual step
    std::fs::create_dir_all(hub_dir(&fx)).unwrap();
    let s = hub::status(&fx.cfg, &exe);
    assert_eq!(
        (s.view(), s.cache.clone(), s.link),
        (View::Manual, Cache::Missing, HubLink::NotListed)
    );
    assert!(s.wants_entry());
    assert!(s.reason().unwrap().contains("has not been received yet"));

    // a machine that does not use the registry yet: no servers, and the reason says what runs the sessions
    write_cache(&fx, &snapshot(false, vec![]));
    let s = hub::status(&fx.cfg, &exe);
    assert_eq!(
        s.cache,
        Cache::Read {
            registry_enabled: false
        }
    );
    assert!(s.reason().unwrap().contains("are not turned on yet"));

    // listed correctly: connected, nothing left to say
    write_cache(
        &fx,
        &snapshot(true, vec![broker(&fx, &["mcp"], "per-session", true)]),
    );
    let s = hub::status(&fx.cfg, &exe);
    assert_eq!((s.view(), s.link), (View::Connected, HubLink::Connected));
    assert_eq!(s.reason(), None);
    assert!(!s.wants_entry());

    // another program path, other arguments, a shared process: stale
    let other = server(
        "vaultwarden-mcp-broker",
        r"C:\old\place\vaultwarden-mcp-broker.exe",
        &["mcp"],
        "per-session",
        true,
    );
    write_cache(&fx, &snapshot(true, vec![other]));
    assert_eq!(
        hub::status(&fx.cfg, &exe).link,
        HubLink::Stale(Stale::Command)
    );
    write_cache(
        &fx,
        &snapshot(
            true,
            vec![broker(&fx, &["mcp", "--ask=false"], "per-session", true)],
        ),
    );
    assert_eq!(
        hub::status(&fx.cfg, &exe).link,
        HubLink::Stale(Stale::Command)
    );
    write_cache(
        &fx,
        &snapshot(true, vec![broker(&fx, &["mcp"], "machine-shared", true)]),
    );
    let s = hub::status(&fx.cfg, &exe);
    assert_eq!(s.link, HubLink::Stale(Stale::Mode));
    assert!(
        s.reason()
            .unwrap()
            .contains("separately for each agent session")
    );

    // switched off
    write_cache(
        &fx,
        &snapshot(true, vec![broker(&fx, &["mcp"], "per-session", false)]),
    );
    assert_eq!(hub::status(&fx.cfg, &exe).link, HubLink::Disabled);

    // the name used by another server: not touched, no entry offered
    let foreign = server(
        "vaultwarden-mcp-broker",
        "npx",
        &["other"],
        "per-session",
        true,
    );
    write_cache(&fx, &snapshot(true, vec![foreign]));
    let s = hub::status(&fx.cfg, &exe);
    assert_eq!(s.link, HubLink::Foreign);
    assert!(!s.wants_entry());

    // other servers of the registry do not matter
    write_cache(
        &fx,
        &snapshot(
            true,
            vec![server(
                "playwright",
                "npx",
                &["@playwright/mcp"],
                "per-session",
                true,
            )],
        ),
    );
    assert_eq!(hub::status(&fx.cfg, &exe).link, HubLink::NotListed);

    // a damaged cache is "unknown", not "empty"
    std::fs::write(hub_dir(&fx).join(hub::CACHE_FILE), b"{not json").unwrap();
    let s = hub::status(&fx.cfg, &exe);
    assert_eq!((s.cache, s.link), (Cache::Unreadable, HubLink::NotListed));
}

#[test]
fn nothing_is_written_and_no_agent_cli_is_called() {
    let fx = Fx::new(&["claude"]);
    write_cache(&fx, &snapshot(true, vec![]));
    let before = tree(&fx.root);
    let cache_before = std::fs::read(hub_dir(&fx).join(hub::CACHE_FILE)).unwrap();

    let _ = hub::status(&fx.cfg, &fx.exe());
    let lines = lifecycle::agents_status_lines(&fx.cfg);
    let hub_line = lines
        .iter()
        .find(|l| l.starts_with("Agent Hub"))
        .expect("a line for the hub");
    assert!(hub_line.contains("a manual step is needed"), "{hub_line}");

    assert_eq!(
        tree(&fx.root),
        before,
        "the status calls must not change any file"
    );
    assert_eq!(
        std::fs::read(hub_dir(&fx).join(hub::CACHE_FILE)).unwrap(),
        cache_before
    );
    assert!(fx.mcp_calls().is_empty(), "no CLI call");
}

#[test]
fn the_entry_is_for_this_installation() {
    let fx = Fx::new(&[]);
    let v: Value = serde_json::from_str(&hub::entry(&fx.exe())).unwrap();
    let s = &v["server"];
    assert_eq!(s["name"], "vaultwarden-mcp-broker");
    assert_eq!(s["transport"], "stdio");
    assert_eq!(s["mode"], "per-session");
    assert_eq!(s["args"], json!(["mcp"]));
    assert_eq!(s["command"], fx.exe().to_string_lossy().as_ref());
    assert_eq!(s["enabled"], true);
    assert!(
        s.get("machineScope").is_none(),
        "mcp_add then limits it to the calling machine"
    );
    // the entry written by the broker is the one the status check accepts
    write_cache(
        &fx,
        &snapshot(true, vec![broker(&fx, &["mcp"], "per-session", true)]),
    );
    assert_eq!(hub::status(&fx.cfg, &fx.exe()).link, HubLink::Connected);
}

fn client(list: &[daemon::integrations::ClientView], id: &str) -> daemon::integrations::ClientView {
    list.iter()
        .find(|c| c.id == id)
        .cloned()
        .unwrap_or_else(|| panic!("no {id}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_window_lists_the_hub_and_refuses_to_change_it() {
    let fx = Fx::new(&["claude"]);
    let m = Manager::new(fx.cfg.clone(), fx.exe());

    let list = m.clients().await;
    let ids: Vec<&str> = list.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["claude-code", "codex", "qwen-code", "agent-hub"]);
    let h = client(&list, "agent-hub");
    assert_eq!(
        (h.state.as_str(), h.installed, h.connected),
        ("not_installed", false, false)
    );
    assert!(h.manual.is_none());
    let e = m.connect("agent-hub").await.unwrap_err();
    assert_eq!(e.code, "not_installed");

    // found, not listed: a manual step with the entry
    std::fs::create_dir_all(hub_dir(&fx)).unwrap();
    let h = client(&m.clients().await, "agent-hub");
    assert_eq!(
        (h.state.as_str(), h.installed, h.connected),
        ("manual", true, false)
    );
    let man = h.manual.expect("the entry");
    let v: Value = serde_json::from_str(&man.text).unwrap();
    assert_eq!(v["server"]["command"], fx.exe().to_string_lossy().as_ref());
    let e = m.connect("agent-hub").await.unwrap_err();
    assert_eq!(e.code, "manual_required");
    let (r, _) = m.disconnect("agent-hub").await.unwrap();
    assert_eq!(r.result, "not_connected");

    // listed: connected, "connect" is a no-op, "disconnect" is the hub's business
    write_cache(
        &fx,
        &snapshot(true, vec![broker(&fx, &["mcp"], "per-session", true)]),
    );
    let h = client(&m.clients().await, "agent-hub");
    assert_eq!(
        (
            h.state.as_str(),
            h.connected,
            h.reason.is_none(),
            h.manual.is_none()
        ),
        ("connected", true, true, true)
    );
    let (r, c) = m.connect("agent-hub").await.unwrap();
    assert_eq!(
        (r.result.as_str(), c.connected),
        ("already_connected", true)
    );
    let e = m.disconnect("agent-hub").await.unwrap_err();
    assert_eq!(e.code, "manual_required");

    // the name taken by another server
    write_cache(
        &fx,
        &snapshot(
            true,
            vec![server(
                "vaultwarden-mcp-broker",
                "npx",
                &["x"],
                "per-session",
                true,
            )],
        ),
    );
    let h = client(&m.clients().await, "agent-hub");
    assert!(h.manual.is_none() && h.state == "manual");
    assert_eq!(
        m.disconnect("agent-hub").await.unwrap_err().code,
        "name_taken"
    );
    assert!(fx.mcp_calls().is_empty(), "no CLI call for any of it");
}
