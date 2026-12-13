# Agent Hub

[Agent Hub](https://github.com/jonasasx/agent-hub) is an open-source, self-hosted hub for coding-agent sessions: one interface to the sessions of Claude Code, Codex and Qwen Code on all of your machines. It has an MCP registry: an MCP server is configured once in the hub and used on every machine. The broker works with sessions that run in the hub like it does with any other agent. This page says how to connect it, what the hub does with the broker, and what the broker can and cannot do about it.

Code: `crates/installer/src/hub.rs` (state and entry), `crates/installer/src/manager.rs` (the window), `crates/daemon/src/agent.rs` (recognizing the hub in the process chain). The facts about the hub below come from its source tree (`agent/src/mcp`, `hub/src/mcp`, `shared/src/mcpRegistry.ts`, `deploy/agent`) as of the time of writing; check them against the version you run.

## Connecting is a manual step

Claude Code, Codex and Qwen Code have a command that registers an MCP server, and the broker runs it (`agents connect`). Agent Hub has no such command and no file the broker could write to:

- A server enters the hub registry as a **draft** that a person **confirms in the hub**. A draft is created by the `mcp_add` tool that the hub gives to every session it runs, or by the add-server form on the MCP page of the hub, or by the hub's import of a machine's local MCP configuration. The REST routes under `/api/mcp/registry` need the signed-in web session of the hub user.
- Each machine's hub agent keeps a read-only copy of the registry it received in `<state dir>/mcp-registry.json`. It is a cache, not an input: the hub overwrites it.

So the broker never writes to the hub's directory, never calls its API and never signs in to it. It does two things:

1. **Reads the cache** to tell whether the broker is listed in the registry of this machine.
2. **Prepares the entry** for this machine, to be added by a person.

## How to connect

1. Run `vaultwarden-mcp-broker agents connect agent-hub`, or open the management window and find Agent Hub in the agents list (the wizard step and the settings). Both show the same entry:

   ```json
   {
     "server": {
       "name": "vaultwarden-mcp-broker",
       "enabled": true,
       "transport": "stdio",
       "mode": "per-session",
       "command": "C:\\Users\\user\\AppData\\Local\\Programs\\vaultwarden-mcp-broker\\vaultwarden-mcp-broker.exe",
       "args": ["mcp"]
     }
   }
   ```

   `command` is the path of the installed program on this machine. The window has a "Copy the entry" button (the entry itself is in "For advanced users"). `machineScope` is left out on purpose: when `mcp_add` gets no scope it limits the server to the machine of the session that calls it.
2. In a session that runs in the hub on this machine, ask the agent to call `mcp_add` with this entry; or add the same values with the add-server form on the hub's MCP page.
3. Confirm the draft in the hub. The hub validates the server before you confirm it (it starts the command and lists the tools).
4. Wait for the hub to sync the registry to the machine. The broker then shows Agent Hub as connected.

**Another route.** Connect the broker to Claude Code or Codex as usual (`agents connect claude-code`), then use the hub's import of the machine's local MCP configuration. As far as the hub source shows, an imported server gets the mode `machine-shared`; the broker reports such an entry as not matching, because the entry above is `per-session` (one broker process per hub session). Change the mode in the hub after the import.

**Machines where the hub does not use the registry yet.** A machine starts to use the hub registry after its local MCP configuration has been imported into the hub. Before that, the hub's sessions keep the MCP configuration of the agent itself (the hub's code says so), so connecting the broker to Claude Code, Codex or Qwen Code with `agents connect` is what such sessions see. The window says this when the cache says the registry is not enabled.

## What the window and `agents status` show

The state is read from the cache each time (a directory check and one file read; no process is started).

| State in the window | When | What you can do |
|---|---|---|
| «Не найден» (not found) | the hub's state directory does not exist | nothing |
| «Нужен ручной шаг» (manual step required) | the directory exists and the broker is not in the registry: no cache yet, a cache without the broker, a cache that cannot be read, or an entry that does not match (another program path or arguments, not `per-session`, switched off) | copy the entry, add or fix it in the hub |
| «Подключён» (connected) | the registry lists `vaultwarden-mcp-broker`: enabled, `stdio`, `per-session`, the command is the installed program, the arguments are `mcp` | remove it in the hub if you want it gone |
| «Нужен ручной шаг», no entry | the name `vaultwarden-mcp-broker` in the registry belongs to another program | the broker leaves it alone; rename or remove it in the hub |

