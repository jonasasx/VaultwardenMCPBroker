//! The program is a Windows (GUI-subsystem) executable so that autostart and a double click show no black
//! window. For a start from a terminal it attaches to the parent's console and points the standard handles at
//! it; a message box reports the result of an installation started without a console.

#[cfg(windows)]
#[allow(unsafe_code)]
mod imp {
    use std::os::windows::io::IntoRawHandle;

    use windows_sys::Win32::Foundation::{
        HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, SetHandleInformation,
    };
    use windows_sys::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE,
        STD_OUTPUT_HANDLE, SetConsoleOutputCP, SetStdHandle,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW};

    fn missing(h: HANDLE) -> bool {
        h.is_null() || h == INVALID_HANDLE_VALUE
    }

    fn std_missing(which: u32) -> bool {
        // SAFETY: plain query of a standard handle.
        missing(unsafe { GetStdHandle(which) })
    }

    /// Makes missing standard handles point at the parent's console. `true` when standard output works.
    pub fn attach_parent_console() -> bool {
        let need = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]
            .into_iter()
            .filter(|w| std_missing(*w))
            .collect::<Vec<_>>();
        if need.is_empty() {
            return true;
        }
        // SAFETY: plain call; fails when the parent has no console (started from Explorer).
        if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
            return !std_missing(STD_OUTPUT_HANDLE);
        }
        // SAFETY: plain call.
        unsafe { SetConsoleOutputCP(65001) };
        for which in need {
            let file = if which == STD_INPUT_HANDLE {
                std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open("CONIN$")
            } else {
                std::fs::OpenOptions::new()
                    .write(true)
                    .read(true)
                    .open("CONOUT$")
            };
            if let Ok(f) = file {
                // the handle lives as long as the process
                let h = f.into_raw_handle();
                // SAFETY: `h` is a valid console handle that is never closed.
                unsafe { SetStdHandle(which, h) };
            }
        }
        !std_missing(STD_OUTPUT_HANDLE)
    }

    /// Stops this process's standard handles from being inherited by processes it starts later. Windows passes
    /// every inheritable handle to a child, so a detached daemon started by `setup` would keep the output pipe of
    /// whoever captures `setup`'s output open for as long as it runs. Rust's own `Stdio` settings are not affected:
    /// they duplicate the handle for the child.
    pub fn protect_std_handles() {
        for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: plain queries and a flag change on the process's own standard handles.
            unsafe {
                let h = GetStdHandle(which);
                if !missing(h) {
                    SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
                }
            }
        }
    }

    /// A message box with an OK button. Not in a session that nobody sees (a service, a task without a logon, a
    /// login over SSH that had no console): a box there would wait for a click that cannot come, and a machine without
    /// a screen is a first-class case (docs/headless.md). The text goes to the standard output when there is one.
    pub fn message_box(title: &str, text: &str) {
        if !daemon::sys::in_active_session() {
            if !std_missing(STD_OUTPUT_HANDLE) {
                println!("{text}");
            }
            return;
        }
        let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        let (t, c) = (w(title), w(text));
        // SAFETY: both strings are NUL-terminated and outlive the call.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                c.as_ptr(),
                t.as_ptr(),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }
}

#[cfg(not(windows))]
mod imp {
    /// A terminal program: the standard handles are the terminal's already.
    pub fn attach_parent_console() -> bool {
        true
    }
    /// Without a message box the text goes to standard output.
    pub fn message_box(_: &str, text: &str) {
        println!("{text}");
    }
    /// Nothing to protect: the standard handles are not inherited by accident outside Windows.
    pub fn protect_std_handles() {}
}

pub use imp::{attach_parent_console, message_box, protect_std_handles};
