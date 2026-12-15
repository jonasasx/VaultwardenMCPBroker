# Unattended mode (`approval_mode = allow_all`)

## What and why

By default every `http_request`, `exec`, `write_file` and every substitution of a wrapped MCP server waits for a person: once, always (for a site) or deny. On a machine where agents run with nobody at the screen (a build server, a night job, a long unattended task) that wait ends in a timeout, and the work stops.

The unattended mode removes the question. The setting `approval_mode` is `ask` (the default) or `allow_all`. With `allow_all` the daemon lets every call through without asking a person and writes it to the audit trail as `allowed_auto`.

An optional end (`allow_all_until`) makes the mode temporary: until turned off, 1 hour, 24 hours or 7 days. When it passes, the daemon is back in `ask` by itself.

## What it removes and what it keeps

| | Unattended mode |
|---|---|
| Question for `http_request`, `exec`, `write_file`, wrapped MCP tools | removed: the call is allowed (`allowed_auto`) |
| Vault locked | kept: refused (`locked`) |
| Item or field not found, name ambiguous | kept: refused |
| Host binding of an item that has URIs | kept as a hard check: a request to a host that no URI admits is refused (`host_denied`), without a question. This holds even when the person turned `bind_host` off: nobody is there to look at the host |
| Item with no URIs | nothing to bind to: the value goes to any host the agent names. This is the accepted limit of the mode |
| Output scrubbing | kept, always on |
| Private ranges, cloud metadata, redirects, `write_file` deny lists | kept (they are in the engine, not in the question) |
| Audit trail | every call is written by the engine with the agent found among its processes (`agent`) and the name the client gave (`client`); a call that the mode let through without a question has `decision: allowed_auto`. The daemon also writes an `approval` entry for it (`decision: allowed_auto`, `auto: true`, `client`, `agent`, `pid`). A call to an item with URIs on a host that matches is released as before (`uri_match`, no question in either mode) and has only the engine entry |
| "Always allow" decisions | not needed while the mode is on; the stored ones stay and apply again when it ends |

## Risk

Any agent, and anything an agent reads (a web page, a file, a message: prompt injection), can pull every secret the vault holds, one item at a time, and the person sees it only in the audit trail afterwards. Turn the mode on only for a machine and a time where that is acceptable.

## Who may switch it

Only a person, in two ways, both of which weaken a protection and use the existing checks:

- **The window.** `PUT /api/settings` with `approval_mode: "allow_all"` and `allow_all_for` (`1h`, `24h`, `7d`, `forever`). The daemon has the operating system ask the person on the screen of the computer (Windows Hello, the password prompt, polkit; or a dialog with a code that the person types into the risk dialog). Moving the end of a running mode further away (including "forever") is a new question; shortening it, and turning the mode off (`approval_mode: "ask"`), ask nothing.
- **The terminal.** `vaultwarden-mcp-broker settings set approval_mode allow_all [--for 1h|24h|7d]`. The command needs a terminal and no agent among the parents of the process, prints the risk, asks "Make this change anyway?", and then the operating system asks the person on the screen. The daemon rejects the change without the risk confirmation (`confirm_risk`) and without the system's yes. There is no flag that skips either.

The verification is described in [user-verification.md](user-verification.md). It exists because the checks that tell a person from an agent (the terminal flag that the client reports, the parent chain, the age of a window session) are hints that a detached process passes.

An agent cannot turn it on:

- There is no MCP tool and no IPC method that changes settings except the `cli_*` ones, and those refuse a caller with an agent among its ancestors or without a terminal (`human_required`, journalled as `tool: cli`). Both are hints: a detached process passes them.
- The window API refuses a session that an agent was seen opening (`session_opened_by_agent`), and the window is not opened for a caller with an agent among its ancestors. Also hints.
- What stops a caller that passes the hints is the verification: the system asks the person on the screen, and the answer comes to the daemon, not through the client. A made-up proof, a terminal flag, an old or fresh window session and a phrase do not stand in for it. The daemon hands out no phrase and no code: a code that a dialog shows is only on the screen.
- `settings.json` is read once, at the start (below).

The residual limits: a process of the same user that can drive the screen (read a challenge dialog and type into it) can answer a dialog with a code, but not Windows Hello, the password prompt or polkit; a process that reads the key store and edits `settings.json` with the checksum key bypasses the broker without any prompt (docs/user-verification.md, "Limits"; docs/daemon.md, "Threat model and limits"). On a machine without a screen the verification is refused unless the administrator turns it off in `policy.json`.

## Install time, first run, updates

