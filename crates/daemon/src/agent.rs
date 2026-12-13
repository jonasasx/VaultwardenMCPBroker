//! Which agent started a client: from the parent process chain, nearest first.
//!
//! The chain is walked upwards. System and service processes (`svchost`, shells, interpreters without an agent in
//! their arguments, the broker itself) are skipped; the walk stops at the roots of a session (`services`,
//! `wininit`, `explorer`), so an agent that merely lives higher up is not mistaken for the caller. Only known
//! agents are named; anything else gives `None`, never a random process name.
//!
//! Agent Hub (<https://github.com/jonasasx/agent-hub>) runs sessions of the other agents and starts the MCP servers of
//! its registry itself, so the parent of a broker started through the hub is the hub's agent: `node` running
//! `supervisor.mjs` or `agent.mjs` from the hub's state directory (`~/.agent-hub`, `%USERPROFILE%\.agent-hub`).
//! It is recognised by that directory in the arguments of an interpreter, or by an image called `agent-hub`.
//! A hub installed to a directory with another name is not recognised; the name the client gives (`clientInfo`)
//! is still shown.

use crate::sys::ProcInfo;

/// Runtimes that host an agent: recognised by the command line (`node ...\claude-code\cli.js`).
const INTERPRETERS: [&str; 8] = [
    "node", "bun", "deno", "python", "python3", "py", "uv", "uvx",
];

/// Roots of a session: nothing above them says who called the broker.
const ROOTS: [&str; 7] = [
    "services", "wininit", "winlogon", "explorer", "smss", "system", "launchd",
];

fn stem(name: &str) -> String {
    let lower = name.to_lowercase();
    for ext in [".exe", ".cmd", ".bat", ".ps1", ".js", ".mjs", ".cjs", ".py"] {
        if let Some(s) = lower.strip_suffix(ext) {
            return s.to_string();
        }
    }
    lower
}

/// A name of a known agent (`claude`, `codex`, `qwen`, `agent-hub`) to the id the window knows.
fn canonical(stem: &str) -> Option<&'static str> {
    Some(match stem {
        "claude" | "claude-code" => "claude-code",
        "codex" => "codex",
        "qwen" | "qwen-code" => "qwen-code",
        "agent-hub" => "agent-hub",
        _ => return None,
    })
}

/// A path segment of a command line that names an agent: the above, or the state directory of Agent Hub. A folder
/// that is merely called `agent-hub` (a clone of its repository) does not count, only the dotted one.
fn canonical_segment(stem: &str) -> Option<&'static str> {
    match stem {
        ".agent-hub" => Some("agent-hub"),
        "agent-hub" => None,
        other => canonical(other),
    }
}

/// The agent named in a command line: the first few non-option words, each cut into path segments
/// (`...\node_modules\@anthropic-ai\claude-code\cli.js`).
fn agent_in_args(args: &str) -> Option<&'static str> {
    args.split(|c: char| c.is_whitespace() || c == '"' || c == '\'')
        .filter(|w| !w.is_empty() && !w.starts_with('-'))
        .take(4)
        .find_map(|w| {
            w.split(['\\', '/'])
                .rev()
                .find_map(|seg| canonical_segment(&stem(seg)))
        })
}

fn recognise(p: &ProcInfo) -> Option<&'static str> {
    let s = stem(&p.image);
    if let Some(n) = canonical(&s) {
        return Some(n);
    }
    if INTERPRETERS.contains(&s.as_str()) {
        return agent_in_args(&p.args);
    }
    None
}

