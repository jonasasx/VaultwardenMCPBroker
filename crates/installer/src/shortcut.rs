//! A shortcut to the window of the program: on Windows a shell shortcut (`.lnk`), created and read through the COM interfaces `IShellLink` and `IPersistFile`, so that
//! no external utility (PowerShell, `wscript`) is started. The installer puts one into the user's "Start" menu.
//!
//! All COM work runs on a thread of its own with its own apartment: the caller may be a thread of an async
//! runtime whose COM state is not ours to change.

use std::io;
use std::path::{Path, PathBuf};

/// What a shortcut holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    /// The program the shortcut starts.
    pub target: PathBuf,
    /// Its command line, after the program name.
    pub arguments: String,
    /// The working directory.
    pub working_dir: PathBuf,
    /// The file the icon is taken from (index 0).
    pub icon: PathBuf,
    /// The tooltip.
    pub description: String,
}

impl Spec {
    /// The same shortcut: paths compare the way the OS compares them, the texts exactly.
    #[must_use]
    pub fn same_as(&self, other: &Spec) -> bool {
        daemon::sys::same_path(&self.target, &other.target)
            && daemon::sys::same_path(&self.working_dir, &other.working_dir)
            && daemon::sys::same_path(&self.icon, &other.icon)
            && self.arguments == other.arguments
            && self.description == other.description
    }
}

/// Reads a shortcut. `None`: no such file, or it is not a shortcut.
#[must_use]
pub fn read(lnk: &Path) -> Option<Spec> {
    imp::read(lnk)
}

/// Writes a shortcut, replacing the file when there is one. The new file is saved beside it and renamed over it,
/// so that a failure leaves the old shortcut as it was.
///
/// # Errors
/// When the folder cannot be created or the shell refuses the shortcut.
pub fn write(lnk: &Path, spec: &Spec) -> io::Result<()> {
    if let Some(dir) = lnk.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = lnk.as_os_str().to_owned();
    tmp.push(".new");
    let tmp = PathBuf::from(tmp);
    let saved = imp::write(&tmp, spec);
    if let Err(e) = saved {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, lnk).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod imp {
    //! SAFETY of the module: every call below is a call of a COM method on an interface pointer that this
    //! module has just obtained from `CoCreateInstance` and owns (the `windows` crate releases it on drop), with
    //! NUL-terminated strings (`HSTRING`) or buffers that outlive the call. COM is initialised on the thread
    //! that makes the calls and uninitialised after the last interface is released.

    use std::io;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};

    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize, IPersistFile, STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{Interface, PCWSTR};

    use super::Spec;

    /// `SLGP_RAWPATH`: the path as stored, without expanding environment variables.
    const RAW_PATH: u32 = 4;
    const BUF: usize = 4096;

    fn wide(p: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        p.as_ref().encode_wide().chain(std::iter::once(0)).collect()
    }

    fn os_error(e: &windows::core::Error) -> io::Error {
        io::Error::other(i18n::t!("installer.shortcut.shellFailed", detail = e))
    }

    /// COM on the current thread for the lifetime of the guard.
    struct Com(bool);

    impl Com {
        fn init() -> windows::core::Result<Com> {
            // SAFETY: plain call, paired with `CoUninitialize` in `drop` when it succeeded.
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            if hr.is_ok() {
                Ok(Com(true))
            } else if hr == RPC_E_CHANGED_MODE {
                // the thread already has another apartment: usable, and not ours to tear down
                Ok(Com(false))
            } else {
                Err(hr.into())
            }
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: paired with the successful `CoInitializeEx` of `init`.
                unsafe { CoUninitialize() };
            }
        }
    }

    fn on_thread<T: Send + 'static>(
        f: impl FnOnce() -> Result<T, windows::core::Error> + Send + 'static,
    ) -> Result<T, windows::core::Error> {
        std::thread::spawn(move || {
            let _com = Com::init()?;
            f()
        })
        .join()
        .unwrap_or_else(|_| {
            Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                -1,
            )))
        })
    }

    fn text(buf: &[u16]) -> String {
        let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..n])
    }

    fn path(buf: &[u16]) -> PathBuf {
        let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        PathBuf::from(std::ffi::OsString::from_wide(&buf[..n]))
    }

    pub fn write(lnk: &Path, spec: &Spec) -> io::Result<()> {
        let (lnk, spec) = (lnk.to_path_buf(), spec.clone());
        on_thread(move || {
            // SAFETY: see the module comment; every string is NUL-terminated and lives until the end of the call.
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(PCWSTR(wide(&spec.target).as_ptr()))?;
                link.SetArguments(PCWSTR(wide(&spec.arguments).as_ptr()))?;
                link.SetWorkingDirectory(PCWSTR(wide(&spec.working_dir).as_ptr()))?;
                link.SetDescription(PCWSTR(wide(&spec.description).as_ptr()))?;
                link.SetIconLocation(PCWSTR(wide(&spec.icon).as_ptr()), 0)?;
                let file: IPersistFile = link.cast()?;
                file.Save(PCWSTR(wide(&lnk).as_ptr()), true)
            }
        })
        .map_err(|e| os_error(&e))
    }

    pub fn read(lnk: &Path) -> Option<Spec> {
        if !lnk.is_file() {
            return None;
        }
        let lnk = lnk.to_path_buf();
        on_thread(move || {
            // SAFETY: see the module comment; the buffers are as long as the sizes passed with them.
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                let file: IPersistFile = link.cast()?;
                file.Load(PCWSTR(wide(&lnk).as_ptr()), STGM_READ)?;
                let mut target = vec![0u16; BUF];
                let mut find = WIN32_FIND_DATAW::default();
                link.GetPath(&mut target, &mut find, RAW_PATH)?;
                let mut args = vec![0u16; BUF];
                link.GetArguments(&mut args)?;
                let mut dir = vec![0u16; BUF];
                link.GetWorkingDirectory(&mut dir)?;
                let mut desc = vec![0u16; BUF];
                link.GetDescription(&mut desc)?;
                let mut icon = vec![0u16; BUF];
                let mut index = 0i32;
                link.GetIconLocation(&mut icon, &mut index)?;
                Ok(Spec {
                    target: path(&target),
                    arguments: text(&args),
                    working_dir: path(&dir),
                    icon: path(&icon),
                    description: text(&desc),
                })
            }
        })
        .ok()
    }
}

