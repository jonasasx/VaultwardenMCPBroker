# Running without a screen

Servers, services, SSH-only machines, containers and agents that run as services are a first-class case. Nothing in the default mode needs a screen, an interactive session or a person at a terminal. The model is described in [trusted-user.md](trusted-user.md): nothing is asked, nobody is refused for who they are, and every action is written to the activity log with its caller.

## What works with no screen and no terminal

| Task | Command | Notes |
|---|---|---|
| Install | `vaultwarden-mcp-broker setup --no-open [--no-agents] [--approval-mode allow_all --for forever] [--update-policy notify]` | flags only, no prompts, no window; exit code 0 on success; `--approval-mode` and `--update-policy` write the setting before the daemon starts and refuse while a daemon already runs (use `settings set` then) |
| Unlock | `vaultwarden-mcp-broker unlock --password-stdin --server URL --email E --days 7 [--code 123456]` | the password is the first line of the standard input; `--server` and `--email` may be left out when saved; `--code` is the code of an authenticator app |
| State | `status` | exit code 0; prints `Mode: no screen` |
| Requests | `approvals`, `approve <number> once\|always\|deny` | a script that runs them counts as the observer of the queue; `watch` is the interactive version and needs a terminal |
| Unattended mode | `settings set approval_mode allow_all [--for 1h\|24h\|7d\|forever]` | no `--for` means no end; `settings set approval_mode ask` turns it off ([unattended-mode.md](unattended-mode.md)) |
| Any other setting | `settings set <key> <value> [--yes]` | every key, weakening ones included; `--yes` answers the question about a changed server address |
| Activity log | `log --since 1h [--follow]` | |
| Update | `update --check` (exit 10: a newer version exists), `update`, `rollback` | `update` does not run while a request waits; with the key kept in memory only (retention 0) it needs `--yes` |
| Key to or from another machine | `send user@host`, `receive` | no terminal is required, but the 8-digit code that `receive` prints on the standard error of ssh has to reach the standard input of `send`: a person types it, a script needs a wrapper that carries it |
| Other MCP servers | `agents wrap <agent:server>` | |
| Uninstall | `uninstall [--purge] --quiet` | |

Every command works from a script, a service or a process that an agent started. The caller is recorded (the client name and the agent found among the parent processes) and refused for nothing.

## Install

```text
chmod +x vaultwarden-mcp-broker-linux-x64
./vaultwarden-mcp-broker-linux-x64 setup --no-open
```

