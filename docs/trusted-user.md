# The trusted same-user model

Design note for the change that made the broker work without a person at the screen. It records the decision, what changed and what stayed.

## Decision

Up to 0.2.3 the broker asked the operating system to confirm the person on the screen before it sent the saved sign-in away (`send`), before a protection was weakened (the unattended mode, `bind_host`, retention, updates, the server address), before an answer let an agent in and before the program was replaced from a file. On a machine without a screen, or with the daemon in a service session, those operations were refused. Issue [#21](https://github.com/jonasasx/VaultwardenMCPBroker/issues/21) was the reason: a process that is not in the tree of the agent passes the terminal and parent-process checks.

The owner's decision replaces that design:

1. **The broker works without a screen and without an interactive session as a first-class case.** Servers, services, SSH-only machines, containers and agents that run as services are the ordinary deployment, not an exception that needs an administrator's file. "Verification is impossible without a session" is not an acceptable answer.
2. **There is no physical defence against a hostile process of the same operating system user, so none is pretended.** Such a process finds the saved key and its protection (DPAPI blob and entropy file, the Keychain, the Secret Service, the kernel keyring of the user, `session.bin`) and reaches the vault without the broker. The question on the screen did not stop that; it stopped the work of the person and of the agents that the person runs as services. What an agent may do is governed by its instructions and by the approvals, which are a workflow control for agent behaviour, not an access barrier.

So the default is the **trusted same-user model**: the broker identifies who called (the client name, the agent found among the parent processes) for the audit trail and refuses nobody for who they are. The question on the screen survives as an opt-in strict mode.

## What `user_verification` does

A setting, `off` (the default) or `ask`.

| | `off` | `ask` |
|---|---|---|
| `send` (the saved sign-in leaves), the settings that weaken a protection, answers "allow" to requests from a terminal or the window, `update --from <file> --sha256 <hash>`, `open` | work at once, from a script, a service or an agent, with or without a terminal and a screen | the operating system asks the person on the screen (Windows Hello, the password prompt, polkit, or a dialog with a code); the terminal flag, the parent chain and the age of the window session also refuse (hints); no screen: refused |
| The risk question of the terminal ("Make this change anyway?") and `confirm_risk` | not asked | asked |
| Who called | written to the audit trail | written to the audit trail |

Turning `ask` on needs nothing (it strengthens). Turning it back to `off` while `ask` is on is a weakening and needs a successful verification. An administrator-owned `policy.json` with `{"user_verification": "ask"}` pins the strict mode: the setting cannot be turned off, a managed machine can force it. Pinning only strengthens, so the file of any owner may do it. The former `{"user_verification": "off"}` in the policy file is read and ignored: it is the default now.

## What stayed, in both modes

These protect secrets in normal operation and do not depend on who the caller is:

- output scrubbing (about 40 encodings plus fuzzy matches);
- host binding of an item with URIs, private ranges and cloud metadata blocks, redirects, the `write_file` deny lists, TLS rules;
- the refusal while the vault is locked;
- the integrity detector of `settings.json` and `decisions.json` (HMAC);
- the browser hygiene of the window: 127.0.0.1, Host and Origin checks, the session header, the one-time login token;
- the approval workflow itself: `ask` mode questions, "Always allow" for a site only, the unattended mode and its end.

## Metadata of the vault

The names, ids, folders, field names and URI hosts of the items are metadata, not secrets, in this model: a process of the same user reads the vault without the broker anyway. The tool `find_items` therefore lists them for an agent without a question (both modes, the vault must be unlocked), and the errors of a failed placeholder name the closest items, the fields of the item and the addresses it allows. A value is never in any of it ([engine.md](engine.md)). Up to 0.2.5 a missing item and a refused address produced one text so that an agent could not list the vault by trial; that protection is dropped for the reason above.

## Audit

Nothing is asked in the default mode, so the audit trail is where an action is recorded. Every settings change (the server address given at an unlock or a `receive` included), answer "allow", revoked decision, key export, program replacement (`update`, `update --from`, `rollback`, the window's Install button) and window opening is written with the way in (`cli`, `window`, `installer`), the client and the agent found among the parent processes, and that it was a settings, approval, export or program action. `tool: verify` entries carry `mode: off`, the purpose, the caller and what was being done.

## Upgrading

A machine that ran 0.2.2 or 0.2.3 with its questions on the screen has the strict mode off after the update: the setting did not exist and its default is `off`. To keep the questions: `settings set user_verification ask`, or pin it in the administrator's `policy.json`.

## Where the code is

| Part | Where |
|---|---|
| the setting, the policy pin, the weakening | `crates/daemon/src/settings.rs` (`UserVerification`, `Policy::user_verification_ask`, `Weakening::UserVerification`) |
| the switch that every gate asks | `App::strict` (`crates/daemon/src/app.rs`), fed to `Verifier::set_strict_source` |
| the gates | `cli_api.rs` (`human`, `verified`), `http.rs` (`require_user_window`, approvals, settings), `ipc_server.rs` (`open_window`), `updates.rs`, the installer commands in `crates/cli/src/commands.rs` |
| the audit | `verify::require_user`, `App::journal_settings_diff`, `settings_changed`, `journal_offline` |

The strict mode is documented in [user-verification.md](user-verification.md); a machine without a screen in [headless.md](headless.md); the unattended mode in [unattended-mode.md](unattended-mode.md); what the broker protects and what it does not in [daemon.md](daemon.md#threat-model-and-limits).
