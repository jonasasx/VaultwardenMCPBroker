# Broker daemon

The daemon holds the unlocked Vaultwarden vault, serves the thin MCP clients (`vaultwarden-mcp-broker mcp`, `wrap`) and the management window, and keeps the audit trail and the user's decisions. It consists of the `crates/daemon` crate (a library), the subcommands `daemon`, `status`, `lock`, `open`, and the `daemon` provider in `crates/broker`. The window contract is in [daemon-api.md](daemon-api.md); the engine and the Vaultwarden client are in [engine-rust.md](engine-rust.md) and [vwclient-rust.md](vwclient-rust.md).

## Overview

```text
 agent (Claude Code, Codex, Qwen Code)
   │ stdio MCP
   ▼
 vaultwarden-mcp-broker mcp | wrap          engine: placeholders, output scrubbing, http_request / exec / write_file
   │ IPC: named pipe \\.\pipe\vaultwarden-mcp-broker-<sid> (Unix: socket 0600), frames u32 + JSON
   ▼
 daemon ── client check (process image) ── policy gate ──► vault ──► vwclient ──► Vaultwarden
   │                                │                 │
   │ HTTP 127.0.0.1:47821           │ approval        └─ session.bin (key protected by the OS)
   ▼                                ▼ queue
 management window (browser)     audit trail audit/YYYY-MM-DD.jsonl
```

The engine runs inside the client process: the request comes from the process that the agent started. The daemon hands the client a value **only** after the client check and the policy gate. The vault password and the vault key are never passed to the client; the client receives the value of one field of one item.

## Modules of `crates/daemon`