- **Default.** The product starts in `ask`. The value is the constant `DEFAULT_APPROVAL_MODE` in `crates/daemon/src/settings.rs`; changing that line changes the default of a fresh installation. The status carries it as `approval_default`, and the first-run step of the window preselects it and, when it is not `ask`, shows the notice `wizard.requests.defaultNotice` ("Unattended mode is preselected. Choose "Ask me for every request" if you want to answer requests yourself.", in all ten languages).
- **First-run window.** After the vault and the agents there is a step "Requests": "Ask me for every request" (preselected) or "Never ask me" with the risk text, the duration and the same risk dialog and the same confirmation by the operating system as the Settings page. Nothing is sent for "Ask me". The last step is "Updates": "Only notify" (the default) or "Install automatically" (a weakening with the same dialog and confirmation).
- **Installer.** `vaultwarden-mcp-broker setup --approval-mode ask|allow_all [--for 1h|24h|7d]` writes the mode before the daemon starts, through the settings store of the daemon (the checksum is recorded, so the first start finds the file genuine). `allow_all` is a weakening and follows the rules of `settings set`: a terminal on standard input and output, no recognised agent among the parents of the process (exit code 3 otherwise, nothing installed or written), the risk text and the question, and then the operating system asks the person on the screen (Windows Hello, the password prompt, polkit, or a dialog with a code that is typed into the terminal). On a machine without a screen the installer refuses (`verification_unavailable`) unless the administrator wrote `{"user_verification": "off"}` into `policy.json`. There is no flag that skips the confirmation: a flag typed at the install terminal (`--accept-risk`) was left out because an agent that runs the installer types the same flag. `ask` needs none of this. When a daemon already runs on the data directory the command refuses and points to `settings set approval_mode`.
- **Update.** `update` (manual or automatic) and `rollback` replace the program and restart the daemon; they never write `settings.json` or `integrity.json` (only `uninstall --purge` removes them). The mode and its end are read again at the restart; an end that passed in the meantime is closed at the start (`approval_mode=ask (expired)` in the journal).

## Pending approvals when the mode comes on

Requests that wait in the queue at the moment of the switch are answered by the switch: allowed once (`decision: allowed_auto`, `auto: true` in the `approval` entry). A waiting request whose item has URIs that do not admit its host is refused instead (`decision: deny`, `auto: true`), as a new call would be. A request that arrives while the mode is on is answered before it is queued; the queue also checks once more after a request is queued, so a request that raced with the switch is never left waiting. The engine entry of such a call may carry `allow_once` in `decision`; the `approval` entry carries the marker.

## The end of a timed mode

The end is checked on every use (no timer), so it holds across a restart:

- the wall clock passed `allow_all_until`: the mode is switched off in the settings and the entry `settings: approval_mode=ask (expired)` is written;
- a monotonic clock, started when the end was read, also counts the remaining time: putting the wall clock back while the daemon runs does not stretch the mode (after a restart the remaining time is taken from the wall clock again, so a clock put back across a restart can stretch it by that much, never beyond 7 days from now);
- an end more than 7 days ahead (the daemon never sets one) or one that cannot be read switches the mode off: it was edited, or the clock was moved a long way.

A mode "until turned off" has no end.

## `settings.json` edited by hand

`approval_mode` and `allow_all_until` are in `settings.json` and covered by the same HMAC as the other fields (`integrity.json`). A file that says `allow_all` and whose checksum is not on record is not believed either, so removing `integrity.key` and `integrity.json` together with the edit does not help. A file changed outside the daemon does not match its checksum: at the start the settings go back to the safe defaults (`ask`, the end removed), the window and `status` show the notice ("… unattended mode off"), and the journal has an `integrity` entry. The check is a detector, not a defence against code that reads the key of the integrity file (docs/daemon.md).

## Where it shows

- Window: a banner on every page ("Unattended mode is on: agents get secrets without asking you", with the end if there is one, and the button "Turn questions back on"); the Settings page has a card with the state, the durations and the risk text. The activity log reads `allowed_auto` as "allowed without asking (unattended mode)".
- Terminal: `status` prints the mode and its end; `settings` lists `approval_mode`.
- API: `GET /api/status` and `GET /api/settings` carry `approval: {mode, until}`.
- The client process of an agent learns the mode from the daemon (`allow_all` in the settings the daemon sends with a value), so its engine writes `allowed_auto` and does not ask again.

## Not changed

The text the MCP server gives to agents says nothing about the mode: an agent is not told how to turn it on, and there is nothing it could do about it.
