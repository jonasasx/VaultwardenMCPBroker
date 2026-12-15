//! The language of the texts of this process (`crates/i18n`): where it comes from and how a change of the setting
//! `language` reaches it.
//!
//! Precedence: the flag `--lang` of the command line, then the setting `language` of `settings.json` (unless it
//! is `auto`), then the environment variable `VW_MCP_BROKER_LANG`, then the language of the operating system, then
//! English. The last two are what `i18n::detect` returns. Library code never chooses the language: an entry point
//! calls [`init_language`] once.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::paths::Paths;
use crate::settings::read_language_setting;

/// `--lang` was given: the setting does not override it while this process runs.
static PINNED: AtomicBool = AtomicBool::new(false);

/// Chooses the language of this process for an entry point (`--lang`, the setting of the default data directory,
/// the environment, the system) and makes it the language of `i18n::t!`. `flag` is the value of `--lang`
/// (an id such as `de` or `pt-BR`; an unknown value is ignored: the caller reports it).
pub fn init_language(flag: Option<&str>) {
    init_language_in(flag, &Paths::default_location());
}

/// Like [`init_language`] for the data directory `paths` (the flag `--data-dir`).
pub fn init_language_in(flag: Option<&str>, paths: &Paths) {
    if let Some(lang) = flag.and_then(i18n::match_tag) {
        PINNED.store(true, Ordering::SeqCst);
        i18n::set_language(lang);
        return;
    }
    PINNED.store(false, Ordering::SeqCst);
    let lang = match read_language_setting(&paths.settings()) {
        Some(s) if s != i18n::AUTO => i18n::resolve(&s),
        _ => i18n::detect(),
    };
    i18n::set_language(lang);
}

/// Makes the setting `language` (`auto` or a language id) the language of this process, unless `--lang` pinned
/// another one. Called when the setting is changed.
pub fn apply_setting(setting: &str) {
    if PINNED.load(Ordering::SeqCst) {
        return;
    }
    i18n::set_language(i18n::resolve(setting));
}

/// The id of the language the daemon uses now (`language_effective` of the status).
#[must_use]
pub fn effective() -> &'static str {
    i18n::language().id()
}
