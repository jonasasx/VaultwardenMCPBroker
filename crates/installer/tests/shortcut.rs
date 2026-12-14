//! The shortcut of the "Start" menu: created, repeated, repaired, removed, shown in a dry run. The folder is a
//! sandbox folder (`Config::start_menu`); the real "Start" menu of the user is only compared with, to show that
//! it is not the one written.

#![cfg(windows)]

mod common;

use common::Fx;
use installer::lifecycle::{
    self, Report, ShortcutState, UninstallOpts, ensure_shortcut, shortcut_path, shortcut_spec,
    shortcut_state,
};
use installer::shortcut;

fn text(r: &Report) -> String {
    r.render()
}

#[test]
fn creates_a_shortcut_that_reads_back_through_ishelllink() {
    let fx = Fx::new(&[]);
    let lnk = shortcut_path(&fx.cfg);
    assert!(
        lnk.starts_with(&fx.root),
        "the sandbox menu, not the real one"
    );
    assert!(lnk.ends_with("Vaultwarden MCP Broker.lnk"));
    assert_eq!(shortcut_state(&fx.cfg), ShortcutState::Missing);

    let r = ensure_shortcut(&fx.cfg, false);
    assert!(r.ok(), "{}", text(&r));
    assert!(
        text(&r).contains("Start menu shortcut: created"),
        "{}",
        text(&r)
    );
    assert!(lnk.is_file());

    let got = shortcut::read(&lnk).expect("a readable shortcut");
    assert!(
        daemon::sys::same_path(&got.target, &fx.exe()),
        "{:?}",
        got.target
    );
    assert!(got.arguments.starts_with("open"), "{}", got.arguments);
    assert!(daemon::sys::same_path(
        &got.working_dir,
        &fx.cfg.install_dir
    ));
    assert!(daemon::sys::same_path(&got.icon, &fx.exe()));
    assert_eq!(got.description, "Vaultwarden MCP Broker management window");
    assert!(got.same_as(&shortcut_spec(&fx.cfg)));
    assert_eq!(shortcut_state(&fx.cfg), ShortcutState::Current);
    // no leftovers of the temporary file
    let names: Vec<_> = std::fs::read_dir(lnk.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["Vaultwarden MCP Broker.lnk"]);
}

#[test]
fn a_repeated_run_changes_nothing() {
    let fx = Fx::new(&[]);
    assert!(ensure_shortcut(&fx.cfg, false).ok());
    let lnk = shortcut_path(&fx.cfg);
    let before = std::fs::metadata(&lnk).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    let r = ensure_shortcut(&fx.cfg, false);
    assert!(
        text(&r).contains("[skipped] Start menu shortcut: already exists"),
        "{}",
        text(&r)
    );
    assert_eq!(std::fs::metadata(&lnk).unwrap().modified().unwrap(), before);
    let n = std::fs::read_dir(lnk.parent().unwrap()).unwrap().count();
    assert_eq!(n, 1, "no duplicates");
}

#[test]
fn a_foreign_target_or_arguments_are_repaired() {
    let fx = Fx::new(&[]);
    let lnk = shortcut_path(&fx.cfg);
    let mut other = shortcut_spec(&fx.cfg);
    other.target = fx.root.join("elsewhere").join("vaultwarden-mcp-broker.exe");
    other.arguments = "daemon".into();
    shortcut::write(&lnk, &other).unwrap();
    assert_eq!(shortcut_state(&fx.cfg), ShortcutState::Outdated);

    let plan = ensure_shortcut(&fx.cfg, true);
    assert!(
        text(&plan).contains("Start menu shortcut: update"),
        "{}",
        text(&plan)
    );
    assert!(text(&plan).contains("[plan]"), "{}", text(&plan));
    assert_eq!(
        shortcut_state(&fx.cfg),
        ShortcutState::Outdated,
        "a dry run writes nothing"
    );

    let r = ensure_shortcut(&fx.cfg, false);
    assert!(
        text(&r).contains("Start menu shortcut: updated"),
        "{}",
        text(&r)
    );
    let got = shortcut::read(&lnk).unwrap();
    assert!(
        daemon::sys::same_path(&got.target, &fx.exe()),
        "{:?}",
        got.target
    );
    assert_eq!(
        got.arguments,
        format!("open --data-dir \"{}\"", fx.cfg.data.dir.display())
    );
    assert_eq!(shortcut_state(&fx.cfg), ShortcutState::Current);

    // a file that is not a shortcut is replaced as well
    std::fs::write(&lnk, b"not a shortcut").unwrap();
    assert_eq!(shortcut_state(&fx.cfg), ShortcutState::Outdated);
    assert!(ensure_shortcut(&fx.cfg, false).ok());
    assert_eq!(shortcut_state(&fx.cfg), ShortcutState::Current);
}

#[tokio::test]
async fn setup_dry_run_shows_the_plan_for_the_shortcut() {
    let fx = Fx::new(&[]);
    let opts = lifecycle::SetupOpts {
        dry_run: true,
        no_open: true,
        no_agents: true,
        ..Default::default()
    };
    let rep = lifecycle::setup(&fx.cfg, &opts).await;
    let t = text(&rep);
    assert!(
        t.contains("[plan]") && t.contains("Start menu shortcut: create"),
        "{t}"
    );
    assert!(!shortcut_path(&fx.cfg).exists());

    assert!(ensure_shortcut(&fx.cfg, false).ok());
    let rep = lifecycle::setup(&fx.cfg, &opts).await;
    assert!(
        text(&rep).contains("Start menu shortcut: already exists"),
        "{}",
        text(&rep)
    );
}

#[tokio::test]
async fn uninstall_removes_the_shortcut_and_dry_run_shows_it() {
    let fx = Fx::new(&[]);
    assert!(ensure_shortcut(&fx.cfg, false).ok());
    let lnk = shortcut_path(&fx.cfg);

    let plan = lifecycle::uninstall(
        &fx.cfg,
        &UninstallOpts {
            purge: false,
            dry_run: true,
        },
    )
    .await;
    assert!(
        text(&plan).contains("Start menu shortcut: remove"),
        "{}",
        text(&plan)
    );
    assert!(lnk.exists());

    let rep = lifecycle::uninstall(&fx.cfg, &UninstallOpts::default()).await;
    assert!(
        text(&rep).contains("[done]    Start menu shortcut: removed"),
        "{}",
        text(&rep)
    );
    assert!(!lnk.exists());
    assert!(fx.cfg.start_menu.exists(), "the menu folder itself stays");

    let again = lifecycle::uninstall(&fx.cfg, &UninstallOpts::default()).await;
    assert!(
        text(&again).contains("Start menu shortcut: it does not exist"),
        "{}",
        text(&again)
    );
}

#[test]
fn the_real_start_menu_is_not_the_sandbox_one() {
    let fx = Fx::new(&[]);
    let real = installer::config::default_start_menu(&std::path::PathBuf::from(
        std::env::var_os("APPDATA").unwrap_or_default(),
    ));
    assert!(!fx.cfg.start_menu.starts_with(&real));
    assert!(!shortcut_path(&fx.cfg).starts_with(&real));
}
