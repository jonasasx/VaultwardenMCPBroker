//! Engine of the Vaultwarden MCP broker: placeholders, output scrubbing, approvals, audit, the tools `http_request`,
//! `exec` and `write_file`, the MCP server and the wrap shell.
//!
//! The outside world (secret source, approval window, audit, decision store, settings) is plugged in through the
//! traits [`Resolver`], [`Approver`], [`Auditor`], [`DecisionStore`] and [`SettingsSource`]. Secrets live in
//! wiping types ([`SecretBytes`]) whose `Debug` and `Display` print `[REDACTED]`; no value is ever formatted into
//! a message, a log line or an audit record.

#![warn(missing_docs)]

pub mod encode;
pub mod json;
pub mod lookup;
pub mod mcp;
pub mod netguard;
pub mod placeholder;
pub mod proc;
pub mod scrub;
pub mod support;
pub mod types;
pub mod wrap;
pub mod writefile;

#[cfg(test)]
mod destination_tests;
mod engine;
mod exec;
mod find;
mod http;
mod ownacl;

#[cfg(feature = "testkit")]
pub mod testkit;

pub use engine::{AgentError, Config, Engine, ToolErr, ToolReply, agent_error, agent_message};
pub use find::{DEFAULT_LIMIT as FIND_DEFAULT_LIMIT, MAX_LIMIT as FIND_MAX_LIMIT, found_json};
pub use mcp::Server;
pub use netguard::{
    ip_blocked, uri_binding_matches, uri_binding_mismatch, uri_hosts, uri_names_endpoint,
    uri_origins,
};
pub use scrub::{Scrubber, Stream};
pub use support::{
    FakeApprover, FakeResolver, FileAuditor, FileResolver, MemAuditor, MemDecisions, StaticApprover,
};
pub use types::*;
pub use wrap::{ImagesMode, InstructionsMode, WrapConfig, run_wrap};

/// SHA-256 of `data`.
#[must_use]
pub fn sha256(data: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(data).into()
}
