//! Operating-system glue: the only place with `unsafe` (Windows API; on Unix `getuid`, `kill`, `proc_pidinfo`).
//! Everything above works with safe functions: DPAPI, the DACL of the pipe and of files, the identity of a pipe
//! client, the process tree.

use std::io;
use std::path::{Path, PathBuf};

/// A process and its image path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcInfo {
    /// Process id.
    pub pid: u32,
    /// File name of the image (`claude.exe`).
    pub image: String,
    /// The command line (best effort: empty when the OS does not let us read it).
    pub args: String,
}

/// Compares two paths the way the OS does (case-insensitive on Windows), after resolving them.
#[must_use]
pub fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| dunce::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (a, b) = (norm(a), norm(b));
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// What the image of a client says about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageCheck {
    /// The image is the daemon's own program.
    Current,
    /// The image is the same program renamed aside by an update (`<name>.old-<digits>` in the same folder): a
    /// client that was started before the update and still runs.
    Outdated,
    /// Some other program.
    Foreign,
    /// The path of the client could not be read: it counts as not verified.
    Unknown,
}

impl ImageCheck {
    /// Whether the client may use the IPC.
    #[must_use]
    pub fn admitted(self) -> bool {
        matches!(self, ImageCheck::Current | ImageCheck::Outdated)
    }
}

/// Compares the image of a client with the image of the daemon (`allowed`).
#[must_use]
pub fn check_image(client: Option<&Path>, allowed: &Path) -> ImageCheck {
    let Some(client) = client else {
        return ImageCheck::Unknown;
    };
    if same_path(client, allowed) {
        ImageCheck::Current
    } else if is_renamed_sibling(client, allowed) {
        ImageCheck::Outdated
    } else {
        ImageCheck::Foreign
    }
}