/// Linux: a launcher of the menu of applications (`.desktop`). The standard keys serve the desktop, the keys
/// `X-VWMB-*` hold the fields of [`Spec`] as they are, so that reading gives back exactly what was written.
#[cfg(not(windows))]
mod imp {
    use std::io;
    use std::path::{Path, PathBuf};

    use super::Spec;
    use crate::autostart::desktop_quote;

    /// A value of a desktop entry: the backslash is doubled, a line break cannot be written.
    fn escape(s: &str) -> io::Result<String> {
        if s.contains(['\n', '\r']) {
            return Err(io::Error::other("a line break in a path"));
        }
        Ok(s.replace('\\', "\\\\"))
    }

    fn unescape(s: &str) -> String {
        let mut o = String::with_capacity(s.len());
        let mut it = s.chars();
        while let Some(c) = it.next() {
            if c == '\\' {
                match it.next() {
                    Some('s') => o.push(' '),
                    Some('n') => o.push('\n'),
                    Some('t') => o.push('\t'),
                    Some('r') => o.push('\r'),
                    Some(other) => o.push(other),
                    None => {}
                }
            } else {
                o.push(c);
            }
        }
        o
    }

    pub fn write(file: &Path, spec: &Spec) -> io::Result<()> {
        let target = spec.target.display().to_string();
        let exec = format!("{} {}", desktop_quote(&target)?, spec.arguments);
        let dir = escape(&spec.working_dir.display().to_string())?;
        let text = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Vaultwarden MCP Broker\n\
             Comment={}\n\
             Exec={exec}\n\
             Path={dir}\n\
             Icon=dialog-password\n\
             Terminal=false\n\
             Categories=Utility;Security;\n\
             X-VWMB-Target={}\n\
             X-VWMB-Arguments={}\n\
             X-VWMB-WorkingDir={dir}\n\
             X-VWMB-Icon={}\n",
            escape(&spec.description)?,
            escape(&target)?,
            escape(&spec.arguments)?,
            escape(&spec.icon.display().to_string())?,
        );
        std::fs::write(file, text)
    }

    pub fn read(file: &Path) -> Option<Spec> {
        let text = std::fs::read_to_string(file).ok()?;
        let get = |key: &str| -> Option<String> {
            text.lines()
                .find_map(|l| l.strip_prefix(key).and_then(|v| v.strip_prefix('=')))
                .map(unescape)
        };
        Some(Spec {
            target: PathBuf::from(get("X-VWMB-Target")?),
            arguments: get("X-VWMB-Arguments")?,
            working_dir: PathBuf::from(get("X-VWMB-WorkingDir")?),
            icon: PathBuf::from(get("X-VWMB-Icon")?),
            description: get("Comment")?,
        })
    }
}
