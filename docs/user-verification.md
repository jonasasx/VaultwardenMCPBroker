# Strict mode: user verification

An opt-in mode in which the operating system asks the person on the screen before the saved sign-in leaves the machine, before a protection is weakened, before an answer lets an agent in and before the program is replaced from a file.

It is off by default. The default is the trusted same-user model ([trusted-user.md](trusted-user.md)): nothing is asked, nobody is refused for who they are, and every such action is written to the audit trail with its caller. The strict mode is for a desktop, a laptop or a managed machine where a person sits at the screen and wants a question before these operations. It is not for servers, containers and services: where nothing can ask, the strict mode refuses (see "Without a screen"), and those machines are described in [headless.md](headless.md).

## Turning it on and off

- `vaultwarden-mcp-broker settings set user_verification ask` (and `off`), or the card in the window's Settings. The setting is `off` (the default) or `ask`.
- Turning `ask` on strengthens the protection and needs nothing. Turning it back to `off` takes the question away and needs a successful verification, like any other weakening.
- An administrator can pin it: `policy.json` (`%PROGRAMDATA%\vaultwarden-mcp-broker\policy.json`, `/etc/vaultwarden-mcp-broker/policy.json` on Linux, `/Library/Application Support/vaultwarden-mcp-broker/policy.json` on macOS) with

  ```json
  {"user_verification": "ask"}
  ```

  A pinned machine is always strict and the setting cannot be turned off. Pinning only strengthens, so a file of any owner may do it: a process that writes `ask` there makes the machine ask more, not less. The former `{"user_verification": "off"}` of 0.2.2 is read and ignored (it is the default now).
- Where it shows: `vaultwarden-mcp-broker status` and `GET /api/status` carry `verification: {mode, strict, setting, pinned}` ([daemon-api.md](daemon-api.md)). `mode` is `off` while the strict mode is not on, and otherwise `system`, `challenge` or `unavailable` (below).

## What the strict mode gives and what it does not

The checks that tell a person from an agent are **hints**, not proof:

- a terminal flag (`tty.stdin`, `tty.stdout`) that the client reports about itself;
- the names of the parent processes, compared with a list of known agents (`agent::detect_agent`).

An agent with a shell starts the broker detached from its own process tree (`nohup`, `setsid`, a scheduler, a launchd job) and under `script` (a pty), and both pass. What such a process cannot do is answer a question that **the operating system shows on the screen of the user**. In the strict mode the daemon, which runs in the session of the user ([sessions.md](sessions.md)), asks it, and the answer comes from the system to the daemon: nothing about it passes through a client. In this mode the hints are kept as an extra layer (a refusal for a caller with no terminal or with an agent among its parents) and the verification is the authority.

What the strict mode does:

- the operations in the table below do not happen without the answer of the person on the screen;
- a caller that is not at a terminal, or has an agent among its parents, is refused first (`human_required`), and a window session that an agent was seen opening is refused (`session_opened_by_agent`);
- a machine that cannot ask refuses these operations instead of falling back to the hints.

What it does not do: **it does not move the key out of the reach of a process of the same operating system user.** Such a process reads the saved key and its protection (the DPAPI blob and its entropy file, the Keychain, the Secret Service, the kernel keyring of the user, `session.bin`), replaces the installed program or edits `settings.json` with the checksum key, and reaches the vault without the broker and without any question. The strict mode closes the paths *through* the broker. If a hostile process of the same user is in your threat model, use isolation of the operating system (a separate user, a container, a virtual machine) for the agent.

## What is asked

| Operation | Ways in | Purpose |
|---|---|---|
| The saved sign-in leaves for another computer (`send`: IPC `cli_export`) | terminal | `export` |
| A setting that weakens the protection (the list below) | window `PUT /api/settings`, terminal `settings set` (IPC `cli_settings_set`), installer `setup --approval-mode`, `setup --update-policy` | `settings` |
| An answer "allow" to a request of an agent (Allow once, Always allow) | window `POST /api/approvals/{id}`, terminal `approve`, `watch` | `approve` |
| The program is replaced from a file (`update --from <file> --sha256 <hash>`) | installer | `program` |

Settings that weaken the protection (`settings::weakenings`, one list for every way in):