| Module | Purpose |
|---|---|
| `daemon` | start and stop: lock file (one instance per user), pipes, timer, `daemon.json` |
| `vault` | key lifecycle: sign-in with 2FA in two calls, retention period, restore, expiry, lock, item lookup |
| `session_store`, `protector`, `keystore` | `session.bin`: format, integrity check, OS protection (DPAPI on Windows; on macOS and Linux a key in the Keychain, the Secret Service, the kernel keyring or memory, see [Platforms](#platforms-windows-linux-macos)) |
| `gate` | policy gate: host binding, questions to the user, "Always allow" decisions, value release |
| `approvals`, `window` | approval queue; sign-in tokens, window sessions, which sessions passed the verification, browser launch at most once a minute (from a fixed absolute path, never through `PATH`) |
| `verify`, `hello` | the verification of the person ([user-verification.md](user-verification.md)): the service, the modes, the limits, the backends (Windows Hello and the message box on Windows; the authorization prompt on macOS; polkit, `zenity` and `kdialog` on Linux) and the fake of the tests |
| `ipc`, `ipc_server`, `proto` | transport, client check, protocol and error codes |
| `http` | local HTTP server of the window, `web/` holds the embedded static files |
| `client` | daemon client and engine adapters: `Resolver`, `Approver`, `Auditor`, `DecisionStore`, `SettingsSource`; starts the daemon if it is not running |
| `settings`, `audit` | `settings.json`, `policy.json`, `decisions.json`; audit trail with 90-day retention |
| `integrity` | HMAC checksums for `settings.json` and `decisions.json`, key in `integrity.key` protected by the OS: editing the files behind the daemon's back is detected at startup |
| `sys` | the `unsafe` code of the daemon (the `hello` module holds the rest, for Windows Hello): DPAPI, DACLs of the pipe and files, SID, process image and parents (Windows); `getuid`, `kill`, `proc_pidinfo` (Unix) |
| `integrations`, `http_integrations` | the "agents and wrap" interface for the window (`/api/clients`, `/api/wrap`); implemented by `crates/installer`, wired in by the binary |
| `agent`, `paths`, `clock`, `fsutil`, `app` | agent name from processes, directories, time (replaced in tests), files, shared state |

## Files and permissions

Data directory: `%LOCALAPPDATA%\vaultwarden-mcp-broker` (Windows), `~/Library/Application Support/vaultwarden-mcp-broker` (macOS), `$XDG_DATA_HOME/vaultwarden-mcp-broker` or `~/.local/share/vaultwarden-mcp-broker` (Linux); overridden by `VW_MCP_BROKER_DATA_DIR` or the `--data-dir` flag. The directory and files are created with owner-only permissions: on Windows a protected DACL "full control for the current user", without inheritance (`SetNamedSecurityInfo`); on Unix `0700` and `0600`. Writes are atomic: a temporary file with restricted permissions, then a rename.

| File | Contents |
|---|---|
| `settings.json` | server, email, default retention period, "ask on first use" (on), "host binding" (on), auto-lock (off), device identifier, language of the texts (`language`, `auto` by default) |
| `decisions.json` | "Always allow" decisions (only the scope `http:<host>`): agent, item, scope, time |
| `integrity.key`, `integrity.entropy`, `integrity.json` | checksum key (Windows: DPAPI with its own entropy file, which is not deleted on lock; elsewhere sealed by a key from the system key store, and kept as it is in the owner-only file when the store lives in memory only) and the recorded HMACs of the two files above |
| `audit/YYYY-MM-DD.jsonl` | audit trail by day (UTC), 90 days, cleaned at startup and once a day |
| `session.bin`, `session.entropy` | saved key; `session.entropy` is the 32 random bytes for DPAPI (Windows only; elsewhere the key of `session.bin` is in the key store) |
| `daemon.lock` | held by the running daemon (`File::try_lock`); released by the OS however the process dies |
| `daemon.json` | pid, window port, pipe name or socket path; needed by `status`, `open` and the tests |
| `daemon.log` | the daemon's own log (fixed texts only, no values), truncated above 5 MiB |
| `%PROGRAMDATA%\vaultwarden-mcp-broker\policy.json` | administrator policy, read by the daemon; on Linux `/etc/vaultwarden-mcp-broker/`, on macOS `/Library/Application Support/vaultwarden-mcp-broker/`. Parameters: `max_retention_days` (no file: 30; corrupt file: ceiling 0, closed by default), `user_verification` (`"ask"` pins the strict mode, [user-verification.md](user-verification.md)), `default_server` and `allow_weak_kdf` (default `false`: a server with PBKDF2 below 100,000 iterations or Argon2id weaker than 2 passes and 16 MiB is rejected). The administrator creates the `ProgramData\vaultwarden-mcp-broker` directory and makes it non-writable for ordinary users: if it does not exist, any user can create it and their own `policy.json` |

### Environment variables

The debug variables work **only in a debug build** (the `dev-env` feature of the `daemon`, `installer` and `engine` crates; the tests enable it). The release `vaultwarden-mcp-broker.exe` does not read them: the broker's environment is set by the agent configuration (the `env` of the MCP entry), and an agent could otherwise give the daemon a foreign data directory, a foreign policy (the key retention ceiling), its own window JavaScript or a foreign shell.

| Variable | Effect (`dev-env` only) |
|---|---|
| `VW_MCP_BROKER_DATA_DIR` | data directory (same as `--data-dir`) |
| `VW_MCP_BROKER_POLICY` | path to `policy.json` |
| `VW_MCP_BROKER_UI_DIR` | serve the interface from disk |
| `VW_MCP_BROKER_NO_BROWSER` | the daemon does not open the browser itself |
| `VW_MCP_BROKER_SKIP_AGENT_CHECK` | the window opens even for a caller with an agent among its parents (the tests run under an agent) |
| `VW_MCP_BROKER_ALLOW_PRIVATE_HOSTS` | comma-separated `host:port`: local test servers that `http_request` may reach |
| `VW_MCP_BROKER_PROVIDER`, `VW_MCP_BROKER_AUDIT` | the client's source of values (`daemon` or `file:<path>`), the client's audit file |
| `VW_MCP_BROKER_INSTALL_DIR`, `_HOME`, `_CLI_PATH`, `_REGISTRY_ROOT` | installer directories and registry (tests) |
| `VW_MCP_BROKER_RELEASE_PUBKEY` | additional verification key for the update manifest (tests) |
| `VW_MCP_BROKER_UPDATE_URL` | the address of `latest.json` (tests: a release server on the loopback; a development build without it checks nothing) |
| `VW_MCP_BROKER_UPDATE_TICK_MS` | how often the background update task looks, and its first delay (tests) |
| `VW_MCP_BROKER_KEY_STORE` | Unix: where the keys of the stored session live: `memory` (the default of a debug build), `file` (next to the data, survives a restart), `kernel` (Linux), `system` (what a release build chooses) |
| `BROKER_BASH` | path to bash for `exec` |

A daemon started by a client (`mcp`, `wrap`) starts with a **cleared environment**: only `SystemRoot`, `windir`, `SystemDrive`, `LOCALAPPDATA`, `APPDATA`, `USERPROFILE`, `USERNAME`, `USERDOMAIN`, `HOMEDRIVE`, `HOMEPATH`, `TEMP`, `TMP`, `PATH`, `PATHEXT`, `ComSpec`, `ProgramData`, `ProgramFiles*`, `ALLUSERSPROFILE`, `PUBLIC`, `COMPUTERNAME` remain (on Unix also `HOME`, `USER`, `XDG_DATA_HOME`, `XDG_RUNTIME_DIR`, `DBUS_SESSION_BUS_ADDRESS`, `TMPDIR`, `DISPLAY`, `WAYLAND_DISPLAY`); a debug build adds `VW_MCP_BROKER_*`. The daemon does not receive the rest (`HTTP_PROXY`, `NODE_OPTIONS`, foreign `PATH` overrides via library variables). `PATH` stays because the daemon launches agent CLIs, so a fake `claude.exe` on the agent's `PATH` remains a residual risk (an `env.PATH` entry in the agent configuration).

`vaultwarden-mcp-broker build-info` prints `release` or `dev-env`; this is how you check that a debug build was not shipped ([releasing.md](releasing.md)).

## Key lifecycle

```text
                    password (+ 2FA code)                     period over / "Lock now" /
 locked ────────────────────────────────► unlocked ───────► server rejection / idle ──► locked
      ▲                                   │      │  ▲                                    (file and memory wiped)
      │ daemon start: session.bin         │      │  └ shorten the period
      │ valid → no password               │      └ daemon restart → restore without a password
      └───────────────────────────────────┘
```

1. **Unlock.** `POST /api/unlock`: vault password, retention period (0, 1, 3, 7, 14 or 30 days; 7 by default; not above the policy ceiling). If 2FA is required, the first call returns `twofactor_required` with the list of methods, the second brings the code, and the password is not needed again. The Vaultwarden client computes the key (KDF), signs in and runs `sync`.
2. **Retention.** With a period above zero the daemon calls `export_session` (user key, refresh token) and writes `session.bin`. The vault password is never saved. The period counts from the last vault password entry and is stored as an absolute timestamp.
3. **"Until restart" mode.** Period 0: the key lives in memory only, nothing is written to disk; stopping the daemon locks the vault.
4. **Daemon start.** If `session.bin` is valid and the period has not expired: `unlock_from_session` (refresh token to the server, no KDF and no password), then `sync`. The restore runs in the background and does not hold the daemon back: the start waits for it for at most 3 s (a client that arrives earlier waits in the pipe queue), then the daemon serves with the status `locked/restoring`. A failed attempt that looks transient (no connection, a timeout of 10 s, a 5xx answer) is repeated after 1, 2, 4 and 8 s; each failed attempt is written to the journal as `restore_attempt_failed` with the number, the time it took in ms and the cause. A request that needs the vault (`resolve`, `destination`, `find_items`, `approve`) waits for a restore in progress for at most 15 s instead of being told `vault_locked` at once. A refusal that will not change (the server rejects the saved sign-in, the file is damaged or expired) ends the restore at once with its reason and is not repeated.
5. **Expiry.** Checked on every use, at startup and by a timer (10 s). The key is wiped in memory, `session.bin` and the entropy are deleted, the status is `locked/expired`. The policy ceiling also applies to an already saved key: the period is at most `unlocked_at + ceiling`.
6. **Server rejection** (vault password change, sign-out, token revocation: `ErrAuthFailed`, `BadSession`) during restore or operation: the same wipe and the status `locked/auth_failed`. An unreachable server does **not** destroy the key: when the quick attempts of point 4 are used up the status is `locked/server_unreachable`, retried once a minute. Locking or unlocking while a restore is in progress wins: the answer of the server that arrives later is dropped.
7. **Manual actions.** "Lock now" (`POST /api/lock`, `vaultwarden-mcp-broker lock`) removes the key from memory and disk. "Shorten the period" (`PUT /api/retention`) can only shorten; to extend, enter the password again. Auto-lock on inactivity (off by default): minutes without item use; when it fires it does the same as "Lock now".
8. **Token rotation.** If the server issues a new refresh token, the daemon rewrites `session.bin` with the same absolute period.
9. **Daemon stop** (Ctrl-C): the key is wiped in memory, `session.bin` stays: the next start restores the key.

### `session.bin` format

```text
"SBSN" | version u8 = 1 | expiry u64 LE (Unix seconds) | blob length u32 LE | blob
blob = Protect( "SBP1" | expiry u64 LE | password entry time u64 LE | JSON export_session )
```

Windows: `CryptProtectData`, bound to the user account, description `vaultwarden-mcp-broker`, `entropy` is 32 random bytes in `session.entropy`. macOS and Linux: a random 32-byte key in the system key store (Keychain; Secret Service; the kernel keyring of the user; see [Platforms](#platforms-windows-linux-macos)), with AES-256-CBC and HMAC-SHA256 on top (encrypt, then MAC). A key that is gone from the store (a restart of a daemon whose key lives in memory, a logout that emptied the kernel keyring, the end of the retention period) is not a forgery: the file is removed, the vault stays locked, the status is the plain `not_unlocked`. The expiry in the plain header is repeated inside the protected part and compared: editing the header (extending the period) causes a refusal. Any corruption, truncation, foreign data, swapped entropy, wrong version or expired period: the file is overwritten with zeros and deleted, the status is `locked/tampered` or `locked/expired`.

## Approvals and the policy gate

A value request (`resolve`) carries the call context: agent, item, field, action, host, wrapped MCP name, call number and a **description of the action** (`details`: scheme, method, path as typed, command, file, start of the template; everything before substitution). The gate applies the same rules as the engine's `authorize`, but before the value is released:

1. The vault is locked: refusal `locked`; the daemon opens the window (at most once every 60 s).
2. The action is `http_request`, host binding is on and the item has a URI: if the origin of the request (scheme, host, port) matches one of the URIs (`engine::uri_binding_matches`), the value is released without a question (`uri_match`); if it does not match, the request is refused with `host_denied` and the user is not asked. Matching rules: the scheme matches (an item without a scheme means `https`; `https` is never downgraded to `http`); the port is the URI's explicit port or the scheme's port, and the request is compared the same way; the host is compared after URL normalization (case, trailing dot, punycode, IPv6, decimal and hexadecimal IPv4 notations); subdomains do not match unless the URI starts with `*.` (then subdomains match, but not the bare domain); credentials in the request URL (`user:pass@`, and also `\`, which URL parsing treats as `/`) are rejected before any substitution; the `Host` header is forbidden in `http_request`.
3. The unattended mode is on (`approval_mode = allow_all`, the end not passed): the value is released without a question (`allowed_auto`), and the call is journalled in the `approval` entry with `auto: true`, the client's name, the agent and the pid. Step 2 still applies, also with `bind_host` off: an item with URIs is never released to a host that none admits. Everything about the mode: [unattended-mode.md](unattended-mode.md).
3a. "Ask on first use" is off: the value is released (`ask_off`).
4. A stored "Always allow" decision exists for (agent, item, scope): the value is released (`allow_always_stored`). **"Always allow" exists only for the scope `http:<host>`.** For `exec`, `write_file` and `mcp:<name>` the answer "Always allow" is impossible: the window rejects it (`always_allowed: false` in the card), and a decision with such a scope that arrives some other way is treated as "Allow once" and is not saved; the daemon deletes any such stored decisions at startup. Reason: "Always allow" for `exec` would give the agent execution of any future command with the secret, and the card has no command to which it could be bound (a security review decision).
5. Otherwise the user is asked. Scope: `http:<host>`, `exec`, `write_file`, `mcp:<name>`. "Allow once" covers one agent call (the other fields of the same item in the same call go without a repeated question); "Always allow" (`http` only) is written to `decisions.json`; "Deny" and the 5-minute timeout give a refusal (`denied`, `approval_timeout`). The card shows the method and path (`http_request`), the command (`exec`, first 300 characters), the file path and the start of the template (`write_file`), the tool and arguments (wrapped MCP); placeholders appear as typed, the card contains no values.

Identical questions for the same (agent, item, scope) are queued. A closed client (the agent aborted the call) withdraws its question from the queue.

If the window is not open (the page has not polled the API for the last 20 s) and a request is waiting, the daemon opens the window in the default browser on the approvals page once every 60 s; the same interval applies to a locked vault.

`find_items` (the IPC method behind the tool of the same name) answers the metadata of the items that match a query (`query`, `limit`: name, id, kind, folder, organization, field names, URIs) and is **not** asked about: the vault must be unlocked (`locked`, `locked_headless`), nothing else is checked, no value is read ([trusted-user.md](trusted-user.md)). The lookup of an item for `resolve` and `destination` is [described in engine.md](engine.md): exact name, folded name when one item matches, `id:<uuid>` or a bare id; a refusal keeps its IPC class as `code` (`not_found`, `ambiguous`, `host_denied`, `locked`: a client of an older version reads only that) and adds `data: {reason, detail}`: `reason` is the exact code (`item_not_found`, `field_not_found`, `field_empty`, `item_ambiguous`, `field_ambiguous`, `host_not_allowed`, `vault_locked`) and `detail` the names (`candidates`, `item`, `fields`, `hosts`, `shortened_id`, `unknown_id`).

`destination` (the IPC method behind the `destination_item` argument of `http_request`) goes through the same gate and releases no value: the answer is the URIs of the item and a `note`. The vault must be unlocked; the item is looked up as for a value (`not_found`, `ambiguous`); an item without URIs answers an empty list (`note: no_uri`, the engine refuses the call); the address of the request must be admitted by a URI (`uri_match` rule of step 2), otherwise `host_denied` without a question **whatever `bind_host` and the unattended mode say**; then with the binding on or the unattended mode on the answer is `uri_match`, with the binding off steps 3a to 5 apply with an empty list of fields (the first use is asked; "always" is never stored for this method, it counts as "once"). A refusal is journalled as an `approval` entry with `destination_item` and no `placeholders`.

In response to the value the client receives a `note` flag and remembers it: when the engine itself later asks for confirmation (`Approver`), the answer is taken from the remembered one, without a second question; the engine's audit trail contains the same `decision` as without the daemon (`uri_match`, `allow_once`, `allow_always_stored`).

### Deliberate decisions (output scrubbing, `exec` without placeholders)

- **Output scrubbing does not protect against `exec` and `write_file`.** A shell that is given the value through the environment can transform it (substring, ROT13, decimal codes, base32, block permutation) so that scrubbing does not find it, and `write_file` puts the value into a file that the agent will read with its own tool. Confirming "Allow once" for `exec` and `write_file` reveals the whole value. Scrubbing (about 40 encodings, splitting by separators) catches mistakes and accidental leaks, not a malicious agent, and is documented that way: it is not a protection boundary. The boundary is the question to the user with a visible command or file, and the absence of "Always allow".
- **`exec` without placeholders is not confirmed and runs.** The agent has its own shell even without the broker (Bash in Claude Code, the terminal in Codex); a ban here protects nothing and breaks harmless calls. Confirmation is needed where a value is substituted into the command. A user who has forbidden Bash to the agent has to forbid it separately: the broker's `exec` tool is also a shell, and it is allowed or denied in the agent configuration.
- Child processes of `exec` survive after the command finishes; in their environment they carry the `BW_n` variable for as long as they live (starting a server in the background is a supported use).

### Where `http_request` may go

The broker does not connect to just any address: loopback, private ranges (10/8, 172.16/12, 192.168/16, 100.64/10), link-local (169.254/16, fe80::/10, including cloud metadata 169.254.169.254, 100.100.100.200, 192.0.0.192), `fc00::/7` (`fd00:ec2::254` and the like), multicast, the unspecified address and addresses hidden in IPv4-mapped, NAT64 and 6to4 are blocked. There is one exception: the endpoint (host and port) **named by the URI of the item** whose value is substituted in this call, or that the call names by `destination_item` (without a wildcard). The broker resolves the name itself before connecting, checks the result, and connects to the checked address (DNS rebinding after the check does not work). Redirects are checked by the same rules at every step. A call without placeholders to a blocked address is also rejected: the request is made by the broker process, outside the agent's network sandbox. Remaining gap: with a system proxy the connection goes to the proxy, and address pinning does not apply (the check of the addresses resolved on the machine remains).

### Where `write_file` may write

The path is checked component by component, in lower case, after resolving links and junctions. These are forbidden: shell profiles, `.ssh`, `.git\hooks`, `.claude`, `.codex`, `.qwen`, `.cursor`, `.vscode\tasks.json`, `.github\workflows`, `.envrc`, `.zshenv`, `.gitconfig`, `CLAUDE.md`, `AGENTS.md`, `.mcp.json`, `config.toml`, `Start Menu\Programs\Startup`, `AppData\Roaming\Microsoft\Windows`, `Windows`, `Program Files*`, `ProgramData`, the broker's program directory, `%LOCALAPPDATA%\vaultwarden-mcp-broker`, `%LOCALAPPDATA%\Programs\vaultwarden-mcp-broker`, OneDrive folders and a git working tree without `.gitignore`. Windows names are rejected: a trailing dot or space (the OS drops it and writes a different file), reserved names CON, NUL, COM1…LPT9 (with any extension), `:stream` streams, 8.3 short names (`CLAUDE~1.MD`), `<>"|?*`. A new file is created exclusively (`create_new`); an existing one is replaced by renaming a temporary file created beforehand; links along the path are not followed; the directory is checked again after creation (a junction substituted between the check and the write). On Windows the file gets an owner-only DACL, on Unix mode 0600. The response and the audit trail include the SHA-256 of the content only if the template has no placeholders (the hash of a file made of a single secret is the hash of the secret); the size is always included. A residual window between resolving the path and opening the file remains in the parent directory: it is narrow but not zero.

## IPC

- **Pipe.** Windows: `\\.\pipe\vaultwarden-mcp-broker-<sid>` (for a non-default data directory the directory hash is appended to the name); created with the DACL `D:P(A;;GA;;;<SID of the current user>)` and `PIPE_REJECT_REMOTE_CLIENTS`; the first instance is created with `FILE_FLAG_FIRST_PIPE_INSTANCE` (the name cannot be taken in advance). Unix: a socket `daemon.sock`, permissions `0600`, in a directory that only the user can enter: `$XDG_RUNTIME_DIR/vaultwarden-mcp-broker/` (else `/run/user/<uid>/vaultwarden-mcp-broker/`; the system empties it at logout) for the default data directory, the data directory itself on macOS and for another data directory (a path above 100 bytes moves the socket to the temporary directory, named by a hash). The daemon refuses to bind when the directory belongs to another user. Accept checks the client with `SO_PEERCRED` (`LOCAL_PEERCRED` and `LOCAL_PEERPID` on macOS): another uid is refused; the socket file is removed when the daemon stops.
- **Client check.** For every connection the daemon learns the client pid (`GetNamedPipeClientProcessId`, `SO_PEERCRED`) and the process image path (Windows: `QueryFullProcessImageName`; Linux: `/proc/<pid>/exe`, a ` (deleted)` ending of a replaced file is cut off; macOS: `proc_pidpath`) and compares it with the path of the broker's own executable (case-insensitive on Windows, after resolving links). On a mismatch: the answer `forbidden` to the first request, an audit entry (`peer image mismatch`), and the connection is closed.
- **Frame.** `u32` little-endian length and JSON, up to 4 MiB. One request per connection at a time; the client keeps a small connection pool (50 parallel calls give 50 connections). A call aborted by the client closes the connection, and the daemon withdraws the pending question.
- **Methods.** `hello` (protocol version, client arguments, the `--client` name; the answer: daemon version, state, settings, the agent found by walking up the parent processes), `resolve`, `destination` (the URIs of an item for `destination_item`, no value; a daemon older than this method answers `no_such_method`, which the client reports to the agent as an unavailable source), `find_items` (the metadata of the items for the tool of that name; an older daemon answers `no_such_method`, which the client reports as an unavailable source), `approve`, `audit`, `status`; and the service methods `lock` and `open_window` (for `vaultwarden-mcp-broker lock` and `open`; `open_window` returns nothing except `opened` and refuses with `window_forbidden` if the caller has an agent among its parents). The method `login_token` (an address with a token) exists only in a debug build. An `audit` event from a client with a `tool` name that belongs to the daemon itself (`approval`, `vault`, `settings`, `ipc`, `daemon`, `window`, `integrity`, `audit`) is recorded as `client:<name>`: a client cannot forge the daemon's audit trail. Any method before `hello` gets `hello_required`.
- **Load.** At most 64 simultaneous connections; extra ones are closed immediately.
- **Error codes:** `window_forbidden`, `forbidden`, `bad_request`, `hello_required`, `no_such_method`, `locked`, `not_found`, `ambiguous`, `unavailable`, `bad_response`, `denied`, `host_denied`, `approval_timeout`, `internal`; texts are in `proto::message`. The client maps them to the engine's error classes (`ErrorKind`) and to agent-facing messages in the language of the process (English by default, see [i18n.md](i18n.md)).

### Client and daemon start

`vaultwarden-mcp-broker mcp` and `wrap` take values from the daemon by default (`--provider daemon`); `--provider file:<file>` remains for tests. If the daemon is not running, the client starts `vaultwarden-mcp-broker daemon` as a separate process (Windows: `DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW`; Unix: a process group of its own) and waits up to 5 s for the pipe. If that fails, the agent receives "the secret source is unavailable (the broker is not running or does not answer): nothing was sent or run. Do not repeat the call; ask the user to start the broker (vaultwarden-mcp-broker daemon).", and the same goes to the client's stderr. If the vault is locked: "the vault is locked: nothing was sent or run. Do not repeat the call; ask the user to unlock the vault in the broker window (it is open) and retry after they answer.". The client's audit events are sent to the daemon from a background task; a daemon stopped by the user is not restarted because of the audit trail.

## Management window

The server listens on `127.0.0.1` only (port 47821; if it is taken, a free one; the address is in `daemon.json`). Protection:

- `Host` check (DNS rebinding) and `Origin`/`Sec-Fetch-Site` check (CSRF); the body must be `application/json` (a form from a foreign page does not pass);
- a one-time sign-in token (**30 s**) is exchanged for a session identifier that the page keeps in memory and sends in the `X-Broker-Session` header (no cookies: see "Window session: header instead of cookie"); without the header the API answers 401; the token in the window address is in the fragment (it does not reach the server or the `Referer`), and the page erases it immediately; the token is never given to a client or to the `open` command: the daemon starts the browser itself;
- `Content-Security-Policy` without inline content or external resources, `X-Frame-Options: DENY`, `no-store`;
- body up to 64 KiB (checked both by the header and while streaming; a pause in the body longer than 15 s aborts the request), request headers within 10 s, the whole request within 90 s, at most 64 connections;
- `POST /api/unlock`: 5 password attempts per minute for the whole daemon (answer 429 with `Retry-After`).

The vault password and the 2FA code are read into a buffer that is wiped on release; while the key is computed and the sign-in runs, the password lives in the wiped buffers of `vwclient`. The audit trail, `daemon.log`, API responses and error messages contain no values. The daemon cannot wipe the input fields themselves (browser) or the network buffers of hyper and the OS.

### Window and agent

An agent with a shell is itself a "process of the same user". Whether it may get the window depends on the model ([trusted-user.md](trusted-user.md)).

**Default mode (`user_verification = off`).** The window opens for any caller of the IPC, `vaultwarden-mcp-broker open` included, and every approval and every setting works from it with no question. The broker still identifies the caller: every token issue and every window session creation is written to the audit trail (`tool: window`) with the initiating agent, if there is one, and every settings change and every answer "allow" is written with its caller (`tool: settings`, `tool: verify` with `mode: off`). The window is a convenience, not a barrier: an agent that gets it can do what a person does there, and so it could with the commands of [cli.md](cli.md).

**Strict mode (`user_verification = ask`).** The window is opened only by a human, not by a process that has an agent among its ancestors:

1. `vaultwarden-mcp-broker open` does not print the token or an address with a token and does not accept `--no-browser` (in a release build). It asks the daemon over IPC (`open_window`); the daemon determines the caller's chain of parent processes via `GetNamedPipeClientProcessId` and the same `detect_agent` that shows the agent in the connections list. If an agent is found, the request is refused with the text "The window has to be opened by the user: Start menu → "Vaultwarden MCP Broker"", and the refusal is written to the audit trail. If there is no agent, the daemon starts the browser itself (`ShellExecute`), and the token goes only into the launch argument.
2. `GET /api/status` returns `window_opened_by_agent` (`null` in the default mode); the page must warn if it is not `null`.
3. Everything that weakens protection (`ask_on_first_use=false`, `bind_host=false`, `approval_mode=allow_all`, or a later end of it, `update_policy=auto` or `off`, a longer retention, a longer or no idle lock, a changed server address, `headless=true`, `user_verification=off`) and every answer "allow" to a request needs the **verification of the person**: the operating system asks him on the screen of the computer, and the answer comes to the daemon ([user-verification.md](user-verification.md)). A window that an agent was seen opening is refused first, as a hint. Details are in [daemon-api.md](daemon-api.md), `PUT /api/settings`.

In both modes the token lives 30 s and is single-use, the window session lives 12 hours, and the token is never given to a client or to the `open` command: the daemon starts the browser itself.

**Why the checks of the strict mode are hints.** The terminal flag comes from the client, the chain of parent processes is a list of names, the window session is a bearer string, the code of an earlier version came back in an HTTP response and the phrase of the terminal in the answer that refused the call. A process detached from the agent's tree (`nohup`, `setsid`, a scheduler, a launchd job, a pty from `script`) passes all of them, and any agent that can run a shell is such a process. So none of them is the authority. What a process cannot supply is the answer of a person to a question that the operating system shows on his screen: Windows Hello (a PIN, a fingerprint), the password prompt of macOS, polkit. Where the system has nothing to authenticate with, a dialog with a random code is shown on the screen and the code is typed back, which stops a process that cannot see the screen. If nothing can ask (a machine without a screen, or a daemon in another session) the strict mode refuses the sensitive operations; it is not meant for such machines ([headless.md](headless.md)). The mechanism, the platforms and the limits are in [user-verification.md](user-verification.md).

**Residual risk, stated plainly.** A process of the same operating system user can reach the vault without the broker, in either mode, and the strict mode does not change that:

- take the DPAPI blob and the entropy (`ProtectedData.Unprotect`), the Keychain item, the Secret Service entry, the kernel keyring of the user or `session.bin` and read the vault bypassing the broker;
- run a copy of the program or replace a file in the user's directory;
- read the daemon's memory, intercept the vault password typed into the browser window;
- edit `settings.json` together with the checksum key.

In the default mode it can also use the broker's own interfaces as a person does: open the window, answer "Allow once", turn the unattended mode on, send the key with `send`. In the strict mode it can additionally read the token from the browser command line during the 30 seconds it is alive and exchange it for a session (the session gets `window_opened_by_agent: null`), but the changes that matter still need the answer from the screen.

Accordingly, the promise of the product is: "the secret values do not enter the agent's context, transcripts, logs or tool output, and an agent that makes a mistake or follows a malicious instruction cannot reach another site's secret through the broker's tools". It is not a promise against a hostile process of the same user: what an agent may do with the broker's interfaces is governed by its instructions and by the approvals (a workflow control for agent behaviour, not an access barrier). If that matters, run the agent as another operating system user, in a container or in a virtual machine, or turn the strict mode on. Unlocking and signing with a TPM or `NCrypt` key bound to Windows Hello is not implemented.

### Window session: header instead of cookie

A browser sends a cookie to any port on `127.0.0.1`: an agent's server on another port that the user opened would see the `Cookie` header and replay it to the window port, setting `Host` and `Origin` by hand. So there is no cookie at all:

- `POST /api/session` exchanges the sign-in token for a session identifier and returns it **in the response body** (`{"result": "ok", "session": "<64 hex>"}`), setting nothing in `Set-Cookie`;
- the page keeps the identifier only in the tab's memory (a JavaScript variable: not `localStorage`, not `sessionStorage`, not the address) and sends it in the **`X-Broker-Session`** header with every request;
- the daemon accepts a session only from this header; a cookie of any name is ignored (a request without the header gets 401);
- a foreign page can neither read the identifier (different origin) nor send its own request with this header: for a non-standard header the browser first sends an `OPTIONS` preflight request, the daemon answers it with 403 (`forbidden_origin`) and never sets `Access-Control-*`; `Host`, `Origin` and `Sec-Fetch-Site` are still checked;
- the session lives 12 hours, as before, and ends with a sign-out (`DELETE /api/session`).

Consequence for people: the identifier does not survive a page refresh or closing the tab. The page then shows "The window is out of date", and the window has to be opened again from the Start menu (the sign-in token lives 30 s and is single-use, so you cannot return via the old link). Residual risk: an agent that obtained the identifier another way (read the token from the browser command line within 30 seconds and exchanged it for a session, see "Window and agent") works with the window just like the page does; the header only closes theft through the browser.

### Waiting for an answer and notification

An agent request waits for the human's answer for **5 minutes** (`approvals::DEFAULT_TIMEOUT`; the last 30 seconds are highlighted in red in the window). The broker engine waits longer (330 s) so as not to cut the request off before the daemon does; the IPC call too. On expiry the agent receives a refusal with the reason "the user did not answer the request in the broker window (the request waited 5 minutes)" (`ApproveError::no_answer` → engine message), and the audit trail records `decision: timeout`.

While a request waits and the page is not polling the API (the window is closed or the tab is not open), the daemon shows a system notification "Vaultwarden MCP Broker: An agent is waiting for your answer: <agent> asks for access to the item "<item>"" (in the language of the daemon; `Window::notify_pending`, `SystemNotifier`; the text contains only the agent name and the item, no command and no values). Windows: a balloon tip (`Shell_NotifyIconW` with `NIF_INFO` from a hidden icon and a message-receiver window; the thread lives up to 30 seconds, the icon is removed after a click or on a timer); clicking the notification opens the window on the requests page, and the sign-in token is issued at the moment of the click. The notification is requested once per new request. The earlier browser launch (at most once every 60 s) is kept. There are no notifications in tests and debug builds (`NoNotifier`).

### Default server and address check

`policy.json` can set `default_server`: the Vaultwarden address that the setup wizard suggests while nothing is saved yet (an organization's server, so that the person does not have to type the address). The value must pass the same check as the server address (`https://…`, `http` only for loopback); otherwise it is ignored. The address is a suggestion: saved settings are not changed, and the password does not go to it without a human action. `POST /api/server/check` checks the address before the password is entered: `GET /api/config`, and on failure `prelogin` with a made-up email; neither the password nor a real email is sent. Limit: 12 checks per minute.

## Platforms: Windows, Linux, macOS

All three are built and tested by the CI (`ci.yml`: format, `clippy -D warnings`, tests, on `windows-latest`, `ubuntu-latest`, `macos-latest`). What differs is the glue to the operating system; the rest of the code is shared.

| | Windows | Linux | macOS |
|---|---|---|---|
| Data directory | `%LOCALAPPDATA%\vaultwarden-mcp-broker` | `$XDG_DATA_HOME/vaultwarden-mcp-broker` (`~/.local/share/...`) | `~/Library/Application Support/vaultwarden-mcp-broker` |
| Administrator policy | `%PROGRAMDATA%\vaultwarden-mcp-broker\policy.json` | `/etc/vaultwarden-mcp-broker/policy.json` | `/Library/Application Support/vaultwarden-mcp-broker/policy.json` |
| IPC | named pipe with a DACL | Unix socket `0600` in `$XDG_RUNTIME_DIR` | Unix socket `0600` in the data directory |
| Client check | pipe pid, image path, session | `SO_PEERCRED` (uid, pid), `/proc/<pid>/exe` | `LOCAL_PEERCRED`, `proc_pidpath` |
| Parent chain | process snapshot | `/proc/<pid>/stat` and `cmdline` | `proc_pidinfo` (parent), `ps` (command line) |
| Key of the stored session | DPAPI and an entropy file | Secret Service, else the kernel keyring, else memory | Keychain, else memory |
| One instance | `daemon.lock` (`File::try_lock`) | same | same |
| Stop | `taskkill` | SIGTERM, SIGKILL after about 4 s | same |
| Window | `ShellExecute` | `xdg-open` | `open` |

The administrator policy and the data directory follow the conventions of each system. `daemon.lock` is a lock of the file, so the OS releases it however the process dies.

### The key of the stored session (Linux and macOS)

The 32-byte key that seals `session.bin` (and, as a second entry, the key of the checksums of the settings and decisions files) is kept by the first of these that works. The choice is made once per process and written to the audit trail at start (`key_store`) and to the status (`GET /api/status`, field `key_store`: `kind` and `survives_restart`).

1. **macOS: the login Keychain** (`security-framework` through the `keyring` crate). A call that does not answer within 8 s at start (the Keychain is locked and there is no one to answer a dialog, an SSH session) counts as a refusal, and the store falls back to memory.
2. **Linux: the Secret Service** (GNOME Keyring, KWallet, KeePassXC) when a D-Bus session exists (`DBUS_SESSION_BUS_ADDRESS`, or `$XDG_RUNTIME_DIR/bus`) and the service answers within 8 s. The key lives as long as the entry does. A locked collection can show an unlock dialog; nobody answers it on a server, and that is why the probe has a time limit.
3. **Linux: the kernel keyring of the user** (`keyctl`, the user keyring `@u`) for sessions without a D-Bus session: SSH, a container, a server. The key stays in kernel memory and never reaches a disk. It is owned by the user (permissions of the key: possessor and user only), and its time-out is set to the retention period of the stored session, so it disappears at the same moment as the right to restore. It is lost when the user has no process left on the machine (a full logout without `loginctl enable-linger`) and at a reboot: the vault then needs the password again, and the daemon reports a locked vault without a tamper warning.
4. **Otherwise: memory of the daemon.** `session.bin` is written but cannot be opened after a restart of the daemon. The retention period then means "until the daemon restarts", and the status says `survives_restart: false` (`vaultwarden-mcp-broker status` shows it, the audit trail has `key_store: memory`). The key of the checksums falls back to an owner-only file, because a key that is lost at every restart would reset the settings at every start.

Every call into a store runs on a thread of its own with a time limit. `zbus` must not be driven from a Tokio worker (that was the panic "Cannot start a runtime from within a runtime"); it now runs on the async-io executor on a plain thread, and a dialog that nobody answers cannot hold a worker.

What the stores do not do: a process of the same user can read the Secret Service, the Keychain (after an approval dialog the first time) and the kernel keyring of its own user. This is the same limit as for DPAPI and is listed in the threat model.

In a debug build (and the tests) the default is memory, so that a test never touches the keys of the person who runs it; `VW_MCP_BROKER_KEY_STORE=file` keeps the key next to the data for the tests that restart a daemon as a new process, `kernel` and `system` exercise the real stores. The tests of the real Keychain and Secret Service are `#[ignore]`: `cargo test -p daemon --lib keystore -- --ignored` in a desktop session.

### Starting at login

`vaultwarden-mcp-broker setup` sets it up per user without administrator rights. Windows: the `Run` key. Linux: the systemd user unit `~/.config/systemd/user/vaultwarden-mcp-broker.service` (`systemctl --user enable`), or, where the user manager is not reachable, the XDG autostart entry `~/.config/autostart/vaultwarden-mcp-broker.desktop`. A server where the daemon must run without a login needs `loginctl enable-linger <user>` (a decision of the administrator; `setup` does not do it). macOS: the LaunchAgent `~/Library/LaunchAgents/io.github.jonasasx.vaultwarden-mcp-broker.plist`, loaded by launchd at the next login. Details in [install.md](install.md).

## Threat model and limits

We protect the item values from entering the agent's context, transcripts, logs and tool output; from agents that make mistakes, received a malicious instruction (prompt injection) or step outside the task (host binding, approvals, scrubbing); from pages in the user's browser; from other OS users; from theft of files from disk without the user account. We **do not protect** against a hostile process under the same operating system user account: it reads the key store and the vault without the broker (see the residual risk above and [trusted-user.md](trusted-user.md)). The default model trusts that user; the opt-in strict mode adds a question on the screen for the operations that go through the broker.

| Threat | What the broker does |
|---|---|
| The agent asks for another item or another host | binding to the item's URI (scheme, host, port, no subdomains), confirmation on first use with a visible method, path, command, file; "Always allow" only for an HTTP host |
| The agent sends a value to the internal network or to cloud metadata | blocked address ranges, name resolution by the broker and connection to the checked address, redirect checks |
| The agent gets the window and approves by itself | default mode: not prevented, and not hidden: the agent seen among the parents is written to the audit trail with each answer; approvals are a workflow control for agent behaviour, not a barrier against the user's own processes. Strict mode: the window does not open for a call with an agent among its ancestors (a hint), and the answers "allow" need the verification of the person, so a window session that an agent holds cannot answer its own requests |
| The agent turns the unattended mode on, weakens another protection or sends the key away (`cli_export`) | default mode: allowed, journalled with the caller (`tool: settings`, `tool: verify` with `mode: off`); the same process can read the key store without the broker. Strict mode: each needs the verification of the person: the system asks him on the screen, nothing a client or a page sends stands in for it, and a code that a dialog shows is in no answer ([user-verification.md](user-verification.md), [unattended-mode.md](unattended-mode.md)) |
| The agent edits `settings.json` and `decisions.json` | HMAC checksums: an edit is detected at startup, settings are reset, "Always allow" decisions are deleted, the window shows a notification (a detector of crude edits, not a protection against code that reads the key) |
| The agent gives the daemon an environment (data directory, policy, window JS) | debug variables exist only in a debug build; the daemon starts with a cleared environment |
| The release channel is attacked (a replaced manifest or file, an old manifest replayed, a forged file) | the signature of the release key over the manifest bytes, `expires_at`, the version check, size and SHA-256 of the file ([releasing.md](releasing.md)) |
| The agent slips in an update file | `update` neither runs nor installs a file without checking the hash or a signed manifest ([releasing.md](releasing.md)); `update --from <file> --sha256 <hash>` takes the hash from the caller, so in the default mode it protects against a damaged file, not against a caller who chose both; the strict mode asks the person before it replaces the program |
| The signing key of a release is misused or stolen | the default is `notify`: a new version, a required one included, is shown and installed only by the user; `auto` is an explicit choice (in the strict mode it needs the verification of the person); the weekly refresh runs only in an environment with required reviewers ([releasing.md](releasing.md)) |
| A foreign script of the same user connects to the pipe | pipe DACL, process image check: a script whose image does not match the broker gets `forbidden`; at most 64 connections |
| A page in the browser (CSRF, DNS rebinding) | Host, Origin, JSON-only, session in the `X-Broker-Session` header (not a cookie; the `OPTIONS` preflight is rejected), one-time 30 s token, CSP |
| Guessing the vault password through the window | 5 attempts per minute |
| A hostile Vaultwarden server asks for weak password hashing | PBKDF2 from 100,000 iterations, Argon2id from 2 passes and 16 MiB (otherwise refusal; the exception is `allow_weak_kdf` in the administrator policy); the server address can be changed only while the vault is locked, not from an agent's window, and with confirmation |
| Theft of `session.bin` | DPAPI (bound to the account) plus entropy; on macOS and Linux the key is in the Keychain, the Secret Service or the kernel keyring, never in a file |
| Tampering with `session.bin` (extending the period, foreign blob) | the period is inside the protected part, MAC, refusal with wiping |
| Values in logs, errors, responses | values are never formatted anywhere; the URL path is logged before substitution; free-form event fields are run through scrubbing; leak checks in tests |

Limits we do not hide:

- **A process of the same user with intent is not stopped, in either mode.** The image check raises the bar for scripts and foreign agents, but does not protect against code that runs as the same user and wants the secret: it can run a copy of `vaultwarden-mcp-broker.exe` (the image path is the same) and hold the same dialog with the daemon, replace the broker file in `%LOCALAPPDATA%\Programs\vaultwarden-mcp-broker` (the user may write there), read the daemon's memory (`PROCESS_VM_READ` for processes of one user), take the DPAPI blob with `CryptUnprotectData` from its own session (DPAPI is bound to the user, not to the program) and read the vault bypassing confirmations, binding and scrubbing, replace `settings.json`, `decisions.json` and the checksum key, and `policy.json` (if the user can write to `ProgramData`). A copy of `vaultwarden-mcp-broker.exe` in another directory gets `forbidden` (check by image path); launching the installed file itself passes the check. The broker protects against agents that make mistakes or go beyond the task, not against a malicious program with user rights.
- **Checksum key and state.** The checksums of the settings and decisions files do not protect against the agent: the key is under DPAPI in the profile of the same user. Accepted. Agent isolation (a sandbox, a ban on reading `%LOCALAPPDATA%\vaultwarden-mcp-broker`) or a key out of the user's reach (a service under a separate account, a key with Windows Hello or a TPM) is not implemented and is left as a possible future step.
- **Revocation on the server.** Locking and `uninstall --purge` wipe the local file and memory, but do not revoke the refresh token on the server: Vaultwarden has no call by which a client can end a single session without the vault password (rotating the security stamp ends all sessions of the account, but requires the password). A copy of `session.bin` together with `session.entropy` (a volume shadow copy, a profile backup) taken before the lock stays usable until the end of the retention period (up to 30 days, 7 by default) and until the server rejects the token. Mitigations: DPAPI binds the copy to the user account and the machine (it cannot be opened on another machine or under another user), the retention period is capped by policy, and the "until restart" mode does not write the key to disk; on the server the session is ended by an administrator or by a vault password change. Overwriting with zeros does not guarantee destroying the data on NTFS and SSDs. It is advisable to exclude the data directory from backups and volume shadow copies.
- **Entropy sits next to the blob** and adds little against someone who reads the user's files: the goal is to separate the blob from copies taken without the entropy file.
- **The machine administrator** and the OS kernel are outside the model.
- **Window and broker on different machines** are not supported: HTTP only on loopback.
- **Server spoofing:** the daemon connects to the server the user specified; `http` is allowed only for loopback; certificates are verified by the OS (`rustls-platform-verifier`).
- **Host binding releases the value without a question** for any request to a host from the item's URI; the right to use a token includes destructive methods (DELETE, PUT).
- **A malicious Vaultwarden server** can swap encrypted fields between items (a property of the Bitwarden protocol).
- **A TOTP secret** stored in the same vault as the password, together with issuing the current code, reduces the second factor to the first.
- **The strict mode needs a screen.** It is opt-in. On a machine without one, or in a daemon that sits in another session than the user's, it refuses the key export, the weakening settings and the answers to requests; such machines run in the default mode ([headless.md](headless.md), [user-verification.md](user-verification.md)). In the strict mode a process of the same user that can drive the screen can answer a dialog with a code, but not Windows Hello, the password prompt or polkit.
- **In the default mode the broker's own interfaces are open to the user's processes.** An agent with a shell can turn the unattended mode on, set `bind_host` off, send the key with `send` or replace the program from a file. The same process can do worse without the broker, so nothing is pretended: these actions are journalled with the caller, and the choice of what an agent may do belongs to its instructions and to the approvals.
- **Agent name.** The agent name comes from `--client`, `clientInfo.name` or the parent image name, and the parent chain is built from a process snapshot; the key of an "Always allow" decision depends on this name. Binding decisions to the client's image path is not done (postponed); the name in the card is a hint.
- **Wrapped MCPs.** `wrap-backups.json` stores the `env` of wrapped servers in plain text (the file is owner-only), while in the agent configuration the `env` stays as it was: the secrets of the wrapped server are visible to the agent. Moving them into placeholders and a warning in the window are postponed.
- **Browser MCPs.** The scope `mcp:<name>` is not bound to the page address: after "Allow once" an agent that drives a browser can type the password into a form on a foreign page. "Always allow" is disabled for this scope; comparing the page address with the item's URI is postponed.
- **Memory leaks** are limited: values, the key, tokens and the password are wiped; the internal buffers of hyper and reqwest, the environment `OsString` when starting processes, swap and memory dumps are not wiped (the project has no `mlock`; servers must not use swap, on workstations the OS decides).
- **Pid race:** the client image is determined at the moment of connection; a process that has managed to exit will not pass the check.
- **Time:** the retention period and the sign-in token lifetime are measured by the machine clock; setting the clock back extends the period up to the `expires_at` mark, but not beyond the policy ceiling counted from the password entry.

## Changes in `engine` and `vwclient`

- `engine`: `Resolver::resolve_in(&Ref, &CallContext)` (calls `resolve` by default); the engine calls it with the agent, action, host, MCP name, call number and action description (`CallDetails`). `ErrorKind::{Denied, HostDenied, ApprovalTimeout}`: a refusal from the source becomes the same agent message and the same audit entry (`status: denied`, `decision: deny`) as a refusal by the engine itself. The messages for `Locked` and `Unavailable` are refined (broker window, broker start). Host binding: `uri_binding_matches` (scheme, host, port), `uri_names_endpoint`, `ip_blocked` (`netguard`). Tests: `crates/engine/tests/context.rs`, `hardening.rs`.
- `vwclient`: the test kit (`src/testkit.rs`: a fake Vaultwarden, client keys) is exposed behind the `testkit` feature and is used by the daemon tests; the crate's own tests work as before.

## Verification

Run:

```text
set VW_MCP_BROKER_TMP=<directory for temporary files>      # export on Linux and macOS
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --no-fail-fast
cargo test --release -p daemon --test ipc resolve_latency -- --nocapture   # resolve latency over IPC
```

The daemon tests run against a fake Vaultwarden (`vwclient::testkit`) in temporary directories, the clock is replaced (`ManualClock`), and the browser is replaced by a recording `Opener`. The integration tests in `crates/broker/tests/daemon.rs` start the real `vaultwarden-mcp-broker mcp`, `daemon` (started by a client, killed and brought up again), `status`, `lock`, `open`.

Not verified by hand: the real macOS Keychain and a real Secret Service of a desktop session (the CI runners have neither: the tests use the kernel keyring and a key kept in memory or in a file, and the tests of the real stores are `#[ignore]`), opening the window in a real desktop session on Linux and macOS (`xdg-open`, `open`), the login-time start through `systemd --user`, XDG autostart and launchd; a real Vaultwarden with 2FA (the fake server reproduces the `vwclient` protocol, but not Vaultwarden's behavior); Qwen Code as a client. There has been no independent security audit.

## Terminal and machines without a screen

Details are in [cli.md](cli.md); the machines without a screen in [headless.md](headless.md); the trusted same-user model in [trusted-user.md](trusted-user.md). For the daemon:

- The `cli_api` module: the IPC methods `cli_*` (list of and answers to approvals, audit trail, decisions, settings, unlock, session export and import, status). The table is in [daemon-api.md](daemon-api.md), "IPC of the terminal". Methods that change state or accept a password pass `human()`: in the default mode it refuses nobody and only identifies the caller (the agent among the client's ancestors, computed by the daemon itself with `window_open_allowed`, or `terminal`) and applies a limit of 60 commands per minute. In the strict mode `human()` also demands a terminal flag from the client and no agent among the ancestors (`human()` is strict-mode only; both are hints), and `cli_export`, `cli_settings_set` (a weakening) and `cli_approve` (an answer "allow") also pass the verification of the person ([user-verification.md](user-verification.md)). Every call and every refusal is written to the audit trail as `tool: cli`. A client cannot write the name `cli` to the audit trail.
- One state: the terminal and the window use the same `Vault`, `Approvals`, `Decisions`, `Settings`, `AuditLog`.
- Headless mode (`Window::is_headless`, the source is the `headless` setting and `sys::graphical_session`): the browser and notifications are not started, `open_window` answers `headless`, `resolve` with a locked vault answers `locked_headless`. An approval request without an observer (`Window::terminal_open`: `watch` polled the queue within the last 20 s, or the window is open) answers the agent `approval_headless` after `HEADLESS_GRACE` (20 s); with an observer it waits the full timeout.
- Session transfer (`Vault::export_transfer`, `import_transfer`): JSON `{v, kind, server, email, session_b64, unlocked_at, expires_at}` up to 64 KiB. The end of the period on the receiving machine is the earliest of the sender's end, the receiver's `days` and the receiver's policy ceiling counted from the password entry; the server and email must match the saved ones. Encryption with a code is on the client side (`crates/cli/src/transfer.rs`); the daemon sees only the blob.
- The daemon's environment keeps `DISPLAY` and `WAYLAND_DISPLAY` (Linux). In a debug build `VW_MCP_BROKER_SESSION=screen|headless` and `DaemonConfig.screen` replace the screen detection so that tests do not depend on the session.
