//! The language of the operating system.
//!
//! Unsafe code is confined to this module: the Windows call that reads the user interface language.

use crate::{Lang, match_tag};

pub(crate) fn detect() -> Lang {
    if let Ok(v) = std::env::var("VW_MCP_BROKER_LANG")
        && let Some(l) = match_tag(&v)
    {
        return l;
    }
    platform()
}

#[cfg(not(windows))]
fn platform() -> Lang {
    for var in ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
        let Ok(value) = std::env::var(var) else {
            continue;
        };
        // LANGUAGE is a colon-separated list; the others hold one name
        for part in value.split(':') {
            if let Some(l) = match_tag(part) {
                return l;
            }
        }
    }
    Lang::En
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn platform() -> Lang {
    use windows_sys::Win32::Globalization::{
        GetUserDefaultLocaleName, GetUserPreferredUILanguages, MUI_LANGUAGE_NAME,
    };

    // SAFETY: the calls get a buffer and its length in UTF-16 units and write at most that many; the first call of
    // GetUserPreferredUILanguages asks for the length, the second fills a buffer of exactly that length.
    unsafe {
        let mut count = 0u32;
        let mut len = 0u32;
        if GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            std::ptr::null_mut(),
            &mut len,
        ) != 0
            && len > 0
        {
            let mut buf = vec![0u16; len as usize];
            if GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &mut count,
                buf.as_mut_ptr(),
                &mut len,
            ) != 0
            {
                // a double-NUL-terminated list of names in the order of preference
                for name in buf.split(|c| *c == 0).filter(|s| !s.is_empty()) {
                    if let Some(l) = match_tag(&String::from_utf16_lossy(name)) {
                        return l;
                    }
                }
            }
        }
        let mut name = [0u16; 85];
        let n = GetUserDefaultLocaleName(name.as_mut_ptr(), 85);
        if n > 1
            && let Some(l) = match_tag(&String::from_utf16_lossy(&name[..(n as usize - 1)]))
        {
            return l;
        }
    }
    Lang::En
}
