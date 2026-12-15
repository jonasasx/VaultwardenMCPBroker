# Sessions: the daemon and its clients on Windows

A person and the agents of that person can run in different Windows sessions of one user account, with different tokens:

- the person signs in through remote desktop or at the console: an interactive session (1, 2, ...) and a **filtered** token (medium integrity level, UAC filtering);
- an agent platform, a scheduled task or an SSH server starts processes in the service session 0 with a **full administrator token** (high integrity level) of the same user.

There is one daemon per user (an exclusive lock file in the data folder), and it runs in whichever session started it: the first client that needed it, or the autostart entry at sign-in. This page describes what that means for the IPC, the client check and the management window, and how to verify it.

## Architecture

- **One per-user process, no Windows service, no helper process.** The daemon is an ordinary program of the user. The installer works without administrator rights; the daemon holds the unlocked key under DPAPI of the user and a lock file in the profile. A service would run under another account or need the password of the user, would need administrator rights to install, and lives in session 0, which has no desktop. A helper process per session would add a second program, a second channel to the daemon and a second thing to attack.
- **The IPC reaches every session.** The named pipe has a DACL for the SID of the user only. Both tokens of the account carry that SID, so a client in any session can connect, whatever integrity level it has.
- **The window is HTTP on 127.0.0.1.** A browser in any session reaches it. The daemon does not need to be in the session of the person.
- **The daemon shows nothing on a screen by itself, except in one case** (see below). The browser for the window is started by the process that the person started.

## Who is a client: the check of the process image

For every connection the daemon takes the pid of the client from the pipe (`GetNamedPipeClientProcessId`) and the session from the pipe (`GetNamedPipeClientSessionId`, which needs no access to the process), then the path of the program image:

1. `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` and `QueryFullProcessImageNameW`.
2. When that gives nothing, `NtQuerySystemInformation(SystemProcessIdInformation)`, information class 88 (`SYSTEM_PROCESS_ID_INFORMATION`, an id in, a `UNICODE_STRING` out). It needs no process handle. This is the case where the daemon has the filtered token and the client has the full one: the security descriptor of a process of the high level has no entry for the user, and `OpenProcess` fails with `ERROR_ACCESS_DENIED`.
3. The NT path from step 2 (`\Device\HarddiskVolume3\...`) is translated into a drive path with `QueryDosDeviceW`: the longest matching device wins, the match is case-insensitive and only at a path boundary; `\Device\Mup\server\share\...` becomes `\\server\share\...`. Paths of any length, with spaces and non-Latin letters, pass through unchanged.

The result is compared with the daemon's own program path (`sys::same_path`: case-insensitive, links and junctions resolved). The outcomes (`sys::ImageCheck`):

| Outcome | Condition | Result |
|---|---|---|
| `Current` | same path | served |
| `Outdated` | `<name>.old-<digits>` in the same folder, where `<name>` is the program name | served, and the journal gets an `ipc` entry `client runs an outdated version of the program` with the file name and the pid |
| `Foreign` | any other path | `forbidden`, journal entry `peer image mismatch` |
| `Unknown` | no path could be read | `forbidden`, journal entry `peer image unknown` |

`Outdated` exists because `update` renames the running program aside as `<name>.old-<digits>` (Windows cannot overwrite a running file). MCP clients that the agent platform started before the update keep running from that file and would otherwise be refused until the platform restarts them. The pattern is strict: the digits are required, the folder must be the folder of the daemon program, the name must be the program name. A daemon that itself runs from a renamed file accepts the other renamed files of the same program.

## The management window

`vaultwarden-mcp-broker open` (the Start menu shortcut runs it) is executed by the person in the person's own session:

1. If that session has no screen (`headless` setting or the service session 0 with `auto`), it prints the text for a machine without a screen and stops.
2. It asks the daemon for the window address over IPC (`open_window`). In the strict mode ([user-verification.md](user-verification.md)) the daemon refuses when an agent is among the parent processes of the caller (`window_forbidden`); in the default mode ([trusted-user.md](trusted-user.md)) it does not refuse and records the agent. It issues a one-time login token (valid 30 seconds, one use, journalled) and answers with the address.
3. The `open` process starts the browser itself (`ShellExecute`), in its own session. The address and the token are printed nowhere and written nowhere; the daemon does not start a browser for this request. It works the same whether the daemon runs in the session of the person or in another one.

What the daemon does on its own initiative (an agent waits for an answer, the vault is locked) depends on its session:

| Daemon | Browser and notification by the daemon | Agent that waits |
|---|---|---|
| A session that a person sees: interactive (not session 0, `WinSta0`), active (`WTSActive`), not locked, the console or a **remote** one (Remote Desktop, a virtual desktop), and a screen | yes | the usual wait for the answer |
| Any other session (service session 0, a disconnected or a locked session) | no | locked vault: `locked_headless` unless a window is open; a request waits for an answer while a window is open or `watch` polls, otherwise after 20 seconds it gets `approval_headless` |
| `headless` setting `true` | no | as above |

The two refusal texts tell the agent to ask the user to open the window with the Start menu shortcut or to run the terminal commands (`vaultwarden-mcp-broker unlock`, `vaultwarden-mcp-broker watch`). `vaultwarden-mcp-broker status` and `GET /api/status` show `mode.shows_ui`; the terminal `status` adds a line when the daemon is not in a session that a person sees. How the session is judged for the strict mode: [user-verification.md](user-verification.md), "Which session can ask". Servers and services in a session without a screen are a normal deployment: [headless.md](headless.md).

