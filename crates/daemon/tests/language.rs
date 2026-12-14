//! The setting `language`: the window API, the terminal API, the validation, and the choice of the language of a
//! process. The language is process-wide, so the tests of this file run one at a time and each puts it back.

mod common;

use common::{Env, Opts};
use daemon::settings::{Policy, SettingsStore, read_language_setting};
use daemon::{CallError, Paths};
use engine::testkit::tmp_dir;
use i18n::Lang;
use serde_json::{Value, json};

static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Unpins the language and makes it English.
fn reset() {
    let none =
        Paths::new(std::env::temp_dir().join("vw-mcp-broker-no-such-dir-for-language-tests"));
    daemon::init_language_in(None, &none);
    i18n::set_language(Lang::En);
}

fn code_and_message<T>(r: &Result<T, CallError>) -> (String, String) {
    match r {
        Err(CallError::Detail { code, message, .. }) => (code.clone(), message.clone()),
        _ => (String::new(), String::new()),
    }
}

async fn cli(c: &daemon::DaemonClient, method: &str, mut p: Value) -> Result<Value, CallError> {
    p["tty"] = json!({"stdin": true, "stdout": true});
    c.call(method, p).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_language_setting_round_trips_through_the_window_api() {
    let _g = LOCK.lock().await;
    reset();
    let e = Env::new(Opts::default()).await;
    let w = e.web_login().await;

    // the default
    let (_, v, _) = w.req("GET", "/api/settings", None).await;
    assert_eq!(v["settings"]["language"], "auto", "{v}");

    // a language: kept, reported by the status, used by the texts at once
    let (st, v, _) = w
        .req("PUT", "/api/settings", Some(json!({"language": "ru"})))
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["settings"]["language"], "ru");
    let s = w.status().await;
    assert_eq!(s["language"], "ru");
    assert_eq!(s["language_effective"], "ru");
    assert_eq!(e.app().settings.get().language, "ru");
    let (st, v, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"idle_lock_minutes": 5000})),
        )
        .await;
    assert_eq!(st, 400, "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Автоблокировка"),
        "{v}"
    );
    // the setting is in the file, so a restart keeps it
    assert_eq!(
        read_language_setting(&e.data_dir().join("settings.json")).as_deref(),
        Some("ru")
    );

    // an invalid value is refused and changes nothing
    let (st, v, _) = w
        .req("PUT", "/api/settings", Some(json!({"language": "xx"})))
        .await;
    assert_eq!(st, 400, "{v}");
    assert_eq!(v["error"]["code"], "invalid_field");
    assert_eq!(v["error"]["field"], "language");
    assert_eq!(e.app().settings.get().language, "ru");
    assert_eq!(w.status().await["language_effective"], "ru");

    // back to the system language: the status names the language that the process uses now
    let (st, v, _) = w
        .req("PUT", "/api/settings", Some(json!({"language": "auto"})))
        .await;
    assert_eq!(st, 200, "{v}");
    let s = w.status().await;
    assert_eq!(s["language"], "auto");
    assert_eq!(s["language_effective"], i18n::detect().id());

    // English again
    let (st, v, _) = w
        .req("PUT", "/api/settings", Some(json!({"language": "en"})))
        .await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(w.status().await["language_effective"], "en");
    let (_, v, _) = w
        .req(
            "PUT",
            "/api/settings",
            Some(json!({"idle_lock_minutes": 5000})),
        )
        .await;
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Auto-lock"),
        "{v}"
    );
    reset();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_language_setting_round_trips_through_the_terminal_api() {
    let _g = LOCK.lock().await;
    reset();
    let e = Env::new(Opts::default()).await;
    let c = e.client();

    let r = cli(&c, "cli_settings_get", json!({})).await.unwrap();
    assert_eq!(r["settings"]["language"], "auto", "{r}");

    // an id in any case is stored in its canonical form
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "language", "value": "PT-br"}),
    )
    .await
    .unwrap();
    assert_eq!(r["settings"]["language"], "pt-BR", "{r}");
    assert_eq!(e.app().settings.get().language, "pt-BR");
    let s = cli(&c, "cli_status", json!({})).await.unwrap();
    assert_eq!(s["language"], "pt-BR");
    assert_eq!(s["language_effective"], "pt-BR");

    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "language", "value": "ru"}),
    )
    .await
    .unwrap();
    assert_eq!(r["settings"]["language"], "ru");
    // the next answer is in Russian
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "no_such_key", "value": "1"}),
    )
    .await;
    let (code, message) = code_and_message(&r);
    assert_eq!(code, "invalid_field");
    assert!(message.starts_with("Такой настройки нет"), "{message}");

    // an invalid value is refused and changes nothing
    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "language", "value": "klingon"}),
    )
    .await;
    let (code, message) = code_and_message(&r);
    assert_eq!(code, "invalid_field");
    assert!(message.contains("auto, en, ru"), "{message}");
    assert_eq!(e.app().settings.get().language, "ru");

    let r = cli(
        &c,
        "cli_settings_set",
        json!({"key": "language", "value": "auto"}),
    )
    .await
    .unwrap();
    assert_eq!(r["settings"]["language"], "auto");
    let s = cli(&c, "cli_status", json!({})).await.unwrap();
    assert_eq!(s["language_effective"], i18n::detect().id());
    reset();
}

