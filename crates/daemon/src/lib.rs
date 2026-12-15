#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

//! The vaultwarden-mcp-broker daemon as a library.
//!
//! One daemon per user holds the unlocked vault. Lightweight MCP clients (`vaultwarden-mcp-broker mcp`, `wrap`) ask it
//! for values over a local IPC channel (a named pipe with a DACL, or a 0600 Unix socket) and the management
//! window talks to it over `127.0.0.1` HTTP. See `docs/daemon.md` and `docs/daemon-api.md`.

/// This build has the debug switches (environment variables that move state, `login_token`, the
/// `--no-browser` address of `open`): a development build or a test. The broker binary asks this, so that one
/// switch (the feature `dev-env` of this crate) decides for all of them. A release build is `false`.
pub const DEV_ENV: bool = cfg!(any(test, feature = "dev-env"));

pub mod agent;
pub mod allow_all;
pub mod app;
pub mod approvals;
pub mod assets;
pub mod audit;
pub mod cli_api;
pub mod client;
pub mod clock;
pub mod daemon;
pub mod fsutil;
pub mod gate;
#[cfg(windows)]
pub mod hello;
pub mod http;
pub mod http_integrations;
pub mod integrations;
pub mod integrity;
pub mod ipc;
pub mod ipc_server;
#[cfg(unix)]
pub mod keystore;
pub mod lang;
pub mod paths;
pub mod protector;
pub mod proto;
pub mod session;
pub mod session_store;
pub mod settings;
pub mod sys;
pub mod updates;
pub mod vault;
pub mod verify;
pub mod window;

pub use client::{
    CallError, ClientConfig, DaemonApprover, DaemonAuditor, DaemonClient, DaemonDecisions,
    DaemonResolver, DaemonSettings, SpawnSpec,
};
pub use daemon::{Daemon, DaemonConfig, StartError};
pub use lang::{init_language, init_language_in};
pub use paths::Paths;
