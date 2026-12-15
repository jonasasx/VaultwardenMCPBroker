# The broker in a terminal: machines without a screen

Everything a person does in the management window is also available as `vaultwarden-mcp-broker` commands: unlocking, answering agent requests, the audit trail, "Always allow" decisions, settings. This mode is for a remote machine with no browser or desktop that the person reaches over SSH. It also covers handing the vault key from a laptop to such a machine without sending the vault password.

Code: `crates/cli` (commands, terminal, transfer), `crates/broker/src/cli_cmd.rs` (arguments), `crates/daemon/src/cli_api.rs` (the `cli_*` IPC methods). Texts and terms are the same as in the window ([ui-glossary.md](ui-glossary.md)). The IPC contract is in [daemon-api.md](daemon-api.md), section "Terminal IPC". The code and tests were checked on Windows 11; the Linux port is a later stage, and the terminal, paths and channels are already behind abstractions (`Term`, `Paths`, `Endpoint`).

The prompts and messages the commands print come in the ten languages of the product ([i18n.md](i18n.md)); the dictionary is `crates/i18n/locales/<id>/cli.json`, and the texts quoted below are the English ones. The language is chosen like this: `--lang <id>` on the command line (any command), then the setting `language` (`settings set language <id>`; the default `auto` follows the system), then the environment variable `VW_MCP_BROKER_LANG`, then the language of the operating system, then English. `--json` output, exit codes, the names of commands, flags and settings, and the values of enumerations (`once|always|deny`, `ok|denied|error`) never depend on the language.

### Choice keys

The keys of the answers in `watch` belong to the dictionary (`cli.approve.keyOnce`, `keyAlways`, `keyDeny`, `keySkip`), so every language has its own letters, and the line of the answers shows them next to the names: English `[o] Allow once  [a] Always allow  [d] Deny  [s] Skip`; Russian uses the Cyrillic letters of its own dictionary. Whatever the language, the English letters `o`, `a`, `d`, `s` and the words `once`, `always`, `deny`, `skip` are also accepted, so a person who switches the keyboard layout still answers. The case of a letter does not matter; a bare Enter is not an answer. Yes/no questions (`[y/N]`) take `y` and `yes` and the words of the entry `cli.confirm.yesWords` (`y`, `yes` in English); a bare Enter is the default shown in capitals.

## Commands

| Command | Action | A human at the terminal is required |
|---|---|---|
| `unlock [--server URL] [--email E] [--days N] [--password-stdin]` | unlock the vault: address, email, vault password (input hidden), the second-factor method and code if needed (up to 3 attempts), the password retention period chosen from a list with a recommendation. Result: "Unlocked until …" | yes |
| `watch` | live queue of agent requests: card, bell (BEL), timer, and the prompt `Reply: [o] Allow once  [a] Always allow  [d] Deny  [s] Skip > ` (once / always / deny / skip; see "Choice keys") | yes |
| `approvals` | list of pending requests (cards without the prompt) | no |
| `approve <number> once\|always\|deny` | answer a request | yes |
| `log [--since 1h] [--follow] [--agent X] [--result ok\|denied\|error] [--limit N]` | audit trail; `--follow` prints new events | no |
| `decisions [list]`, `decisions revoke <number>`, `decisions revoke-all` | "Always allow" decisions | revoking: yes |
| `settings [get [key]]`, `settings set <key> <value> [--for 1h\|24h\|7d]` | settings (including `language`); weakening a protection, and turning the unattended mode on, ask the operating system for the verification of the person ([user-verification.md](user-verification.md)) | `set`: yes |
| `lock` | Lock now | no (same as in the window) |
| `status` | key lifetime, number of pending requests, open windows and terminals, warnings (`tamper_notice`, weakened protection, unattended mode and its end), screenless mode | no |
| `send <ssh-target> [--days N] [--remote-bin path] [-- ssh arguments]` | send the key to a remote machine | yes |
| `receive [--days N]` | receive the key (`send` starts it over ssh; you do not run it by hand) | yes |

Exit codes: 0 success, 1 refusal or error, 2 invalid arguments, 3 a human-only command was run by something other than a human (no terminal, or an agent among the ancestors).

The vault password and confirmation codes are accepted neither as an argument nor from an environment variable. `unlock` asks for them with hidden input. The exception is `--password-stdin`, allowed only when standard input is not a terminal (a script run by a human); with a terminal the flag is rejected. With `--password-stdin` the second-factor code cannot be asked for: the command says a code is needed and asks you to run it in a terminal. After the call, the client overwrites the password strings in memory.

