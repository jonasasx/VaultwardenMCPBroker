# Unattended mode (`approval_mode = allow_all`)

## What and why

By default every `http_request`, `exec`, `write_file` and every substitution of a wrapped MCP server waits for a person: once, always (for a site) or deny. On a machine where agents run with nobody at the screen (a build server, a night job, a long unattended task) that wait ends in a timeout, and the work stops.

The unattended mode removes the question. The setting `approval_mode` is `ask` (the default) or `allow_all`. With `allow_all` the daemon lets every call through without asking a person and writes it to the audit trail as `allowed_auto`.

An optional end (`allow_all_until`) makes the mode temporary: 1 hour, 24 hours or 7 days. Without an end it lasts until a person turns it off. When an end passes, the daemon is back in `ask` by itself.

## What it removes and what it keeps

| | Unattended mode |
|---|---|
| Question for `http_request`, `exec`, `write_file`, wrapped MCP tools | removed: the call is allowed (`allowed_auto`) |
| Vault locked | kept: refused (`locked`) |
| Item or field not found, name ambiguous | kept: refused |
| Host binding of an item that has URIs | kept as a hard check: a request to a host that no URI admits is refused (`host_denied`), without a question. This holds even when the person turned `bind_host` off: nobody is there to look at the host |
| `destination_item` (an address admitted by the URIs of an item, no value substituted) | the same rule as for a value: no question, and an address that no URI admits is refused whatever `bind_host` says. An item with no URIs is refused (there is nothing to bind to; a value of such an item would be released) |
| Item with no URIs | nothing to bind to: the value goes to any host the agent names. This is the accepted limit of the mode |
| Output scrubbing | kept, always on |
| Private ranges, cloud metadata, redirects, `write_file` deny lists | kept (they are in the engine, not in the question) |
| Audit trail | every call is written by the engine with the agent found among its processes (`agent`) and the name the client gave (`client`); a call that the mode let through without a question has `decision: allowed_auto`. The daemon also writes an `approval` entry for it (`decision: allowed_auto`, `auto: true`, `client`, `agent`, `pid`). A call to an item with URIs on a host that matches is released as before (`uri_match`, no question in either mode) and has only the engine entry |
| "Always allow" decisions | not needed while the mode is on; the stored ones stay and apply again when it ends |

## Risk

Any agent, and anything an agent reads (a web page, a file, a message: prompt injection), can pull every secret the vault holds, one item at a time, and the person sees it only in the audit trail afterwards. Turn the mode on only for a machine and a time where that is acceptable. A mode with no end is the riskiest choice: it stays until somebody turns it off.

## Who may switch it, and how

The mode is a setting like the others. In the default model ([trusted-user.md](trusted-user.md)) nothing asks for a person: whoever can reach the broker as the user (the person in the window or a terminal, a script, a service, an agent that runs a shell) turns it on, from a machine with a screen or without one. The change is written to the audit trail with the way in (`window`, `cli`, `installer`), the client and the agent found among the parents (`tool: settings`, `initiator`, `agent`).

- **The window.** `PUT /api/settings` with `approval_mode: "allow_all"` and `allow_all_for` (`1h`, `24h`, `7d`, `forever`). The durations in the window are 1 hour, 24 hours, 7 days and "Until I turn it off". The window preselects `1h`: a default that is clicked through should be the safe one. Shortening the end of a running mode, and turning the mode off (`approval_mode: "ask"`), are never questions.
- **The terminal.** `vaultwarden-mcp-broker settings set approval_mode allow_all [--for 1h|24h|7d|forever]`. It works without a terminal and from a script. **Without `--for` the mode has no end**; `--for forever` says the same explicitly, which is better in a script that someone reads later. The command prints the risk. `--yes` answers its yes/no questions with yes. `settings set approval_mode ask` turns the mode off.
- **The installer.** `vaultwarden-mcp-broker setup --approval-mode ask|allow_all [--for 1h|24h|7d|forever]` writes the mode before the daemon starts. It runs without a terminal, a screen or a typed phrase (a provisioning script, a Dockerfile, a service unit).

There is no MCP tool that changes settings; an agent that has a shell can run the commands above like any other process of the user. What stands between an agent and the mode is the instructions the agent is given and the fact that the change is journalled, not a barrier in the broker.

