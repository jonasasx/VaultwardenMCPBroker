//! Autostart and the uninstall entry, in a test subtree of `HKEY_CURRENT_USER`; the real `Run` and `Uninstall`
//! keys are only read, to show that the tests leave them alone.

#![cfg(windows)]

mod common;

use common::Fx;
use installer::registry;

#[test]
fn autostart_and_uninstall_entry_live_in_the_given_subtree() {
    let fx = Fx::new(&[]);
    let exe = fx.exe();
    let mut real = fx.cfg.clone();
    real.registry_root = "Software".into();
    let real_run_before = registry::get_run(&real);
    let real_uninstall_before = registry::get_uninstall(&real);

    assert!(registry::get_run(&fx.cfg).is_none());
    assert!(registry::get_uninstall(&fx.cfg).is_none());

    let cmd = fx.cfg.autostart_command(&exe);
    assert!(
        cmd.starts_with('"') && cmd.contains("\" daemon --data-dir \""),
        "{cmd}"
    );
    registry::set_run(&fx.cfg, &cmd).unwrap();
    assert_eq!(registry::get_run(&fx.cfg).as_deref(), Some(cmd.as_str()));

    registry::set_uninstall(&fx.cfg, &exe, "0.1.0", "20261212", 4321).unwrap();
    let u = registry::get_uninstall(&fx.cfg).unwrap();
    assert_eq!(u.version, "0.1.0");
    assert_eq!(u.location, fx.cfg.install_dir.display().to_string());
    assert_eq!(u.uninstall, format!("\"{}\" uninstall", exe.display()));
    assert!(!u.display_name.is_empty());

    assert!(registry::remove_run(&fx.cfg).unwrap());
    assert!(
        !registry::remove_run(&fx.cfg).unwrap(),
        "a second removal is not an error"
    );
    assert!(registry::remove_uninstall(&fx.cfg).unwrap());
    assert!(!registry::remove_uninstall(&fx.cfg).unwrap());

    assert_eq!(registry::get_run(&real), real_run_before);
    assert_eq!(registry::get_uninstall(&real), real_uninstall_before);
}

#[test]
fn only_test_subtrees_can_be_removed() {
    assert!(registry::remove_test_root(r"Software\Microsoft").is_err());
    assert!(registry::remove_test_root("Software").is_err());
}
