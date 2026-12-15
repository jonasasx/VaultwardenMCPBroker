//! Whether the session of the daemon can show something to a person (docs/user-verification.md).
//!
//! The daemon asks the person on the screen of its own session, so the question is: is this session one where
//! somebody can see and answer a window now? That is the case for the console session **and for a remote one**
//! (Remote Desktop, Azure Virtual Desktop, Citrix, a cloud PC): what matters is that the session is interactive
//! (not the service session 0, attached to `WinSta0`), active (somebody is connected to it) and not locked (its
//! input desktop is the one of the user). Whether the session happens to be the physical console is not a
//! criterion: a person who works over Remote Desktop has no console user at all.
//!
//! The reading of the system ([`SessionInfo`]) is separate from the decision ([`classify`]), so that the decision is
//! a pure function that every platform tests with a table; the real calls (`sys::session_info`) are Windows only.

/// The connection state of a Windows session (`WTS_CONNECTSTATE_CLASS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectState {
    /// A user is logged on and connected: the session is in use (`WTSActive`).
    Active,
    /// A client is connected but nobody is logged on yet (`WTSConnected`).
    Connected,
    /// The session is being connected (`WTSConnectQuery`).
    ConnectQuery,
    /// The session shadows another one (`WTSShadow`).
    Shadow,
    /// The session is logged on but its client has gone: nobody sees it (`WTSDisconnected`).
    Disconnected,
    /// Waiting for a client, `WTSIdle`, `WTSListen`, `WTSReset`, `WTSDown`, `WTSInit` and unknown values.
    Other,
}

impl ConnectState {
    /// The value of `WTS_CONNECTSTATE_CLASS`.
    #[must_use]
    pub fn from_wts(v: i32) -> Self {
        match v {
            0 => ConnectState::Active,
            1 => ConnectState::Connected,
            2 => ConnectState::ConnectQuery,
            3 => ConnectState::Shadow,
            4 => ConnectState::Disconnected,
            _ => ConnectState::Other,
        }
    }
}

/// The window station of the process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    /// `WinSta0`: the interactive window station of the session, the only one that has a screen and input.
    Interactive,
    /// Another window station (a service's own, `Service-0x0-3e7$`): no screen.
    Other,
    /// The name could not be read.
    Unknown,
}

/// What the system says about the session of this process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionInfo {
    /// The session id of the process (`ProcessIdToSessionId`); `None`: unreadable.
    pub session_id: Option<u32>,
    /// The connection state of that session; `None`: unreadable.
    pub state: Option<ConnectState>,
    /// The window station of the process.
    pub station: Station,
    /// Whether the input desktop could be opened (`OpenInputDesktop`): it is the desktop of the user when the
    /// session is unlocked, and the secure desktop (which a process of the user cannot open) when it is locked or a
    /// credential prompt is up.
    pub input_desktop_open: bool,
    /// Whether the session is a remote one (`SM_REMOTESESSION`). Only reported: it never decides.
    pub remote: bool,
}

/// Why a person cannot be asked in this session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The session is not an interactive one: the service session 0, another window station than `WinSta0`, or
    /// the system did not say (fail closed).
    NoInteractiveSession,
    /// The session is logged on but nobody is connected to it.
    Disconnected,
    /// The session is locked (the input desktop is not the one of the user).
    Locked,
}

impl Problem {
    /// The word for the status of the daemon.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Problem::NoInteractiveSession => "no_interactive_session",
            Problem::Disconnected => "disconnected",
            Problem::Locked => "locked",
        }
    }
}

