# Broker daemon management window API

The contract between the daemon (`crates/daemon`, `src/http.rs`) and the window UI. This is the entry point for the UI developer: everything needed for the screens "connect and unlock", "status", "approvals", "audit trail", "settings", "Always decisions" and "connected agents". Architecture and threat model are in [daemon.md](daemon.md).

Error texts (`error.message`) are for a person and depend on the language of the daemon (default English; see "Language" below and [i18n.md](i18n.md)); the texts quoted in this document are the English ones. Codes (`error.code`) and `field` never depend on the language: the UI picks its behavior from them.

## How the window reaches the daemon

1. The daemon listens on `127.0.0.1` only. Port 47821; if it is taken, any free port. The actual port is stored in `daemon.json` next to the data (`http_port`) and in the `GET /api/status` response (`window.port`).
2. The window is opened by the daemon. The user starts it from the Start menu → "Vaultwarden MCP Broker" (or with `vaultwarden-mcp-broker open` in their own terminal); the command asks the daemon over IPC (`open_window`), the daemon answers with the one-time address, and the command starts the browser in its own session (`ShellExecute` on Windows, `/usr/bin/open` on macOS and `xdg-open` from a fixed directory on Linux, never through `PATH`); the address is printed nowhere (the release build has no `open --no-browser`; [sessions.md](sessions.md)). Whoever can speak IPC as a verified client gets that address; the window session is a convenience, not a proof of who sits behind it (see point 5, [trusted-user.md](trusted-user.md) and, for the strict mode, [user-verification.md](user-verification.md)). The daemon also opens the window on its own initiative when it is waiting for an approval or the vault is locked. If the window is not open and an agent is waiting for an answer, the daemon also shows a system notification "An agent is waiting for your answer: <agent> asks for access to the item "<item>"" (the text is in the language of the daemon) (Windows; clicking it opens the window on the requests; the text contains no values and no commands). Address in the browser: `http://127.0.0.1:<port>/#token=<64 hex>&view=<view>`. `view`: `status` (default), `unlock`, `approvals`.
   In the **strict mode** only (`user_verification = ask`, [user-verification.md](user-verification.md)) a window request is **refused** (`window_forbidden`, text "The window has to be opened by the user: Start menu → "Vaultwarden MCP Broker"" (the text depends on the language of the daemon)) if a recognized agent (Claude Code, Codex, Qwen Code; the same chain as in `GET /api/connections`) is found among the caller's parent processes. The refusal is written to the audit trail together with the agent. In the default mode the window opens for any caller; the agent found among its parents is recorded in the audit trail and as `window_opened_by_agent` of the session. The choice and the remaining risk are described in [daemon.md](daemon.md), section "Window and agent".
3. The page `/` (static, no token) reads the fragment, **removes it from the address at once** (`history.replaceState`) and exchanges the token for a session: `POST /api/session {"token": "..."}`. The token is single-use and lives **30 s**. The response carries the session identifier **in the body** (`{"result": "ok", "session": "<64 hex>"}`); there are no cookies (a cookie is sent to any `127.0.0.1` port, so the window session is bound to a header instead). The page keeps the identifier only in the tab's memory and sends it in the `X-Broker-Session` header on every request. A session lives 12 hours and does not survive a page reload; after that (or after a reload) any call returns 401, and the page shows "The window is out of date" with the text "Close the window and open "Vaultwarden MCP Broker" from the Start menu.". Every token issue and every session creation is written to the audit trail (`tool: window`) together with the initiating agent, if there is one.
4. Without the `X-Broker-Session` header (or with a wrong value; cookies are not accepted) every `/api/*` except `POST /api/session` returns 401.
5. Changes that weaken protection (the list is under `PUT /api/settings`) and the answers "Allow once" and "Always allow" to a request of an agent work at once in the default mode (`user_verification = off`): nothing asks the person, and the audit trail records the way in, the client and the agent seen among the parents. In the **strict mode** (`user_verification = ask`) they need the **verification of the person**: the operating system asks him on the screen of the computer (Windows Hello, the password prompt, polkit), or a dialog with a code that the person types into the window. A window session, the age of a session and `window_opened_by_agent` are not proof of anything; the last one is only a hint that, in the strict mode, refuses an agent that was seen opening the window. Details: [trusted-user.md](trusted-user.md), [user-verification.md](user-verification.md) and `PUT /api/settings`.

The page must poll the API: `GET /api/status` every 3-5 seconds. While the page is polling (the last call is not older than 20 s), the daemon considers the window open and does not open the browser itself. The approval list, `GET /api/approvals`, is polled in the same loop.

## Request requirements (checked on every call)

| Check | Rule | Refusal |
|---|---|---|
| Host | `127.0.0.1:<port>` or `localhost:<port>`, anything else is rejected (DNS rebinding protection) | 403 `forbidden_host` |
| Origin | if present, must be `http://127.0.0.1:<port>` or `http://localhost:<port>`; required for `POST`, `PUT`, `DELETE` (the browser sets it itself for `fetch`) | 403 `forbidden_origin` |
| Sec-Fetch-Site | if present, only `same-origin` or `none` | 403 `forbidden_origin` |
| Content-Type | for requests with a body, only `application/json` | 415 `unsupported_media_type` |
| Body size | at most 64 KiB | 413 `too_large` |
| Session | the `X-Broker-Session` header with the identifier from the body of the `POST /api/session` response; cookies are not accepted. A preflight `OPTIONS` request (sent by the browser for a foreign page that wants to send this header) gets 403 `forbidden_origin` without `Access-Control-*` | 401 `unauthorized` |