/// The name without the `.old-<digits>` the installer adds when it renames a running program aside; `None` when the
/// name has no such ending.
fn without_old_suffix(name: &str) -> Option<&str> {
    // ASCII lowercasing keeps every byte offset, so the position found in the copy is valid in `name`
    let at = name.to_ascii_lowercase().rfind(".old-")?;
    let (base, tail) = name.split_at(at);
    let digits = &tail[".old-".len()..];
    (!base.is_empty() && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        .then_some(base)
}

fn same_name(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// `client` is `<name>.old-<digits>` of the program `allowed` (or of the program `allowed` itself was renamed
/// from) in the folder of `allowed`. The folder is compared as a path, the name as a pattern: nothing else is
/// accepted next to the program.
fn is_renamed_sibling(client: &Path, allowed: &Path) -> bool {
    let (Some(cname), Some(aname)) = (
        client.file_name().and_then(|n| n.to_str()),
        allowed.file_name().and_then(|n| n.to_str()),
    ) else {
        return false;
    };
    let (Some(cdir), Some(adir)) = (client.parent(), allowed.parent()) else {
        return false;
    };
    let Some(cbase) = without_old_suffix(cname) else {
        return false;
    };
    let abase = without_old_suffix(aname).unwrap_or(aname);
    same_name(cbase, abase) && same_path(cdir, adir)
}

/// Translates a path of the NT object namespace (`\Device\HarddiskVolume3\Users\x\a.exe`) into the Win32 form
/// (`C:\Users\x\a.exe`). `drives` are the drive letters with the device each one points to
/// (`('C', "\Device\HarddiskVolume3")`); the longest matching device wins, the name of the device is compared
/// without regard to case and only at a path boundary (`HarddiskVolume3` does not match `HarddiskVolume30`).
/// `\Device\Mup\server\share\x` becomes `\\server\share\x`. `None` when the path is not in a known form.
#[must_use]
pub fn nt_path_to_dos(nt: &str, drives: &[(char, String)]) -> Option<PathBuf> {
    fn strip<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
        let head = s.get(..prefix.len())?;
        head.eq_ignore_ascii_case(prefix)
            .then(|| &s[prefix.len()..])
    }
    // the Win32 namespace as the kernel spells it
    if let Some(rest) = strip(nt, r"\??\") {
        if let Some(unc) = strip(rest, r"UNC\") {
            return (!unc.is_empty()).then(|| PathBuf::from(format!(r"\\{unc}")));
        }
        let b = rest.as_bytes();
        return (b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\')
            .then(|| PathBuf::from(rest));
    }
    let best = drives
        .iter()
        .filter_map(|(letter, device)| {
            let device = device.trim_end_matches('\\');
            let rest = strip(nt, device)?;
            (!device.is_empty() && rest.starts_with('\\') && rest.len() > 1).then_some((
                device.len(),
                *letter,
                rest,
            ))
        })
        .max_by_key(|(len, _, _)| *len);
    if let Some((_, letter, rest)) = best {
        return Some(PathBuf::from(format!(
            "{}:{rest}",
            letter.to_ascii_uppercase()
        )));
    }
    let unc = strip(nt, r"\Device\Mup\")?;
    (!unc.is_empty()).then(|| PathBuf::from(format!(r"\\{unc}")))
}

/// The path of the running executable.
///
/// # Errors
/// When the OS cannot tell.
pub fn current_exe() -> io::Result<PathBuf> {
    std::env::current_exe().map(|p| dunce::canonicalize(&p).unwrap_or(p))
}

/// Whether this session has a screen to open a browser on. A development build takes the answer from
/// `VW_MCP_BROKER_SESSION` (`screen` or `headless`) so that tests do not depend on the session they run in.
#[must_use]
pub fn graphical_session() -> bool {
    dev_session_override().unwrap_or_else(session_has_screen)
}

/// A development build only: `VW_MCP_BROKER_SESSION` (`screen` or `headless`) replaces every look at the session.
#[must_use]
pub fn dev_session_override() -> Option<bool> {
    if crate::DEV_ENV {
        match std::env::var("VW_MCP_BROKER_SESSION").as_deref() {
            Ok("screen") => return Some(true),
            Ok("headless") => return Some(false),
            _ => {}
        }
    }
    None
}

/// Why a person cannot see a window of this process now (`None`: somebody can). The session of the process must be
/// an interactive one that somebody is connected to and that is not locked: the console session or a remote one
/// (Remote Desktop, a virtual desktop), it does not matter which. A daemon in the service session 0, in a
/// disconnected or a locked session must not open a browser, show a notification or ask for a confirmation:
/// nobody would see it. A development build takes the answer from `VW_MCP_BROKER_SESSION`.
#[must_use]
pub fn session_problem() -> Option<crate::session::Problem> {
    match dev_session_override() {
        Some(true) => None,
        Some(false) => Some(crate::session::Problem::NoInteractiveSession),
        None => session_problem_real(),
    }
}

/// Whether a window of this process would appear before a person ([`session_problem`] is `None`).
#[must_use]
pub fn in_active_session() -> bool {
    session_problem().is_none()
}

#[cfg(unix)]
pub use self::unix::*;
#[cfg(windows)]
pub use self::win::*;

#[cfg(unix)]
mod unix {
    use super::{PathBuf, ProcInfo, io};
    use std::path::Path;

    /// Identity of the current user used in names of IPC endpoints (the numeric uid).
    ///
    /// # Errors
    /// Never on Unix.
    pub fn current_user_sid() -> io::Result<String> {
        // SAFETY: getuid has no preconditions.
        #[allow(unsafe_code)]
        let uid = unsafe { libc::getuid() };
        Ok(uid.to_string())
    }

    /// Whether there is a graphical session to open a browser in: macOS always, elsewhere a display server named
    /// in the environment of the daemon (`DISPLAY`, `WAYLAND_DISPLAY`).
    #[must_use]
    pub fn session_has_screen() -> bool {
        cfg!(target_os = "macos")
            || ["DISPLAY", "WAYLAND_DISPLAY"]
                .iter()
                .any(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty()))
    }

    /// The session problem of this process: on Unix the session of the daemon is the one of the user; whether
    /// there is a display is a separate question ([`session_has_screen`]: `DISPLAY` and `WAYLAND_DISPLAY` are set
    /// in a local, an xrdp or a VNC session, and not over plain SSH).
    #[must_use]
    pub fn session_problem_real() -> Option<crate::session::Problem> {
        None
    }

    /// Whether `path` and the folder it is in belong to the administrator (root) and nobody else can write to them:
    /// the user account cannot have made or changed them. `policy.json` is believed to turn the verification off only
    /// then (docs/user-verification.md).
    #[must_use]
    pub fn owned_by_administrator(path: &Path) -> bool {
        use std::os::unix::fs::MetadataExt;
        let ok =
            |p: &Path| std::fs::metadata(p).is_ok_and(|m| m.uid() == 0 && m.mode() & 0o022 == 0);
        ok(path) && path.parent().is_some_and(ok)
    }

    /// Restricts a file (0600) or a directory (0700) to the owner.
    ///
    /// # Errors
    /// When permissions cannot be changed.
    pub fn restrict_to_owner(path: &Path, is_dir: bool) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let mode = if is_dir { 0o700 } else { 0o600 };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }

    /// Image path of a process.
    #[must_use]
    pub fn process_image_path(pid: u32) -> Option<PathBuf> {
        #[cfg(target_os = "linux")]
        {
            let link = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
            // a program that was replaced or removed while it runs reads as `<path> (deleted)`
            let text = link.to_string_lossy();
            match text.strip_suffix(" (deleted)") {
                Some(path) => Some(PathBuf::from(path)),
                None => Some(link),
            }
        }
        #[cfg(target_os = "macos")]
        {
            let mut buf = vec![0u8; 4096];
            // SAFETY: the buffer is valid for its length.
            #[allow(unsafe_code)]
            let n = unsafe {
                libc::proc_pidpath(
                    i32::try_from(pid).ok()?,
                    buf.as_mut_ptr().cast(),
                    u32::try_from(buf.len()).ok()?,
                )
            };
            let n = usize::try_from(n).ok().filter(|n| *n > 0)?;
            buf.truncate(n);
            String::from_utf8(buf).ok().map(PathBuf::from)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            let _ = pid;
            None
        }
    }

    /// Whether the process still runs. A process that has ended has no image name here (`/proc/<pid>/exe` of a
    /// zombie cannot be read; `proc_pidpath` fails for it too).
    #[must_use]
    pub fn process_alive(pid: u32) -> bool {
        process_image_path(pid).is_some()
    }

    /// Sends SIGTERM (`force`: SIGKILL) to a process of the same user.
    ///
    /// # Errors
    /// When the process does not exist or belongs to another user.
    pub fn signal_process(pid: u32, force: bool) -> io::Result<()> {
        let pid = i32::try_from(pid).map_err(|_| io::Error::other("bad pid"))?;
        let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
        // SAFETY: `kill` takes plain integers; a wrong pid only makes it fail.
        #[allow(unsafe_code)]
        let rc = unsafe { libc::kill(pid, sig) };
        if rc == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// The parent chain of process `start`, nearest first (at most `depth` entries).
    #[must_use]
    pub fn parent_chain(start: u32, depth: usize) -> Vec<ProcInfo> {
        let mut out = Vec::new();
        let mut pid = start;
        for _ in 0..depth {
            let Some(ppid) = parent_of(pid) else { break };
            if ppid == 0 || ppid == pid {
                break;
            }
            let image = process_image_path(ppid)
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default();
            out.push(ProcInfo {
                pid: ppid,
                image,
                args: command_line(ppid),
            });
            pid = ppid;
        }
        out
    }

    fn command_line(pid: u32) -> String {
        #[cfg(target_os = "linux")]
        {
            std::fs::read(format!("/proc/{pid}/cmdline"))
                .map(|b| {
                    String::from_utf8_lossy(&b)
                        .replace('\0', " ")
                        .trim()
                        .to_string()
                })
                .unwrap_or_default()
        }
        #[cfg(not(target_os = "linux"))]
        {
            std::process::Command::new("ps")
                .args(["-o", "args=", "-p", &pid.to_string()])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_default()
        }
    }

    fn parent_of(pid: u32) -> Option<u32> {
        #[cfg(target_os = "linux")]
        {
            let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            let rest = stat.rsplit_once(')')?.1;
            rest.split_whitespace().nth(1)?.parse().ok()
        }
        #[cfg(not(target_os = "linux"))]
        {
            #[cfg(target_os = "macos")]
            if let Some(ppid) = macos_ppid(pid) {
                return Some(ppid);
            }
            let out = std::process::Command::new("ps")
                .args(["-o", "ppid=", "-p", &pid.to_string()])
                .output()
                .ok()?;
            String::from_utf8_lossy(&out.stdout).trim().parse().ok()
        }
    }

    /// The parent of a process from the kernel (`proc_pidinfo`, `PROC_PIDTBSDINFO`): no helper process that
    /// could be replaced on the `PATH`.
    #[cfg(target_os = "macos")]
    fn macos_ppid(pid: u32) -> Option<u32> {
        // SAFETY: an all-zero `proc_bsdinfo` is a valid value of this plain C structure.
        #[allow(unsafe_code)]
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = i32::try_from(std::mem::size_of::<libc::proc_bsdinfo>()).ok()?;
        // SAFETY: `info` is valid for `size` bytes for the whole call.
        #[allow(unsafe_code)]
        let n = unsafe {
            libc::proc_pidinfo(
                i32::try_from(pid).ok()?,
                libc::PROC_PIDTBSDINFO,
                0,
                (&raw mut info).cast(),
                size,
            )
        };
        (n == size).then_some(info.pbi_ppid)
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    use super::{PathBuf, ProcInfo, io};
    use std::ffi::c_void;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;
    use std::ptr;

    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
    use windows_sys::Wdk::System::SystemInformation::NtQuerySystemInformation;
    use windows_sys::Wdk::System::Threading::NtQueryInformationProcess;
    use windows_sys::Win32::Foundation::{
        CloseHandle, HANDLE, INVALID_HANDLE_VALUE, LocalFree, UNICODE_STRING,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        GetNamedSecurityInfoW, SE_FILE_OBJECT, SetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    use windows_sys::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetTokenInformation,
        OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, SECURITY_ATTRIBUTES,
        TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::QueryDosDeviceW;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Pipes::{
        GetNamedPipeClientProcessId, GetNamedPipeClientSessionId,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetExitCodeProcess, OpenProcess, OpenProcessToken,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use zeroize::{Zeroize, Zeroizing};

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn wide_path(p: &Path) -> Vec<u16> {
        p.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn from_wide_ptr(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut n = 0;
        // SAFETY: the OS returns a NUL-terminated string.
        while unsafe { *p.add(n) } != 0 {
            n += 1;
        }
        // SAFETY: n elements were just read.
        let s = unsafe { std::slice::from_raw_parts(p, n) };
        String::from_utf16_lossy(s)
    }

    /// RAII for a kernel handle.
    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
                // SAFETY: the handle was returned by the OS and is closed once.
                unsafe { CloseHandle(self.0) };
            }
        }
    }

    /// Whether this process runs in a session that has a desktop where a window can appear. Session 0 (services,
    /// an OpenSSH server session) has none.
    #[must_use]
    pub fn session_has_screen() -> bool {
        let mut session = 0u32;
        // SAFETY: the out-pointer is valid for the call.
        let ok = unsafe {
            windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId(
                std::process::id(),
                &raw mut session,
            )
        };
        ok != 0 && session != 0
    }

    /// What the system says about the session of this process: the session id, its connection state, the window
    /// station and whether the input desktop opens (it does not when the session is locked).
    #[must_use]
    pub fn session_info() -> crate::session::SessionInfo {
        use crate::session::{ConnectState, SessionInfo, Station};
        use windows_sys::Win32::System::RemoteDesktop::{
            ProcessIdToSessionId, WTSConnectState, WTSFreeMemory, WTSQuerySessionInformationW,
        };
        use windows_sys::Win32::System::StationsAndDesktops::{
            CloseDesktop, DESKTOP_SWITCHDESKTOP, GetProcessWindowStation,
            GetUserObjectInformationW, OpenInputDesktop, UOI_NAME,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};

        let mut id = 0u32;
        // SAFETY: the out-pointer is valid for the call.
        let session_id =
            (unsafe { ProcessIdToSessionId(std::process::id(), &raw mut id) } != 0).then_some(id);

        let state = session_id.and_then(|id| {
            let mut buf: *mut u16 = ptr::null_mut();
            let mut len = 0u32;
            // SAFETY: the current server (null handle), valid out-pointers; the buffer is freed below.
            let ok = unsafe {
                WTSQuerySessionInformationW(
                    ptr::null_mut(),
                    id,
                    WTSConnectState,
                    &raw mut buf,
                    &raw mut len,
                )
            };
            if ok == 0 || buf.is_null() {
                return None;
            }
            let v = if len as usize >= std::mem::size_of::<i32>() {
                // SAFETY: for WTSConnectState the buffer holds one WTS_CONNECTSTATE_CLASS (an i32), and `len`
                // says it is at least that long; read unaligned to be safe about the allocation.
                Some(unsafe { ptr::read_unaligned(buf.cast::<i32>()) })
            } else {
                None
            };
            // SAFETY: allocated by WTSQuerySessionInformationW.
            unsafe { WTSFreeMemory(buf.cast()) };
            v.map(ConnectState::from_wts)
        });

        // SAFETY: no arguments; the handle belongs to the process and is not closed.
        let station = unsafe { GetProcessWindowStation() };
        let station = if station.is_null() {
            Station::Unknown
        } else {
            let mut name = [0u16; 128];
            let mut needed = 0u32;
            // SAFETY: the buffer holds 128 u16 = 256 bytes, which is the size passed.
            let ok = unsafe {
                GetUserObjectInformationW(
                    station,
                    UOI_NAME,
                    name.as_mut_ptr().cast(),
                    (name.len() * 2) as u32,
                    &raw mut needed,
                )
            };
            if ok == 0 {
                Station::Unknown
            } else {
                let n = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                if String::from_utf16_lossy(&name[..n]).eq_ignore_ascii_case("WinSta0") {
                    Station::Interactive
                } else {
                    Station::Other
                }
            }
        };

        // SAFETY: no pointers; the handle, when there is one, is closed right away.
        let desktop = unsafe { OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP) };
        let input_desktop_open = !desktop.is_null();
        if input_desktop_open {
            // SAFETY: the handle was just returned by OpenInputDesktop.
            unsafe { CloseDesktop(desktop) };
        }

        // SAFETY: no pointers.
        let remote = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0;
        SessionInfo {
            session_id,
            state,
            station,
            input_desktop_open,
            remote,
        }
    }

    /// The decision of [`crate::session::classify`] for the real session of this process.
    #[must_use]
    pub fn session_problem_real() -> Option<crate::session::Problem> {
        crate::session::classify(&session_info())
    }

    /// The SID of the current user as a string (`S-1-5-21-...`).
    ///
    /// # Errors
    /// When the process token cannot be read.
    pub fn current_user_sid() -> io::Result<String> {
        let mut token: HANDLE = ptr::null_mut();
        // SAFETY: out-pointer is valid.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = Handle(token);
        let mut len = 0u32;
        // SAFETY: first call only asks for the size.
        unsafe { GetTokenInformation(token.0, TokenUser, ptr::null_mut(), 0, &raw mut len) };
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buf = vec![0u8; len as usize];
        // SAFETY: the buffer has `len` bytes.
        if unsafe {
            GetTokenInformation(
                token.0,
                TokenUser,
                buf.as_mut_ptr().cast(),
                len,
                &raw mut len,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the buffer starts with a TOKEN_USER (alignment: Vec<u8> from the allocator is 8+ aligned).
        let tu = unsafe { ptr::read_unaligned(buf.as_ptr().cast::<TOKEN_USER>()) };
        let mut s: *mut u16 = ptr::null_mut();
        // SAFETY: Sid points into `buf`.
        if unsafe { ConvertSidToStringSidW(tu.User.Sid, &raw mut s) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let out = from_wide_ptr(s);
        // SAFETY: allocated by the OS with LocalAlloc.
        unsafe { LocalFree(s.cast()) };
        Ok(out)
    }

    /// Whether `path` and the folder it is in are owned by an administrator account (Administrators, SYSTEM or a
    /// service such as TrustedInstaller): a file that the user account made is owned by the user, and a process
    /// that runs as the user cannot give a file to the administrators. `policy.json` is believed to turn the
    /// verification off only then (docs/user-verification.md).
    #[must_use]
    pub fn owned_by_administrator(path: &Path) -> bool {
        fn owner_ok(path: &Path) -> bool {
            let wp = wide_path(path);
            let mut owner: *mut c_void = ptr::null_mut();
            let mut sd: *mut c_void = ptr::null_mut();
            // SAFETY: a valid path and valid out-pointers; the descriptor is freed below.
            let rc = unsafe {
                GetNamedSecurityInfoW(
                    wp.as_ptr(),
                    SE_FILE_OBJECT,
                    OWNER_SECURITY_INFORMATION,
                    &raw mut owner,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    &raw mut sd,
                )
            };
            if rc != 0 || owner.is_null() {
                return false;
            }
            let mut s: *mut u16 = ptr::null_mut();
            // SAFETY: `owner` points into the descriptor that is still alive.
            let text = if unsafe { ConvertSidToStringSidW(owner, &raw mut s) } == 0 {
                String::new()
            } else {
                let t = from_wide_ptr(s);
                // SAFETY: allocated by the OS with LocalAlloc.
                unsafe { LocalFree(s.cast()) };
                t
            };
            // SAFETY: allocated by the OS with LocalAlloc.
            unsafe { LocalFree(sd) };
            matches!(text.as_str(), "S-1-5-32-544" | "S-1-5-18") || text.starts_with("S-1-5-80-")
        }
        owner_ok(path) && path.parent().is_some_and(owner_ok)
    }

    /// Replaces the ACL of a file or directory with "full control for the current user only", without
    /// inheritance.
    ///
    /// # Errors
    /// When the ACL cannot be built or applied.
    pub fn restrict_to_owner(path: &Path, is_dir: bool) -> io::Result<()> {
        let sid = current_user_sid()?;
        let sddl = if is_dir {
            format!("D:P(A;OICI;FA;;;{sid})")
        } else {
            format!("D:P(A;;FA;;;{sid})")
        };
        with_descriptor(&sddl, |sd| {
            let mut present = 0;
            let mut defaulted = 0;
            let mut dacl: *mut ACL = ptr::null_mut();
            // SAFETY: `sd` is a valid descriptor.
            if unsafe {
                GetSecurityDescriptorDacl(sd, &raw mut present, &raw mut dacl, &raw mut defaulted)
            } == 0
                || present == 0
            {
                return Err(io::Error::last_os_error());
            }
            let wp = wide_path(path);
            // SAFETY: valid path and DACL.
            let rc = unsafe {
                SetNamedSecurityInfoW(
                    wp.as_ptr(),
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    dacl,
                    ptr::null(),
                )
            };
            if rc == 0 {
                Ok(())
            } else {
                Err(io::Error::from_raw_os_error(i32::try_from(rc).unwrap_or(5)))
            }
        })
    }

    fn with_descriptor<T>(
        sddl: &str,
        f: impl FnOnce(*mut c_void) -> io::Result<T>,
    ) -> io::Result<T> {
        let w = wide(sddl);
        let mut sd: *mut c_void = ptr::null_mut();
        // SAFETY: valid string and out-pointer; revision 1 is SDDL_REVISION_1.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                w.as_ptr(),
                1,
                &raw mut sd,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let r = f(sd);
        // SAFETY: allocated by the OS with LocalAlloc.
        unsafe { LocalFree(sd) };
        r
    }

    /// Shows a balloon notification (it appears as a toast on current Windows) from a hidden icon and calls
    /// `on_click` when the user clicks it. A thread owns a message-only window and the icon for at most 30
    /// seconds, then removes the icon. Failures are silent (the window is opened by the browser anyway).
    pub fn balloon(title: &str, text: &str, on_click: Box<dyn FnOnce() + Send>) {
        let title = title.to_string();
        let text = text.to_string();
        let _ = std::thread::Builder::new()
            .name("sb-notify".into())
            .spawn(move || balloon_thread(&title, &text, on_click));
    }

    struct BalloonState {
        on_click: Option<Box<dyn FnOnce() + Send>>,
    }

    const WM_BALLOON: u32 = 0x8000 + 1; // WM_APP + 1
    const BALLOON_LIFETIME_MS: u32 = 30_000;

    fn fill(dst: &mut [u16], s: &str) {
        let mut n = 0;
        for c in s.encode_utf16().take(dst.len().saturating_sub(1)) {
            dst[n] = c;
            n += 1;
        }
        dst[n] = 0;
    }

    unsafe extern "system" fn balloon_proc(
        hwnd: windows_sys::Win32::Foundation::HWND,
        msg: u32,
        wparam: windows_sys::Win32::Foundation::WPARAM,
        lparam: windows_sys::Win32::Foundation::LPARAM,
    ) -> windows_sys::Win32::Foundation::LRESULT {
        use windows_sys::Win32::UI::Shell::NIN_BALLOONUSERCLICK;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DefWindowProcW, GWLP_USERDATA, GetWindowLongPtrW, PostQuitMessage, WM_TIMER,
        };
        match msg {
            WM_BALLOON => {
                if ((lparam as u32) & 0xffff) == NIN_BALLOONUSERCLICK {
                    // SAFETY: the pointer is the `BalloonState` the thread stored and frees after the loop.
                    let st = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut BalloonState;
                    if !st.is_null() {
                        // SAFETY: see above; only this thread touches the state.
                        if let Some(f) = unsafe { (*st).on_click.take() } {
                            f();
                        }
                    }
                    // SAFETY: plain message-loop call on the owning thread.
                    unsafe { PostQuitMessage(0) };
                }
                // a timeout or hide: the toast went to the notification centre, the icon stays until the
                // lifetime ends so that a click there still reaches us
                0
            }
            WM_TIMER => {
                // SAFETY: plain message-loop call on the owning thread.
                unsafe { PostQuitMessage(0) };
                0
            }
            // SAFETY: default handling of a message of our own window.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn balloon_thread(title: &str, text: &str, on_click: Box<dyn FnOnce() + Send>) {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::Shell::{
            NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_STATE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
            NIS_HIDDEN, NOTIFYICONDATAW, Shell_NotifyIconW,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetMessageW,
            HWND_MESSAGE, IDI_INFORMATION, KillTimer, LoadIconW, MSG, RegisterClassExW, SetTimer,
            SetWindowLongPtrW, TranslateMessage, UnregisterClassW, WNDCLASSEXW,
        };
        let class = wide("VaultwardenMcpBrokerNotifyWindow");
        // SAFETY: a NULL module name asks for the handle of the running executable.
        let hinst = unsafe { GetModuleHandleW(ptr::null()) };
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(balloon_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: ptr::null_mut(),
            hCursor: ptr::null_mut(),
            hbrBackground: ptr::null_mut(),
            lpszMenuName: ptr::null(),
            lpszClassName: class.as_ptr(),
            hIconSm: ptr::null_mut(),
        };
        // SAFETY: `wc` is fully initialised and the class name outlives the call; a second registration of the
        // same class fails harmlessly (the class exists already).
        unsafe { RegisterClassExW(&wc) };
        // SAFETY: valid class name, message-only parent, no creation parameter.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                hinst,
                ptr::null(),
            )
        };
        if hwnd.is_null() {
            return;
        }
        let state = Box::into_raw(Box::new(BalloonState {
            on_click: Some(on_click),
        }));
        // SAFETY: the window belongs to this thread; the state is freed below after the loop ends.
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize) };

        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_INFO | NIF_STATE,
            uCallbackMessage: WM_BALLOON,
            // SAFETY: a stock system icon needs no module and is not freed by us.
            hIcon: unsafe { LoadIconW(ptr::null_mut(), IDI_INFORMATION) },
            dwState: NIS_HIDDEN,
            dwStateMask: NIS_HIDDEN,
            dwInfoFlags: NIIF_INFO,
            ..NOTIFYICONDATAW::default()
        };
        fill(&mut nid.szTip, "Vaultwarden MCP Broker");
        fill(&mut nid.szInfo, text);
        fill(&mut nid.szInfoTitle, title);
        // SAFETY: `nid` is initialised with the right size.
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) } != 0;
        if added {
            // SAFETY: the timer ends the loop when nobody clicked; killed below.
            unsafe { SetTimer(hwnd, 1, BALLOON_LIFETIME_MS, None) };
            let mut msg = MSG::default();
            // SAFETY: standard message loop of the owning thread; ends on WM_QUIT (or on error, -1).
            while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
                // SAFETY: `msg` was filled by GetMessageW.
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            // SAFETY: remove the icon we added and the timer we set.
            unsafe {
                KillTimer(hwnd, 1);
                Shell_NotifyIconW(NIM_DELETE, &nid);
            }
        }
        // SAFETY: destroy our own window, drop the class, free the state we boxed above.
        unsafe {
            DestroyWindow(hwnd);
            UnregisterClassW(class.as_ptr(), hinst);
            drop(Box::from_raw(state));
        }
    }

    /// Opens a URL with the default handler of the user (the browser) through `ShellExecute`: the daemon starts
    /// the browser itself and no helper process carries the address in its command line.
    ///
    /// # Errors
    /// When the shell refuses.
    pub fn shell_open(url: &str) -> io::Result<()> {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let verb = wide("open");
        let target = wide(url);
        // SAFETY: valid NUL-terminated strings that outlive the call; the other arguments are optional.
        let rc = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                verb.as_ptr(),
                target.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        // the call reports success with a value above 32
        if (rc as usize) > 32 {
            Ok(())
        } else {
            Err(io::Error::other("ShellExecute failed"))
        }
    }

    /// Creates a pipe server instance whose DACL admits only the current user and which refuses remote clients.
    ///
    /// # Errors
    /// When the pipe cannot be created (for instance the name is taken by another process).
    pub fn create_pipe_server(name: &str, first: bool) -> io::Result<NamedPipeServer> {
        let sid = current_user_sid()?;
        with_descriptor(&format!("D:P(A;;GA;;;{sid})"), |sd| {
            let mut sa = SECURITY_ATTRIBUTES {
                nLength: u32::try_from(std::mem::size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(24),
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let mut o = ServerOptions::new();
            o.first_pipe_instance(first).reject_remote_clients(true);
            // SAFETY: `sa` and the descriptor live until the call returns; the pipe copies the descriptor.
            unsafe { o.create_with_security_attributes_raw(name, (&raw mut sa).cast()) }
        })
    }

    /// Whether a pipe with this name still has an instance. Asks the file system and does not connect: a probe
    /// that opened the pipe would take the instance of a waiting listener.
    #[must_use]
    pub fn pipe_exists(name: &str) -> bool {
        use windows_sys::Win32::System::Pipes::WaitNamedPipeW;
        const ERROR_FILE_NOT_FOUND: i32 = 2;
        let w = wide(name);
        // SAFETY: `w` is a NUL-terminated wide string that lives until the call returns.
        if unsafe { WaitNamedPipeW(w.as_ptr(), 1) } != 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() != Some(ERROR_FILE_NOT_FOUND)
    }

    /// The process id of the client of a connected pipe instance.
    ///
    /// # Errors
    /// When the OS cannot tell.
    pub fn pipe_client_pid(p: &NamedPipeServer) -> io::Result<u32> {
        let mut pid = 0u32;
        // SAFETY: valid pipe handle and out-pointer.
        if unsafe { GetNamedPipeClientProcessId(p.as_raw_handle(), &raw mut pid) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(pid)
    }

    /// The session of the client of a connected pipe instance. Unlike `ProcessIdToSessionId` it needs no access to
    /// the client process (a process of a higher integrity level that the daemon cannot open still has one).
    #[must_use]
    pub fn pipe_client_session(p: &NamedPipeServer) -> Option<u32> {
        let mut session = 0u32;
        // SAFETY: valid pipe handle and out-pointer.
        (unsafe { GetNamedPipeClientSessionId(p.as_raw_handle(), &raw mut session) } != 0)
            .then_some(session)
    }

    /// Full image path of a process in the Win32 form (`C:\...`), or `None` when it cannot be told.
    ///
    /// First the documented way: open the process with the limited query right and ask for its image name.
    /// A process of a higher integrity level of the same user (a full administrator token against a filtered
    /// one) cannot be opened at all (`ERROR_ACCESS_DENIED`); then the name comes from the system process table
    /// (`NtQuerySystemInformation(SystemProcessIdInformation)`), which needs no handle. That class is not
    /// documented: when it fails or answers in an unexpected shape the result is `None` and the caller treats
    /// the process as not verified.
    #[must_use]
    pub fn process_image_path(pid: u32) -> Option<PathBuf> {
        win32_image_path(pid).or_else(|| nt_image_path(pid))
    }

    /// Whether the process still runs.
    ///
    /// The image name does not tell: a process that has ended stays in the system as an object for as long as
    /// any other process holds a handle to it (the one that started it, a monitor), and until the last handle is
    /// closed it keeps its id and its image name. Only the exit code says whether it ended. A process that cannot
    /// be opened at all (a higher integrity level) counts as running while the process table lists it.
    #[must_use]
    pub fn process_alive(pid: u32) -> bool {
        // exit code of a process that has not ended (STILL_ACTIVE)
        const STILL_ACTIVE: u32 = 259;
        // SAFETY: plain API call.
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            return process_image_path(pid).is_some();
        }
        let h = Handle(h);
        let mut code = 0u32;
        // SAFETY: valid handle and out-pointer.
        if unsafe { GetExitCodeProcess(h.0, &raw mut code) } == 0 {
            return true;
        }
        code == STILL_ACTIVE
    }

    /// `QueryFullProcessImageNameW` on a handle opened with limited rights.
    fn win32_image_path(pid: u32) -> Option<PathBuf> {
        // SAFETY: plain API call.
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            return None;
        }
        let h = Handle(h);
        let mut buf = vec![0u16; 32_768];
        let mut len = u32::try_from(buf.len()).unwrap_or(32_768);
        // SAFETY: buffer and length are valid.
        if unsafe { QueryFullProcessImageNameW(h.0, 0, buf.as_mut_ptr(), &raw mut len) } == 0 {
            return None;
        }
        buf.truncate(len as usize);
        Some(PathBuf::from(std::ffi::OsString::from_wide(&buf)))
    }

    /// `SystemProcessIdInformation`: the class number of the request for the image name of a process by its id.
    const SYSTEM_PROCESS_ID_INFORMATION: i32 = 88;

    /// The input and output of the request: the id goes in, a `UNICODE_STRING` whose buffer the caller supplies
    /// comes back.
    #[repr(C)]
    struct ProcessIdInformation {
        process_id: usize,
        image_name: UNICODE_STRING,
    }

    /// The NT path of a process image (`\Device\HarddiskVolume3\...`) from the system process table.
    fn nt_image_name(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        // the longest string a UNICODE_STRING can hold (65534 bytes), as u16 units
        let mut buf = vec![0u16; 32_767];
        let mut info = ProcessIdInformation {
            process_id: pid as usize,
            image_name: UNICODE_STRING {
                Length: 0,
                MaximumLength: u16::try_from(buf.len() * 2).unwrap_or(u16::MAX - 1),
                Buffer: buf.as_mut_ptr(),
            },
        };
        let mut ret = 0u32;
        // SAFETY: `info` is the structure of this class and, like the buffer that `image_name` points to, lives
        // through the call; `MaximumLength` is the size of the buffer in bytes.
        let status = unsafe {
            NtQuerySystemInformation(
                SYSTEM_PROCESS_ID_INFORMATION,
                (&raw mut info).cast(),
                u32::try_from(std::mem::size_of::<ProcessIdInformation>()).unwrap_or(0),
                &raw mut ret,
            )
        };
        let units = usize::from(info.image_name.Length) / 2;
        // an undocumented class: believe only a success whose string lies in the buffer we gave
        if status < 0
            || units == 0
            || units > buf.len()
            || info.image_name.Buffer != buf.as_mut_ptr()
        {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..units]))
    }

    /// The drive letters and the devices they point to (`C:` -> `\Device\HarddiskVolume3`). Letters made by
    /// `subst` (`\??\C:\dir`) point into another drive and are left out: the image path never uses them.
    fn drive_devices() -> Vec<(char, String)> {
        let mut out = Vec::new();
        for letter in 'A'..='Z' {
            let name = wide(&format!("{letter}:"));
            let mut target = vec![0u16; 1024];
            // SAFETY: NUL-terminated name; the length is in characters.
            let n = unsafe { QueryDosDeviceW(name.as_ptr(), target.as_mut_ptr(), 1024) } as usize;
            if n == 0 {
                continue;
            }
            // a list of NUL-terminated strings; the first is the current target
            let first = target[..n.min(target.len())]
                .split(|c| *c == 0)
                .next()
                .unwrap_or_default();
            let dev = String::from_utf16_lossy(first);
            if !dev.is_empty() && !dev.starts_with(r"\??\") {
                out.push((letter, dev));
            }
        }
        out
    }

    /// The image of a process through the system process table only, in the Win32 form (the second step of
    /// [`process_image_path`]; public for the tests of that step).
    #[must_use]
    pub fn nt_image_path(pid: u32) -> Option<PathBuf> {
        super::nt_path_to_dos(&nt_image_name(pid)?, &drive_devices())
    }

    /// The command line of a process, or an empty string when it cannot be read (no rights, the process is gone).
    fn command_line(pid: u32) -> String {
        // ProcessCommandLineInformation: a UNICODE_STRING followed by its characters, readable with limited rights.
        const PROCESS_COMMAND_LINE_INFORMATION: i32 = 60;
        // SAFETY: plain API call.
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            return String::new();
        }
        let h = Handle(h);
        // u64 elements keep the buffer aligned for the UNICODE_STRING header.
        let mut buf = vec![0u64; 4096];
        let mut ret = 0u32;
        // SAFETY: the buffer is valid for the stated length (in bytes).
        let status = unsafe {
            NtQueryInformationProcess(
                h.0,
                PROCESS_COMMAND_LINE_INFORMATION,
                buf.as_mut_ptr().cast(),
                u32::try_from(buf.len() * 8).unwrap_or(0),
                &raw mut ret,
            )
        };
        if status < 0 {
            return String::new();
        }
        // SAFETY: on success the buffer starts with a UNICODE_STRING whose Buffer points into the same buffer.
        let us = unsafe { &*buf.as_ptr().cast::<UNICODE_STRING>() };
        let n = usize::from(us.Length) / 2;
        if us.Buffer.is_null() || n == 0 || n > buf.len() * 4 {
            return String::new();
        }
        // SAFETY: Buffer points at `n` UTF-16 units inside `buf` (checked against its size above).
        let units = unsafe { std::slice::from_raw_parts(us.Buffer, n) };
        String::from_utf16_lossy(units)
    }

    /// The parent chain of process `start`, nearest first (at most `depth` entries).
    #[must_use]
    pub fn parent_chain(start: u32, depth: usize) -> Vec<ProcInfo> {
        // SAFETY: plain API call.
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snap == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let snap = Handle(snap);
        let mut table: Vec<(u32, u32, String)> = Vec::new();
        // SAFETY: zeroed PROCESSENTRY32W with dwSize set is the documented way to start.
        let mut e: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
        e.dwSize = u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or(0);
        // SAFETY: valid snapshot and entry.
        let mut ok = unsafe { Process32FirstW(snap.0, &raw mut e) } != 0;
        while ok {
            table.push((
                e.th32ProcessID,
                e.th32ParentProcessID,
                from_wide_ptr(e.szExeFile.as_ptr()),
            ));
            // SAFETY: as above.
            ok = unsafe { Process32NextW(snap.0, &raw mut e) } != 0;
        }
        let mut out = Vec::new();
        let mut pid = start;
        for _ in 0..depth {
            let Some(&(_, ppid, _)) = table.iter().find(|(p, _, _)| *p == pid) else {
                break;
            };
            let Some((_, _, image)) = table.iter().find(|(p, _, _)| *p == ppid) else {
                break;
            };
            if ppid == 0 || ppid == pid {
                break;
            }
            out.push(ProcInfo {
                pid: ppid,
                image: image.clone(),
                args: command_line(ppid),
            });
            pid = ppid;
        }
        out
    }

    /// Encrypts with DPAPI: bound to the user account, with extra `entropy`, description `vaultwarden-mcp-broker`.
    ///
    /// # Errors
    /// When DPAPI fails.
    pub fn dpapi_protect(plain: &[u8], entropy: &[u8]) -> io::Result<Vec<u8>> {
        let input = blob(plain);
        let ent = blob(entropy);
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };
        let descr = wide("vaultwarden-mcp-broker");
        // SAFETY: blobs point to live slices; the output is freed below.
        let ok = unsafe {
            CryptProtectData(
                &raw const input,
                descr.as_ptr(),
                &raw const ent,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &raw mut out,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the OS filled the blob.
        let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
        // SAFETY: allocated by the OS with LocalAlloc.
        unsafe { LocalFree(out.pbData.cast()) };
        Ok(v)
    }

    /// Decrypts a DPAPI blob made by [`dpapi_protect`]; the plaintext is wiped when dropped.
    ///
    /// # Errors
    /// When the blob is damaged, made by another user, or made with other entropy.
    pub fn dpapi_unprotect(cipher: &[u8], entropy: &[u8]) -> io::Result<Zeroizing<Vec<u8>>> {
        let input = blob(cipher);
        let ent = blob(entropy);
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };
        // SAFETY: as in `dpapi_protect`.
        let ok = unsafe {
            CryptUnprotectData(
                &raw const input,
                ptr::null_mut(),
                &raw const ent,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &raw mut out,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the OS filled the blob.
        let slice = unsafe { std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize) };
        let v = Zeroizing::new(slice.to_vec());
        slice.zeroize();
        // SAFETY: allocated by the OS with LocalAlloc.
        unsafe { LocalFree(out.pbData.cast()) };
        Ok(v)
    }

    fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(b.len()).unwrap_or(0),
            pbData: b.as_ptr().cast_mut(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_the_user_made_is_not_owned_by_an_administrator() {
        let dir = std::env::temp_dir().join(format!("vwmb-owner-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("policy.json");
        std::fs::write(&f, b"{}").unwrap();
        // a process that runs as an elevated administrator (or root) owns what it makes: only the plain user is certain
        #[cfg(unix)]
        let plain_user = {
            #[allow(unsafe_code)]
            // SAFETY: geteuid has no preconditions.
            let uid = unsafe { libc::geteuid() };
            uid != 0
        };
        #[cfg(windows)]
        let plain_user = false;
        if plain_user {
            assert!(!owned_by_administrator(&f));
        }
        assert!(
            !owned_by_administrator(&dir.join("missing.json")),
            "a missing file is not trusted"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_of_root_that_nobody_else_can_write_is_trusted() {
        assert!(owned_by_administrator(std::path::Path::new("/etc/passwd")));
    }

    #[cfg(windows)]
    #[test]
    fn a_file_of_the_system_is_trusted() {
        let root = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        assert!(owned_by_administrator(
            &root.join(r"System32\drivers\etc\hosts")
        ));
    }

    fn drives() -> Vec<(char, String)> {
        vec![
            ('C', r"\Device\HarddiskVolume3".into()),
            ('D', r"\Device\HarddiskVolume30".into()),
            ('E', r"\Device\HarddiskVolume3\Mount".into()),
        ]
    }

    #[test]
    fn an_nt_path_becomes_a_drive_path_with_spaces_and_cyrillic_kept() {
        assert_eq!(
            nt_path_to_dos(
                r"\Device\HarddiskVolume3\Program Files\Брокер секретов\broker.exe",
                &drives()
            ),
            Some(PathBuf::from(
                r"C:\Program Files\Брокер секретов\broker.exe"
            ))
        );
    }

    #[test]
    fn the_device_is_matched_without_case_and_only_at_a_path_boundary() {
        let d = drives();
        assert_eq!(
            nt_path_to_dos(r"\device\HARDDISKVOLUME3\Users\A\b.exe", &d),
            Some(PathBuf::from(r"C:\Users\A\b.exe"))
        );
        // volume 30 is not volume 3 with a tail
        assert_eq!(
            nt_path_to_dos(r"\Device\HarddiskVolume30\x.exe", &d),
            Some(PathBuf::from(r"D:\x.exe"))
        );
        assert_eq!(nt_path_to_dos(r"\Device\HarddiskVolume300\x.exe", &d), None);
        // the longest device wins
        assert_eq!(
            nt_path_to_dos(r"\Device\HarddiskVolume3\Mount\x.exe", &d),
            Some(PathBuf::from(r"E:\x.exe"))
        );
        assert_eq!(
            nt_path_to_dos(r"\Device\HarddiskVolume3\Mounted\x.exe", &d),
            Some(PathBuf::from(r"C:\Mounted\x.exe"))
        );
    }

    #[test]
    fn a_device_without_a_file_or_a_path_that_is_not_a_path_gives_nothing() {
        let d = drives();
        for nt in [
            "",
            r"\Device\HarddiskVolume3",
            r"\Device\HarddiskVolume3\",
            r"\Device\Unknown\x.exe",
            "System",
            "Ж",
            "ЖЖЖЖЖЖЖЖЖЖЖЖЖЖЖЖЖЖЖЖЖЖЖЖ",
            r"\??\",
            r"\??\Volume{1234}\x.exe",
            r"\Device\Mup\",
        ] {
            assert_eq!(nt_path_to_dos(nt, &d), None, "{nt:?}");
        }
        assert_eq!(nt_path_to_dos(r"\Device\HarddiskVolume3\x.exe", &[]), None);
    }

    #[test]
    fn network_and_win32_namespace_forms() {
        let d = drives();
        assert_eq!(
            nt_path_to_dos(r"\Device\Mup\srv\share\dir\x.exe", &d),
            Some(PathBuf::from(r"\\srv\share\dir\x.exe"))
        );
        assert_eq!(
            nt_path_to_dos(r"\??\UNC\srv\share\x.exe", &d),
            Some(PathBuf::from(r"\\srv\share\x.exe"))
        );
        assert_eq!(
            nt_path_to_dos(r"\??\C:\Users\x.exe", &d),
            Some(PathBuf::from(r"C:\Users\x.exe"))
        );
    }

    #[test]
    fn a_long_path_survives_the_translation() {
        let dir = "очень длинное имя каталога ".repeat(3);
        let tail = std::iter::repeat_n(dir.trim_end(), 8)
            .collect::<Vec<_>>()
            .join(r"\");
        let nt = format!(r"\Device\HarddiskVolume3\{tail}\broker.exe");
        assert!(nt.chars().count() > 600);
        let got = nt_path_to_dos(&nt, &drives()).expect("translated");
        assert_eq!(got, PathBuf::from(format!(r"C:\{tail}\broker.exe")));
    }

    #[test]
    fn the_renamed_name_is_a_pattern() {
        assert_eq!(
            without_old_suffix("secret-broker.exe.old-1797153932746"),
            Some("secret-broker.exe")
        );
        assert_eq!(without_old_suffix("a.exe.OLD-5"), Some("a.exe"));
        for bad in [
            "a.exe",
            "a.exe.old-",
            "a.exe.old-1a",
            "a.exe.old-5.bak",
            ".old-5",
            "a.exe.old--5",
            "a.exe.new-5",
        ] {
            assert_eq!(without_old_suffix(bad), None, "{bad}");
        }
    }

    /// A folder with a program name of its own; removed at the end.
    struct Dirs(PathBuf);

    impl Dirs {
        fn new() -> Dirs {
            // A counter, not the clock: the clock of Windows ticks every few milliseconds, two tests that start in the
            // same tick would share a folder and the first one to finish would remove it under the other.
            static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let root = std::env::temp_dir().join(format!("vw-sys-test-{}-{n}", std::process::id()));
            std::fs::create_dir_all(root.join("Папка с пробелами").join("sub")).unwrap();
            std::fs::create_dir_all(root.join("other")).unwrap();
            Dirs(root)
        }
        fn dir(&self) -> PathBuf {
            self.0.join("Папка с пробелами")
        }
        fn touch(&self, p: &Path) {
            std::fs::write(p, b"x").unwrap();
        }
    }

    impl Drop for Dirs {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_client_renamed_by_an_update_is_outdated_and_nothing_else_is_admitted() {
        let t = Dirs::new();
        let dir = t.dir();
        let allowed = dir.join("secret-broker.exe");
        t.touch(&allowed);
        let check = |p: &Path| check_image(Some(p), &allowed);

        assert_eq!(check(&allowed), ImageCheck::Current);
        assert_eq!(check_image(None, &allowed), ImageCheck::Unknown);
        assert!(!ImageCheck::Unknown.admitted() && !ImageCheck::Foreign.admitted());
        assert!(ImageCheck::Current.admitted() && ImageCheck::Outdated.admitted());

        for name in [
            "secret-broker.exe.old-1797153932746",
            "secret-broker.exe.old-1",
        ] {
            let old = dir.join(name);
            t.touch(&old);
            assert_eq!(check(&old), ImageCheck::Outdated, "{name}");
        }
        // the file need not exist any more: the pattern and the folder decide
        assert_eq!(
            check(&dir.join("secret-broker.exe.old-42")),
            ImageCheck::Outdated
        );
        if cfg!(windows) {
            assert_eq!(
                check(&dir.join("SECRET-BROKER.EXE.OLD-7")),
                ImageCheck::Outdated
            );
            // a path spelled with `..` is the same folder
            assert_eq!(
                check(&dir.join("sub").join("..").join("secret-broker.exe.old-9")),
                ImageCheck::Outdated
            );
        }
        for name in [
            "secret-broker.exe.old-",
            "secret-broker.exe.old-1a",
            "secret-broker.exe.old-1.bak",
            "secret-broker.exe.new-1",
            "secret-broker.exe.bak",
            "other-broker.exe.old-1",
            "secret-broker.exe2.old-1",
            ".old-1",
        ] {
            assert_eq!(check(&dir.join(name)), ImageCheck::Foreign, "{name}");
        }
        // the same name in another folder, or in a subfolder, is not next to the program
        assert_eq!(
            check(&t.0.join("other").join("secret-broker.exe.old-1")),
            ImageCheck::Foreign
        );
        assert_eq!(
            check(&dir.join("sub").join("secret-broker.exe.old-1")),
            ImageCheck::Foreign
        );
        assert_eq!(
            check(&t.0.join("other").join("secret-broker.exe")),
            ImageCheck::Foreign
        );
    }

    #[test]
    fn a_daemon_that_runs_from_a_renamed_file_admits_the_other_renamed_files_only() {
        let t = Dirs::new();
        let allowed = t.dir().join("secret-broker.exe.old-7");
        t.touch(&allowed);
        assert_eq!(check_image(Some(&allowed), &allowed), ImageCheck::Current);
        assert_eq!(
            check_image(Some(&t.dir().join("secret-broker.exe.old-9")), &allowed),
            ImageCheck::Outdated
        );
        assert_eq!(
            check_image(Some(&t.dir().join("secret-broker.exe")), &allowed),
            ImageCheck::Foreign
        );
    }

    #[cfg(windows)]
    mod windows {
        use super::*;
        use std::process::{Child, Command, Stdio};

        fn ping() -> PathBuf {
            let root = std::env::var_os("SystemRoot")
                .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
            root.join("System32").join("PING.EXE")
        }

        /// Starts a copy of `ping` that lives about twenty seconds.
        fn run_copy(path: &Path) -> Child {
            Command::new(path)
                .args(["-n", "20", "127.0.0.1"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("a copy of ping starts")
        }

        fn stop(mut c: Child) {
            let _ = c.kill();
            let _ = c.wait();
        }

        #[test]
        fn a_process_that_ended_but_is_held_by_its_parent_is_not_alive() {
            let mut c = Command::new(ping())
                .args(["-n", "30", "127.0.0.1"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("ping starts");
            let pid = c.id();
            assert!(process_alive(pid));
            // `taskkill /F` as the installer does; `c` is not dropped: its handle keeps the ended process around
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/F"])
                .output();
            let t = std::time::Instant::now();
            while process_alive(pid) && t.elapsed() < std::time::Duration::from_secs(10) {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            assert!(!process_alive(pid), "the exit code says it ended");
            // what made the installer wait in vain: the ended process still has its image name
            assert!(
                process_image_path(pid).is_some(),
                "an ended process held by a handle still has an image name"
            );
            let _ = c.kill();
            let _ = c.wait();
        }

        #[test]
        fn the_process_table_gives_the_image_of_this_process() {
            let me = current_exe().unwrap();
            let by_table = nt_image_path(std::process::id()).expect("class 88 answers");
            assert!(same_path(&by_table, &me), "{by_table:?} vs {me:?}");
            let chain = process_image_path(std::process::id()).expect("the full path");
            assert!(same_path(&chain, &me), "{chain:?}");
        }

        #[test]
        fn a_child_process_in_a_folder_with_spaces_and_cyrillic() {
            let t = Dirs::new();
            let exe = t.dir().join("пинг копия.exe");
            std::fs::copy(ping(), &exe).unwrap();
            let child = run_copy(&exe);
            let by_table = nt_image_path(child.id());
            let chain = process_image_path(child.id());
            stop(child);
            let (by_table, chain) = (by_table.expect("class 88 answers"), chain.expect("path"));
            assert!(same_path(&by_table, &exe), "{by_table:?} vs {exe:?}");
            assert!(same_path(&chain, &exe), "{chain:?}");
            // and a renamed-aside client of the daemon in that folder is recognised from the path the OS gives
            let allowed = t.dir().join("пинг копия.exe");
            assert_eq!(check_image(Some(&by_table), &allowed), ImageCheck::Current);
        }

        #[test]
        fn a_child_process_with_a_path_longer_than_the_classic_limit() {
            let t = Dirs::new();
            let mut dir = t.0.clone();
            while dir.as_os_str().len() < 330 {
                dir.push("длинный каталог для проверки пути");
            }
            let verbatim = PathBuf::from(format!(r"\\?\{}", dir.display()));
            std::fs::create_dir_all(&verbatim).unwrap();
            let exe = verbatim.join("ping.exe");
            std::fs::copy(ping(), &exe).unwrap();
            let child = match Command::new(&exe)
                .args(["-n", "20", "127.0.0.1"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    // CreateProcess refuses a long program path without a long-path manifest: nothing to measure
                    eprintln!("skipped: a program in a long path does not start here: {e}");
                    return;
                }
            };
            let by_table = nt_image_path(child.id());
            stop(child);
            let got = by_table.expect("class 88 answers for a long path");
            assert!(got.as_os_str().len() > 300, "{got:?}");
            assert!(same_path(&got, &exe), "{got:?} vs {exe:?}");
        }

        #[test]
        fn a_child_started_through_a_junction_reports_the_real_folder() {
            let t = Dirs::new();
            let real = t.0.join("real");
            std::fs::create_dir_all(&real).unwrap();
            let exe = real.join("ping.exe");
            std::fs::copy(ping(), &exe).unwrap();
            let link = t.0.join("ссылка на каталог");
            let made = Command::new("cmd")
                .arg("/C")
                .arg("mklink")
                .arg("/J")
                .arg(&link)
                .arg(&real)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if !made.is_ok_and(|s| s.success()) {
                eprintln!("skipped: no junction could be made");
                return;
            }
            let child = run_copy(&link.join("ping.exe"));
            let got = process_image_path(child.id());
            stop(child);
            let got = got.expect("path");
            assert!(same_path(&got, &exe), "{got:?} vs {exe:?}");
            assert!(same_path(&got, &link.join("ping.exe")), "{got:?}");
        }

        #[test]
        fn processes_that_do_not_exist_give_nothing() {
            assert_eq!(process_image_path(0), None);
            assert_eq!(nt_image_path(0), None);
            // ids are multiples of four: this one is not in use and cannot be
            assert_eq!(process_image_path(u32::MAX - 3), None);
            assert_eq!(nt_image_path(u32::MAX - 3), None);
            assert_eq!(nt_image_path(2), None);
        }

        #[test]
        fn a_finished_process_gives_nothing() {
            let t = Dirs::new();
            let exe = t.dir().join("ping.exe");
            std::fs::copy(ping(), &exe).unwrap();
            let mut c = Command::new(&exe)
                .args(["-n", "1", "127.0.0.1"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let pid = c.id();
            c.wait().unwrap();
            // the id is free only when the last handle is closed
            drop(c);
            // The id of an ended process is free until another process takes it. Windows hands every inheritable
            // handle to every child, so a process that another test starts at this moment can keep the ended one
            // in the table for a while: wait until the last such handle is gone.
            let gone = |got: Option<PathBuf>| got.is_none_or(|p| !same_path(&p, &exe));
            for _ in 0..200 {
                if gone(nt_image_path(pid)) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            assert!(
                gone(nt_image_path(pid)),
                "an ended process is still named after 10 s"
            );
        }

        /// A process of the system that this user's token cannot open: the table still names its image.
        #[test]
        fn a_protected_system_process_is_named_without_opening_it() {
            let out = Command::new("tasklist")
                .args(["/FI", "IMAGENAME eq csrss.exe", "/FO", "CSV", "/NH"])
                .output();
            let Ok(out) = out else { return };
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            let pid = text
                .lines()
                .filter_map(|l| l.split(',').nth(1))
                .find_map(|f| f.trim_matches('"').parse::<u32>().ok());
            let Some(pid) = pid else {
                eprintln!("skipped: no csrss.exe in the task list");
                return;
            };
            let root = std::env::var_os("SystemRoot")
                .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
            let want = root.join("System32").join("csrss.exe");
            let by_table = nt_image_path(pid).expect("class 88 answers for a protected process");
            assert!(same_path(&by_table, &want), "{by_table:?}");
        }
    }

    /// The real calls on this machine, whatever session the test runs in (the console, a remote desktop, the
    /// service session 0 of a CI runner): they answer, and the answer is consistent. No particular session is
    /// required; `examples/session_probe.rs` prints the values.
    #[cfg(windows)]
    #[test]
    fn the_real_session_reading_is_consistent() {
        use crate::session::{Problem, Station, classify};
        let info = session_info();
        assert!(info.session_id.is_some(), "{info:?}");
        let got = classify(&info);
        if info.session_id == Some(0) {
            assert_eq!(got, Some(Problem::NoInteractiveSession), "{info:?}");
        }
        if info.station != Station::Interactive {
            assert_eq!(got, Some(Problem::NoInteractiveSession), "{info:?}");
        }
        if got.is_none() {
            assert!(info.input_desktop_open && info.session_id != Some(0));
            assert_eq!(info.state, Some(crate::session::ConnectState::Active));
        }
    }
}