The window has no "Connect" or "Disconnect" button for Agent Hub. A request to `POST /api/clients/agent-hub/connect` or `/disconnect` answers 409 `manual_required` (or `not_installed`, `name_taken`), or reports that there is nothing to do ([daemon-api.md](daemon-api.md)).

In a terminal:

| Command | Result |
|---|---|
| `agents status` | a line for Agent Hub |
| `agents connect agent-hub` | the state and the entry; exit code 0 when the broker is already listed or the hub is not on the machine, 3 when a manual step remains |
| `agents disconnect agent-hub` | nothing is changed; exit code 0 when the broker is not listed, 3 when the entry must be removed in the hub |
| `agents connect all` | the agents with a CLI only; the hub is not in `all` |
| `setup`, `uninstall` | a step "Agent Hub" that reports the state and changes nothing |

**Where the cache is.** `AGENT_STATE_DIR` if set, else `AGENT_HUB_HOME`, else `~/.agent-hub` (`%USERPROFILE%\.agent-hub` on Windows). The file is `mcp-registry.json`. The hub's agent installs to `~/.agent-hub`; a hub installed elsewhere is found only when one of the variables is set in the environment of the broker.

## How the hub appears in approvals and the log

A broker started by the hub's gateway has the hub's agent as its parent process. The daemon names it from the process chain: a `node` process whose first arguments contain the hub's state directory `.agent-hub` (the agent `agent.mjs`, the launcher `supervisor.mjs`; Windows, Linux and macOS paths), or a process image called `agent-hub`. A folder that is merely called `agent-hub` (a clone of the repository) does not count, and a hub installed to a directory with another name is not recognized.

An approval card, the notification and the log show:

- «Agent Hub» when the client says nothing or introduces itself as the hub (`agent-hub`, `agent_hub`, `agent-hub-validator`: the last is the name the hub's agent uses when it validates a draft);
- «Claude Code (через Agent Hub)», «Codex (через Agent Hub)» or «Qwen Code (через Agent Hub)» when the client introduces itself as one of these agents and the process chain says Agent Hub. The hub runs those agents, so this is not shown as a mismatch. Any other name under the hub is shown with the usual yellow notice.

The name a client gives is its own claim; the process chain is the broker's own observation. The hub forwards the `initialize` request of the session's client to the broker, so the client name is the one that Claude Code, Codex or Qwen Code send. The names of Codex and Qwen Code are not checked here: a name that the broker does not know is shown as is.

## Limits

- **Only the cache is read.** The state can lag behind the hub, and it does not prove that the hub started the broker: it says the registry of this machine lists a matching entry. The cache is secret-free by the hub's design; the broker reads only the fields `name`, `enabled`, `transport`, `mode`, `command`, `args` and `registryEnabled`.
- **The daemon and the hub's session.** The hub's agent runs as a background task (on Windows a scheduled task that works without a sign-in), so the first broker the hub starts may start the daemon in a session other than yours. Keep the broker's autostart on, so that the daemon is started in your session at sign-in, and see [sessions.md](sessions.md) for what happens when it is not.
- **Not verified against a running hub.** The integration was written from the hub's source and tested against a fake state directory and a fake registry cache. It has not been run against a live hub, a live hub session or a real draft confirmation.

## Proposal for the hub

A short text that can be copied into an issue of the Agent Hub repository.

> **A local command to propose an MCP server for confirmation**
>
> Programs that ship an MCP server (a password broker, a database tool) can register themselves with Claude Code, Codex and Qwen Code with `<agent> mcp add`. With Agent Hub the user has to copy a JSON entry into a hub session, because drafts are created only by `mcp_add` of a session or by the web form, both under a signed-in browser session.
>
> Proposal: `agent-hub mcp propose --file entry.json` on the machine, using the token the machine's agent already has (`agent.env`). It creates a draft for the owner of that machine, with the machine as the default scope, validates it as `mcp_add` does and prints the confirmation link. The confirmation stays a human decision in the hub; nothing is connected without it. The same file format as the `server` object of `mcp_add` would do.
>
> Also useful: `agent-hub mcp status --json`, which prints the registry servers of the machine with their state, so that a program can tell whether it is listed without reading `mcp-registry.json`, and a documented location of that file.