All responses (static files and API) carry `Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `Cache-Control: no-store`, `X-Frame-Options: DENY`. Consequences for the UI: no inline script or inline style, no external addresses (fonts, CDN, analytics), `fetch` only to its own origin. Static files: the UI from `ui/dist` is embedded into the binary at build time (`build.rs`, `src/assets.rs`); `VW_MCP_BROKER_UI_DIR` enables serving from disk only in a debug build (feature `dev-env`), a release build ignores it; UI routes (`/log`, `/settings`, ...) return `index.html`, a file with an extension that does not exist returns 404. Without `ui/dist` a placeholder page from `crates/daemon/web/` is served. The UI structure is described in [ui.md](ui.md).

## Error format

```json
{"error": {"code": "invalid_field", "message": "The e-mail address is not valid", "field": "email"}}
```

`code` and `field` never depend on the language. `message` is a text for a person, in the language of the daemon (setting `language`, see "Language" below); the examples in this document show the English texts (the default language); in another language the same `code` comes with a translated `message`. `field` is present only for field errors.

## Endpoints

### `POST /api/session` - sign in with a token

Request: `{"token": "<from the address fragment>"}`. Response 200: `{"result": "ok", "session": "<64 hex>"}`, no `Set-Cookie`. Error: 401 `bad_token`, "The sign-in link is not valid or has already been used. Open "Vaultwarden MCP Broker" from the Start menu".

### `DELETE /api/session` - sign out

Response 200: `{"result": "ok"}`. The session stops being valid.

### `GET /api/status`

```json
{
  "state": "unlocked",
  "lock_reason": null,
  "expires_at": "2026-12-19T10:15:00Z",
  "retention_days": 7,
  "memory_only": false,
  "key_store": {"kind": "secret-service", "survives_restart": true},
  "restore_pending": false,
  "server": "https://vault.example.com",
  "email": "user@example.com",
  "configured": true,
  "version": "0.1.0",
  "pending_approvals": 0,
  "clients": 2,
  "agents": [
    {"id": "claude-code", "name": "Claude Code", "found": true},
    {"id": "codex", "name": "Codex", "found": true},
    {"id": "qwen-code", "name": "Qwen Code", "found": false},
    {"id": "agent-hub", "name": "Agent Hub", "found": true}
  ],
  "capabilities": {"clients": true, "wrap": true},
  "policy": {"max_retention_days": 30, "choices": [0, 1, 3, 7, 14, 30], "invalid": false, "default_server": "https://vault.example.com"},
  "window": {"port": 47821},
  "protection": {"ask_on_first_use": true, "bind_host": true},
  "verification": {"mode": "off", "strict": false, "setting": "off", "pinned": false},
  "window_opened_by_agent": null,
  "tamper_notice": null,
  "language": "auto",
  "language_effective": "en"
}
```

| Field | Meaning |
|---|---|
| `state` | `unlocked` or `locked` |
| `lock_reason` | when `locked`: `not_unlocked` (not unlocked since the daemon started and there is no saved key), `manual`, `expired` (the key's retention period has ended), `auth_failed` (the server rejected the saved key: the master password was changed, the account was logged out, the token was revoked), `idle` (auto-lock), `tampered` (the saved key is damaged or replaced), `server_unreachable` (the key is intact, the server is unreachable, the daemon retries once a minute), `restoring` (right after a start the daemon checks the saved key with the server and repeats a failed attempt after 1, 2, 4 and 8 s; a few seconds, nothing to do); `null` when `unlocked` |
| `expires_at` | end of the retention period, RFC 3339 UTC; `null` in the "until the broker restarts" mode |
| `retention_days` | the selected period, `0` means "until the broker restarts"; `null` when `locked` |
| `memory_only` | the key is only in memory, it is not on disk |
| `key_store` | where the key of the saved session lives: `kind` is `dpapi` (Windows), `keychain`, `secret-service`, `kernel-keyring`, or `memory` (macOS and Linux without a usable store); `survives_restart` is `false` for `memory`: the saved key is lost when the daemon restarts (`vaultwarden-mcp-broker status` prints a warning; the window does not show it yet). Added with the Linux and macOS port; older daemons do not send it |
| `restore_pending` | the key is saved, the daemon is waiting for the server (`lock_reason` is `restoring` or `server_unreachable`) |
| `server`, `email` | the connected account (when `locked`, taken from the settings) |
| `configured` | both the server and the e-mail are set |
| `agents` | agents found on the machine by their settings directories (`~/.claude`, `~/.codex`, `~/.qwen`, `~/.agent-hub`); `found` means the directory exists. For connecting and for state, use `GET /api/clients` |
| `capabilities` | what this daemon build can do: `clients` - connecting agents, `wrap` - wrapping other MCP servers. `false` means hide the corresponding screens (the routes answer 503 `unavailable`) |
| `clients` | the number of currently connected `vaultwarden-mcp-broker mcp`/`wrap` processes |
| `window_opened_by_agent` | `null` unless the strict mode is on. In the strict mode: `null` or the id of the agent (`claude-code`, ...) if this session's window was opened by an agent; if not `null`, show a warning that an agent opened this window, not the user and do not offer to weaken protection. In the default mode the field is always `null`: nothing refuses a window an agent opened, so the page has nothing to warn about (the audit trail still names the agent) |
| `language` | the setting `language`: `auto` (follow the system) or a language id (`en`, `ru`, `zh-CN`, `es`, `pt-BR`, `de`, `fr`, `ja`, `ko`, `th`). The window applies it on every poll of the status |
| `language_effective` | the id of the language the daemon uses now for its texts (the setting, or what `--lang`, `VW_MCP_BROKER_LANG` or the operating system gave when the setting is `auto`) |
| `tamper_notice` | `null` or a text in the language of the daemon: at startup the daemon found `settings.json` and/or `decisions.json` changed not through the daemon (the checksum did not match). The settings were reset to safe values and the "Always" decisions were deleted. Show it prominently; the text stays until the daemon is restarted |
| `approval` | `{"mode": "ask" or "allow_all", "until": RFC 3339 or null}`: the unattended mode ([unattended-mode.md](unattended-mode.md)). While `mode` is `allow_all` show the banner "Unattended mode is on: agents get secrets without asking you" on every page, with the end and the button "Turn questions back on" (`PUT /api/settings` with `approval_mode: "ask"`, no code). A timed mode whose end passed is reported as `ask` |
| `verification` | `{"mode", "strict", "setting", "pinned"}`. `strict` is `true` when the operating system asks the person before the protection is weakened or an agent is let in ([user-verification.md](user-verification.md)); `setting` is the setting `user_verification` (`off` or `ask`); `pinned` is `true` when the administrator's `policy.json` pins `ask` (the setting cannot be turned off). `mode` is `off` while `strict` is `false` (nothing is asked: the default), and with `strict: true` it is `system` (the operating system asks: Windows Hello, a password prompt, polkit), `challenge` (a dialog with a code on the screen, the code is typed into the window) or `unavailable` (no screen, or the daemon is not in the session of the user: sensitive changes are refused with `verification_unavailable`) |
| `protection` | the protection state from the settings: `ask_on_first_use`, `bind_host`. If at least one is `false`, show the label "Protection weakened" on the main screen |
| `policy` | the retention ceiling from the administrator's `policy.json`; `choices` are the values allowed for the form's list; `invalid` means the policy file is damaged and only `0` is in effect; `default_server` is the server address that the connection form offers while nothing is saved (an empty string means not set or the value is not valid) |

The display "Unlocked until <date>" is built from `expires_at`, in the browser's local time.

### `POST /api/unlock` - unlock (two steps with 2FA)

First call, the password:

```json
{"server": "https://vault.example.com", "email": "user@example.com",
 "password": "…", "retention_days": 7}
```

`server` and `email` may be omitted: they are taken from the settings. An address different from the saved one requires `"confirm_server_change": true` (see the error table): the vault password will go to the new address. `retention_days` is one of the `choices` from `/api/status` (by default from the settings, 7).

Response 200, 2FA not needed:

```json
{"result": "unlocked", "warning": null, "status": { …the same object as in GET /api/status… }}
```

`warning` is a string if the sign-in could not be saved to disk and the vault is unlocked only until the broker stops ("Could not save the sign-in to disk: the vault stays unlocked until the broker stops"). Show it to the user.

Response 200, 2FA required:

```json
{"result": "twofactor_required", "providers": ["authenticator", "email"],
 "attempt": 1, "retry": false, "message": "Enter the verification code"}