## Protection against an agent (window session binding applied to the terminal)

Commands that change state or accept a password (`unlock`, `watch`, `approve`, `settings set`, `decisions revoke*`, `send`, `receive`) work only when three conditions hold:

1. the process's standard input and output are a terminal (the client checks this and tells the daemon);
2. there is no recognized agent among the process's ancestors (the client checks this up front);
3. the daemon itself checks the client's ancestor chain over IPC, with the same code as for `open_window`. This is the check that decides: the client cannot use it or bypass it.

From an agent's process the answer is: "This action is for a person. Open a terminal yourself (on this machine over SSH, or at the keyboard) and run the command there. It does not work from an agent's process or without a terminal". Every such call, refused or successful, is written to the audit trail as a `cli` event with the command (`note`), the result, the initiator (`terminal` or the agent's name) and the pid. Queue polling by `watch` does not flood the audit trail (the login and refusals are recorded). Reading (`status`, `log`, `approvals`, `decisions`, `settings get`) has no conditions: it returns what the window shows after login, and secret values are never among that.

Debug build (`dev-env`): `VW_MCP_BROKER_SKIP_AGENT_CHECK` and `VW_MCP_BROKER_ASSUME_TTY` for tests, `VW_MCP_BROKER_SSH` replaces the `ssh` program, `VW_MCP_BROKER_SESSION=screen|headless` sets whether there is a screen. A release build does not read them.

Limit: 60 human commands per minute; password entry has the same limit of 5 per minute as in the window.

## A machine without a screen

The `headless` setting in `settings.json`: `auto` (default), `true`, `false`.

- `auto`: there is no screen in Windows session 0 (services, the OpenSSH server session, Task Scheduler jobs outside a logon); on Linux (L2) there is no `DISPLAY` and no `WAYLAND_DISPLAY`.
- `true`: no screen, whatever the session says. `false`: there is a screen.

**Sending the key and weakening settings are refused without a screen** (`verification_unavailable`): there is nothing on the machine that an agent running as the same user cannot reach. An administrator who accepts that writes `{"user_verification": "off"}` into `policy.json` (`%PROGRAMDATA%\vaultwarden-mcp-broker\policy.json`, `/etc/vaultwarden-mcp-broker/policy.json`; not writable by the user account); the sensitive commands then rely on the terminal flag, the parent chain and the question, as versions up to 0.2.1 did. `setup --approval-mode allow_all` and `setup --update-policy auto` follow the same rule. The answers to requests (`approve`, `watch`) keep working without a screen on the hints. Details: [user-verification.md](user-verification.md), "A machine without a screen".

Without a screen the daemon does not open a browser or show a notification, `vaultwarden-mcp-broker open` answers that there is no window, and `setup` does not open the window. When the vault is locked, the agent gets a refusal that says there is no screen for the window and asks the user to run `vaultwarden-mcp-broker watch` (requests) or `vaultwarden-mcp-broker unlock` (vault password) on this machine (the text is `daemon.proto.lockedHeadless`, in the language of the daemon). A request waits for an answer for up to 5 minutes as usual; but if nobody has polled the queue for 20 seconds (`watch` is not running and there is no window), the agent gets a refusal with the same hint. The mode is visible in `status`, in `GET /api/status` (`mode.headless`, `mode.setting`) and in `GET /api/settings`.

## Scenarios

### Set up a remote server over SSH

1. Install the broker on the server and connect the agent: `vaultwarden-mcp-broker setup`. No window opens; the command prints the next step ("run `vaultwarden-mcp-broker unlock`"). `--no-open` still exists here.
2. On the server (over SSH, in a terminal): `vaultwarden-mcp-broker unlock`. The command asks for the vault address (it suggests the one from the settings or from `policy.json`), the email, the vault password (input hidden), the second factor if enabled, and the password retention period. Result: "Unlocked until 20 December 2026, 18:10 (UTC)".
3. Restart the agent so that it sees the broker.

Or without typing the password on the server: see "Send the key from a laptop".

### Daily use

