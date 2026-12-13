//! Process trees: starting a child so that the whole tree can be killed.
//!
//! This is the only module of the crate with `unsafe` code. The unsafe blocks are calls into the Windows
//! Job Object API (and `kill(2)` on Unix) with handles and process ids that this module itself creates; each
//! block states what it relies on.
//!
//! Windows: a child is created suspended, put into a Job Object, then resumed, so that no grandchild can be
//! started outside the job. The job can be configured to kill everything when its handle closes, which also
//! happens when the broker itself is killed. Unix: the child leads a new process group and the group is killed.

#![allow(unsafe_code)]

use tokio::process::{Child, Command};

#[cfg(windows)]
pub use win::ProcGroup;

#[cfg(unix)]
pub use unix::ProcGroup;

/// `CREATE_NO_WINDOW`.
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Keeps a helper process (git, taskkill) from opening a console window.
pub fn hide_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::process::Stdio;

    use tokio::process::{Child, Command};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };

    use super::CREATE_NO_WINDOW;

    const CREATE_SUSPENDED: u32 = 0x4;

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtResumeProcess(process: HANDLE) -> i32;
    }

    /// A Job Object holding one child and its descendants.
    pub struct ProcGroup {
        job: usize,
        suspended: bool,
        attached: bool,
        pid: u32,
        done: bool,
    }

    impl ProcGroup {
        /// Creates the group. With `kill_on_close` every process in it dies when the group is dropped or the
        /// broker process ends.
        #[must_use]
        pub fn new(kill_on_close: bool) -> Self {
            // SAFETY: both arguments are optional and null; the result is a new handle owned by this value.
            let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) } as usize;
            if job != 0 && kill_on_close {
                // SAFETY: an all-zero JOBOBJECT_EXTENDED_LIMIT_INFORMATION is a valid initial value.
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                // SAFETY: `job` is the live handle created above; `info` outlives the call and its size is passed.
                unsafe {
                    SetInformationJobObject(
                        job as HANDLE,
                        JobObjectExtendedLimitInformation,
                        std::ptr::from_ref(&info).cast::<c_void>(),
                        u32::try_from(std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
                            .unwrap_or(0),
                    );
                }
            }
            ProcGroup {
                job,
                suspended: false,
                attached: false,
                pid: 0,
                done: false,
            }
        }

        /// Configures the command: no console window, and start suspended when a job is available.
        pub fn prepare(&mut self, cmd: &mut Command) {
            let mut flags = CREATE_NO_WINDOW;
            if self.job != 0 {
                flags |= CREATE_SUSPENDED;
                self.suspended = true;
            }
            cmd.creation_flags(flags);
            cmd.kill_on_drop(true);
        }

        /// Puts the started child into the job and lets it run.
        pub fn attach(&mut self, child: &Child) {
            self.pid = child.id().unwrap_or(0);
            let Some(handle) = child.raw_handle() else {
                return;
            };
            if self.job != 0 {
                // SAFETY: both handles are live: the job is owned by `self`, the process handle by `child`.
                if unsafe { AssignProcessToJobObject(self.job as HANDLE, handle as HANDLE) } != 0 {
                    self.attached = true;
                }
            }
            if self.suspended {
                // SAFETY: `handle` is the live process handle of `child`, which was created suspended by us.
                unsafe {
                    NtResumeProcess(handle as HANDLE);
                }
            }
        }

        /// Kills the whole tree.
        pub fn kill(&self) {
            if self.attached {
                // SAFETY: the job handle is live while `self` exists.
                unsafe {
                    TerminateJobObject(self.job as HANDLE, 1);
                }
            } else if self.pid != 0 {
                let mut tk = std::process::Command::new("taskkill");
                tk.args(["/PID", &self.pid.to_string(), "/T", "/F"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                std::os::windows::process::CommandExt::creation_flags(&mut tk, CREATE_NO_WINDOW);
                let _ = tk.status();
            }
        }

        /// The child finished normally: dropping the group no longer kills the tree.
        pub fn mark_done(&mut self) {
            self.done = true;
        }
    }

    impl Drop for ProcGroup {
        fn drop(&mut self) {
            if !self.done {
                self.kill();
            }
            if self.job != 0 {
                // SAFETY: the handle was created by `new` and is closed exactly once, here.
                unsafe {
                    CloseHandle(self.job as HANDLE);
                }
            }
        }
    }
}

#[cfg(unix)]
mod unix {
    use tokio::process::{Child, Command};

    /// A process group led by the child.
    pub struct ProcGroup {
        pid: Option<u32>,
        done: bool,
    }

    impl ProcGroup {
        /// Creates the group. `kill_on_close` has no effect on Unix: a hard kill of the broker does not take
        /// the child with it.
        #[must_use]
        pub fn new(_kill_on_close: bool) -> Self {
            ProcGroup {
                pid: None,
                done: false,
            }
        }

        /// Makes the child the leader of a new process group.
        pub fn prepare(&mut self, cmd: &mut Command) {
            cmd.process_group(0);
            cmd.kill_on_drop(true);
        }

        /// Remembers the group id.
        pub fn attach(&mut self, child: &Child) {
            self.pid = child.id();
        }

        /// Kills the whole group.
        pub fn kill(&self) {
            if let Some(pid) = self.pid.and_then(|p| i32::try_from(p).ok()) {
                // SAFETY: `kill` with a negative pid signals the process group that this value created with
                // `process_group(0)`; no memory is involved.
                unsafe {
                    libc::kill(-pid, libc::SIGKILL);
                }
            }
        }

        /// The child finished normally.
        pub fn mark_done(&mut self) {
            self.done = true;
        }
    }

    impl Drop for ProcGroup {
        fn drop(&mut self) {
            if !self.done {
                self.kill();
            }
        }
    }
}

/// A started child and the group it belongs to.
pub struct Started {
    /// The process.
    pub child: Child,
    /// Its group.
    pub group: ProcGroup,
}

/// Spawns `cmd` inside a new group.
///
/// # Errors
/// The spawn error.
pub fn spawn_in_group(mut cmd: Command, kill_on_close: bool) -> std::io::Result<Started> {
    let mut group = ProcGroup::new(kill_on_close);
    group.prepare(&mut cmd);
    let child = cmd.spawn()?;
    group.attach(&child);
    Ok(Started { child, group })
}
