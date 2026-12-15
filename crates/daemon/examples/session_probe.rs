//! Prints what the daemon sees about its session and what the verification would do here. It asks nothing, shows
//! nothing and touches no data: a manual check for a remote desktop, a locked or a disconnected session
//! (docs/user-verification.md).
//!
//! ```text
//! cargo run -p daemon --example session_probe
//! ```

#![allow(missing_docs, clippy::print_stdout)]

fn main() {
    #[cfg(windows)]
    {
        use daemon::verify::UserVerifier;
        let info = daemon::sys::session_info();
        println!("session_info: {info:?}");
        println!("classify: {:?}", daemon::session::classify(&info));
        println!(
            "hello availability: {}",
            daemon::hello::describe_availability()
        );
        let v = daemon::hello::WindowsVerifier::new();
        println!("backend mode: {:?}", v.mode());
    }
    #[cfg(not(windows))]
    {
        println!("session_problem: {:?}", daemon::sys::session_problem());
        println!("graphical_session: {}", daemon::sys::graphical_session());
    }
}
