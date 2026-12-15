//! The terminal as the commands see it: a few operations that tests replace with a script. The real one reads
//! and writes the standard streams, hides the password while it is typed and knows nothing else about the
//! screen: no cursor movement, no raw mode, so it works through SSH, tmux and a narrow window.

use std::io::{self, BufRead, IsTerminal, Write};
use std::sync::mpsc;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use zeroize::Zeroizing;

/// What a read of a line brought.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// A line without its end of line.
    Text(String),
    /// The time given ran out.
    Timeout,
    /// The input is closed (the terminal went away).
    Eof,
}

/// The longest line that is read from the terminal.
pub const MAX_LINE: usize = 4096;

/// What the commands need from a terminal.
pub trait Term: Send + Sync {
    /// Standard input is a terminal.
    fn is_input_tty(&self) -> bool;
    /// Standard output is a terminal.
    fn is_output_tty(&self) -> bool;
    /// Width in characters (at least 20).
    fn width(&self) -> usize;
    /// Bold and colour may be used.
    fn color(&self) -> bool;
    /// Writes to standard output; `false` when the terminal is gone.
    fn out(&mut self, text: &str) -> bool;
    /// Writes to standard error.
    fn err(&mut self, text: &str);
    /// Reads a line, waiting at most `timeout` (`None`: as long as it takes).
    fn read_line(&mut self, timeout: Option<Duration>) -> Line;
    /// Reads a line typed without an echo (a password, a code).
    ///
    /// # Errors
    /// When there is no terminal to type on.
    fn read_secret(&mut self, prompt: &str) -> io::Result<Zeroizing<String>>;
    /// The sound that tells the person that something waits.
    fn bell(&mut self) {
        let _ = self.out("\x07");
    }
}

/// The debug switch of the tests: the standard streams are taken for a terminal. A release build ignores it.
#[must_use]
pub fn assume_tty() -> bool {
    daemon::DEV_ENV && std::env::var_os("VW_MCP_BROKER_ASSUME_TTY").is_some_and(|v| !v.is_empty())
}

/// The standard streams.
pub struct StdTerm {
    assume_tty: bool,
    color: bool,
    width: usize,
    lines: Option<Mutex<mpsc::Receiver<Option<String>>>>,
}

impl Default for StdTerm {
    fn default() -> Self {
        StdTerm::new()
    }
}

impl StdTerm {
    /// The standard streams of this process.
    #[must_use]
    pub fn new() -> Self {
        let out_tty = io::stdout().is_terminal();
        let vt = out_tty && console::enable_vt();
        let color = vt && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
        let cols = console::width().or_else(|| {
            std::env::var("COLUMNS")
                .ok()
                .and_then(|c| c.trim().parse::<usize>().ok())
        });
        StdTerm {
            assume_tty: assume_tty(),
            color,
            width: cols.unwrap_or(80).max(20),
            lines: None,
        }
    }

    /// A reader thread that hands the lines over, so that a wait can have a limit. Started on first use: a
    /// thread that waits in a read must not compete with the hidden input of a password.
    fn reader(&mut self) -> &Mutex<mpsc::Receiver<Option<String>>> {
        self.lines.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let stdin = io::stdin();
                loop {
                    let mut buf = Vec::new();
                    match stdin
                        .lock()
                        .take(MAX_LINE as u64)
                        .read_until(b'\n', &mut buf)
                    {
                        Ok(0) | Err(_) => {
                            let _ = tx.send(None);
                            return;
                        }
                        Ok(_) => {
                            let s = String::from_utf8_lossy(&buf)
                                .trim_end_matches(['\r', '\n'])
                                .to_string();
                            if tx.send(Some(s)).is_err() {
                                return;
                            }
                        }
                    }
                }
            });
            Mutex::new(rx)
        })
    }
}

use std::io::Read as _;

impl Term for StdTerm {
    fn is_input_tty(&self) -> bool {
        self.assume_tty || io::stdin().is_terminal()
    }