`setup` copies the program (`~/.local/bin` on Linux and macOS, `%LOCALAPPDATA%\Programs\vaultwarden-mcp-broker` on Windows), starts the daemon in a process group of its own, connects the agents it finds and prints the next step. Verify the checksum first ([releasing.md](releasing.md#verifying-a-download)).

A daemon that is not running is started by the first command or the first MCP client that needs it, so a machine works without an autostart entry. The autostart entry exists for a start at boot:

| System | Start at boot with nobody logged in |
|---|---|
| Linux | the systemd user unit that `setup` writes runs while the user's manager runs: `loginctl enable-linger <user>` once (an administrator does it). Over SSH without a user manager `setup` falls back to an XDG autostart entry that only a desktop session reads; on a server use linger, or a system unit (below) |
| macOS | the LaunchAgent loads at the next login, not at boot; without a login the first command starts the daemon |
| Windows | the `Run` key starts the daemon at sign-in; for a start without a sign-in use a scheduled task that runs `vaultwarden-mcp-broker.exe daemon` as the user (not verified here: a task run without the user's password cannot open the DPAPI-protected saved key, so the vault needs `unlock` after such a start) |

A system unit that runs the daemon as a service account, for a machine where no user logs in:

```ini
[Unit]
Description=Vaultwarden MCP Broker daemon
After=network-online.target

[Service]
User=agent
ExecStart=/home/agent/.local/bin/vaultwarden-mcp-broker daemon
Restart=on-failure
RestartSec=10
KillMode=process

[Install]
WantedBy=multi-user.target
```

Run the agent as the same user. The agent's own service must not own the daemon: a daemon started by an agent's service dies with that service's control group, so start it from its own unit.

### Containers

Run `vaultwarden-mcp-broker daemon --data-dir /data/broker` as the main process of a container (or a second one), mount `/data/broker` on a volume for the activity log, the decisions and the settings, and give the agent process the same `--data-dir`. Unlock with `docker exec -i <container> vaultwarden-mcp-broker unlock --data-dir /data/broker --password-stdin --server URL --email E`. The default seccomp profile of Docker blocks the kernel keyring, so the key stays in memory and the vault is locked after the container restarts.

## Unlock

```text
printf '%s\n' "$VAULT_PASSWORD" | vaultwarden-mcp-broker unlock --password-stdin --server https://vault.example.com --email you@example.com --days 7
```

The password never appears as an argument or in the environment of the command; a file, a pipe from a secret store or `systemd-creds` works as the standard input (`unlock --password-stdin < "$CREDENTIALS_DIRECTORY/vault"`). The owner accepts that an agent running as the same user may supply it: it can read the saved key anyway. A second factor that is an authenticator code goes in `--code` (the code is valid for about 30 seconds, so its place in the command line matters little). An account whose only second factor is the code by e-mail: the first run sends the code and stops, the second run gives it with `--code` (the password goes again; not verified against a real Vaultwarden).

The saved key lives in the system key store while the retention period lasts: Secret Service when a D-Bus session exists, else the kernel keyring of the user, else memory ([daemon.md](daemon.md#platforms-windows-linux-macos)). The kernel keyring is lost at a reboot or when the user has no process left, and memory at a restart of the daemon: unlock again. The status says which store is in use.

## Approvals

Two ways, both with no terminal:

1. **The unattended mode.** `settings set approval_mode allow_all` (no end) or with `--for`. Every call is allowed without a question and written as `allowed_auto`. What it does not remove is in [unattended-mode.md](unattended-mode.md).
2. **Questions answered by a script or a person.** In `ask` mode a request waits up to five minutes. With nobody observing the queue (no `watch`, no open window, and in the default mode no recent `approvals` or `approve` call) the agent gets a refusal after 20 seconds that says so. A script that polls `approvals` every few seconds and answers with `approve` is an observer; so is `watch` in tmux. Otherwise use the unattended mode.

## The MCP client and the daemon

`vaultwarden-mcp-broker mcp` (what the agent starts) connects to the daemon of the same user: on Linux and macOS a socket in `$XDG_RUNTIME_DIR/vaultwarden-mcp-broker` (else `/run/user/<uid>`, else the data directory), on Windows a named pipe of the user. The client and the daemon must be the same program file and have the same data directory. The client starts the daemon when none runs.

## The window

A machine with no screen has no window: `open` prints the reason (nothing can open a browser there, whatever the mode). Everything the window does is a command above.

## Updates

The default is `notify`: `update --check` reports, `update` installs. `update_policy auto` installs by itself when no request waits and the key is stored ([releasing.md](releasing.md)). A new version replaces the program file and restarts the daemon; with the key in memory only, the restart locks the vault.

## Security notes

- A hostile process of the same operating system user can read the saved key and reach the vault without the broker, with or without a screen. The strict mode does not change that; separate users, containers or a sandbox for the agent do ([daemon.md](daemon.md#threat-model-and-limits)).
- The strict mode (`settings set user_verification ask`) asks on the screen. A machine with none refuses what it would ask, so it is not for servers. An administrator's `policy.json` with `{"user_verification": "ask"}` pins it (read when the daemon starts).
- Kept in every mode: output scrubbing, the binding of a value to the host of its item, private-range and metadata blocks, path deny lists, the locked-vault refusal.
- A script that passes the vault password reads it from somewhere: protect that place like the vault.

## Tested in CI

`crates/broker/tests/install.rs` (`a_machine_without_a_screen_is_driven_through_the_command_line_alone`) runs a real daemon with no screen on Windows, Linux and macOS and drives it through the command line only: unlock with the password on the standard input, `settings set approval_mode allow_all --for forever` by a normal process and by a detached process with no terminal, a tool call that is allowed without a question (`allowed_auto`), `update --check` and `status`.