```

(English message: "Enter the verification code".) The daemon keeps the started sign-in for 120 s and **does not ask for the password a second time**. Second call, the code:

```json
{"twofactor": {"provider": "authenticator", "code": "123456"}}
```

Responses: `unlocked` (as above), or `twofactor_required` again with `"retry": true`, `"attempt": 2`, `"message": "The code was not accepted. Enter the code again"`; up to three attempts, then 422 `invalid_credentials`. The user chooses the method (`authenticator` - an authenticator app, `email` - a code by e-mail); for `email` the page first calls `POST /api/unlock/email`. The password and the code can also be sent in one call (`password` and `twofactor` together).

The password and the code are erased from the daemon's memory right after use and never reach the audit trail. The page clears the password field after the response in any case.

Errors:

| HTTP | `code` | Text |
|---|---|---|
| 400 | `invalid_field` (`server`) | "The server address must start with https://" / "The server address is not valid" / "The server asks for weak encryption parameters for the vault password ..." (PBKDF2 below 100,000 iterations, Argon2id below 2 iterations or 16 MiB; an administrator can allow `allow_weak_kdf` in `policy.json`) |
| 409 | `confirmation_required` (`server`) | "The vault password will be sent to "...", but the saved server address is "...". Confirm the change of address": `server` in the request differs from the saved one. Repeat with `"confirm_server_change": true` after the user's explicit confirmation |
| 403 | `session_opened_by_agent` | strict mode only: the window was opened by an agent, changing the server address in it is disabled |
| 400 | `invalid_field` (`email`) | "The e-mail address is not valid" |
| 400 | `invalid_field` (`retention_days`) | "The retention period is at most N days (limit set by the administrator)" |
| 400 | `invalid_field` (`password`) | "Enter the vault password" |
| 400 | `invalid_field` (`twofactor.provider`) | "Verification method: authenticator or email" |
| 400 | `invalid_field` (`twofactor`) | "This verification method is not turned on for the account" |
| 409 | `no_pending_unlock` | "The sign-in has not started or has expired. Enter the vault password again" (a code was sent without a password and there is no started sign-in) |
| 422 | `invalid_credentials` | "Wrong vault password or verification code" |
| 422 | `twofactor_unsupported` | "The account uses a verification method that the broker does not support. Turn on the code from an authenticator app or the code by e-mail" (WebAuthn, Duo and YubiKey are not supported) |
| 422 | `new_device` | "The server asks you to confirm a new device. Confirm the sign-in by e-mail and try again" |
| 429 | `rate_limited` | "Too many password attempts. Wait N s and try again" + the `Retry-After` header |
| 502 | `server_unreachable` | "The vault server is unreachable. Check the server address and the network" |
| 500 | `internal` | "Internal broker error. Try again" |

Limit: 5 password attempts per minute for the whole daemon. Every call with a password counts (right or wrong); the second step with a code does not. After a successful sign-in the server address and the e-mail are saved in the settings.

### `POST /api/unlock/email` - send a code by e-mail

Body `{}`. Requires a started sign-in that is waiting for a code. Response 200: `{"result": "sent"}`. Errors: 409 `no_pending_unlock`, 502 `server_unreachable`.

### `POST /api/server/check` - check the server address

Request `{"server": "https://vault.example.com"}`. The daemon asks the server what it is, **sending neither the password nor the real e-mail**: `GET /api/config`, and if the server does not answer like Bitwarden-compatible ones, `prelogin` with a made-up address. Response 200:

```json
{"result": "ok", "reachable": true, "kind": "vaultwarden", "version": "2025.12.0",
 "message": "Server found: it is a Vaultwarden vault"}
```

(English message: "Server found: this is a Vaultwarden password vault".)

`kind`: `vaultwarden`, `bitwarden` (another compatible server, "Server found: it looks like a Bitwarden vault") or `unknown` (it answers but does not look like one: "The server answers, but it does not look like a password vault. Check the address"). If the server does not answer (address, network, certificate): also 200, `reachable: false`, `kind: null`, "The server does not answer. Check the address and the network connection (a server in a closed network needs a VPN)". An address that fails validation (`https://` or `http` on loopback): 400 `invalid_field` (`server`). At most 12 checks per minute (429 `rate_limited`). The page calls the check when the connection form is submitted and does not continue if the server is not found, until the person confirms.

### `POST /api/lock` - lock now

Body `{}`. Erases the key from memory and from disk (`session.bin`, entropy). Response 200: `{"result": "locked", "status": {…}}`; the status has `lock_reason: "manual"`.

### `PUT /api/retention` - shorten the period

Request `{"days": 1}`. The period is counted from the last entry of the vault password and can **only be shortened**: the new value must give an end earlier than the current one. `0` switches the key to the "until the broker restarts" mode (the file on disk is deleted). If the new end is already in the past, the vault is locked. Response 200: `{"result": "ok", "status": {…}}`.

| HTTP | `code` | Text |
|---|---|---|
| 400 | `invalid_field` (`days`) | "There is no such retention period" / "The period can only be shortened. To extend it, unlock the vault again" / "The key is kept in memory only: the period cannot be extended without entering the password" |
| 409 | `locked` | "The vault is locked" |

### `GET /api/approvals` - pending approvals

```json
{"approvals": [{
  "id": "9f2c41aa7be0d311",
  "client": "claude-code",
  "agent": "claude-code",
  "item": "Tracker example",
  "fields": ["password"],
  "host": "tracker.example.test",
  "action": "http_request",
  "scope": "http:tracker.example.test",
  "method": "GET",
  "path": "/api/v1/issue/{{vw:Tracker example:field:issue}}",
  "command_preview": null,
  "file_path": null,
  "template_preview": null,
  "always_allowed": true,
  "host_mismatch": false,
  "record_hosts": ["tracker.example.test"],
  "created": "2026-12-12T18:10:03Z",
  "expires_at": "2026-12-12T18:12:03Z",
  "seconds_left": 97,
  "total_seconds": 300
}]}
```