    fn is_output_tty(&self) -> bool {
        self.assume_tty || io::stdout().is_terminal()
    }

    fn width(&self) -> usize {
        self.width
    }

    fn color(&self) -> bool {
        self.color
    }

    fn out(&mut self, text: &str) -> bool {
        let mut o = io::stdout().lock();
        o.write_all(text.as_bytes()).is_ok() && o.flush().is_ok()
    }

    fn err(&mut self, text: &str) {
        let mut e = io::stderr().lock();
        let _ = e.write_all(text.as_bytes());
        let _ = e.flush();
    }

    fn read_line(&mut self, timeout: Option<Duration>) -> Line {
        if self.lines.is_none() && timeout.is_none() {
            // a plain blocking read: nothing else reads the input meanwhile
            let mut buf = Vec::new();
            return match io::stdin()
                .lock()
                .take(MAX_LINE as u64)
                .read_until(b'\n', &mut buf)
            {
                Ok(0) | Err(_) => Line::Eof,
                Ok(_) => Line::Text(
                    String::from_utf8_lossy(&buf)
                        .trim_end_matches(['\r', '\n'])
                        .to_string(),
                ),
            };
        }
        let rx = self.reader().lock().unwrap_or_else(PoisonError::into_inner);
        let got = match timeout {
            Some(t) => rx.recv_timeout(t),
            None => rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected),
        };
        match got {
            Ok(Some(s)) => Line::Text(s),
            Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => Line::Eof,
            Err(mpsc::RecvTimeoutError::Timeout) => Line::Timeout,
        }
    }

    fn read_secret(&mut self, prompt: &str) -> io::Result<Zeroizing<String>> {
        if !self.is_input_tty() {
            return Err(io::Error::other("no terminal"));
        }
        rpassword::prompt_password(prompt).map(Zeroizing::new)
    }
}

/// The console of Windows: the escape sequences of colour and the width of the window.
mod console {
    #[cfg(windows)]
    #[allow(unsafe_code)]
    mod imp {
        use windows_sys::Win32::System::Console::{
            CONSOLE_SCREEN_BUFFER_INFO, ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode,
            GetConsoleScreenBufferInfo, GetStdHandle, STD_OUTPUT_HANDLE, SetConsoleMode,
        };

        /// Turns on the escape sequences of the output console; `false` when it is not a console.
        pub fn enable_vt() -> bool {
            // SAFETY: plain calls on the standard output handle with a valid out-pointer.
            unsafe {
                let h = GetStdHandle(STD_OUTPUT_HANDLE);
                let mut mode = 0u32;
                if h.is_null() || GetConsoleMode(h, &raw mut mode) == 0 {
                    return false;
                }
                mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0
                    || SetConsoleMode(h, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
            }
        }

        /// Width of the console window.
        pub fn width() -> Option<usize> {
            // SAFETY: the structure is plain data that the call fills.
            unsafe {
                let h = GetStdHandle(STD_OUTPUT_HANDLE);
                let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
                if h.is_null() || GetConsoleScreenBufferInfo(h, &raw mut info) == 0 {
                    return None;
                }
                let w = i32::from(info.srWindow.Right) - i32::from(info.srWindow.Left) + 1;
                usize::try_from(w).ok().filter(|w| *w > 0)
            }
        }
    }

    #[cfg(not(windows))]
    #[allow(unsafe_code)]
    mod imp {
        /// Terminals of Unix take escape sequences.
        pub fn enable_vt() -> bool {
            true
        }

        /// Width of the terminal on standard output (`TIOCGWINSZ`); `None` when it is not a terminal.
        pub fn width() -> Option<usize> {
            // SAFETY: an all-zero `winsize` is a valid value of this plain C structure.
            let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
            // SAFETY: `TIOCGWINSZ` writes one `winsize` through the pointer, which is valid for the call.
            let rc = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &raw mut ws) };
            (rc == 0 && ws.ws_col > 0).then(|| usize::from(ws.ws_col))
        }
    }

    pub use imp::{enable_vt, width};
}