**The strict mode.** With `user_verification = ask` (opt-in, or pinned by the administrator's `policy.json`, [user-verification.md](user-verification.md)) turning the mode on, or moving its end further away (including to "forever"), is a weakening: the terminal needs a terminal and no agent among the parents, prints the risk and asks "Make this change anyway?", and then the operating system asks the person on the screen (Windows Hello, the password prompt, polkit, or a dialog with a code). The window refuses a session that an agent was seen opening (`session_opened_by_agent`). The installer refuses an unattended mode on a machine where nothing can ask (`verification_unavailable`) and, without a terminal or with an agent among the parents, exits with code 3.

The limit in both modes: a process of the same user that reads the key store and edits `settings.json` with the checksum key bypasses the broker without any prompt (docs/daemon.md, "Threat model and limits"). `settings.json` is read once, at the start (below).

## Install time, first run, updates

- **Default.** The product starts in `ask`. The value is the constant `DEFAULT_APPROVAL_MODE` in `crates/daemon/src/settings.rs`; changing that line changes the default of a fresh installation. The status carries it as `approval_default`, and the first-run step of the window preselects it and, when it is not `ask`, shows the notice `wizard.requests.defaultNotice` ("Unattended mode is preselected. Choose "Ask me for every request" if you want to answer requests yourself.", in all ten languages).
- **First-run window.** After the vault and the agents there is a step "Requests": "Ask me for every request" (preselected) or "Never ask me" with the risk text and the duration, as on the Settings page; in the strict mode the same risk dialog and the same confirmation by the operating system apply. Nothing is sent for "Ask me". The last step is "Updates": "Only notify" (the default) or "Install automatically" (a weakening; in the strict mode with the same dialog and confirmation).
- **Installer.** `vaultwarden-mcp-broker setup --approval-mode ask|allow_all [--for 1h|24h|7d|forever]` writes the mode before the daemon starts, through the settings store of the daemon (the checksum is recorded, so the first start finds the file genuine). Without `--for` the mode has no end. In the default model the command needs no terminal, no screen and no confirmation; it is written to the audit trail as `tool: settings`, `initiator: installer`, with the agent found among the parents. In the strict mode `allow_all` is a weakening with the rules of `settings set`: a terminal on standard input and output, no recognised agent among the parents (exit code 3 otherwise, nothing installed or written), the risk text and the question, and then the operating system asks the person on the screen; where nothing can ask, the installer refuses (`verification_unavailable`). A flag typed at the install terminal (`--accept-risk`) was left out because an agent that runs the installer types the same flag. `ask` needs none of this. When a daemon already runs on the data directory the command refuses and points to `settings set approval_mode`.
- **Update.** `update` (manual or automatic) and `rollback` replace the program and restart the daemon; they never write `settings.json` or `integrity.json` (only `uninstall --purge` removes them). The mode and its end are read again at the restart; an end that passed in the meantime is closed at the start (`approval_mode=ask (expired)` in the journal).

## Pending approvals when the mode comes on

Requests that wait in the queue at the moment of the switch are answered by the switch: allowed once (`decision: allowed_auto`, `auto: true` in the `approval` entry). A waiting request whose item has URIs that do not admit its host is refused instead (`decision: deny`, `auto: true`), as a new call would be. A request that arrives while the mode is on is answered before it is queued; the queue also checks once more after a request is queued, so a request that raced with the switch is never left waiting. The engine entry of such a call may carry `allow_once` in `decision`; the `approval` entry carries the marker.

## The end of a timed mode

The end is checked on every use (no timer), so it holds across a restart:

- the wall clock passed `allow_all_until`: the mode is switched off in the settings and the entry `settings: approval_mode=ask (expired)` is written;
- a monotonic clock, started when the end was read, also counts the remaining time: putting the wall clock back while the daemon runs does not stretch the mode (after a restart the remaining time is taken from the wall clock again, so a clock put back across a restart can stretch it by that much, never beyond 7 days from now);
- an end more than 7 days ahead (the daemon never sets one) or one that cannot be read switches the mode off: it was edited, or the clock was moved a long way.

The 7-day ceiling applies only to an end that is set. A mode without an end (no `--for`, or `forever`) has none: it lasts until a person turns it off.

## `settings.json` edited by hand

`approval_mode` and `allow_all_until` are in `settings.json` and covered by the same HMAC as the other fields (`integrity.json`). A file that says `allow_all` and whose checksum is not on record is not believed either, so removing `integrity.key` and `integrity.json` together with the edit does not help. A file changed outside the daemon does not match its checksum: at the start the settings go back to the safe defaults (`ask`, the end removed), the window and `status` show the notice ("… unattended mode off"), and the journal has an `integrity` entry. The check is a detector, not a defence against code that reads the key of the integrity file (docs/daemon.md).

## Where it shows

- Window: a banner on every page ("Unattended mode is on: agents get secrets without asking you", with the end if there is one, and the button "Turn questions back on"); the Settings page has a card with the state, the durations and the risk text. The activity log reads `allowed_auto` as "allowed without asking (unattended mode)".
- Terminal: `status` prints the mode and its end; `settings` lists `approval_mode`.
- API: `GET /api/status` and `GET /api/settings` carry `approval: {mode, until}`.
- The client process of an agent learns the mode from the daemon (`allow_all` in the settings the daemon sends with a value), so its engine writes `allowed_auto` and does not ask again.

## Not changed

The text the MCP server gives to agents says nothing about the mode: an agent is not told how to turn it on.