/// The agent behind a client: the nearest known agent in the parent chain, else `None`. The result is a hint
/// for the user, not proof of identity.
#[must_use]
pub fn detect_agent(chain: &[ProcInfo]) -> Option<String> {
    for p in chain {
        let s = stem(&p.image);
        if let Some(n) = recognise(p) {
            return Some(n.to_string());
        }
        if ROOTS.contains(&s.as_str()) {
            return None;
        }
        // services, shells, the broker and unrecognised processes are passed over
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(image: &str, args: &str) -> ProcInfo {
        ProcInfo {
            pid: 1,
            image: image.into(),
            args: args.into(),
        }
    }

    fn agent(chain: &[ProcInfo]) -> Option<String> {
        detect_agent(chain)
    }

    #[test]
    fn known_agent_by_image() {
        assert_eq!(
            agent(&[
                p("node.exe", ""),
                p("claude.exe", ""),
                p("explorer.exe", "")
            ])
            .as_deref(),
            Some("claude-code")
        );
        assert_eq!(
            agent(&[p("cmd.exe", ""), p("Codex.exe", "")]).as_deref(),
            Some("codex")
        );
        assert_eq!(agent(&[p("qwen.exe", "")]).as_deref(), Some("qwen-code"));
    }

    #[test]
    fn interpreter_with_agent_in_arguments() {
        let node = p(
            "node.exe",
            r#""C:\Program Files\nodejs\node.exe" "C:\Users\u\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\cli.js" --resume"#,
        );
        assert_eq!(agent(&[node]).as_deref(), Some("claude-code"));
        let codex = p(
            "node",
            "node /usr/lib/node_modules/@openai/codex/bin/codex.js exec",
        );
        assert_eq!(agent(&[codex]).as_deref(), Some("codex"));
        let qwen = p("node.exe", r"node.exe C:\x\qwen-code\cli.js");
        assert_eq!(agent(&[qwen]).as_deref(), Some("qwen-code"));
    }

    #[test]
    fn services_and_shells_are_not_agents() {
        // a service case: the parent of the MCP client is svchost
        let chain = [
            p("svchost.exe", r"C:\Windows\system32\svchost.exe -k netsvcs"),
            p("services.exe", ""),
            p("wininit.exe", ""),
        ];
        assert_eq!(agent(&chain), None);
        assert_eq!(
            agent(&[
                p("vaultwarden-mcp-broker.exe", ""),
                p("pwsh.exe", ""),
                p("conhost.exe", "")
            ]),
            None
        );
        // a plain interpreter without an agent in its arguments
        assert_eq!(agent(&[p("node.exe", "node server.js --port 3000")]), None);
        assert_eq!(agent(&[p("python.exe", "python -m http.server")]), None);
        // an unknown program is not named
        assert_eq!(agent(&[p("mytool.exe", "")]), None);
        assert_eq!(agent(&[]), None);
    }

    #[test]
    fn skips_service_processes_on_the_way_up() {
        let chain = [
            p("svchost.exe", ""),
            p("powershell.exe", ""),
            p("node.exe", "node server.js"),
            p("codex.exe", ""),
        ];
        assert_eq!(agent(&chain).as_deref(), Some("codex"));
    }

    #[test]
    fn the_walk_stops_at_the_session_root() {
        let chain = [p("cmd.exe", ""), p("explorer.exe", ""), p("claude.exe", "")];
        assert_eq!(agent(&chain), None);
        let chain = [
            p("svchost.exe", ""),
            p("services.exe", ""),
            p("codex.exe", ""),
        ];
        assert_eq!(agent(&chain), None);
    }

    #[test]
    fn a_start_from_the_start_menu_has_no_agent() {
        // the shortcut "Vaultwarden MCP Broker": the broker started by the shell, parent explorer
        let chain = [
            p("vaultwarden-mcp-broker.exe", "open"),
            p("explorer.exe", ""),
        ];
        assert_eq!(agent(&chain), None);
        // even when an agent runs higher up in the same session
        let chain = [
            p("vaultwarden-mcp-broker.exe", "open"),
            p("explorer.exe", ""),
            p("claude.exe", ""),
        ];
        assert_eq!(agent(&chain), None);
        // while a broker started by an agent is still refused
        let chain = [p("vaultwarden-mcp-broker.exe", "open"), p("claude.exe", "")];
        assert_eq!(agent(&chain).as_deref(), Some("claude-code"));
    }

    #[test]
    fn agent_hub_on_windows_is_the_node_of_its_state_directory() {
        // the broker `mcp` that the hub's gateway started: parent node (agent.mjs), above it the supervisor, a task
        let chain = [
            p(
                "node.exe",
                r#""C:\Users\u\.agent-hub\node\node.exe" "C:\Users\u\.agent-hub\app\versions\1.4.0\agent.mjs""#,
            ),
            p(
                "node.exe",
                r#""C:\Users\u\.agent-hub\node\node.exe" --env-file="C:\Users\u\.agent-hub\agent.env" "C:\Users\u\.agent-hub\app\supervisor.mjs""#,
            ),
            p("svchost.exe", r"C:\Windows\system32\svchost.exe -k netsvcs"),
            p("services.exe", ""),
        ];
        assert_eq!(agent(&chain).as_deref(), Some("agent-hub"));
        // a space in the user name splits the path into two words
        let spaced = p(
            "node.exe",
            r#""C:\Users\Ann Lee\.agent-hub\node\node.exe" "C:\Users\Ann Lee\.agent-hub\app\supervisor.mjs""#,
        );
        assert_eq!(agent(&[spaced]).as_deref(), Some("agent-hub"));
    }

    #[test]
    fn agent_hub_on_linux_and_macos() {
        let sys = p(
            "node",
            "/home/u/.agent-hub/node/bin/node --env-file=/home/u/.agent-hub/agent.env /home/u/.agent-hub/app/supervisor.mjs",
        );
        assert_eq!(agent(&[sys]).as_deref(), Some("agent-hub"));
        let mac = p(
            "node",
            "/Users/u/.agent-hub/node/bin/node /Users/u/.agent-hub/app/versions/1.4.0/agent.mjs",
        );
        assert_eq!(agent(&[mac]).as_deref(), Some("agent-hub"));
        assert_eq!(
            agent(&[p("agent-hub", "")]).as_deref(),
            Some("agent-hub"),
            "an image called agent-hub"
        );
    }

    #[test]
    fn a_clone_of_the_hub_repository_is_not_the_hub_agent() {
        let dev = p("node.exe", r"node.exe C:\src\agent-hub\agent\dist\main.js");
        assert_eq!(agent(&[dev]), None);
        // the directory must be in the first words, not in a late option
        let other = p(
            "node",
            "node /srv/app/server.js a b c --state /home/u/.agent-hub",
        );
        assert_eq!(agent(&[other]), None);
        // a node process of an unrelated project
        assert_eq!(
            agent(&[p("node", "node /home/u/work/agent/index.js")]),
            None
        );
    }

    #[test]
    fn the_hub_is_named_before_an_agent_higher_up() {
        // the hub started from a terminal where Claude Code once ran: the nearest one is named
        let chain = [
            p("node", "node /home/u/.agent-hub/app/versions/1/agent.mjs"),
            p("bash", ""),
            p("claude", ""),
        ];
        assert_eq!(agent(&chain).as_deref(), Some("agent-hub"));
    }

    #[test]
    fn arguments_deep_in_the_line_do_not_count() {
        // `claude` as a value of a late option of a script is not the caller
        let n = p("node.exe", "node a.js b.js c.js d.js e.js claude");
        assert_eq!(agent(&[n]), None);
    }
}