#[test]
fn a_settings_file_without_the_field_loads_as_auto() {
    let dir = tmp_dir();
    let path = dir.join("settings.json");
    std::fs::write(
        &path,
        br#"{"version":1,"server":"https://vault.example.test"}"#,
    )
    .unwrap();
    let s = SettingsStore::load(&path, &Policy::default()).get();
    assert_eq!(s.language, "auto");
    assert_eq!(s.server, "https://vault.example.test");
    // a value that is not a language does not survive the load
    std::fs::write(&path, br#"{"version":1,"language":"klingon"}"#).unwrap();
    assert_eq!(
        SettingsStore::load(&path, &Policy::default())
            .get()
            .language,
        "auto"
    );
    assert_eq!(read_language_setting(&path), None);
    assert_eq!(read_language_setting(&dir.join("missing.json")), None);
    std::fs::write(&path, br#"{"language":"zh-CN"}"#).unwrap();
    assert_eq!(read_language_setting(&path).as_deref(), Some("zh-CN"));
}

#[test]
fn the_flag_beats_the_setting_and_the_setting_beats_the_system() {
    let _g = LOCK.blocking_lock();
    let dir = tmp_dir();
    let paths = Paths::new(dir.path());
    let write = |lang: &str| {
        std::fs::write(paths.settings(), format!(r#"{{"language":"{lang}"}}"#)).unwrap();
    };

    // an explicit setting: that language, whatever the system says
    write("ru");
    daemon::init_language_in(None, &paths);
    assert_eq!(i18n::language(), Lang::Ru);
    write("zh-CN");
    daemon::init_language_in(None, &paths);
    assert_eq!(i18n::language(), Lang::ZhCn);

    // `--lang` beats the setting, and the setting no longer moves a process that was told
    daemon::init_language_in(Some("de"), &paths);
    assert_eq!(i18n::language(), Lang::De);
    daemon::lang::apply_setting("ru");
    assert_eq!(i18n::language(), Lang::De, "pinned by --lang");
    daemon::init_language_in(Some("pt_BR"), &paths);
    assert_eq!(i18n::language(), Lang::PtBr);

    // an unknown flag value is ignored here (the entry point reports it): the setting decides
    daemon::init_language_in(Some("xx"), &paths);
    assert_eq!(i18n::language(), Lang::ZhCn);

    // without the flag the setting moves the language again
    daemon::lang::apply_setting("ru");
    assert_eq!(i18n::language(), Lang::Ru);

    // `auto`, no file, a damaged file: what the environment or the system says
    write("auto");
    daemon::init_language_in(None, &paths);
    assert_eq!(i18n::language(), i18n::detect());
    std::fs::write(paths.settings(), b"not json").unwrap();
    daemon::init_language_in(None, &paths);
    assert_eq!(i18n::language(), i18n::detect());
    std::fs::remove_file(paths.settings()).unwrap();
    daemon::init_language_in(None, &paths);
    assert_eq!(i18n::language(), i18n::detect());
    reset();
}
