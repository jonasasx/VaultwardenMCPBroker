# Broker daemon management window API

The contract between the daemon (`crates/daemon`, `src/http.rs`) and the window UI. This is the entry point for the UI developer: everything needed for the screens "connect and unlock", "status", "approvals", "audit trail", "settings", "Always decisions" and "connected agents". Architecture and threat model are in [daemon.md](daemon.md).

Error texts (`error.message`) are in Russian and are shown to the user as they are; an English translation is given next to each quoted text in this document, and the UI will be localized later. Codes (`error.code`) are stable: the UI picks its behavior from them.

## How the window reaches the daemon

1. The daemon listens on `127.0.0.1` only. Port 47821; if it is taken, any free port. The actual port is stored in `daemon.json` next to the data (`http_port`) and in the `GET /api/status` response (`window.port`).
2. The window is opened by the daemon. The user starts it from the Start menu → "Vaultwarden MCP Broker" (or with `vaultwarden-mcp-broker open` in their own terminal); the command asks the daemon over IPC (`open_window`), the daemon launches the browser itself (`ShellExecute`), and the sign-in token goes only into the argument of that launch: neither the command nor anyone else receives the token or the address that carries it (the release build has no `open --no-browser` and no method that returns the address). The daemon also opens the window on its own initiative when it is waiting for an approval or the vault is locked. If the window is not open and an agent is waiting for an answer, the daemon also shows a system notification «Агент ждёт вашего ответа: <агент> просит доступ к записи «<запись>»» ("The agent is waiting for your answer: <agent> asks for access to the item «<item>»") (Windows; clicking it opens the window on the requests; the text contains no values and no commands). Address in the browser: `http://127.0.0.1:<port>/#token=<64 hex>&view=<view>`. `view`: `status` (default), `unlock`, `approvals`.
   A window request is **refused** (`window_forbidden`, text «Окно нужно открыть самому: меню «Пуск» → «Vaultwarden MCP Broker»» (English: "Open the window yourself: Start menu → "Vaultwarden MCP Broker"")) if a recognized agent (Claude Code, Codex, Qwen Code; the same chain as in `GET /api/connections`) is found among the caller's parent processes. The refusal is written to the audit trail together with the agent. The choice and the remaining risk are described in [daemon.md](daemon.md), section "Window and agent".
3. The page `/` (static, no token) reads the fragment, **removes it from the address at once** (`history.replaceState`) and exchanges the token for a session: `POST /api/session {"token": "..."}`. The token is single-use and lives **30 s**. The response carries the session identifier **in the body** (`{"result": "ok", "session": "<64 hex>"}`); there are no cookies (a cookie is sent to any `127.0.0.1` port, so the window session is bound to a header instead). The page keeps the identifier only in the tab's memory and sends it in the `X-Broker-Session` header on every request. A session lives 12 hours and does not survive a page reload; after that (or after a reload) any call returns 401, and the page shows «Окно устарело: закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск»» (English: "The window is out of date: close it and open "Vaultwarden MCP Broker" from the Start menu"). Every token issue and every session creation is written to the audit trail (`tool: window`) together with the initiating agent, if there is one.
4. Without the `X-Broker-Session` header (or with a wrong value; cookies are not accepted) every `/api/*` except `POST /api/session` returns 401.
5. Changes that weaken protection (`ask_on_first_use=false`, `bind_host=false`) and a change of the server address require a window opened by the user, not by an agent (`window_opened_by_agent` is empty), and a fresh session no older than 10 minutes; details are under `PUT /api/settings`.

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
{"error": {"code": "invalid_field", "message": "Почта записана неверно", "field": "email"}}
```

(English message: "The e-mail address is invalid".) `field` is present only for field errors.

## Endpoints

### `POST /api/session` - sign in with a token

Request: `{"token": "<from the address fragment>"}`. Response 200: `{"result": "ok", "session": "<64 hex>"}`, no `Set-Cookie`. Error: 401 `bad_token`, «Ссылка для входа недействительна или уже использована. Откройте «Vaultwarden MCP Broker» из меню «Пуск»» (English: "The sign-in link is invalid or has already been used. Open "Vaultwarden MCP Broker" from the Start menu").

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
  "window_opened_by_agent": null,
  "tamper_notice": null
}
```

