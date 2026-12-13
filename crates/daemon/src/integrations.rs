//! What the window needs from the installer: the agents found on the machine, connecting the broker to them,
//! and wrapping other MCP servers. The daemon knows only this interface; `crates/installer` implements it and
//! `crates/broker` plugs it in. Every call comes from the window (an authenticated HTTP request of the user);
//! no IPC client, that is no agent, can reach it.

use async_trait::async_trait;
use serde::Serialize;

/// Text the user can copy (the entry for Agent Hub, which accepts a connection only by hand).
#[derive(Clone, Debug, Serialize)]
pub struct ManualEntry {
    /// What it is for.
    pub title: String,
    /// What to copy.
    pub text: String,
}

/// An agent as the window shows it.
#[derive(Clone, Debug, Serialize)]
pub struct ClientView {
    /// `claude-code`, `codex`, `qwen-code`, `agent-hub`.
    pub id: String,
    /// Name for the user.
    pub name: String,
    /// Found on this machine.
    pub installed: bool,
    /// The broker is registered at it.
    pub connected: bool,
    /// Version of the agent, when known.
    pub version: Option<String>,
    /// Why it cannot be connected, in Russian.
    pub reason: Option<String>,
    /// `connected`, `not_connected`, `repair`, `not_installed`, `manual`, `unavailable`.
    pub state: String,
    /// Entry to copy, when the agent cannot be connected automatically (`agent-hub`).
    pub manual: Option<ManualEntry>,
}

/// Result of an action.
#[derive(Clone, Debug, Serialize)]
pub struct ActionResult {
    /// `connected`, `already_connected`, `repaired`, `disconnected`, `not_connected`, `wrapped`, `unwrapped`,
    /// `already_wrapped`, `already_unwrapped`.
    pub result: String,
    /// A sentence for the user.
    pub message: String,
}

/// A server that can be wrapped, or is.
#[derive(Clone, Debug, Serialize)]
pub struct WrapItem {
    /// `<agent>:<name>`.
    pub id: String,
    /// Agent identifier.
    pub agent: String,
    /// Agent name for the user.
    pub agent_name: String,
    /// Name of the server at the agent.
    pub name: String,
    /// Name for the user.
    pub label: String,
    /// The command, secrets hidden.
    pub command: String,
    /// Already wrapped.
    pub wrapped: bool,
    /// May be wrapped.
    pub supported: bool,
    /// Why not.
    pub reason: Option<String>,
}

/// Kind of a failure, mapped to an HTTP status by the window server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailKind {
    /// No such agent or entry (404).
    NotFound,
    /// The state does not allow it (409).
    Conflict,
    /// The agent's CLI failed (502).
    Failed,
    /// The agent's CLI did not finish (504).
    Timeout,
    /// A wrong value (400).
    Invalid,
}

/// A failure with a stable code and a text for the user.
#[derive(Clone, Debug)]
pub struct Fail {
    /// Kind.
    pub kind: FailKind,
    /// Stable code.
    pub code: &'static str,
    /// Russian text, safe to show.
    pub message: String,
}

/// Agents and wrapping.
#[async_trait]
pub trait Integrations: Send + Sync {
    /// The agents with their state.
    async fn clients(&self) -> Vec<ClientView>;
    /// Registers the broker at an agent.
    async fn connect(&self, id: &str) -> Result<(ActionResult, ClientView), Fail>;
    /// Removes the broker's entry from an agent.
    async fn disconnect(&self, id: &str) -> Result<(ActionResult, ClientView), Fail>;
    /// Servers that can be wrapped.
    async fn wrap_list(&self) -> Result<Vec<WrapItem>, Fail>;
    /// Wraps or unwraps one server.
    async fn wrap_set(&self, id: &str, enabled: bool) -> Result<ActionResult, Fail>;
}