/// Decides: `None` when a person can see and answer a window in this session now, otherwise why not. Everything
/// that is not clearly good counts as bad (fail closed).
#[must_use]
pub fn classify(info: &SessionInfo) -> Option<Problem> {
    // session 0 is the service session (no desktop for a person); an unreadable id gives no proof of anything
    if !matches!(info.session_id, Some(id) if id != 0) {
        return Some(Problem::NoInteractiveSession);
    }
    if info.station != Station::Interactive {
        return Some(Problem::NoInteractiveSession);
    }
    match info.state {
        Some(ConnectState::Active) => {}
        // disconnected, or connected without a logon, shadowing, being connected, idle, listening
        Some(_) => return Some(Problem::Disconnected),
        None => return Some(Problem::NoInteractiveSession),
    }
    if !info.input_desktop_open {
        return Some(Problem::Locked);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good() -> SessionInfo {
        SessionInfo {
            session_id: Some(1),
            state: Some(ConnectState::Active),
            station: Station::Interactive,
            input_desktop_open: true,
            remote: false,
        }
    }

    #[test]
    fn the_session_table() {
        let remote = SessionInfo {
            remote: true,
            session_id: Some(2),
            ..good()
        };
        let cases: Vec<(&str, SessionInfo, Option<Problem>)> = vec![
            ("console session", good(), None),
            // the report of 0.2.2: Remote Desktop, no console user, the daemon in an active session 1
            ("remote desktop, active", remote, None),
            (
                "remote desktop, another user at the console",
                SessionInfo {
                    session_id: Some(3),
                    ..remote
                },
                None,
            ),
            (
                "disconnected",
                SessionInfo {
                    state: Some(ConnectState::Disconnected),
                    input_desktop_open: false,
                    ..remote
                },
                Some(Problem::Disconnected),
            ),
            (
                "disconnected, even when the desktop opens",
                SessionInfo {
                    state: Some(ConnectState::Disconnected),
                    ..good()
                },
                Some(Problem::Disconnected),
            ),
            (
                "locked",
                SessionInfo {
                    input_desktop_open: false,
                    ..good()
                },
                Some(Problem::Locked),
            ),
            (
                "locked, remote",
                SessionInfo {
                    input_desktop_open: false,
                    ..remote
                },
                Some(Problem::Locked),
            ),
            (
                "service session 0",
                SessionInfo {
                    session_id: Some(0),
                    ..good()
                },
                Some(Problem::NoInteractiveSession),
            ),
            (
                "service session 0, everything else looks fine",
                SessionInfo {
                    session_id: Some(0),
                    state: Some(ConnectState::Active),
                    station: Station::Interactive,
                    input_desktop_open: true,
                    remote: false,
                },
                Some(Problem::NoInteractiveSession),
            ),
            (
                "no WinSta0",
                SessionInfo {
                    station: Station::Other,
                    ..good()
                },
                Some(Problem::NoInteractiveSession),
            ),
            (
                "window station unreadable",
                SessionInfo {
                    station: Station::Unknown,
                    ..good()
                },
                Some(Problem::NoInteractiveSession),
            ),
            (
                "session id unreadable",
                SessionInfo {
                    session_id: None,
                    ..good()
                },
                Some(Problem::NoInteractiveSession),
            ),
            (
                "state unreadable",
                SessionInfo {
                    state: None,
                    ..good()
                },
                Some(Problem::NoInteractiveSession),
            ),
            (
                "connected, nobody logged on",
                SessionInfo {
                    state: Some(ConnectState::Connected),
                    ..good()
                },
                Some(Problem::Disconnected),
            ),
            (
                "idle or listening",
                SessionInfo {
                    state: Some(ConnectState::Other),
                    ..good()
                },
                Some(Problem::Disconnected),
            ),
        ];
        for (name, info, want) in cases {
            assert_eq!(classify(&info), want, "{name}: {info:?}");
        }
    }

    #[test]
    fn remote_is_reported_and_never_decides() {
        for remote in [false, true] {
            let info = SessionInfo { remote, ..good() };
            assert_eq!(classify(&info), None, "remote={remote}");
        }
    }

    #[test]
    fn wts_states_map() {
        assert_eq!(ConnectState::from_wts(0), ConnectState::Active);
        assert_eq!(ConnectState::from_wts(1), ConnectState::Connected);
        assert_eq!(ConnectState::from_wts(4), ConnectState::Disconnected);
        assert_eq!(ConnectState::from_wts(9), ConnectState::Other);
        assert_eq!(ConnectState::from_wts(-1), ConnectState::Other);
    }
}