| Field | Meaning |
|---|---|
| `state` | `unlocked` or `locked` |
| `lock_reason` | when `locked`: `not_unlocked` (not unlocked since the daemon started and there is no saved key), `manual`, `expired` (the key's retention period has ended), `auth_failed` (the server rejected the saved key: the master password was changed, the account was logged out, the token was revoked), `idle` (auto-lock), `tampered` (the saved key is damaged or replaced), `server_unreachable` (the key is intact, the server is unreachable, the daemon retries once a minute); `null` when `unlocked` |
| `expires_at` | end of the retention period, RFC 3339 UTC; `null` in the "until the broker restarts" mode |
| `retention_days` | the selected period, `0` means "until the broker restarts"; `null` when `locked` |
| `memory_only` | the key is only in memory, it is not on disk |
| `key_store` | where the key of the saved session lives: `kind` is `dpapi` (Windows), `keychain`, `secret-service`, `kernel-keyring`, or `memory` (macOS and Linux without a usable store); `survives_restart` is `false` for `memory`: the saved key is lost when the daemon restarts (`vaultwarden-mcp-broker status` prints a warning; the window does not show it yet). Added with the Linux and macOS port; older daemons do not send it |
| `restore_pending` | the key is saved, the daemon is waiting for the server |
| `server`, `email` | the connected account (when `locked`, taken from the settings) |
| `configured` | both the server and the e-mail are set |
| `agents` | agents found on the machine by their settings directories (`~/.claude`, `~/.codex`, `~/.qwen`, `~/.agent-hub`); `found` means the directory exists. For connecting and for state, use `GET /api/clients` |
| `capabilities` | what this daemon build can do: `clients` - connecting agents, `wrap` - wrapping other MCP servers. `false` means hide the corresponding screens (the routes answer 503 `unavailable`) |
| `clients` | the number of currently connected `vaultwarden-mcp-broker mcp`/`wrap` processes |
| `window_opened_by_agent` | `null` or the id of the agent (`claude-code`, ...) if this session's window was opened by an agent. If not `null`, show the warning «Это окно открыл агент, а не вы» ("This window was opened by an agent, not by you") and do not offer to weaken protection. In a release build the daemon does not open a window for an agent; the field is a safety net in case the process-chain check is bypassed |
| `tamper_notice` | `null` or a Russian text: at startup the daemon found `settings.json` and/or `decisions.json` changed not through the daemon (the checksum did not match). The settings were reset to safe values and the "Always" decisions were deleted. Show it prominently; the text stays until the daemon is restarted |
| `protection` | the protection state from the settings: `ask_on_first_use`, `bind_host`. If at least one is `false`, show the label «Защита ослаблена» ("Protection weakened") on the main screen |
| `policy` | the retention ceiling from the administrator's `policy.json`; `choices` are the values allowed for the form's list; `invalid` means the policy file is damaged and only `0` is in effect; `default_server` is the server address that the connection form offers while nothing is saved (an empty string means not set or the value is not valid) |

The display "Unlocked until <date>" (Russian UI: «Разблокировано до <дата>») is built from `expires_at`, in the browser's local time.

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

`warning` is a string if the sign-in could not be saved to disk and the vault is unlocked only until the broker stops («Не удалось сохранить вход на диск: хранилище разблокировано до остановки брокера», English: "Could not save the sign-in to disk: the vault is unlocked until the broker stops"). Show it to the user.

Response 200, 2FA required:

```json
{"result": "twofactor_required", "providers": ["authenticator", "email"],
 "attempt": 1, "retry": false, "message": "Введите код подтверждения"}
```

(English message: "Enter the verification code".) The daemon keeps the started sign-in for 120 s and **does not ask for the password a second time**. Second call, the code:

```json
{"twofactor": {"provider": "authenticator", "code": "123456"}}
```

Responses: `unlocked` (as above), or `twofactor_required` again with `"retry": true`, `"attempt": 2`, `"message": "Код не подошёл. Введите код ещё раз"` (English: "The code was not accepted. Enter the code again"); up to three attempts, then 422 `invalid_credentials`. The user chooses the method (`authenticator` - an authenticator app, `email` - a code by e-mail); for `email` the page first calls `POST /api/unlock/email`. The password and the code can also be sent in one call (`password` and `twofactor` together).

The password and the code are erased from the daemon's memory right after use and never reach the audit trail. The page clears the password field after the response in any case.

Errors:

| HTTP | `code` | Text |
|---|---|---|
| 400 | `invalid_field` (`server`) | «Адрес сервера должен начинаться с https://» ("The server address must start with https://") / «Адрес сервера записан неверно» ("The server address is invalid") / «Сервер задал слабые параметры шифрования пароля от хранилища …» ("The server set weak vault password encryption parameters ...") (PBKDF2 below 100,000 iterations, Argon2id below 2 iterations or 16 MiB; an administrator can allow `allow_weak_kdf` in `policy.json`) |
| 409 | `confirmation_required` (`server`) | «Пароль от хранилища будет отправлен на «…», а сохранённый адрес сервера — «…». Подтвердите смену адреса» (English: "The vault password will be sent to "...", while the saved server address is "...". Confirm the address change"): `server` in the request differs from the saved one. Repeat with `"confirm_server_change": true` after the user's explicit confirmation |
| 403 | `session_opened_by_agent` | the window was opened by an agent, changing the server address in it is disabled |
| 400 | `invalid_field` (`email`) | «Почта записана неверно» ("The e-mail address is invalid") |
| 400 | `invalid_field` (`retention_days`) | «Срок хранения не больше N дн. (ограничение администратора)» ("The retention period is at most N days (administrator limit)") |
| 400 | `invalid_field` (`password`) | «Введите пароль от хранилища» ("Enter the vault password") |
| 400 | `invalid_field` (`twofactor.provider`) | «Способ подтверждения: authenticator или email» ("Verification method: authenticator or email") |
| 400 | `invalid_field` (`twofactor`) | «Этот способ подтверждения для учётной записи не включён» ("This verification method is not enabled for the account") |
| 409 | `no_pending_unlock` | «Вход не начат или истёк. Введите пароль от хранилища заново» ("Sign-in was not started or has expired. Enter the vault password again") (a code was sent without a password and there is no started sign-in) |
| 422 | `invalid_credentials` | «Неверный пароль от хранилища или код подтверждения» ("Wrong vault password or verification code") |
| 422 | `twofactor_unsupported` | «На учётной записи включён способ подтверждения, который брокер не поддерживает. Включите код из приложения-аутентификатора или код по почте» ("The account has a verification method the broker does not support. Enable an authenticator app code or an e-mail code") (WebAuthn, Duo and YubiKey are not supported) |
| 422 | `new_device` | «Сервер просит подтвердить новое устройство. Подтвердите вход по почте и повторите» ("The server asks to confirm a new device. Confirm the sign-in by e-mail and try again") |
| 429 | `rate_limited` | «Слишком много попыток ввода пароля. Подождите N с и повторите» ("Too many password attempts. Wait N s and try again") + the `Retry-After` header |
| 502 | `server_unreachable` | «Сервер хранилища недоступен. Проверьте адрес сервера и сеть» ("The vault server is unreachable. Check the server address and the network") |
| 500 | `internal` | «Внутренняя ошибка брокера. Повторите действие» ("Internal broker error. Try again") |

Limit: 5 password attempts per minute for the whole daemon. Every call with a password counts (right or wrong); the second step with a code does not. After a successful sign-in the server address and the e-mail are saved in the settings.

### `POST /api/unlock/email` - send a code by e-mail

Body `{}`. Requires a started sign-in that is waiting for a code. Response 200: `{"result": "sent"}`. Errors: 409 `no_pending_unlock`, 502 `server_unreachable`.

### `POST /api/server/check` - check the server address

Request `{"server": "https://vault.example.com"}`. The daemon asks the server what it is, **sending neither the password nor the real e-mail**: `GET /api/config`, and if the server does not answer like Bitwarden-compatible ones, `prelogin` with a made-up address. Response 200:

```json
{"result": "ok", "reachable": true, "kind": "vaultwarden", "version": "2025.12.0",
 "message": "Сервер найден: это хранилище паролей Vaultwarden"}
```

(English message: "Server found: this is a Vaultwarden password vault".)

`kind`: `vaultwarden`, `bitwarden` (another compatible server, «Сервер найден и похож на хранилище паролей Bitwarden», English: "Server found and it looks like a Bitwarden password vault") or `unknown` (it answers but does not look like one: «Сервер отвечает, но не похож на хранилище паролей. Проверьте адрес», English: "The server answers but does not look like a password vault. Check the address"). If the server does not answer (address, network, certificate): also 200, `reachable: false`, `kind: null`, «Сервер не отвечает. Проверьте адрес и подключение к сети (для сервера в закрытой сети нужен VPN)» (English: "The server does not answer. Check the address and the network connection (a server in a closed network needs a VPN)"). An address that fails validation (`https://` or `http` on loopback): 400 `invalid_field` (`server`). At most 12 checks per minute (429 `rate_limited`). The page calls the check when the connection form is submitted and does not continue if the server is not found, until the person confirms.

### `POST /api/lock` - lock now

Body `{}`. Erases the key from memory and from disk (`session.bin`, entropy). Response 200: `{"result": "locked", "status": {…}}`; the status has `lock_reason: "manual"`.

### `PUT /api/retention` - shorten the period

Request `{"days": 1}`. The period is counted from the last entry of the vault password and can **only be shortened**: the new value must give an end earlier than the current one. `0` switches the key to the "until the broker restarts" mode (the file on disk is deleted). If the new end is already in the past, the vault is locked. Response 200: `{"result": "ok", "status": {…}}`.

| HTTP | `code` | Text |
|---|---|---|
| 400 | `invalid_field` (`days`) | «Такого срока хранения нет» ("There is no such retention period") / «Срок можно только сократить; чтобы продлить, разблокируйте хранилище заново» ("The period can only be shortened; to extend it, unlock the vault again") / «Ключ хранится только в памяти: срок нельзя продлить без ввода пароля» ("The key is kept in memory only: the period cannot be extended without entering the password") |
| 409 | `locked` | «Хранилище заблокировано» ("The vault is locked") |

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

Show everything that is present: the user decides by the method and path, by the command text, by the file and template, not by the item's name. The card contains no secret values and cannot: the fields are taken from the agent's arguments before substitution. The list is ordered from old to new. After 5 minutes (300 s) the request disappears and the agent gets a refusal with the reason «пользователь не ответил на запрос в окне брокера» (English: "the user did not answer the request in the broker window"); the audit trail has `decision: timeout`.

### `POST /api/approvals/{id}` - answer

Request `{"decision": "allow_once" | "allow_always" | "deny"}`. "Allow once" applies to one agent call (all fields of one item in that call). "Always allow" is saved for the pair (agent, item, scope) in `decisions.json` and is revoked through `DELETE /api/decisions/{id}`. Response 200: `{"result": "ok"}`. Errors: 404 `not_found`, «Запрос уже обработан или истёк» (English: "The request has already been handled or has expired"); 400 `invalid_field` (`decision`), «Решение: allow_once, allow_always или deny» (English: "Decision: allow_once, allow_always or deny"). A decision `allow_always` for a request with `always_allowed: false` (`exec`, `write_file`, scope `mcp:*`) is rejected: 400 `invalid_field` (`decision`), «Для команды, записи файла и вызова инструмента «Всегда» недоступно: разрешите «Один раз» или запретите» (English: ""Always" is not available for a command, a file write or a tool call: allow once or deny"); the request stays in the queue. At startup the daemon deletes earlier "Always" decisions for such scopes from `decisions.json`.

### `GET /api/audit?since=<RFC 3339>&limit=<1..1000>` - audit trail

Newest first, strictly newer than `since`, at most `limit` (default 200, ceiling 1000). Encode `since` in the address (`:` as `%3A`). Errors: 400 `invalid_field` (`since`: «Время в формате 2026-12-12T10:00:00Z», English: "Time in the format 2026-12-12T10:00:00Z"; `limit`: «Число от 1 до 1000», English: "A number from 1 to 1000").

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
| `http_request`, `exec`, `write_file`, the tool name of a wrapped MCP server | engine | a call; `decision`: `uri_match` (the host matched the item's URI), `ask_off`, `allow_once`, `allow_always_stored`, `allow_always`, `deny`, `no_secrets` |
| `approval` | daemon | the decision on a request: `decision` = `allow_once`, `allow_always`, `deny`, `timeout`, `revoked`; `status` = `ok`, `denied`, `timeout`; `note` is the scope; a refusal by host: `decision: deny`, `error: "denied host"` |
| `vault` | daemon | `note`: `unlock retention_days=N`, `lock`, `expired`, `auth_failed`, `idle_lock`, `tampered`, `restored`, `restore_server_unreachable`, `restore_timeout`, `unlock_failed`, `retention days=N`, `save_failed` |
| `settings` | daemon | a change of `ask_on_first_use` or `bind_host` |
| `window` | daemon | issue of a sign-in token (`note: login token issued`, `via`: `open` at the user's request, `auto` on the daemon's initiative, `dev` in a test build), creation of a window session (`note: window session created`), a refusal to open the window for an agent (`status: denied`, `note: open refused…`); the `agent` field is the initiating agent, if there is one. Tokens are never written to the audit trail |
| `integrity` | daemon | at startup the settings or decisions file did not match its checksum: reset |
| `ipc` | daemon | a refusal to a process that is not the broker (`error: "peer image mismatch"`, `pid`) |
| `daemon` | daemon | `start`, `stop` |

Audit files are kept for 90 days; a query covers everything that exists.

### `GET /api/settings`, `PUT /api/settings`

```json
{"settings": {"server": "https://vault.example.com", "email": "user@example.com",
  "retention_days": 7, "ask_on_first_use": true, "bind_host": true, "idle_lock_minutes": 0},
 "policy": {"max_retention_days": 30, "choices": [0, 1, 3, 7, 14, 30], "invalid": false},
 "retention_choices": [0, 1, 3, 7, 14, 30]}
```

`PUT` accepts any subset of the `settings` fields (absent ones stay) plus the service fields `confirm_code` and `confirm_server_change`; the response is the same as for `GET`.

| Field | Meaning | Default |
|---|---|---|
| `server` | Vaultwarden address: `https://…` (http only for localhost) | empty |
| `email` | the account's e-mail | empty |
| `retention_days` | the period offered in the unlock form | 7 |
| `ask_on_first_use` | ask when an agent uses an item for the first time | on |
| `bind_host` | the value goes over HTTP only to the host from the item's URI (host binding) | on |
| `idle_lock_minutes` | lock after N minutes without use (`0` means off, 1-1440) | 0 |

The administrator's `policy.json` file (`%PROGRAMDATA%\vaultwarden-mcp-broker\policy.json`): `max_retention_days`, `allow_weak_kdf` (`false` by default) and `default_server` (the Vaultwarden address that the connection form offers until a server is saved; it goes through the same validation as the server address, otherwise it is ignored). While `allow_weak_kdf` is off, the daemon refuses to sign in to a server that announced PBKDF2 below 100,000 iterations or Argon2id below 2 iterations and 16 MiB (see the `invalid_field` error of `/api/unlock`).

Errors: 400 `invalid_field` for `server`, `email`, `retention_days` («Срок хранения пароля: 0, 1, 3, 7, 14, 30. Администратор разрешил не больше N дн.», English: "Password retention period: 0, 1, 3, 7, 14, 30. The administrator allowed at most N days"), `idle_lock_minutes` («Автоблокировка: от 1 до 1440 минут или 0, чтобы выключить», English: "Auto-lock: from 1 to 1440 minutes, or 0 to turn off"); 409 `locked_required`, «Чтобы сменить сервер или почту, сначала заблокируйте хранилище» (English: "To change the server or the e-mail, lock the vault first") (when the vault is unlocked); 500 `internal`, «Не удалось сохранить настройки» (English: "Could not save the settings"). The daemon accepts a **weakening of protection** (`ask_on_first_use` from `true` to `false`, `bind_host` from `true` to `false`) only in this way:

1. The window was opened by the user, not by an agent (`window_opened_by_agent: null`), otherwise 403 `session_opened_by_agent`: «Это окно открыл агент, а не вы: здесь такие изменения отключены. Закройте окно и откройте его сами: меню «Пуск» → «Vaultwarden MCP Broker»» (English: "This window was opened by an agent, not by you: such changes are disabled here. Close the window and open it yourself: Start menu → "Vaultwarden MCP Broker"").
2. The session is not older than 10 minutes, otherwise 403 `fresh_session_required` («… Закройте окно и откройте его заново: меню «Пуск» → «Vaultwarden MCP Broker»», English: "... Close the window and open it again: Start menu → "Vaultwarden MCP Broker"").
3. A one-time code: the page calls `POST /api/settings/confirm` (body `{}`), gets `{"code": "123456", "expires_in": 120}`, **shows the code to the user in a confirmation dialog**, the user types it in, and the page sends `PUT` with `"confirm_code": "123456"`. Without a code: 409 `confirmation_required`; a wrong, expired or used code: 403 `invalid_confirm_code`. The code is bound to the session, lives 120 s and is invalidated after three wrong attempts. `POST /api/settings/confirm` itself answers 403 for points 1 and 2.

Strengthening protection (`true`) and the other fields need no code. The choice of "a code in the window instead of re-entering the master password": the daemon does not store the password and cannot verify it without signing in to the server (with 2FA on, signing in also needs a code), so protection relies on a window that a person opened and on the freshness of the session; the code protects against one careless click and against a script that does not read the response. An agent that holds a window session gets the code the same way the page does: do not rely on the code as a barrier; the barrier is the refusal to open the window for an agent (section "Window and agent" in [daemon.md](daemon.md)).

**Changing the server address** (`server` when a non-empty one is already saved): only while the vault is locked (otherwise 409 `locked_required`), in a window not opened by an agent (403 `session_opened_by_agent`), and with confirmation: without `"confirm_server_change": true` the answer is 409 `confirmation_required` (`field: server`), and the text names the old and the new address. The page shows the dialog «Пароль от хранилища будет отправляться на <новый адрес>» (English: "The vault password will be sent to <new address>") and repeats the request with the flag.

### `GET /api/decisions`, `DELETE /api/decisions/{id}` - "Always" decisions

```json
{"decisions": [{"id": "a1b2c3d4e5f6", "client": "claude-code", "item": "Tracker example",
  "scope": "http:tracker.example.test", "decision": "allow_always", "created": "2026-12-12T18:10:07Z"}]}
```

`DELETE` revokes: the agent's next call will ask again. Response 200 `{"result": "ok"}`; an unknown `id` gives 404 `not_found` («Такого решения нет», English: "There is no such decision").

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
{"enabled": true, "current": "0.1.1", "policy": "auto", "state": "available", "latest": "0.2.0", "forced": false,
 "notes": "…", "checked_at": "2026-12-13T12:00:00Z", "error": null,
 "blocked": null, "blocked_text": null,
 "last_apply": {"at": "…", "from": "0.1.0", "to": "0.1.1", "outcome": "applied", "detail": "…"},
 "can_rollback": true}
```

`state`: `unchecked`, `up_to_date`, `available`, `applying` (an install has started: the daemon restarts in a few seconds), `error` (`error` has the text of the last failed check). `forced`: the installed version is below the `min_version` of the manifest. `blocked` (only with `state: available`): `approvals_pending` (requests of agents wait for an answer) or `consent_required` (the key is kept in memory only; the install restarts the daemon and the vault gets locked); `blocked_text` explains it. `last_apply.outcome`: `applied`, `rolled_back` (the new program did not start, the old one was put back), `failed`.

`POST /api/update/check` asks the release server (fetch, signature, schema, dates, version, the file for this system) and answers like `GET`; `502 update_check_failed` with the reason otherwise.

`POST /api/update/apply`, body `{"allow_lock": false}`: downloads the file, verifies size and SHA-256, and starts the helper that replaces the program, restarts the daemon and goes back on failure. Answer `{"result": "started", "update": {…}}`. Errors: `409 no_update`, `409 approvals_pending`, `409 consent_required` (repeat with `allow_lock: true` after the user agreed), `403 session_opened_by_agent`, `502 update_download_failed`, `502 update_start_failed`. After the restart the window needs a new session; the result stays in `last_apply`.

The setting `update_policy` (`auto`, `notify`, `off`; default `auto`) is in `GET /api/settings` and accepted in `PUT /api/settings`. The IPC methods `cli_settings_get` and `cli_settings_set` carry it as well, and the IPC `status` has `memory_only`.

### `GET /api/clients` - agents on this machine

Agents the broker can be connected to: Claude Code, Codex, Qwen Code, and Agent Hub (read only, see below). The state is read from the agents' settings (without starting their programs); the version comes from the command `<agent> --version`, and the result is cached for 2 minutes.

```json
{"clients": [
  {"id": "claude-code", "name": "Claude Code", "installed": true, "connected": true,
   "version": "2.1.78", "reason": null, "state": "connected", "manual": null},
  {"id": "qwen-code", "name": "Qwen Code", "installed": false, "connected": false,
   "version": null, "reason": "Программа не найдена на этом компьютере", "state": "not_installed", "manual": null},
  {"id": "agent-hub", "name": "Agent Hub", "installed": true, "connected": false,
   "version": null, "reason": "Agent Hub добавляет подключения только после подтверждения человеком: …", "state": "manual",
   "manual": {"title": "Запись для подключения в Agent Hub", "text": "{ …JSON… }"}}
]}
```

(English `reason`: "The program was not found on this computer".)

| `state` | What to show |
|---|---|
| `connected` | "Connected" (Russian UI: «Подключён»), a "Disconnect" button («Отключить») |
| `not_connected` | "Not connected" («Не подключён»), a "Connect" button («Подключить») |
| `repair` | the broker's entry is outdated (a different path to the program): the "Connect" button will update it; `reason` explains |
| `not_installed` | "Not found on this computer" («Не найден на этом компьютере»), no buttons; `reason` is the text |
| `unavailable` | the agent's settings could not be read or the name `vaultwarden-mcp-broker` is taken by a foreign entry (the broker does not touch it); `reason` is the text |
| `manual` | only Agent Hub: it takes a connection only after a person confirms it in the hub. Show `reason` and, when `manual` is not `null`, a field with `manual.text` with a "Copy" button («Скопировать»). The state is read from the hub's registry cache; `manual` is `null` when the name `vaultwarden-mcp-broker` is taken by another server of the hub. When the broker is listed in the registry, the state is `connected` (no disconnect button: it is removed in the hub). See [agent-hub.md](agent-hub.md) |

Order: `claude-code`, `codex`, `qwen-code`, `agent-hub`.

### `POST /api/clients/{id}/connect`, `POST /api/clients/{id}/disconnect`

Body `{}`. `id` is from the list. The daemon itself runs the agent's official command (`claude mcp add --scope user vaultwarden-mcp-broker -- <path to the broker> mcp`, `codex mcp add …`, `qwen mcp add …`; disconnecting is `mcp remove`), waits for it for at most 45 s and re-reads the agent's settings: success only if the entry actually appeared (disappeared). Connecting again does not duplicate the entry; an entry `vaultwarden-mcp-broker` that does not belong to the broker is neither deleted nor replaced.

Response 200:

```json
{"result": "connected", "message": "Claude Code подключён к брокеру. Перезапустите Claude Code, чтобы он увидел брокера",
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

The mode "Protect password entry in Playwright MCP and others" (Russian UI: «Защитить ввод паролей в Playwright MCP и других»): the agent already has a local MCP server, and the broker wraps it with the command `vaultwarden-mcp-broker wrap -- <original command>`. The list is built from the agents' settings (user level); remote servers (by URL) and the broker's own entry are not included.

```json
{"servers": [
  {"id": "claude-code:playwright", "agent": "claude-code", "agent_name": "Claude Code",
   "name": "playwright", "label": "Playwright MCP (браузер)", "command": "npx @playwright/mcp@latest",
   "wrapped": false, "supported": true, "reason": null}
]}
```

(English `label`: "Playwright MCP (browser)".)

`command` is the command without values: arguments that look like secrets (`--token …`, `KEY=…`) are replaced with "…", and environment variables are not shown. `supported: false` means it cannot be wrapped, and `reason` says why (currently: Qwen Code). For an empty list show «Подходящих серверов нет» ("No suitable servers").

### `POST /api/wrap` - turn wrapping on or off

```json
{"id": "claude-code:playwright", "enabled": true}
```

Before the change the original entry is saved (a private file `wrap-backups.json` in the data directory); then the daemon deletes the entry and creates it again with the agent's command, with the wrapper. Any failure restores the original entry; the error says whether it worked. `enabled: false` restores the original entry (from the backup or, if there is none, from the command inside the wrapper).

Response 200: `{"result": "wrapped" | "already_wrapped" | "unwrapped" | "already_unwrapped", "message": "…"}`. Errors are the same as for connecting, plus 400 `invalid` (a wrong `id` or entry name) and 404 `not_found` (there is no entry). The agent picks up the change after a restart: `message` says so.

## What the UI must do

- **Locking and unlocking.** `locked` → the unlock form (server, e-mail, password, period from `policy.choices`, by default 7 or `settings.retention_days`); on `twofactor_required`, a method choice and a code field; `unlocked` → "Unlocked until <date>" (or "until the broker restarts" when `memory_only`), with the buttons "Lock" («Заблокировать») and "Shorten period" («Сократить срок»).
- **Lock reason.** Show by `lock_reason`: `expired` - «Срок хранения пароля истёк, введите пароль от хранилища» ("The password retention period has ended, enter the vault password"); `auth_failed` - «Сервер не принял сохранённый вход (сменён пароль или выполнен выход). Введите пароль от хранилища» ("The server did not accept the saved sign-in (the password was changed or the account was logged out). Enter the vault password"); `tampered` - «Сохранённый вход повреждён и удалён. Введите пароль от хранилища» ("The saved sign-in was damaged and has been deleted. Enter the vault password"); `server_unreachable` - «Сервер недоступен, брокер повторяет попытку» ("The server is unreachable, the broker keeps retrying"); `idle` - «Заблокировано после простоя» ("Locked after inactivity").
- **Approvals.** A request card: who (`client`), what (`item`, `fields`), where to (`host` or the action), three buttons: «Один раз» ("Allow once"), «Всегда» ("Always allow", for the pair agent-item-scope), «Запретить» ("Deny"); a countdown from `seconds_left`. The username (`username`) is not considered a secret; the password, token, notes and TOTP are hidden - these values are never passed to the UI at all.
- **Agents.** The "Connection" screen: the list from `GET /api/clients`, with the state, the version and a button per the `state` table; after a click show `message`, on an error show `error.message`. For an agent in the `manual` state show the text `manual.text` and a "Copy" button. The section «Защитить ввод паролей в Playwright MCP и других» ("Protect password entry in Playwright MCP and others") uses `GET /api/wrap`, with checkboxes by `wrapped`, everything off by default; show it only if `capabilities.wrap`.
- **Audit trail.** A table from `/api/audit`: time, agent, tool, item and field (`placeholders`), host, decision, status; there are no values.
- **Password.** A `type=password` field, `autocomplete=off`, cleared after every response; do not write the value to `localStorage`, the address or the console.
- **Errors.** Show `error.message`; highlight the field with the error by `error.field`; on 401 show «Окно устарело» ("The window is out of date") with the text «Закройте окно и откройте «Vaultwarden MCP Broker» из меню «Пуск»» ("Close the window and open "Vaultwarden MCP Broker" from the Start menu") (the command `vaultwarden-mcp-broker open` only in the «Для опытных» ("For advanced users") block).

## Terminal IPC (`cli_*`)

The commands `vaultwarden-mcp-broker unlock`, `watch`, `approve`, `log`, `decisions`, `settings`, `status`, `send`, `receive` ([cli.md](cli.md)) talk to the daemon over the same IPC channel as `mcp` and `open`, with `cli_*` methods, without an HTTP window session. The window contract (`/api/*`) does not change; the window and the terminal see the same state (one vault, one approval queue, one set of settings, one audit trail). Framing and client verification are the same as for the other methods ([daemon.md](daemon.md), "IPC").

The client adds `tty: {"stdin": bool, "stdout": bool}` to the parameters of every method. An error response carries `error: {code, message, data}`; `message` is in Russian, for a human, and `data` is an object (the `field`, the phrase `phrase`, the risk `risk`, the confirmation kind `kind`).

| Method | Parameters | Response | Condition |
|---|---|---|---|
| `cli_status` | none | as `GET /api/status` plus `mode`, `windows.browser_open`, `windows.terminals_watching`, `clients`, `protection`, `policy` | read |
| `cli_approvals` | `watch?` | `approvals[]` (fields as in `GET /api/approvals`), `state`, `expires_at` | read; with `watch: true` a human is required, and the terminal is marked as a watcher |
| `cli_approve` | `id`, `decision`: `allow_once`, `allow_always`, `deny` | `result: ok`; `not_found` if the request was already handled; "always" is rejected if the request does not allow it | human |
| `cli_log` | `since?`, `limit?` 1-1000, `agent?`, `result?` `ok`/`denied`/`error` | `events[]` | read |
| `cli_decisions` | none | `decisions[]` | read |
| `cli_decision_revoke` | `id` or `all: true` | `revoked` | human |
| `cli_settings_get` | none | `settings`, `headless_now`, `policy`, `retention_choices` | read |
| `cli_settings_set` | `key`, `value`, `confirm_phrase?`, `confirm_server_change?` | as `cli_settings_get`; errors `confirmation_required` (`data.kind`: `phrase` or `server_change`) and `invalid_confirm_phrase` | human |
| `cli_server_check` | `server` | as `POST /api/server/check` | human |
| `cli_unlock` | `server?`, `email?`, `password?`, `retention_days?`, `twofactor?: {provider, code}`, `password_stdin?`, `confirm_server_change?` | `result`: `unlocked` or `twofactor_required` (`providers`, `attempt`, `retry`) | human; with `password_stdin` no terminal is required |
| `cli_unlock_email` | none | `result: sent` | human |
| `cli_export` | `days?` | `blob` (base64): a session for another machine | human, the vault is unlocked |
| `cli_send_begin` | none | `state` | human (a terminal is required): a check before ssh is started |
| `cli_receive_begin` | none | `state`, `max_retention_days` | human, no terminal needed (ssh channel) |
| `cli_import` | `blob`, `days?` | `result: unlocked`, `expires_at`, `warning?`, `status` | human, no terminal needed |

The "human" condition: `tty` points to a terminal (except where marked) and there is no recognized agent among the client's ancestors (the daemon determines this itself, not the client). The refusal is `human_required` with the text «Это действие выполняет человек: откройте терминал сами…» (English: "This action is performed by a human: open a terminal yourself..."), and an audit entry `tool: cli` (`note` is the method, `status: denied`, `initiator`, `pid`). A successful call of this kind is also recorded (`status: ok`), except for `watch` polling, the address check and the e-mail with a code. Limit on human commands: 60 per minute (`rate_limited`); password entry and the address check use the window's limits. Other codes: `locked_required` (a server change while the vault is unlocked), `invalid_credentials`, `no_pending_unlock`, `twofactor_unsupported`, `new_device`, `bad_transfer` (format, version, expiry, or a foreign server in the transferred session), `invalid_field`.

New codes for the agent (the `resolve` method): `locked_headless` (the vault is locked, there is no screen) and `approval_headless` (a request is waiting, `watch` is not running and there is no window). The `open_window` method on a machine without a screen answers `headless`.

The `headless` setting (`auto`, `true`, `false`) is present in `GET /api/settings` (`settings.headless`) and is accepted in `PUT /api/settings`; `GET /api/status` contains `mode: {headless, setting}`.