- `ask_on_first_use`: `true` to `false`;
- `bind_host`: `true` to `false`;
- `approval_mode`: to `allow_all`, or the end of a running `allow_all` moves away or disappears;
- `update_policy`: to `auto` (code arrives without a question), or to `off` (security fixes and a required update stop arriving, even as a notice);
- `idle_lock_minutes`: a longer time, or none (`0`) (the vault stays unlocked longer);
- `retention_days`: up, and above the default of 7 days (`0`, until the daemon stops, is the shortest);
- `server`: a saved address changes (the vault password goes there from now on);
- `headless`: to `true` (the machine is declared to have no screen);
- `user_verification`: from `ask` back to `off`.

Strengthening a setting, and the other settings, ask nothing. Turning a protection on again is never a question. The confirmation of a changed server address (`confirm_server_change`, `--yes`) is not part of this: it is asked in both modes.

The answers to requests are asked in a lighter way: "Allow once" in a window session that passed the verification stays verified for 5 minutes (`SESSION_VERIFIED_FOR`); "Always allow" outlives the session and asks every time; a terminal answer asks every time. "Deny" asks nothing. The question names the agent, the item and the action, and for settings the values (`bind_host=false`), in words that no language setting changes.

In the strict mode the terminal also asks the risk question ("Make this change anyway?", `confirm_risk`) before the system's question for a weakening.

Where the machine cannot ask at all (no screen, or the daemon is in another session), the answers to requests are **refused as well**. If they fell back to the hints, an agent could make the machine unable to ask (start the daemon in another session or without a screen) and then answer its own requests.

A challenge belongs to whoever started it: the pid of the terminal process for IPC, the window session for HTTP. Another caller is told that a question is open (`verification_busy`) and can neither answer it nor burn its tries. Across processes (the daemon, the installer) one prompt at a time is held by a lock file (`verify.lock` in the data folder). A lock that another holder lets go within half a second is waited for (a child process keeps its copy of a descriptor until it has run `exec`); a lock held for the time of a dialog gives `verification_busy`. The audit entry `tool: verify` names the rule that said busy (`busy`: `prompt`, `lock`, `limit`, `owner`, `dialog`).

## The modes of the verifier

`Verifier` (`crates/daemon/src/verify.rs`) chooses by what the platform offers. With the strict mode not on, the state is `off` and nothing is asked.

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

## What a caller meets in the strict mode

| Path | In the strict mode |
|---|---|
| a detached process + `script` passes the terminal flag and the parent chain, calls `cli_export` | refused: the system asks the person on the screen, and no flag or process name answers for him |
| `cli_settings_set approval_mode=allow_all` | needs `confirm_risk` and the system's yes; the daemon hands out no phrase |
| `open_window` gives a window session | the window is not opened for a caller with an agent among its parents; the change in the window needs the system's yes, and a code that a dialog shows is not in any response |
| a window session approves the agent's own requests | `POST /api/approvals/{id}` needs the person on the screen (once per 5 minutes per session; "Always allow" every time); a machine that cannot ask refuses |
| the installer flag `setup --approval-mode allow_all` | the installer asks the system itself; a terminal and no agent among the parents are required (exit code 3 otherwise) |
| `update --from <file> --sha256 <hash>` with a hash the caller chose | replaces the program: needs the system's yes (`program`); the update the daemon starts itself passes the signed manifest and signature to the helper instead of a hash |
| the daemon started in another session or without a screen, so that it cannot ask and falls back | no fallback: sending the key, weakening settings and answering requests are all refused |

Tests drive the rest with a fake behind the trait `UserVerifier` (`verify::Scripted`): the real dialogs do not run in CI. What the tests prove: in the strict mode no sensitive operation succeeds without a `Granted` answer; a self-reported tty and a detached caller are refused unless the system says yes; the code of a dialog is not in any answer; an unavailable verifier refuses; a wrong, old or foreign code is void (`crates/daemon/tests/verify.rs`, `crates/daemon/src/verify.rs`).

## Limits, stated plainly