| Field | What to show |
|---|---|
| `client` | the agent as it introduced itself (MCP `clientInfo.name` or `--client`) |
| `agent` | the agent found by the daemon through the chain of parent processes; a hint, not proof of identity; `null` if there is no known agent in the chain. Show it alongside if it is not `null` and differs from `client` |
| `item`, `fields` | the item and the fields the call uses |
| `action` | `http_request`, `exec`, `write_file`, `mcp_tool` |
| `host` | the request host (`http_request` only) |
| `scope` | the scope of an "Always" decision: `http:<host>`, `exec`, `write_file`, `mcp:<name>` |
| `method` | `http_request`: the method; otherwise `null` |
| `path` | `http_request`: the path **as the agent typed it**, without the query; placeholders stay as `{{vw:…}}`, there are no values; otherwise `null` |
| `command_preview` | `exec`: the command as typed, the first 300 characters (`…` at the end if truncated); for `mcp_tool`, the tool name and arguments in the same way; otherwise `null` |
| `file_path`, `template_preview` | `write_file`: the path and the first 300 characters of the template with unexpanded placeholders; otherwise `null` |
| `always_allowed` | whether "Always" can be answered. `true` only for `http_request` to a host; for `exec`, `write_file` and `mcp_tool` (scope `mcp:*`) it is `false`: do not show the "Always" button, only "Allow once" and "Deny" remain |
| `host_mismatch` | `http_request`: the item has addresses and none matched the request address (scheme, host, port). This happens when host binding is off or the agent asks for the wrong site: show a yellow banner "the address does not match the item's address" and do not offer "Always" |
| `record_hosts` | hosts from the item's addresses (up to three, without duplicates; `*.host` for a pattern), so the UI can write "the item specifies: ..." |
| `seconds_left`, `total_seconds` | how much is left before the timeout refusal and how long the request waits in total (300 s); the window shows the last 30 s in red |

Show everything that is present: the user decides by the method and path, by the command text, by the file and template, not by the item's name. The card contains no secret values and cannot: the fields are taken from the agent's arguments before substitution. The list is ordered from old to new. After 5 minutes (300 s) the request disappears and the agent gets a refusal with the reason "the user did not answer the request in the broker window"; the audit trail has `decision: timeout`.

### `POST /api/approvals/{id}` - answer

Request `{"decision": "allow_once" | "allow_always" | "deny", "verify"?: {"id", "code"}}`. "Allow once" applies to one agent call (all fields of one item in that call). "Always allow" is saved for the pair (agent, item, scope) in `decisions.json` and is revoked through `DELETE /api/decisions/{id}`. Response 200: `{"result": "ok"}`. Errors: 404 `not_found`, "The request has already been handled or has expired"; 400 `invalid_field` (`decision`), "Decision: allow_once, allow_always or deny". A decision `allow_always` for a request with `always_allowed: false` (`exec`, `write_file`, scope `mcp:*`) is rejected: 400 `invalid_field` (`decision`), ""Always allow" is not available for a command, a file write or a tool call: allow it once or deny it"; the request stays in the queue. At startup the daemon deletes earlier "Always" decisions for such scopes from `decisions.json`.

"Allow once" and "Always allow" are the answers that let an agent in, so in the default mode they work at once and the audit trail records the caller (`tool: verify`, `mode: off`, `agent`). In the strict mode the daemon asks the person for them ([user-verification.md](user-verification.md)): the request waits (up to 75 s) while the system asks him; after "Allow once" the window session stays verified for 5 minutes, "Always allow" asks every time. In the strict mode a machine that cannot ask answers 503 `verification_unavailable` (only "Deny" works there). When the system has only a dialog with a code, the first answer is `409 verification_required` with `error.verify: {"id", "mode": "challenge"}`; the page asks for the code that the dialog shows and repeats the request with `verify: {"id", "code"}`. A wrong code is `409 invalid_verification_code` (`error.verify.left`: tries left); three wrong codes or 120 s void the challenge (`409 verification_expired`). The other refusals: `403 verification_denied`, `504 verification_timeout`, `500 verification_failed`, `429 verification_busy` (another question is open, or too many were started). "Deny" asks nothing in either mode.

### `GET /api/audit?since=<RFC 3339>&limit=<1..1000>` - audit trail

Newest first, strictly newer than `since`, at most `limit` (default 200, ceiling 1000). Encode `since` in the address (`:` as `%3A`). Errors: 400 `invalid_field` (`since`: "Time in the format 2026-12-12T10:00:00Z"; `limit`: "A number from 1 to 1000").

```json
{"events": [
  {"t": "2026-12-12T18:10:09.123Z", "tool": "http_request", "client": "claude-code",
   "agent": "claude-code", "method": "GET", "host": "tracker.example.test", "path": "/api/v1/myself",
   "placeholders": ["Tracker example:password"], "decision": "allow_once", "status": "ok", "http_status": 200, "ms": 212},
  {"t": "2026-12-12T18:10:07Z", "tool": "approval", "client": "claude-code", "agent": "claude-code",
   "action": "http_request", "host": "tracker.example.test", "placeholders": ["Tracker example:password"],
   "decision": "allow_once", "status": "ok", "note": "http:tracker.example.test"}
]}
```

The event fields are the same as the engine's (`t`, `client`, `tool`, `method`, `host`, `path`, `placeholders`, `decision`, `status`, `http_status`, `error`, `at`, `ref`, `shell`, `command_sha256`, `command_len`, `exit`, `timed_out`, `bytes`, `sha256`, `overwritten`, `ms`, `note`); absent fields are not sent. The daemon adds `agent`. Secret values and request bodies are absent from the audit trail.

The `tool` values and their meaning:

