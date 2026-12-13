//! Autostart and the launcher of the menu of applications on Linux: the files the installer writes, read back,
//! repeated, repaired and removed. Everything goes to the directories of the sandbox (`Config::appdata`,
//! `Config::start_menu`); a sandbox never calls `systemctl`.

#![cfg(target_os = "linux")]

mod common;

use common::Fx;
use installer::autostart::{self, Method};
use installer::lifecycle::{
    ShortcutState, StepStatus, ensure_shortcut, shortcut_path, shortcut_spec, shortcut_state,
};

#[test]
fn the_unit_starts_the_daemon_with_the_data_directory() {
    let fx = Fx::new(&[]);
    let exe = fx.exe();
    let unit = autostart::unit_text(&fx.cfg, &exe).unwrap();
    assert!(
        unit.contains(&format!(
            "ExecStart=\"{}\" \"daemon\" \"--data-dir\" \"{}\"",
            exe.display(),
            fx.cfg.data.dir.display()
        )),
        "{unit}"
    );
    assert!(unit.contains("WantedBy=default.target"), "{unit}");
    assert!(unit.contains("Restart=on-failure"), "{unit}");
    assert!(unit.contains("KillMode=process"), "{unit}");
}

#[test]
fn a_path_with_special_characters_is_quoted_in_the_unit_and_in_the_desktop_entry() {
    let mut fx = Fx::new(&[]);
    fx.cfg.data.dir = fx.root.join("my data 50%$HOME");
    let exe = fx.exe();
    let unit = autostart::unit_text(&fx.cfg, &exe).unwrap();
    assert!(unit.contains("my data 50%%$$HOME"), "{unit}");
    let desktop = autostart::desktop_text(&fx.cfg, &exe).unwrap();
    assert!(desktop.contains("my data 50%%\\\\$HOME"), "{desktop}");
}

#[test]
fn autostart_is_written_repeated_and_removed() {
    let fx = Fx::new(&[]);
    let exe = fx.exe();
    assert_eq!(autostart::method(&fx.cfg), Method::Systemd);
    assert!(!autostart::is_current(&fx.cfg, &exe));
    assert!(!autostart::is_present(&fx.cfg));

    let how = autostart::install(&fx.cfg, &exe).unwrap();
    assert!(how.contains("systemd"), "{how}");
    let unit = fx
        .cfg
        .appdata
        .join("systemd")
        .join("user")
        .join("vaultwarden-mcp-broker.service");
    assert!(unit.is_file(), "{}", unit.display());
    assert!(autostart::is_current(&fx.cfg, &exe));
    assert!(autostart::is_present(&fx.cfg));

    // a changed unit is not current any more, and the next install repairs it
    std::fs::write(&unit, "[Service]\nExecStart=/bin/false\n").unwrap();
    assert!(!autostart::is_current(&fx.cfg, &exe));
    autostart::install(&fx.cfg, &exe).unwrap();
    assert!(autostart::is_current(&fx.cfg, &exe));

    assert!(autostart::remove(&fx.cfg).unwrap());
    assert!(!unit.exists());
    assert!(!autostart::is_present(&fx.cfg));
    assert!(
        !autostart::remove(&fx.cfg).unwrap(),
        "nothing left to remove"
    );
}

#[test]
fn without_a_user_manager_the_desktop_autostart_is_used() {
    let fx = Fx::new(&[]);
    let exe = fx.exe();
    // a sandbox follows the files: an entry of the desktop and no unit means that the desktop is the way
    let xdg = fx
        .cfg
        .appdata
        .join("autostart")
        .join("vaultwarden-mcp-broker.desktop");
    std::fs::create_dir_all(xdg.parent().unwrap()).unwrap();
    std::fs::write(&xdg, "[Desktop Entry]\nType=Application\n").unwrap();
    assert_eq!(autostart::method(&fx.cfg), Method::Xdg);
    autostart::install(&fx.cfg, &exe).unwrap();
    let text = std::fs::read_to_string(&xdg).unwrap();
    assert!(text.contains("Exec=") && text.contains("daemon"), "{text}");
    assert!(autostart::is_current(&fx.cfg, &exe));
    assert!(
        !fx.cfg
            .appdata
            .join("systemd")
            .join("user")
            .join("vaultwarden-mcp-broker.service")
            .exists(),
        "only one way is set"
    );
    assert!(autostart::remove(&fx.cfg).unwrap());
    assert!(!xdg.exists());
}

#[test]
fn the_launcher_is_created_read_back_repaired_and_removed() {
    let fx = Fx::new(&[]);
    let file = shortcut_path(&fx.cfg);
    assert!(
        file.starts_with(&fx.root),
        "the sandbox menu, not the real one"
    );
    assert!(file.ends_with("vaultwarden-mcp-broker.desktop"));
    assert_eq!(shortcut_state(&fx.cfg), ShortcutState::Missing);

    let r = ensure_shortcut(&fx.cfg, true);
    assert_eq!(r.steps[0].status, StepStatus::Planned);
    assert!(!file.exists(), "a dry run writes nothing");

    let r = ensure_shortcut(&fx.cfg, false);
    assert_eq!(r.steps[0].status, StepStatus::Done, "{}", r.render());
    assert_eq!(shortcut_state(&fx.cfg), ShortcutState::Current);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with("[Desktop Entry]\n"), "{text}");
    assert!(
        text.contains("Type=Application") && text.contains("Terminal=false"),
        "{text}"
    );
    let exec = text.lines().find(|l| l.starts_with("Exec=")).unwrap();
    assert!(
        exec.contains(&fx.exe().display().to_string()) && exec.contains(" open "),
        "{exec}"
    );
    // read back as written
    let spec = installer::shortcut::read(&file).expect("readable");
    assert!(spec.same_as(&shortcut_spec(&fx.cfg)));

    // the second run has nothing to do
    let r = ensure_shortcut(&fx.cfg, false);
    assert_eq!(r.steps[0].status, StepStatus::Skipped);

    // a launcher that points elsewhere is repaired
    std::fs::write(
        &file,
        "[Desktop Entry]\nType=Application\nExec=/bin/false\n",
    )
    .unwrap();
    assert_eq!(shortcut_state(&fx.cfg), ShortcutState::Outdated);
    let r = ensure_shortcut(&fx.cfg, false);
    assert_eq!(r.steps[0].status, StepStatus::Done);
    assert_eq!(shortcut_state(&fx.cfg), ShortcutState::Current);
}