- **Same-user file access is still there.** A process that reads `session.bin` with its entropy (DPAPI of the same user), replaces the installed program or edits `settings.json` with the checksum key bypasses the broker without any prompt. The verification closes the paths *through* the broker, it does not move the key out of the user's reach.
- **The challenge mode is weak against a same-user process that can see the screen.** A challenge dialog can be read (a screenshot, UI Automation, `AXUIElement`) and typed into by a process that has the permission to do so; on macOS the Accessibility and Screen Recording permissions stand in the way, on Windows and X11 nothing does. Windows Hello, the macOS password prompt and polkit ask for something the agent does not hold (a PIN, a fingerprint, a password), so they are the strong modes; the challenge dialog is the weaker one and stops what cannot see the screen: an agent that speaks only IPC, HTTP and the shell.
- **The system prompts say little.** macOS and polkit show a generic authorization text, not the sentence the broker would like to show. The window and the terminal name the action first (the risk dialog, the terminal question).
- **The prompt can be provoked.** An agent can trigger a prompt, and a person who clicks yes at a prompt that he did not expect gives it the answer. The prompts are limited (8 refused or unanswered per 5 minutes, one open at a time), journalled (`tool: verify`) and show a notification text only through the system.
- **The daemon must be in a session that a person sees.** A daemon started by an agent in the service session 0, or in a session that is disconnected or locked, cannot ask: it fails closed for the key, the settings and the answers to requests. The person restarts the broker from his own session, the console one or a remote one. The session is not tied to the physical console: an agent that starts a daemon in another *active* session of the same account (a remote session that nobody looks at) gets a daemon that asks there; with Windows Hello nothing in that session can answer without the PIN or the biometrics, with the dialog with a code only a process that can see that desktop can, which is the weakness of the challenge mode stated above. There is still one daemon per user (the lock file of the data folder, [sessions.md](sessions.md)), so this needs a moment when no daemon runs. A process of the SYSTEM account can open the secure desktop of a locked session; the daemon is a process of the user and never runs as SYSTEM, so the locked-session check is about the user's own processes.
- **The mode is not hidden.** Which mode answered is written to the audit trail with each entry (`tool: verify`), so a downgrade from the system prompt to the dialog is visible afterwards. Windows Hello availability is read with three answers (ready, not set up, unclear); an unclear answer fails closed instead of falling back to the dialog.
- **A setting file edited by hand does not turn it off.** When the daemon saves the settings it also records a checksum of the word `ask`. A `settings.json` that fails its checksum is reset to the defaults, but the recorded `ask` (or an `ask` written in the file) keeps the strict mode, and the pin of the policy applies on top. A `policy.json` that cannot be parsed but plainly says `"user_verification": "ask"` still pins it. The limit is the one of [daemon.md](daemon.md): code that holds the checksum key can rewrite the record, and removing the key and the record together makes everything untrusted and brings back the default, `off`. The pin is read when the daemon starts; a changed `policy.json` needs a restart.

## Without a screen

The strict mode refuses on a machine where nothing can ask: sending the key, weakening settings and answering requests return `verification_unavailable`. There is no switch that makes it work there, and none is intended: such a machine runs in the default mode ([headless.md](headless.md)). If a machine without a screen has a pinned `policy.json` (`"ask"`), it cannot be operated until the pin is removed by an administrator.

`setup --approval-mode allow_all` and `setup --update-policy auto` follow the same rule: while the strict mode is on and nothing can ask, the installer refuses and says so. A flag typed at the install terminal (`--accept-risk`) was considered and left out: an agent that runs the installer types the same flag, so it would add no factor.

## Where it lives

| Part | File |
|---|---|
| service, modes, limits, backends macOS and Linux, `Scripted` | `crates/daemon/src/verify.rs` |
| Windows Hello and the message box | `crates/daemon/src/hello.rs` (the only `unsafe` of this feature) |
| the switch every gate asks | `App::strict` (`crates/daemon/src/app.rs`) |
| the gates | `cli_api.rs` (`cli_export`, `cli_settings_set`, `cli_approve`), `http.rs` (`PUT /api/settings`, `POST /api/approvals/{id}`), `ipc_server.rs` (`open_window`), `updates.rs`, `crates/cli/src/commands.rs` (`install_approval_mode`, `install_update_policy`) |
| the list of weakenings, the policy pin | `settings::weakenings`, `Policy::user_verification_ask` |
| the terminal side (the code typed back) | `crates/cli/src/lib.rs` (`call_verified`) |
| the window side | `ui/src/components/VerifyDialog.tsx`, `ui/src/components/RiskDialog.tsx` |

The wire contract is in [daemon-api.md](daemon-api.md) (`error.verify`, the codes `verification_*`) and [cli.md](cli.md); the model in [trusted-user.md](trusted-user.md); the unattended mode in [unattended-mode.md](unattended-mode.md); the updates in [releasing.md](releasing.md).