| `tool` | Source | Meaning |
|---|---|---|
| `http_request`, `exec`, `write_file`, the tool name of a wrapped MCP server | engine | a call; `decision`: `uri_match` (the host matched the item's URI), `ask_off`, `allowed_auto` (the unattended mode), `allow_once`, `allow_always_stored`, `allow_always`, `deny`, `no_secrets` |
| `approval` | daemon | the decision on a request: `decision` = `allow_once`, `allow_always`, `allowed_auto` (the unattended mode let the call through without a question; `auto: true`, plus `client`, `agent` and `pid` of the process that asked), `deny`, `timeout`, `revoked`; `status` = `ok`, `denied`, `timeout`; `note` is the scope; a refusal by host: `decision: deny`, `error: "denied host"` |
| `vault` | daemon | `note`: `unlock retention_days=N`, `lock`, `expired`, `auth_failed`, `idle_lock`, `tampered`, `restored`, `restore_attempt_failed` (fields `attempt`, `ms`, `cause`), `restore_server_unreachable`, `unlock_failed`, `retention days=N`, `save_failed` |
| `settings` | daemon | a change of `ask_on_first_use`, `bind_host` or the approval mode (`approval_mode=allow_all until=...` (`until=forever` without an end), `approval_mode=ask (turned off by a person)`, `approval_mode=ask (expired)`); and a generic note for the settings that have no entry of their own: `server=...`, `email=...`, `idle_lock_minutes=...`, `language=...`, `user_verification=...`. `initiator`: `window`, `cli`, `installer` or `daemon`; `agent`: the agent seen among the parents of the caller (the opener of the window for `window`), or `null`. In the default mode nothing is asked, so this entry is where a change and its caller are recorded |
| `verify` | daemon | the question of the strict mode and its outcome. `note` is the purpose (`settings`, `approve`, `export` or `program`: the kind of action), `via` is `cli`, `window` or `installer`, `agent` the agent seen among the callers, `detail` says what is being done (for settings the new values, for example `bind_host=false`), `status` is `ok`, `pending` or `denied` (with `error`: the code of the refusal, and `busy`: the rule that said busy), `mode` is what answered: `system`, `challenge`, `unavailable`, or `off` in the default mode, where nothing is asked and the entry only records the caller. The code of a dialog is never in it |
| `cli` | daemon | a call of a terminal command that changes something or carries a password: `note` is the method, `status` (`ok`, or `denied` in the strict mode), `initiator` (`terminal` or the agent's name), `agent`, `pid` |
| `window` | daemon | issue of a sign-in token (`note: login token issued`, `via`: `open` at the user's request, `auto` on the daemon's initiative, `dev` in a test build), creation of a window session (`note: window session created`), a refusal to open the window for an agent (`status: denied`, `note: open refused…`); the `agent` field is the initiating agent, if there is one. Tokens are never written to the audit trail |
| `integrity` | daemon | at startup the settings or decisions file did not match its checksum: reset |
| `ipc` | daemon | a refusal to a process that is not the broker (`error: "peer image mismatch"`, `pid`) |
| `daemon` | daemon | `start`, `stop` |

Audit files are kept for 90 days; a query covers everything that exists.

### `GET /api/settings`, `PUT /api/settings`

```json
{"settings": {"server": "https://vault.example.com", "email": "user@example.com",
  "retention_days": 7, "ask_on_first_use": true, "bind_host": true, "idle_lock_minutes": 0,
  "headless": "auto", "update_policy": "auto", "language": "auto",
  "approval_mode": "ask", "allow_all_until": null},
 "approval": {"mode": "ask", "until": null},
 "policy": {"max_retention_days": 30, "choices": [0, 1, 3, 7, 14, 30], "invalid": false},
 "retention_choices": [0, 1, 3, 7, 14, 30]}
```

`PUT` accepts any subset of the `settings` fields (absent ones stay) plus the service fields `verify`, `confirm_server_change` and `allow_all_for`; the response is the same as for `GET`.

| Field | Meaning | Default |
|---|---|---|
| `server` | Vaultwarden address: `https://…` (http only for localhost) | empty |
| `email` | the account's e-mail | empty |
| `retention_days` | the period offered in the unlock form | 7 |
| `ask_on_first_use` | ask when an agent uses an item for the first time | on |
| `bind_host` | the value goes over HTTP only to the host from the item's URI (host binding) | on |
| `approval_mode` | `ask` (a person answers requests) or `allow_all` (unattended: no questions). Turning it on is a weakening of protection (asked only in the strict mode, see below); any other value: 400 `invalid_field` (`field: approval_mode`) | `ask` |
| `allow_all_for` | write-only, with `approval_mode: "allow_all"`: `1h`, `24h`, `7d` or `forever` (the default); the daemon sets `allow_all_until` from it; any other value: 400 `invalid_field` (`field: allow_all_for`). `allow_all_until` itself (RFC 3339, read-only) cannot be written. The 7-day ceiling applies only to an end that is set, never to `forever` ([unattended-mode.md](unattended-mode.md)) | `forever` |
| `user_verification` | `off` or `ask`: the strict mode ([user-verification.md](user-verification.md)). `ask` needs no verification; `off` while `ask` is on is a weakening (the verification below); with the administrator's pin `ask` the value `off` is refused (400 `invalid_field`, `field: user_verification`); any other value: 400 `invalid_field` | `off` |
| `idle_lock_minutes` | lock after N minutes without use (`0` means off, 1-1440) | 0 |
| `update_policy` | `notify` (check and tell; installing is the user's click), `auto` (install by itself; a weakening) or `off` (do not check). A forced update is shown under `notify`, never installed without the user | `notify` |
| `headless` | `auto`, `true`, `false`: whether the machine has a screen ([headless.md](headless.md)). `true` is a weakening in the strict mode | `auto` |
| `language` | language of the texts: `auto` or one of the ids listed under `GET /api/status`; any other value is refused with 400 `invalid_field` (`field: language`). A change takes effect at once for the texts of the daemon (unless the daemon was started with `--lang`, which stays) | `auto` |

The administrator's `policy.json` file (`%PROGRAMDATA%\vaultwarden-mcp-broker\policy.json`): `max_retention_days`, `allow_weak_kdf` (`false` by default), `default_server` (the Vaultwarden address that the connection form offers until a server is saved; it goes through the same validation as the server address, otherwise it is ignored) and `user_verification` (`"ask"` pins the strict mode: the setting cannot be turned off, and a file of any owner may do it because pinning only strengthens; any other value, the former `"off"` included, leaves the choice to the setting, whose default is `off`; [user-verification.md](user-verification.md)). While `allow_weak_kdf` is off, the daemon refuses to sign in to a server that announced PBKDF2 below 100,000 iterations or Argon2id below 2 iterations and 16 MiB (see the `invalid_field` error of `/api/unlock`).

Errors: 400 `invalid_field` for `server`, `email`, `retention_days` ("Password retention period: 0, 1, 3, 7, 14, 30. The administrator allows at most N days."), `idle_lock_minutes` (the auto-lock range message: 1 to 1440 minutes, or 0 to turn off); 409 `locked_required`, "To change the server or the e-mail, lock the vault first" (when the vault is unlocked); 500 `internal`, "Could not save the settings".

**A weakening of protection** is one of these changes (`settings::weakenings`): `ask_on_first_use` from `true` to `false`; `bind_host` from `true` to `false`; `approval_mode` to `allow_all`, or a later or missing end of a running `allow_all`; `update_policy` to `auto` or `off`; `idle_lock_minutes` longer or `0`; `retention_days` up and above 7; a changed `server`; `headless` to `true`; `user_verification` from `ask` to `off`.

In the default mode (`user_verification = off`) the `PUT` makes such a change at once: no question, no `verification_*` or `session_opened_by_agent` error, whoever holds the window session. The change is written to the audit trail (`tool: settings`, `initiator: window`, `agent`). In the **strict mode** the daemon takes it only after the **verification of the person**:

1. A window that an agent was seen opening (`window_opened_by_agent` is not `null`) is refused: 403 `session_opened_by_agent`. This is a hint, not the barrier.
2. The system asks the person on the screen of the computer. The `PUT` waits for the answer (up to 75 s). Yes: the change is made. No: 403 `verification_denied`. Nobody answers: 504 `verification_timeout`. The question could not be shown: 500 `verification_failed`. The machine cannot ask (no screen, the daemon is not in the session of the user): 503 `verification_unavailable`.
3. Where the system has nothing to authenticate with, a dialog on the screen shows a six-digit code and the first `PUT` answers `409 verification_required` with `error.verify: {"id", "mode": "challenge"}`. The window asks the person for the code and repeats the `PUT` with `"verify": {"id", "code"}`. The code is only on the screen of the computer: it is in no response, header, journal or log. Wrong code: `409 invalid_verification_code` (`error.verify.left`); void after three wrong codes or 120 s: `409 verification_expired`; one use, bound to the purpose.

There is no endpoint that issues a code (`POST /api/settings/confirm` was removed), and the age of the window session does not matter: in the strict mode the system's answer does. Strengthening protection (`true`) and the other fields ask nothing in either mode.

**Changing the server address** (`server` when a non-empty one is already saved): only while the vault is locked (otherwise 409 `locked_required`), (in the strict mode also in a window not opened by an agent: 403 `session_opened_by_agent`), and with confirmation (asked in both modes): without `"confirm_server_change": true` the answer is 409 `confirmation_required` (`field: server`), and the text names the old and the new address. The page shows the dialog "Your password will be sent to a different address" (the text names the old and the new address) and repeats the request with the flag.

### Language

The texts of the daemon that a person or an agent reads (the `message` of an error, the `blocked_text` and `message` of the update and wrapping answers, the texts of the terminal IPC, the notification of a waiting request) are produced in one process-wide language. The dictionaries are `crates/i18n/locales/<id>/daemon.json`; see [i18n.md](i18n.md).

- The setting `language` (`auto` or an id) is in `GET/PUT /api/settings`, the status carries `language` and `language_effective`, and the terminal IPC has the same fields in `cli_status` and `cli_settings_get`; `cli_settings_set` takes the key `language` (the id is matched ignoring case, `auto` or an id).
- Precedence in a process: `--lang <id>` of the command line, then the setting `language` (when it is not `auto`), then `VW_MCP_BROKER_LANG`, then the language of the operating system, then English. An old `settings.json` without the field is read as `auto`.
- Everything machine-readable does not depend on the language: error `code` and `field`, enumerations, audit fields, `--json` output.
- A text that has the data to be built from (a count, a date, a name) is built by the window from its own dictionary; the daemon sends the values.

### `GET /api/decisions`, `DELETE /api/decisions/{id}` - "Always" decisions

```json
{"decisions": [{"id": "a1b2c3d4e5f6", "client": "claude-code", "item": "Tracker example",
  "scope": "http:tracker.example.test", "decision": "allow_always", "created": "2026-12-12T18:10:07Z"}]}
```

`DELETE` revokes: the agent's next call will ask again. Response 200 `{"result": "ok"}`; an unknown `id` gives 404 `not_found` ("No such decision").

### `GET /api/connections` - connected processes

```json
{"connections": [{"id": 3, "pid": 14872, "image": "vaultwarden-mcp-broker.exe", "agent": "claude-code",
  "parents": ["node.exe", "claude.exe", "explorer.exe"], "args": ["mcp"],
  "connected_at": "2026-12-12T17:55:00Z", "last_request": "2026-12-12T18:10:09Z"}]}
```

These are the `vaultwarden-mcp-broker mcp` and `vaultwarden-mcp-broker wrap` processes that hold a connection to the daemon. `agent` is determined from the chain of parents (`claude.exe` → `claude-code`, `codex` → `codex`, `qwen` → `qwen-code`, an image `agent-hub` or an interpreter whose first arguments contain the state directory `.agent-hub` of Agent Hub → `agent-hub`; an interpreter `node`/`python` is recognized by its arguments, for example `...\@anthropic-ai\claude-code\cli.js`). Services and shells (`svchost`, `cmd`, `powershell`, `conhost`) and the broker itself are skipped, and the climb stops at `services`, `wininit`, `explorer`. If nobody is recognized, the value is `null`, not the name of a random process. If the client introduced itself (`--client`), its value is used. `args` are the client's command-line arguments (the first 8).

The list of connected processes is `/api/connections`: the name `/api/clients` is taken by the list of agents.

### `GET /api/update`, `POST /api/update/check`, `POST /api/update/apply` - updates of the program

Present only when `capabilities.updates` is true (the build has a release address); otherwise `503 unavailable`.

`GET /api/update` answers with the state the daemon keeps (no network):

```json
{"enabled": true, "current": "0.1.1", "policy": "notify", "state": "available", "latest": "0.2.0", "forced": false,
 "notes": "…", "checked_at": "2026-12-13T12:00:00Z", "error": null,
 "blocked": null, "blocked_text": null,
 "last_apply": {"at": "…", "from": "0.1.0", "to": "0.1.1", "outcome": "applied", "detail": "…"},
 "can_rollback": true}
```

`job`: the check or the install that the window started and that still runs, or the last one that ended (`null` before the first): `{"id": 3, "kind": "check" | "apply", "phase": "running" | "done" | "failed", "started_at": "…", "finished_at": null, "error": null}`; `error` is `{"code": "update_check_failed", "message": "…"}` when `phase` is `failed`. `id` is unique in the process of the daemon; the window follows the job it started by `id`. The daemon keeps one job at a time. `GET /api/update` itself starts a check (a job of kind `check`) when the last one is older than 10 minutes and the policy is not `off`.

`state`: `unchecked`, `up_to_date`, `available`, `applying` (an install has started: the daemon restarts in a few seconds), `error` (`error` has the text of the last failed check). `forced`: the installed version is below the `min_version` of the manifest. `blocked` (only with `state: available`): `approvals_pending` (requests of agents wait for an answer) or `consent_required` (the key is kept in memory only; the install restarts the daemon and the vault gets locked); `blocked_text` explains it. `last_apply.outcome`: `applied`, `rolled_back` (the new program did not start, the old one was put back), `failed`.

`POST /api/update/check` starts a check of the release server (fetch, signature, schema, dates, version, the file for this system) and answers `202` at once with the object of `GET` (`job.phase` is `running`). A check that is already running is not started twice: the answer carries its job. The window asks `GET /api/update` (every second while `job.phase` is `running`) until the job ends: `done` (the new `state` is in the same object) or `failed` with `job.error` (`update_check_failed` and the reason).

`POST /api/update/apply`, body `{"allow_lock": false}`: the conditions are checked at once, then the install runs as a job: it downloads the file, verifies size and SHA-256 and starts the helper that replaces the program, restarts the daemon and goes back on failure. Answer `202` `{"result": "started", "update": {…}}`; `update.job` is the job of kind `apply`. Refusals before the start: `409 no_update`, `409 approvals_pending`, `409 consent_required` (repeat with `allow_lock: true` after the user agreed), `409 update_busy` (a check or an install is running), `403 session_opened_by_agent` (strict mode only). Failures of the job come in `job.error`: `update_download_failed`, `update_start_failed`, `update_check_failed`. When the job is `done` the helper has started and `state` is `applying`. After the restart the window needs a new session; the result stays in `last_apply`.

The setting `update_policy` (`notify`, `auto`, `off`; default `notify`: the program tells about a version and installs it on the user's click, a required update included; `auto` installs by itself and is an explicit choice that needs the verification above in the strict mode) is in `GET /api/settings` and accepted in `PUT /api/settings`. The IPC methods `cli_settings_get` and `cli_settings_set` carry it as well, and the IPC `status` has `memory_only`.

### `GET /api/clients` - agents on this machine

Agents the broker can be connected to: Claude Code, Codex, Qwen Code, and Agent Hub (read only, see below). The state is read from the agents' settings (without starting their programs); the version comes from the command `<agent> --version`, and the result is cached for 2 minutes.

```json
{"clients": [
  {"id": "claude-code", "name": "Claude Code", "installed": true, "connected": true,
   "version": "2.1.78", "reason": null, "state": "connected", "manual": null},
  {"id": "qwen-code", "name": "Qwen Code", "installed": false, "connected": false,
   "version": null, "reason": "The program is not installed on this computer", "state": "not_installed", "manual": null},
  {"id": "agent-hub", "name": "Agent Hub", "installed": true, "connected": false,
   "version": null, "reason": "Agent Hub adds connections only after a person confirms them: …", "state": "manual",
   "manual": {"title": "Entry to connect in Agent Hub", "text": "{ …JSON… }"}}
]}
```

(English `reason`: "The program was not found on this computer".)

| `state` | What to show |
|---|---|
| `connected` | "Connected", a "Disconnect" button |
| `not_connected` | "Found, not connected", a "Connect" button |
| `repair` | the broker's entry is outdated (a different path to the program): the "Connect" button will update it; `reason` explains |
| `not_installed` | "Not found", no buttons; `reason` is the text |
| `unavailable` | the agent's settings could not be read or the name `vaultwarden-mcp-broker` is taken by a foreign entry (the broker does not touch it); `reason` is the text |
| `manual` | only Agent Hub: it takes a connection only after a person confirms it in the hub. Show `reason` and, when `manual` is not `null`, a field with `manual.text` with a "Copy configuration" button. The state is read from the hub's registry cache; `manual` is `null` when the name `vaultwarden-mcp-broker` is taken by another server of the hub. When the broker is listed in the registry, the state is `connected` (no disconnect button: it is removed in the hub). See [agent-hub.md](agent-hub.md) |

Order: `claude-code`, `codex`, `qwen-code`, `agent-hub`.

### `POST /api/clients/{id}/connect`, `POST /api/clients/{id}/disconnect`

Body `{}`. `id` is from the list. The daemon itself runs the agent's official command (`claude mcp add --scope user vaultwarden-mcp-broker -- <path to the broker> mcp`, `codex mcp add …`, `qwen mcp add …`; disconnecting is `mcp remove`), waits for it for at most 45 s and re-reads the agent's settings: success only if the entry actually appeared (disappeared). Connecting again does not duplicate the entry; an entry `vaultwarden-mcp-broker` that does not belong to the broker is neither deleted nor replaced.

Response 200:

```json
{"result": "connected", "message": "Claude Code is connected to the broker. Restart Claude Code so that it sees the broker.",
 "client": { …object from GET /api/clients… }}
```

(English message: "Claude Code is connected to the broker. Restart Claude Code so that it sees the broker".)

`result`: `connected`, `already_connected`, `repaired` (an outdated entry was replaced), `disconnected`, `not_connected` (there was nothing to disconnect). Show `message` as is.

| HTTP | `code` | When |
|---|---|---|
| 404 | `unknown_client` | there is no such `id` |
| 409 | `not_installed` | the agent's program was not found |
| 409 | `name_taken` | the name `vaultwarden-mcp-broker` is taken by a foreign entry |
| 409 | `manual_required` | Agent Hub: connect, or disconnect of a listed broker, is done in the hub (`manual` from the list). For `connect` of a listed broker the answer is 200 `already_connected`; for `disconnect` of a broker that is not listed, 200 `not_connected`; the daemon never changes anything of the hub |
| 409 | `unsupported` | the agent does not support the operation |
| 502 | `cli_failed` | the agent's command failed; `message` contains its output in a safe form (one line, up to 300 characters, without control characters, the user profile replaced with `~`) |
| 502 | `not_registered` | the command succeeded but there is no entry in the agent's settings |
| 502 | `config_unreadable` | the agent's settings file cannot be read |
| 504 | `cli_timeout` | the command did not finish in 45 s and was stopped |
| 503 | `unavailable` | a build without agent connection (`capabilities.clients: false`) |

Only this route can run agents' commands (a request from the window, with a session). The agent's name is checked against a fixed list, the path to the broker is taken from the daemon itself, and no arguments from the request are accepted.

### `GET /api/wrap` - servers that can be protected

The mode "Protect password entry in the agent's browser": the agent already has a local MCP server, and the broker wraps it with the command `vaultwarden-mcp-broker wrap -- <original command>`. The list is built from the agents' settings (user level); remote servers (by URL) and the broker's own entry are not included.

```json
{"servers": [
  {"id": "claude-code:playwright", "agent": "claude-code", "agent_name": "Claude Code",
   "name": "playwright", "label": "Playwright MCP", "command": "npx @playwright/mcp@latest",
   "wrapped": false, "supported": true, "reason": null}
]}
```

`command` is the command without values: arguments that look like secrets (`--token …`, `KEY=…`) are replaced with "…", and environment variables are not shown. `supported: false` means it cannot be wrapped, and `reason` says why (currently: Qwen Code). For an empty list show "No suitable tools found".

### `POST /api/wrap` - turn wrapping on or off

```json
{"id": "claude-code:playwright", "enabled": true}
```

Before the change the original entry is saved (a private file `wrap-backups.json` in the data directory); then the daemon deletes the entry and creates it again with the agent's command, with the wrapper. Any failure restores the original entry; the error says whether it worked. `enabled: false` restores the original entry (from the backup or, if there is none, from the command inside the wrapper).

Response 200: `{"result": "wrapped" | "already_wrapped" | "unwrapped" | "already_unwrapped", "message": "…"}`. Errors are the same as for connecting, plus 400 `invalid` (a wrong `id` or entry name) and 404 `not_found` (there is no entry). The agent picks up the change after a restart: `message` says so.

## What the UI must do

- **Locking and unlocking.** `locked` → the unlock form (server, e-mail, password, period from `policy.choices`, by default 7 or `settings.retention_days`); on `twofactor_required`, a method choice and a code field; `unlocked` → "Unlocked until <date>" (or "until the broker restarts" when `memory_only`), with the buttons "Lock now" and "Shorten period".
- **Lock reason.** Show by `lock_reason`: `expired` - "The password retention period has ended. Enter the vault password again."; `auth_failed` - "The server did not accept the saved sign-in: you may have changed the vault password or signed out of the account. Enter the password again."; `tampered` - "The saved sign-in is damaged"; `server_unreachable` - "the server is unreachable, the broker keeps trying"; `restoring` - "restoring the saved sign-in" (with `restore_pending`, hide the password form); `idle` - "The vault was locked after a long period of inactivity. Enter the vault password.".
- **Approvals.** A request card: who (`client`), what (`item`, `fields`), where to (`host` or the action), three buttons: "Allow once", "Always allow" (for the pair agent-item-scope), "Deny"; a countdown from `seconds_left`. The username (`username`) is not considered a secret; the password, token, notes and TOTP are hidden - these values are never passed to the UI at all.
- **Agents.** The "Connection" screen: the list from `GET /api/clients`, with the state, the version and a button per the `state` table; after a click show `message`, on an error show `error.message`. For an agent in the `manual` state show the text `manual.text` and a "Copy" button. The section "Protect password entry in the agent's browser" uses `GET /api/wrap`, with checkboxes by `wrapped`, everything off by default; show it only if `capabilities.wrap`.
- **Audit trail.** A table from `/api/audit`: time, agent, tool, item and field (`placeholders`), host, decision, status; there are no values.
- **Password.** A `type=password` field, `autocomplete=off`, cleared after every response; do not write the value to `localStorage`, the address or the console.
- **Errors.** Show `error.message`; highlight the field with the error by `error.field`; on 401 show "The window is out of date" with the text "Close the window and open "Vaultwarden MCP Broker" from the Start menu." (the command `vaultwarden-mcp-broker open` only in the "For advanced users" block).

## Terminal IPC (`cli_*`)

The commands `vaultwarden-mcp-broker unlock`, `watch`, `approve`, `log`, `decisions`, `settings`, `status`, `send`, `receive` ([cli.md](cli.md)) talk to the daemon over the same IPC channel as `mcp` and `open`, with `cli_*` methods, without an HTTP window session. The window contract (`/api/*`) does not change; the window and the terminal see the same state (one vault, one approval queue, one set of settings, one audit trail). Framing and client verification are the same as for the other methods ([daemon.md](daemon.md), "IPC").

The client adds `tty: {"stdin": bool, "stdout": bool}` to the parameters of every method. An error response carries `error: {code, message, data}`; `message` is for a human, in the language of the daemon (see "Language" below), and `data` is an object (the `field`, the risk text `risk`, the confirmation kind `kind`, and for a verification the challenge `id`, `mode` and `left`).

| Method | Parameters | Response | Condition |
|---|---|---|---|
| `cli_status` | none | as `GET /api/status` plus `mode`, `windows.browser_open`, `windows.terminals_watching`, `clients`, `protection`, `policy` | read |
| `cli_approvals` | `watch?` | `approvals[]` (fields as in `GET /api/approvals`), `state`, `expires_at` | read; with `watch: true` a human is required, and the terminal is marked as a watcher |
| `cli_approve` | `id`, `decision`: `allow_once`, `allow_always`, `deny`, `verify?` | `result: ok`; `not_found` if the request was already handled; "always" is rejected if the request does not allow it | human; an answer that lets an agent in also needs the verification of the person (strict mode only) |
| `cli_log` | `since?`, `limit?` 1-1000, `agent?`, `result?` `ok`/`denied`/`error` | `events[]` | read |
| `cli_decisions` | none | `decisions[]` | read |
| `cli_decision_revoke` | `id` or `all: true` | `revoked` | human |
| `cli_settings_get` | none | `settings`, `headless_now`, `policy`, `retention_choices` | read |
| `cli_settings_set` | `key`, `value`, `for?`, `confirm_risk?`, `confirm_server_change?`, `verify?` | as `cli_settings_get`; errors `confirmation_required` (`data.kind`: `risk`, with the text of what is taken away in `data.risk`, or `server_change`), the `verification_*` codes and `conflict` (the settings moved while the person was asked) | human; a weakening also needs the verification of the person (strict mode only); `key` may be `user_verification`; `for`: `1h`, `24h`, `7d` or `forever`, absent means no end |
| `cli_server_check` | `server` | as `POST /api/server/check` | human |
| `cli_unlock` | `server?`, `email?`, `password?`, `retention_days?`, `twofactor?: {provider, code}`, `password_stdin?`, `confirm_server_change?` | `result`: `unlocked` or `twofactor_required` (`providers`, `attempt`, `retry`) | human; with `password_stdin` no terminal is required; `twofactor` carries the code of `--code` |
| `cli_unlock_email` | none | `result: sent` | human |
| `cli_export` | `days?`, `verify?` | `blob` (base64): a session for another machine | human, the vault is unlocked; in the strict mode also the verification of the person (no fallback to the hints) |
| `cli_send_begin` | none | `state` | human: a check before ssh is started |
| `cli_receive_begin` | none | `state`, `max_retention_days` | human |
| `cli_import` | `blob`, `days?` | `result: unlocked`, `expires_at`, `warning?`, `status` | human |

The verification of the person (`verify`): a method that needs it answers `verification_required` (`data: {"id", "mode": "challenge"}`) when a dialog with a code is on the screen of the computer: the terminal asks the person for the code and repeats the call with `"verify": {"id", "code"}`. Where the operating system asks (Windows Hello, a password prompt, polkit) the call waits for the answer (up to 75 s) and `verify` is not used. The other codes: `verification_denied`, `verification_timeout`, `verification_failed`, `verification_unavailable`, `verification_busy`, `invalid_verification_code` (`data.left`), `verification_expired`. `cli_status` and `cli_settings_get` carry `verification: {"mode": "off" | "system" | "challenge" | "unavailable", "strict", "setting", "pinned"}` (as in `GET /api/status`). All of this happens in the strict mode only: in the default mode a method that "needs the verification" simply runs. The code of a dialog is in no answer. Details: [user-verification.md](user-verification.md).

The "human" condition is a strict-mode condition: `tty` points to a terminal (except where marked) and there is no recognized agent among the client's ancestors (the daemon determines this itself, not the client). In the default mode nobody is refused for who they are: the method runs, and the caller (the agent found among the ancestors, or `terminal`) goes to the audit trail. In the strict mode the refusal is `human_required` with the text "This action is for a person. Open a terminal yourself ...", and an audit entry `tool: cli` (`note` is the method, `status: denied`, `initiator`, `pid`). A successful call of this kind is also recorded in both modes (`status: ok`, `initiator`, `agent`), except for `watch` polling, the address check and the e-mail with a code. Limit on these commands: 60 per minute (`rate_limited`); password entry and the address check use the window's limits. Other codes: `locked_required` (a server change while the vault is unlocked), `invalid_credentials`, `no_pending_unlock`, `twofactor_unsupported`, `new_device`, `bad_transfer` (format, version, expiry, or a foreign server in the transferred session), `invalid_field`.

New codes for the agent (the `resolve` method): `locked_headless` (the vault is locked, there is no screen) and `approval_headless` (a request is waiting, `watch` is not running and there is no window). The `open_window` method on a machine without a screen answers `headless`.

The `headless` setting (`auto`, `true`, `false`) is present in `GET /api/settings` (`settings.headless`) and is accepted in `PUT /api/settings`; `GET /api/status` contains `mode: {headless, setting}`.