- Requests: keep `vaultwarden-mcp-broker watch` running in a separate tmux window. When a request arrives you get a bell, a card (agent, item, fields, address, method and path, or command/file) and a timer. Answers: `o` allow once, `a` always (only for requests to a site whose address matched), `d` deny, `s` skip (the card stays, the rest of the queue is not blocked; the window, another terminal or the timeout will answer it); the letters follow the language, see "Choice keys". Warnings ("The request host does not match the item's host", "The agent gave its own name: the broker could not verify who it is from the running processes") are shown in bold and color, and "always" is not offered with them. `watch` does not break on a narrow terminal (lines wrap to the width), survives an SSH drop (when the terminal is lost it exits and answers nothing on the person's behalf; requests wait for their timeout) and a daemon restart (it reconnects by itself).
- Without `watch`: `vaultwarden-mcp-broker approvals`, then `vaultwarden-mcp-broker approve <number> once`.
- Audit trail: `vaultwarden-mcp-broker log --since 1h --result denied`, `vaultwarden-mcp-broker log --follow --agent claude-code`.
- "Always allow" decisions: `vaultwarden-mcp-broker decisions`, `decisions revoke <number>`, `decisions revoke-all`.
- Lock: `vaultwarden-mcp-broker lock`.

Settings: `settings` shows all of them, `settings get retention_days`, `settings set retention_days 3`. Keys: `server`, `email`, `retention_days`, `ask_on_first_use`, `bind_host`, `idle_lock_minutes`, `approval_mode`, `headless`, `language` (`auto`, the default, follows the system, or a language id: `en`, `ru`, `zh-CN`, `es`, `pt-BR`, `de`, `fr`, `ja`, `ko`, `th`; the window shows the same setting, and it also changes the language of the daemon's texts that agents receive), `update_policy` (`notify`: only tell, the default; `auto`: install new releases by itself; `off`: do not look; a forced update, see [releasing.md](releasing.md), is shown under `notify` and never installed without you; `auto` is the explicit choice). A change that weakens a protection does not pass silently: `ask_on_first_use false`, `bind_host false`, `approval_mode allow_all` (or a later end), `update_policy auto` or `off`, `idle_lock_minutes` longer (or `0`), `retention_days` above 7 and up, a changed `server`, `headless true`. The daemon returns what it costs, the command prints it and asks "Make this change anyway?", and then **the operating system asks you on the screen of this computer** (Windows Hello, the password prompt, polkit; the command says so while it waits). Where the system has only a dialog with a code, the dialog shows a six-digit code and the command asks "Type the code from it:"; the code is never printed by the command or sent by the daemon to the terminal. There is no phrase to type any more: a phrase that the daemon handed out was readable by any process that called it. `approval_mode`: `ask` (the default) or `allow_all`, the unattended mode ([unattended-mode.md](unattended-mode.md)). `settings set approval_mode allow_all --for 24h` (`1h`, `24h`, `7d`; without `--for` it has no end) prints the risk and asks the same question; an agent among the parents or a pipe instead of a terminal gets exit code 3. `settings set approval_mode ask` turns it off and asks nothing; moving the end of a running mode further away is a new question. `status` shows the mode and its end. Changing `server` and `email` is possible only while the vault is locked and with a "yes" confirmation: the vault password will be sent to the new address. The password retention ceiling from `policy.json` always applies.

### Send the key from a laptop

The vault is unlocked on the laptop. The broker is also installed on the server (the `vaultwarden-mcp-broker` command is on the `PATH` over SSH; otherwise use `--remote-bin`).

```text
vaultwarden-mcp-broker send me@server --days 3
```

1. `send` runs `ssh -T me@server vaultwarden-mcp-broker receive --days 3` (on Linux and macOS the program is installed in `~/.local/bin`, which a non-interactive ssh session often does not have on its `PATH`: pass `--remote-bin` with the full path, for example `/home/me/.local/bin/vaultwarden-mcp-broker`) (your own ssh arguments go after `--`, for example `-- -p 2222`).
2. The server prints "Confirmation code: 1234 5678". This text arrives over ssh in your terminal on the laptop.
3. `send` asks for the code: type it in.
4. The laptop asks its daemon for a session export and sends it encrypted. The server decrypts it, checks the format and version, restores the unlocked state and answers: "Vault unlocked until …". The vault password is neither typed nor transferred.

What is transferred: the server and email, the user key and the refresh token (the same data the daemon keeps in `session.bin`), the time the password was entered, and the end of the retention period. The daemon does not store the master (vault) password, so it cannot transfer it.

Retention period on the server: the earliest of three: the end given by the laptop (no later than its own end and the policy ceiling counted from the password entry), `--days` on the server (counted from now), and the server's policy ceiling counted from the password entry on the laptop. A key that exists only in the laptop's memory (retention "until restart") arrives with no end and stays in the server's memory unless `--days` is given. If the server already has a different vault server or a different email saved, the transfer is rejected (on the next unlock the vault password would otherwise go to a foreign address).

#### Transfer encryption scheme

The ssh channel is already encrypted. The code protects against something else: a process of the same user on the server can read the standard input of `receive` (the pipe) and would obtain the vault key. So the transfer is additionally encrypted with a key derived from a one-time code that this process does not see (the code goes to the laptop's terminal through ssh's standard error).

- Code: 8 decimal digits (about 26.6 bits), generated by `receive` without bias from the system random generator and shown on standard error.
- Key: Argon2id (m = 64 MiB, t = 3, p = 1) from the code digits and a random 16-byte salt, 32-byte output. `receive` sends the parameters in `hello`; `send` accepts them only within bounds (memory 19-256 MiB, passes 2-10, lanes 1-4), so a hostile server cannot make guessing cheaper or make the client burn memory. One guess costs about 0.1-0.3 s and 64 MiB.
- Cipher: AES-256-GCM with a random one-time nonce. AAD = protocol version, Argon2 parameters and salt: tampering with any of them breaks decryption.
- Attempt limiting: the code lives for one run of `receive` and accepts one blob. A wrong code or a modified blob ends the run with a refusal; a new transfer creates a new code. Someone who steals the blob from the channel gets no online attempts at all; what remains is an offline search over 10^8 codes, about 10^7 CPU-seconds with Argon2id (months), and the blob is worth no more than the key's lifetime and is useless without the refresh token on the server. For a code this is noticeable but not absolute protection (see residual risks).
- Protocol: lines `SBX1 {json}` over the ssh channel; everything else in the channel (banners) is skipped (at most 50 lines). Step timeout 120 s. Data goes only through the standard input and output of the ssh process: not in arguments, files or variables.
- The format version is `v1` and the kind is `vaultwarden-mcp-broker-session`; a different version or kind, an oversized blob (over 64 KiB), a password-entry time in the future (more than 5 minutes ahead) or an already expired retention period are rejected.

### What the agent sees

- Vault locked, no screen: a refusal without values and a hint to run `vaultwarden-mcp-broker watch` or `vaultwarden-mcp-broker unlock`.
- A request with no terminal watching: a refusal with a hint to run `watch`; the request is in the audit trail.
- The agent itself runs `unlock`, `approve`, `send` or `receive`: "This action is for a person…", and a `cli` entry with the agent's name in the audit trail.
- The agent never receives values from the vault in any mode.

## Limitations and residual risks

- The "standard input and output are a terminal" flag comes from the client; the daemon cannot verify it. An agent that speaks IPC itself is stopped by the check of the process image and the ancestor chain, not by the flag; the window has the same limit (window session binding, [daemon.md](daemon.md)). An agent the daemon does not recognize (an unknown name, a process outside the chain) bypasses this protection. Hardening on Linux (L2): matching the session's controlling terminal (`/proc/<pid>/stat`, `tty_nr`).
- The transfer code has 8 digits. Only someone who also sees ssh's standard error can decrypt the blob. An attacker who reads both the channel and the laptop's terminal already owns the laptop. Offline guessing of the code with Argon2id at 64 MiB is expensive but not impossible for a powerful attacker holding an intercepted blob.
- The key in the blob is as strong as `session.bin`: an intercepted and decrypted blob gives access to the vault until the retention period ends or the refresh token is revoked (change the master password or revoke the device on the server).
- Clocks: the retention period is computed with the clocks of both machines; a difference of more than 5 minutes rejects the transfer.
- `watch` holds a connection to the daemon; losing SSH without tmux ends the command, and requests wait for the timeout or an answer from another terminal.
- The terminal flag and the process chain are hints, and a detached process (`nohup`, `setsid`, a pty from `script`) passes them. What stops it from sending the key or weakening a setting is the verification of the person on the screen of the computer ([user-verification.md](user-verification.md)); on a machine without a screen there is none: see "A machine without a screen".
- There are no ConPTY tests on a real console: the commands were tested against a fake terminal (`cli::fake`), and the real `StdTerm` is built on `rpassword` and the standard streams. On Linux and macOS the terminal functions are the standard ones: `isatty`, `rpassword` for the hidden password, `TIOCGWINSZ` for the width, the bell character. A live check over SSH to a Windows server and to a Linux server is still to do (L2).
- There has been no independent security audit of the transfer scheme or of the rest of the broker.

## Testing

`cargo test --workspace` (command tests in `crates/cli/tests`, IPC in `crates/daemon/tests/cli.rs`, the binary in `crates/broker/tests/cli.rs`). The tests use a fake Vaultwarden (`vwclient::testkit`), two daemons with separate data directories for `send`/`receive`, and a fake terminal; they need no screen and do not depend on the Windows session.
