//! Running the official CLI of an agent: no shell, fixed arguments, a time limit, a capped and cleaned output.

use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const MAX_OUTPUT: u64 = 64 * 1024;

/// What a CLI printed and how it ended.
#[derive(Debug, Clone, Default)]
pub struct CliOutput {
    /// Exit code; `None` when it was killed.
    pub code: Option<i32>,
    /// Standard output (capped).
    pub stdout: String,
    /// Standard error (capped).
    pub stderr: String,
    /// The time limit was hit and the process was killed.
    pub timed_out: bool,
}

impl CliOutput {
    /// Exited with code 0.
    #[must_use]
    pub fn success(&self) -> bool {
        self.code == Some(0) && !self.timed_out
    }
}

fn drain<R: Read + Send + 'static>(r: R) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = r.take(MAX_OUTPUT).read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    })
}

/// Starts the command; a file that another process has open for writing at this moment ("text file busy", an
/// agent that is being updated, or a copy of the file that has just been written while a thread of this process
/// forks) is tried again a few times.
fn spawn_retrying(cmd: &mut Command) -> io::Result<std::process::Child> {
    let mut tries = 0;
    loop {
        match cmd.spawn() {
            Err(e) if e.kind() == io::ErrorKind::ExecutableFileBusy && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            r => return r,
        }
    }
}

/// Runs `exe args…` without a window and waits at most `timeout`.
///
/// # Errors
/// When the process cannot be started (or the arguments cannot be passed to a batch file safely).
pub fn run(exe: &Path, args: &[String], timeout: Duration) -> io::Result<CliOutput> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = spawn_retrying(&mut cmd)?;
    let out = child.stdout.take().map(drain);
    let err = child.stderr.take().map(drain);
    let start = Instant::now();
    let mut timed_out = false;
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break Some(s);
        }
        if start.elapsed() >= timeout {
            timed_out = true;
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let join = |h: Option<std::thread::JoinHandle<String>>| {
        h.and_then(|h| h.join().ok()).unwrap_or_default()
    };
    Ok(CliOutput {
        code: status.and_then(|s| s.code()),
        stdout: join(out),
        stderr: join(err),
        timed_out,
    })
}

/// Output that is safe to show in the window: no escape sequences and control characters, one line, at most
/// 300 characters, the profile directory replaced by `~`.
#[must_use]
pub fn sanitize(s: &str, home: &Path) -> String {
    let mut text = s.to_string();
    let h = home.to_string_lossy();
    if h.len() > 3 {
        text = text.replace(h.as_ref(), "~");
        text = text.replace(&h.replace('\\', "/"), "~");
    }
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // CSI: ESC [ … final byte
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            }
            continue;
        }
        if c.is_control() {
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut cut: String = collapsed.chars().take(300).collect();
    if collapsed.chars().count() > 300 {
        cut.push('…');
    }
    cut
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_cleans() {
        let home = Path::new(r"C:\Users\user");
        let s = sanitize(
            "\u{1b}[31mошибка\u{1b}[0m в C:\\Users\\user\\x\r\n\tвторая\u{7}",
            home,
        );
        assert_eq!(s, "ошибка в ~\\x вторая");
        let long = "я".repeat(500);
        assert_eq!(sanitize(&long, home).chars().count(), 301);
    }
}
