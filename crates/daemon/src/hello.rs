//! Windows backend of the user verification (docs/user-verification.md): Windows Hello through
//! `UserConsentVerifier` (a PIN, a fingerprint or a face, asked by the system itself), and where Hello is not set
//! up a message box with a challenge code on the desktop of the session of the daemon.
//!
//! The daemon runs in the session of the user (docs/sessions.md), so both appear on his screen. A process of the
//! agent cannot answer Hello without the PIN or the biometrics; it can click a message box, which is why the box
//! carries a code that has to be typed back where the request was made.

#![allow(unsafe_code)]

use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::Security::Credentials::UI::{
    UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
};
use windows::Win32::System::WinRT::{
    IUserConsentVerifierInterop, RO_INIT_MULTITHREADED, RoInitialize,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SetForegroundWindow, WINDOW_EX_STYLE, WINDOW_STYLE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{HSTRING, factory, w};
use windows_future::IAsyncOperation;

use crate::verify::{Mode, Outcome, UserVerifier, challenge_text};

/// How long an answer about Hello is reused.
const AVAILABILITY_TTL: Duration = Duration::from_secs(30);

fn init() {
    // an error here only says that the thread is initialised already
    // SAFETY: plain initialisation of the Windows Runtime on the calling thread
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
}

/// What the system says about Windows Hello for this user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HelloState {
    /// A PIN, a fingerprint or a face is set up: the system can authenticate the person.
    Ready,
    /// There is no device, no PIN or Hello is switched off by policy: the weaker dialog with a code is all there is.
    /// A remote session without a Hello device is this case (measured on Windows 11 over Remote Desktop:
    /// `DeviceNotPresent`), so there the dialog appears on the remote desktop.
    NotSetUp,
    /// The system did not give a clear answer (busy, an error): not a reason to fall back to a weaker way.
    Unknown,
}

/// Asks the system whether Windows Hello can verify this user now.
fn hello_state() -> HelloState {
    std::thread::spawn(|| {
        init();
        match UserConsentVerifier::CheckAvailabilityAsync().and_then(|op| op.join()) {
            Ok(a) if a == UserConsentVerifierAvailability::Available => HelloState::Ready,
            Ok(a)
                if a == UserConsentVerifierAvailability::DeviceNotPresent
                    || a == UserConsentVerifierAvailability::NotConfiguredForUser
                    || a == UserConsentVerifierAvailability::DisabledByPolicy =>
            {
                HelloState::NotSetUp
            }
            _ => HelloState::Unknown,
        }
    })
    .join()
    .unwrap_or(HelloState::Unknown)
}

/// The raw answer of the system about Hello, for diagnostics (`examples/session_probe.rs`).
#[must_use]
pub fn describe_availability() -> String {
    std::thread::spawn(|| {
        init();
        match UserConsentVerifier::CheckAvailabilityAsync().and_then(|op| op.join()) {
            Ok(a) => format!("{a:?}"),
            Err(e) => format!("error {e}"),
        }
    })
    .join()
    .unwrap_or_else(|_| "panic".to_string())
}

/// Shows Hello over a window of our own and waits for the answer, at most `timeout`.
fn hello_verify(reason: &str, timeout: Duration) -> Outcome {
    let reason = reason.to_string();
    let (tx, rx) = mpsc::channel::<IAsyncOperation<UserConsentVerificationResult>>();
    let (done_tx, done_rx) = mpsc::channel::<Outcome>();
    std::thread::spawn(move || {
        init();
        let outcome = (|| -> Option<Outcome> {
            // the owner of the system dialog: a window of ours that nobody sees
            // SAFETY: a window of a system class, created and destroyed on this thread
            let hwnd = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0),
                    w!("STATIC"),
                    w!("Vaultwarden MCP Broker"),
                    WINDOW_STYLE(WS_POPUP.0),
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .ok()?;
            // SAFETY: the window was just created by this thread
            let _ = unsafe { SetForegroundWindow(hwnd) };
            let r = (|| -> Option<Outcome> {
                let interop = factory::<UserConsentVerifier, IUserConsentVerifierInterop>().ok()?;
                // SAFETY: `hwnd` is a live window of this thread, the message is a valid string
                let op: IAsyncOperation<UserConsentVerificationResult> = unsafe {
                    interop.RequestVerificationForWindowAsync(hwnd, &HSTRING::from(reason))
                }
                .ok()?;
                let _ = tx.send(op.clone());
                let res = op.join().ok()?;
                Some(if res == UserConsentVerificationResult::Verified {
                    Outcome::Granted
                } else {
                    Outcome::Denied
                })
            })();
            // SAFETY: the window belongs to this thread
            let _ = unsafe { DestroyWindow(hwnd) };
            r
        })();
        let _ = done_tx.send(outcome.unwrap_or(Outcome::Failed));
    });
    let start = Instant::now();
    // the operation is handed over first so that a timeout can cancel it
    let op = rx.recv_timeout(timeout).ok();
    let left = timeout.saturating_sub(start.elapsed());
    match done_rx.recv_timeout(left) {
        Ok(o) => o,
        Err(_) => {
            if let Some(op) = op {
                let _ = op.Cancel();
            }
            Outcome::TimedOut
        }
    }
}

/// A message box with the challenge on the desktop of the session. Returns when the box is closed.
fn message_box(reason: &str, code: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW,
    };
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let text = wide(&challenge_text(reason, code));
    let title = wide("Vaultwarden MCP Broker");
    // SAFETY: both strings are NUL-terminated and live for the call; there is no owner window
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

/// Hello when it is set up, the message box with a code when the system says it is not, nothing (fail closed) when
/// the system does not say.
pub struct WindowsVerifier {
    cached: std::sync::Mutex<Option<(Instant, HelloState)>>,
}

impl WindowsVerifier {
    /// A verifier that has not looked at Hello yet.
    #[must_use]
    pub fn new() -> Self {
        WindowsVerifier {
            cached: std::sync::Mutex::new(None),
        }
    }

    fn hello(&self) -> HelloState {
        let mut c = self
            .cached
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((t, v)) = *c
            && t.elapsed() < AVAILABILITY_TTL
        {
            return v;
        }
        let v = hello_state();
        // an unclear answer is asked again next time
        *c = (v != HelloState::Unknown).then(|| (Instant::now(), v));
        v
    }
}

impl Default for WindowsVerifier {
    fn default() -> Self {
        Self::new()
    }
}

impl UserVerifier for WindowsVerifier {
    fn mode(&self) -> Option<Mode> {
        match self.hello() {
            HelloState::Ready => Some(Mode::System),
            HelloState::NotSetUp => Some(Mode::Challenge),
            HelloState::Unknown => None,
        }
    }

    fn authenticate(&self, reason: &str, timeout: Duration) -> Outcome {
        hello_verify(reason, timeout)
    }

    fn show_challenge(&self, reason: &str, code: &str, done: Box<dyn FnOnce() + Send>) {
        let (reason, code) = (reason.to_string(), code.to_string());
        std::thread::spawn(move || {
            message_box(&reason, &code);
            done();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A manual probe on a real desktop: `cargo test -p daemon --lib hello -- --ignored --nocapture`. It only asks
    /// the system whether Hello is set up; no dialog is shown.
    #[test]
    #[ignore = "needs a real desktop session"]
    fn hello_availability_probe() {
        let v = WindowsVerifier::new();
        eprintln!("Windows Hello: {:?}", v.hello());
        eprintln!("mode: {:?}", v.mode());
    }
}
