//! The installer of vaultwarden-mcp-broker: copies the program, starts the daemon, sets up autostart and the uninstall
//! entry, connects agents through their official CLIs (Agent Hub: a ready entry and a status by its registry cache), wraps other MCP servers, removes everything again.
//! Used by `crates/broker` (the commands) and plugged into the daemon (the window).

pub mod agents;
pub mod autostart;
pub mod cli;
pub mod config;
pub mod console;
pub mod hub;
pub mod lifecycle;
pub mod manager;
pub mod registry;
pub mod release;
pub mod shortcut;
pub mod update;
pub mod wrap;

pub use config::Config;
pub use manager::Manager;
