//! Access rights of a file written by `write_file`: only the current user may read or change it.
//!
//! Windows: a protected DACL "full control for the current user", no inheritance (the file would otherwise
//! carry the rights of its folder). Unix: the file is created with mode 0600, nothing to do here.
//!
//! The only `unsafe` code of the crate besides `proc`: calls into the Windows security API with pointers that
//! this module creates and frees itself.

#![allow(unsafe_code)]

use std::io;
use std::path::Path;

/// Restricts `path` (a file) to the current user.
///
/// # Errors
/// When the rights cannot be built or applied.
pub fn restrict_to_owner(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        win::restrict_to_owner(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Ok(())
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SE_FILE_OBJECT, SetNamedSecurityInfoW,
    };
    use windows_sys::Win32::Security::{
        ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetTokenInformation,
        PROTECTED_DACL_SECURITY_INFORMATION, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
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
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) })
    }

    fn current_user_sid() -> io::Result<String> {
        let mut token: HANDLE = ptr::null_mut();
        // SAFETY: the out-pointer is valid.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut len = 0u32;
        // SAFETY: the first call only asks for the size.
        unsafe { GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &raw mut len) };
        let result = (|| {
            if len == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut buf = vec![0u8; len as usize];
            // SAFETY: the buffer has `len` bytes.
            if unsafe {
                GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &raw mut len)
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the buffer starts with a TOKEN_USER; the read is unaligned-safe.
            let tu = unsafe { ptr::read_unaligned(buf.as_ptr().cast::<TOKEN_USER>()) };
            let mut s: *mut u16 = ptr::null_mut();
            // SAFETY: the SID points into `buf`, which is alive.
            if unsafe { ConvertSidToStringSidW(tu.User.Sid, &raw mut s) } == 0 {
                return Err(io::Error::last_os_error());
            }
            let out = from_wide_ptr(s);
            // SAFETY: allocated by the OS with LocalAlloc.
            unsafe { LocalFree(s.cast()) };
            Ok(out)
        })();
        // SAFETY: the token handle was opened above and is closed once.
        unsafe { CloseHandle(token) };
        result
    }

    pub fn restrict_to_owner(path: &Path) -> io::Result<()> {
        let sid = current_user_sid()?;
        let sddl = wide(std::ffi::OsStr::new(&format!("D:P(A;;FA;;;{sid})")));
        let mut sd: *mut c_void = ptr::null_mut();
        // SAFETY: valid string and out-pointer; revision 1 is SDDL_REVISION_1.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                1,
                &raw mut sd,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let result = (|| {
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
            let wp = wide(path.as_os_str());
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
        })();
        // SAFETY: allocated by the OS with LocalAlloc.
        unsafe { LocalFree(sd) };
        result
    }
}
