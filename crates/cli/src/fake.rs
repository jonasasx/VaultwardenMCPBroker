//! A scripted terminal for the tests: lines the person "types", everything the commands print, and switches for
//! the cases of a real terminal that go wrong (no terminal, a narrow window, a closed connection).

use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use zeroize::Zeroizing;

use crate::term::{Line, Term};

#[derive(Default)]
struct State {
    input: VecDeque<Line>,
    secrets: VecDeque<String>,
    out: String,
    err: String,
    in_tty: bool,
    out_tty: bool,
    width: usize,
    color: bool,
    /// The terminal is gone: writing fails and reading gives the end of input.
    closed: bool,
    /// Prompts of `read_secret`, in order (the typed text never appears here or in the output).
    prompts: Vec<String>,
    /// Calls of `read_line` with a time limit that found nothing.
    idle_polls: usize,
}

/// The test's handle to a [`FakeTerm`]: types lines, reads what was printed, breaks the terminal.
#[derive(Clone, Default)]
pub struct FakeIo(Arc<Mutex<State>>);

impl FakeIo {
    fn st(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The person types a line.
    pub fn type_line(&self, s: &str) {
        self.st().input.push_back(Line::Text(s.to_string()));
    }

    /// The person types a password or a code on the hidden input.
    pub fn type_secret(&self, s: &str) {
        self.st().secrets.push_back(s.to_string());
    }

    /// The input is closed after the lines typed so far.
    pub fn close_input(&self) {
        self.st().input.push_back(Line::Eof);
    }

    /// The whole terminal goes away: no more input, writes fail.
    pub fn disconnect(&self) {
        self.st().closed = true;
    }

    /// Everything printed to standard output.
    #[must_use]
    pub fn output(&self) -> String {
        self.st().out.clone()
    }

    /// Everything printed to standard error.
    #[must_use]
    pub fn errors(&self) -> String {
        self.st().err.clone()
    }

    /// Output and errors together (what is on the screen).
    #[must_use]
    pub fn screen(&self) -> String {
        let s = self.st();
        format!("{}{}", s.out, s.err)
    }

    /// The prompts shown for hidden input.
    #[must_use]
    pub fn prompts(&self) -> Vec<String> {
        self.st().prompts.clone()
    }

    /// Forgets the output printed so far.
    pub fn clear(&self) {
        let mut s = self.st();
        s.out.clear();
        s.err.clear();
    }

    /// How many times a timed read found no input.
    #[must_use]
    pub fn idle_polls(&self) -> usize {
        self.st().idle_polls
    }

    /// Lines typed and not read yet.
    #[must_use]
    pub fn pending_lines(&self) -> usize {
        self.st().input.len()
    }
}

/// A terminal driven by a [`FakeIo`].
pub struct FakeTerm(FakeIo);

impl FakeTerm {
    /// A terminal that is one (input and output), 80 characters wide, without colour; and its handle.
    #[must_use]
    pub fn new() -> (FakeTerm, FakeIo) {
        let io = FakeIo::default();
        {
            let mut s = io.st();
            s.in_tty = true;
            s.out_tty = true;
            s.width = 80;
        }
        (FakeTerm(io.clone()), io)
    }

    /// Like [`FakeTerm::new`] with the given properties.
    #[must_use]
    pub fn with(in_tty: bool, out_tty: bool, width: usize, color: bool) -> (FakeTerm, FakeIo) {
        let (t, io) = FakeTerm::new();
        {
            let mut s = io.st();
            s.in_tty = in_tty;
            s.out_tty = out_tty;
            s.width = width;
            s.color = color;
        }
        (t, io)
    }
}

impl Term for FakeTerm {
    fn is_input_tty(&self) -> bool {
        self.0.st().in_tty
    }

    fn is_output_tty(&self) -> bool {
        self.0.st().out_tty
    }

    fn width(&self) -> usize {
        self.0.st().width.max(20)
    }

    fn color(&self) -> bool {
        self.0.st().color
    }

    fn out(&mut self, text: &str) -> bool {
        let mut s = self.0.st();
        if s.closed {
            return false;
        }
        s.out.push_str(text);
        true
    }

    fn err(&mut self, text: &str) {
        let mut s = self.0.st();
        if !s.closed {
            s.err.push_str(text);
        }
    }

    fn read_line(&mut self, timeout: Option<Duration>) -> Line {
        let next = {
            let mut s = self.0.st();
            if s.closed {
                return Line::Eof;
            }
            s.input.pop_front()
        };
        if let Some(l) = next {
            // a real terminal echoes the end of the line the person typed
            if matches!(l, Line::Text(_)) {
                self.0.st().out.push('\n');
            }
            return l;
        }
        match timeout {
            Some(t) => {
                self.0.st().idle_polls += 1;
                std::thread::sleep(t.min(Duration::from_millis(20)));
                Line::Timeout
            }
            // a script that ran out while the command still asks: the input is over
            None => Line::Eof,
        }
    }

    fn read_secret(&mut self, prompt: &str) -> io::Result<Zeroizing<String>> {
        let mut s = self.0.st();
        if !s.in_tty || s.closed {
            return Err(io::Error::other("no terminal"));
        }
        s.prompts.push(prompt.to_string());
        s.out.push_str(prompt);
        s.secrets
            .pop_front()
            .map(Zeroizing::new)
            .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "end of input"))
    }
}
