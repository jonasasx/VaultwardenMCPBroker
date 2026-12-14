//! Smoke run of the native notification: shows the "The agent is waiting for your answer" balloon once and waits for a
//! click (printing what the click did) or for the end of the balloon's lifetime. It touches no daemon, no data
//! directory and no settings: a bare `Window` with a recording opener.
//!
//! ```text
//! cargo run -p daemon --example notify_smoke [-- SECONDS]
//! ```

#![allow(missing_docs, clippy::print_stdout)]

use std::sync::Arc;
use std::time::Duration;

use daemon::clock::SystemClock;
use daemon::window::{Opener, SystemNotifier, Window};

struct Print;

impl Opener for Print {
    fn open(&self, url: &str) {
        // the token is a throw-away of this process; show only the shape
        let shape = url.split('#').next().unwrap_or("");
        println!("click -> the browser would open {shape}#token=…&view=approvals");
    }
}

fn main() {
    let secs: u64 = std::env::args()
        .nth(1)
        .and_then(|v| v.parse().ok())
        .unwrap_or(35);
    let window = Arc::new(Window::new(Arc::new(SystemClock), Arc::new(Print)));
    window.set_port(47_999);
    window.set_notifier(Arc::new(SystemNotifier));
    let shown = window.notify_pending("claude-code", "Tracker PAT");
    println!("notification requested: {shown}");
    std::thread::sleep(Duration::from_secs(secs));
    println!("done");
}
