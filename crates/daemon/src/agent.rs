//! Which agent started a client: from the parent process chain, nearest first.
//!
//! The chain is walked upwards. System and service processes (`svchost`, shells, interpreters without an agent in
//! their arguments, the broker itself) are skipped; the walk stops at the roots of a session (`services`,
//! `wininit`, `explorer`), so an agent that merely lives higher up is not mistaken for the caller. Only known
//! agents are named; anything else gives `None`, never a random process name.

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

/// A name of a known agent (`claude`, `codex`, `qwen`) to the id the window knows.
fn canonical(stem: &str) -> Option<&'static str> {
    Some(match stem {
        "claude" | "claude-code" => "claude-code",
        "codex" => "codex",
        "qwen" | "qwen-code" => "qwen-code",
        _ => return None,
    })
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
                .find_map(|seg| canonical(&stem(seg)))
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
    fn arguments_deep_in_the_line_do_not_count() {
        // `claude` as a value of a late option of a script is not the caller
        let n = p("node.exe", "node a.js b.js c.js d.js e.js claude");
        assert_eq!(agent(&[n]), None);
    }
}