## Combinations that were checked

| Daemon | Client | Result |
|---|---|---|
| session 1, filtered token | session 0, full token | works (before the class 88 step: `peer image mismatch`) |
| session 0, full token | session 1, filtered token | works |
| session 1 | session 1 | works |
| session 0 | session 0 | works |

Verification script: [`scripts/verify-cross-session.ps1`](../scripts/verify-cross-session.ps1) (Windows PowerShell 5.1). It builds a debug binary, copies it into a temporary folder, starts a daemon from that copy in the interactive session of the user with a scheduled task (`LogonType Interactive`, run level `Limited`), runs `status` as a client from the session of the script, runs a client that looks like an outdated one and a program of another name, checks the answers and the journal, and removes the task, the process and the folder. Run it from a session other than the user's interactive one (for example from the service session) with `-RequireCrossSession`. It does not touch an installed copy: the data folder is passed with `--data-dir`, and the pipe name depends on it.

## Limits

- **Information class 88 is not documented.** It has worked since Windows 8. If it fails or answers in an unexpected shape (the string must lie in the buffer that the daemon gave), the image is `Unknown` and the client is refused with `forbidden` and a journal entry, not served and not a crash.
- **Not every path is translated.** Volumes mounted into a folder, `subst` drives and network drives that are not reachable through `\Device\Mup` give no drive path: the client is `Unknown` and refused. Paths with unpaired UTF-16 surrogates are read with replacement characters and do not match.
- **The image check is not a boundary.** It stops scripts and foreign programs of the same user. It does not stop a process that wants the secret: it can run a copy of the real program with any `--client`, replace the program file (the folder is writable by the user, and the `.old-<digits>` rule accepts a file of that name in that folder), or read the memory of the daemon. Processes of the high integrity level can read the memory of a daemon of the medium level; the protection rests on the person's answer in the window, the access rights of the data folder and DPAPI. The pid is read at connection time; a process that already exited does not pass.
- **The address for `open` goes to the caller.** Before this change the daemon started the browser itself and no client ever received a login token. Now the verified client of a person (`open`) receives the one-time address. The gates are the image check and, in the strict mode only, the refusal when an agent is among the parent processes. An agent that detaches a copy of the program from its own process tree (a task scheduler, WMI) defeats the parent chain and would receive an address; with it that process can drive the window API as the person does, including the approvals of its own requests. The token lives 30 seconds, works once and is journalled; the session is not marked as opened by an agent, because the daemon could not tell. This is the price of opening the window from a session other than the daemon's. In the default mode a process of the same user may do anything the window does, and the audit trail names the caller ([trusted-user.md](trusted-user.md)). In the strict mode (opt-in) what that session can do is limited: it cannot weaken a setting or answer the request of an agent without the person's answer on the screen ([user-verification.md](user-verification.md)). The question appears in the session of the daemon: with the strict mode on, a daemon in a service session, or in a session that is disconnected or locked, cannot ask, and the sensitive operations are refused there (the refusal says which of these it is). A remote session that is connected and unlocked can ask.
- **The daemon stays in the session that started it.** A second sign-in of the same user runs the autostart entry, which finds the lock held and exits. When the daemon was started in session 0 by an agent, the person works through the Start menu shortcut and the terminal commands; the daemon never shows a notification there.

## What to update in `docs/daemon.md` and `docs/install.md`

`docs/daemon.md`:

- Overview diagram and the module table (`sys` row): add the session of the pipe client, the process table fallback and the NT path translation.
- IPC, **Client check**: the order of the three steps, the `Outdated` and `Unknown` outcomes and their journal entries; remove the statement that only a path mismatch is refused.
- Management window, **Window and agent**, item 1: `open` no longer asks the daemon to open the browser; the daemon answers with the address and the process of the person starts the browser. Keep the refusal text and the parent-chain rule.
- **Waiting for an answer and notification**: notifications and automatic opening only when the session of the daemon is the active console session; the two agent texts changed.
- **Threat model and limits**: add the address given to `open`, the undocumented class, the `.old-` rule; the **Pid race** line stays.
- **Terminal and machines without a screen**: the `Window::is_headless` bullet gains `Window::shows_ui` / `Window::unattended`, `caller_has_screen` for `open_window`, `DaemonConfig.console`; `approval_headless` and `locked_headless` now also apply to a daemon outside the console session.
- **Verification**: add `scripts/verify-cross-session.ps1` and the tests `daemon/tests/sessions.rs`, `broker/tests/sessions.rs`.

`docs/install.md`:

- Step 3 (autostart): say that the autostart entry runs in every interactive sign-in but only one daemon per user lives, and in which session it lives.
- Step 7 (opens the window): the installer or `open` starts the browser from its own process; on a machine where the current session has no screen it prints the next step.
- `update`: the program is renamed aside as `<name>.old-<digits>`; clients that were started before the update keep working and are journalled as outdated; restart the agent's MCP servers to move them to the new file.
- Variables for tests: `VW_MCP_BROKER_SESSION` also decides the answer to "is this the session at the console" in a development build.

Also: `docs/daemon-api.md` (the `open_window` method answers `{"url": ...}` instead of `{"result": "opened"}`; the `ipc` journal entries `peer image unknown` and the outdated-client note; `mode.shows_ui` in the status answers), `docs/cli.md` (the `open` and `status` texts).
