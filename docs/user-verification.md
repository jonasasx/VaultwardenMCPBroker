# User verification

A factor that a process of the agent cannot supply. It guards what hands out the key of the vault and what takes protection away.

## Why

The checks that tell a person from an agent are **hints**, not proof:

- a terminal flag (`tty.stdin`, `tty.stdout`) that the client reports about itself;
- the names of the parent processes, compared with a list of known agents (`agent::detect_agent`).

An agent with a shell starts the broker detached from its own process tree (`nohup`, `setsid`, a scheduler, a launchd job) and under `script` (a pty), and both pass. It also reads what the daemon itself hands out: the confirmation phrase of the terminal (it was in the answer that refused the call), the one-time code of the window (`POST /api/settings/confirm` returned it in the response), the window address (`open_window` answered with it). Issue [#21](https://github.com/jonasasx/VaultwardenMCPBroker/issues/21) describes the path: `cli_export` (the key of the user and the refresh token, that is the whole vault with the organisation collections), `cli_settings_set approval_mode=allow_all`, and a window session for the same settings.

What an agent cannot do, and a person can, is answer a question that **the operating system shows on the screen of the user**. The daemon runs in the session of the user (docs/sessions.md), so it can ask. The answer comes from the system to the daemon; nothing about it passes through a client.

## What is asked

| Operation | Ways in | Purpose |
|---|---|---|
| The saved sign-in leaves for another computer (`send`: IPC `cli_export`) | terminal | `export` |
| A setting that weakens the protection (the list below) | window `PUT /api/settings`, terminal `settings set` (IPC `cli_settings_set`), installer `setup --approval-mode`, `setup --update-policy` | `settings` |
| An answer "allow" to a request of an agent (Allow once, Always allow) | window `POST /api/approvals/{id}`, terminal `approve`, `watch` | `approve` |

Settings that weaken the protection (`settings::weakenings`, one list for every way in):

- `ask_on_first_use`: `true` to `false`;
- `bind_host`: `true` to `false`;
- `approval_mode`: to `allow_all`, or the end of a running `allow_all` moves away or disappears;
- `update_policy`: to `auto` (code arrives without a question), or to `off` (security fixes and a required update stop arriving, even as a notice);
- `idle_lock_minutes`: a longer time, or none (`0`) (the vault stays unlocked longer);
- `retention_days`: up, and above the default of 7 days (`0`, until the daemon stops, is the shortest);
- `server`: a saved address changes (the vault password goes there from now on);
- `headless`: to `true` (the machine is declared to have no screen, which turns the verification itself off for the answers to requests).

Strengthening a setting, and the other settings, ask nothing. Turning a protection on again is never a question.

The answers to requests are asked in a lighter way: "Allow once" in a window session that passed the verification stays verified for 5 minutes (`SESSION_VERIFIED_FOR`); "Always allow" outlives the session and asks every time; a terminal answer asks every time. "Deny" asks nothing. The question names the agent, the item and the action, and for settings the values (`bind_host=false`), in words that no language setting changes.

Where the machine cannot ask at all (no screen, or the daemon is in another session), the answers to requests are **refused as well**. If they fell back to the hints, an agent could make the machine unable to ask (start the daemon in another session or without a screen) and then answer its own requests. A server answers its requests only with the administrator's `policy.json` (below).

A challenge belongs to whoever started it: the pid of the terminal process for IPC, the window session for HTTP. Another caller is told that a question is open (`verification_busy`) and can neither answer it nor burn its tries. Across processes (the daemon, the installer) one prompt at a time is held by a lock file (`verify.lock` in the data folder). A lock that another holder lets go within half a second is waited for (a child process keeps its copy of a descriptor until it has run `exec`); a lock held for the time of a dialog gives `verification_busy`. The audit entry `tool: verify` names the rule that said busy (`busy`: `prompt`, `lock`, `limit`, `owner`, `dialog`).

## The three modes

`Verifier` (`crates/daemon/src/verify.rs`) chooses by what the platform offers.

- **System** (`Mode::System`). The system authenticates the person and the daemon waits for the verdict (at most 75 s, under the 90 s limit of a window request).
  - Windows: Windows Hello (`UserConsentVerifier.RequestVerificationForWindowAsync`): PIN, fingerprint or face, asked by the system itself.
  - macOS: the authorization prompt of the system (password, Touch ID where offered): `/usr/bin/osascript` runs `true` with administrator privileges, and the exit status is the verdict.
  - Linux: polkit: `pkexec /usr/bin/true` in the graphical session (the administrator password).
- **Challenge** (`Mode::Challenge`). Where the system has nothing to authenticate with (Windows without Hello, Linux without polkit but with `zenity` or `kdialog`), the daemon shows a dialog with a random six-digit code on the screen of the user. The code is only there: it is never in an IPC answer, an HTTP response, a header, the audit trail or a log. The person types it back where he asked: the terminal asks `Type the code`, the window opens a field. Three wrong tries, 120 s, one use, bound to the purpose.
- **Unavailable.** Fail closed: `verification_unavailable` (HTTP 503), with a text that says which of these it is:
  - no screen, or the daemon is not in an interactive session (the service session 0, a login over SSH);
  - the session of the daemon is disconnected, or locked;
  - the session is fine, but the system has nothing to ask with (no prompt program, an unclear answer of the system).

### Which session can ask

The daemon asks on the screen of its own session, so the session must be one that a person sees now. On Windows `sys::session_info` reads it and `session::classify` decides (a pure function with a table test):

| Session | Can ask |
|---|---|
| the console session, unlocked | yes |
| a **remote** session (Remote Desktop, Azure Virtual Desktop, Citrix, a cloud PC), connected and unlocked, whoever sits at the console or nobody | yes |
| a session whose client has disconnected (`WTSDisconnected`) | no: `Disconnected` |
| a locked session (the input desktop `OpenInputDesktop` cannot be opened: the lock screen or a credential prompt is up) | no: `Locked` |
| the service session 0, another window station than `WinSta0`, an unreadable session | no: `NoInteractiveSession` |

The criteria are: the session id of the process is not 0 (`ProcessIdToSessionId`), the connection state is `WTSActive` (`WTSQuerySessionInformation`), the process is attached to `WinSta0`, and the input desktop opens. Whether the session is the physical console is not a criterion: a person who works over Remote Desktop has no console user at all (versions up to 0.2.2 compared the session with `WTSGetActiveConsoleSessionId` and so refused every operation there). Whether the session is remote is only reported.

In a remote session Windows Hello is tried as everywhere else. When it is ready the system asks (PIN; a fingerprint or a face reader is not available through Remote Desktop unless redirected). When the system says there is no Hello device or it is not set up (on Windows 11 over Remote Desktop without a device it answers `DeviceNotPresent`) the dialog with the code appears on the remote desktop, which works over Remote Desktop. An unclear answer of the system stays closed in a remote session too (`noPrompt`: Windows Hello could not be queried, try again).

macOS and Linux need no such check: the daemon of the user lives in the session of the user (a Screen Sharing or VNC session on macOS is the same graphical session as the console one). On Linux a graphical session is the presence of `DISPLAY` or `WAYLAND_DISPLAY` in the environment of the daemon, which an xrdp or a VNC session sets as a local one does; over plain SSH there is none and the prompt is unavailable.

Every program that a backend starts has an absolute path from a fixed list (`/usr/bin/osascript`, `/usr/bin/pkexec`, `/usr/bin/zenity`, `/usr/bin/kdialog`, `/usr/bin/xdg-open` and the like); nothing is looked up through `PATH`.

## What an agent cannot do now

| Path of issue #21 | Now |
|---|---|
| detached process + `script` passes `human()`, calls `cli_export` | refused: the system asks the person on the screen, and no flag or process name answers for him |
| `cli_settings_set approval_mode=allow_all` with the phrase from the refusal | the phrase is gone; the call needs `confirm_risk` and the system's yes |
| `open_window` gives a window session, `POST /api/settings/confirm` gives the code | the endpoint is gone; the change needs the system's yes, and a code that a dialog shows is not in any response |
| a window session approves the agent's own requests | `POST /api/approvals/{id}` needs the person on the screen (once per 5 minutes per session; "Always allow" every time); a machine that cannot ask refuses |
| the installer flag `setup --approval-mode allow_all` | the installer asks the system itself |
| `update --from <file> --sha256 <hash>` with a hash the caller chose | replaces the program: needs the system's yes (`program`); the update the daemon starts itself passes the signed manifest and signature to the helper instead of a hash |
| the daemon started in another session or without a screen, so that it cannot ask and falls back | no fallback: sending the key, weakening settings and answering requests are all refused |

Tests drive the rest with a fake behind the trait `UserVerifier` (`verify::Scripted`): the real dialogs do not run in CI. What the tests prove: no sensitive operation succeeds without a `Granted` answer; a self-reported tty and a detached caller are refused unless the system says yes; the code of a dialog is not in any answer; an unavailable verifier refuses; a wrong, old or foreign code is void (`crates/daemon/tests/verify.rs`, `crates/daemon/src/verify.rs`).

## Limits, stated plainly

- **The challenge mode is weak against a same-user process that can see the screen.** A challenge dialog can be read (a screenshot, UI Automation, `AXUIElement`) and typed into by a process that has the permission to do so; on macOS the Accessibility and Screen Recording permissions stand in the way, on Windows and X11 nothing does. Windows Hello, the macOS password prompt and polkit ask for something the agent does not hold (a PIN, a fingerprint, a password), so they are the strong modes; the challenge dialog is the weaker one and stops what cannot see the screen: an agent that speaks only IPC, HTTP and the shell.
- **The system prompts say little.** macOS and polkit show a generic authorization text, not the sentence the broker would like to show. The window and the terminal name the action first (the risk dialog, the terminal question).
- **The prompt can be provoked.** An agent can trigger a prompt, and a person who clicks yes at a prompt that he did not expect gives it the answer. The prompts are limited (8 refused or unanswered per 5 minutes, one open at a time), journalled (`tool: verify`) and show a notification text only through the system.
- **Same-user file access is still there.** A process that reads `session.bin` with its entropy (DPAPI of the same user), replaces the installed program or edits `settings.json` with the checksum key bypasses the broker without any prompt. The verification closes the paths *through* the broker, it does not move the key out of the user's reach.
- **The daemon must be in a session that a person sees.** A daemon started by an agent in the service session 0, or in a session that is disconnected or locked, cannot ask: it fails closed for the key, the settings and the answers to requests. The person restarts the broker from his own session, the console one or a remote one. The session is not tied to the physical console: an agent that starts a daemon in another *active* session of the same account (a remote session that nobody looks at) gets a daemon that asks there; with Windows Hello nothing in that session can answer without the PIN or the biometrics, with the dialog with a code only a process that can see that desktop can, which is the weakness of the challenge mode stated above. There is still one daemon per user (the lock file of the data folder, [sessions.md](sessions.md)), so this needs a moment when no daemon runs. A process of the SYSTEM account can open the secure desktop of a locked session; the daemon is a process of the user and never runs as SYSTEM, so the locked-session check is about the user's own processes.
- **The mode is not hidden.** Which mode answered is written to the audit trail with each entry (`tool: verify`), so a downgrade from the system prompt to the dialog is visible afterwards. Windows Hello availability is read with three answers (ready, not set up, unclear); an unclear answer fails closed instead of falling back to the dialog.
- **Without a screen** (a server over SSH): there is no factor outside the reach of an agent that runs as the same account. See below.

## A machine without a screen

Sending the key, weakening settings and answering requests are refused with `verification_unavailable`. The documented option is the administrator's `policy.json` (`%PROGRAMDATA%\vaultwarden-mcp-broker\policy.json`, `/etc/vaultwarden-mcp-broker/policy.json` on Linux and macOS) with:

```json
{"user_verification": "off"}
```

The broker reads it at start and believes the word `off` **only in a file that an administrator owns** (root on Linux and macOS, with neither the file nor its folder writable by others; Administrators, SYSTEM or a service account on Windows): a file that the user account made, which an agent could write and then restart the daemon, is ignored and the journal says so (`tool: policy`). On Windows create the folder and the file from an elevated prompt (`%PROGRAMDATA%\vaultwarden-mcp-broker` does not exist by default, and a user-created one is owned by the user). With it, the sensitive operations fall back to the hints (a terminal flag, the parent chain, the risk question), which is what versions up to 0.2.1 did on every machine. Only the word `off` is read from the file as a request to turn the check off; the other fields keep being read from any file as before. A person who is the administrator of his own server writes it once with `sudo`; an agent that runs as the same account cannot (it needs root). If the agent runs as root, nothing protects the machine, with the broker or without it.

`setup --approval-mode allow_all` and `setup --update-policy auto` on a machine without a screen need the same file; without it the installer refuses and says so. A flag typed at the install terminal (`--accept-risk`) was considered and left out: an agent that runs the installer types the same flag, so it would add no factor.

## Where it lives

| Part | File |
|---|---|
| service, modes, limits, backends macOS and Linux, `Scripted` | `crates/daemon/src/verify.rs` |
| Windows Hello and the message box | `crates/daemon/src/hello.rs` (the only `unsafe` of this feature) |
| the gates | `cli_api.rs` (`cli_export`, `cli_settings_set`, `cli_approve`), `http.rs` (`PUT /api/settings`, `POST /api/approvals/{id}`), `crates/cli/src/commands.rs` (`install_approval_mode`, `install_update_policy`) |
| the list of weakenings | `settings::weakenings` |
| the terminal side (the code typed back) | `crates/cli/src/lib.rs` (`call_verified`) |
| the window side | `ui/src/components/VerifyDialog.tsx`, `ui/src/components/RiskDialog.tsx` |

The wire contract is in [daemon-api.md](daemon-api.md) (`error.verify`, the codes `verification_*`) and [cli.md](cli.md); the unattended mode in [unattended-mode.md](unattended-mode.md); the updates in [releasing.md](releasing.md).
