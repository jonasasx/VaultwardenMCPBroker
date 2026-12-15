# Installing the broker

A single file: `vaultwarden-mcp-broker.exe` on Windows, `vaultwarden-mcp-broker-linux-x64`, `vaultwarden-mcp-broker-macos-arm64` or `vaultwarden-mcp-broker-macos-x64` on the other systems. Double-clicking the Windows file with no arguments starts a wizard that installs the program for the current user, without administrator rights; on Linux and macOS run the downloaded file with `setup` (make it executable first: `chmod +x <file>`). What is installed where on each system is in [Linux and macOS](#linux-and-macos) below. The release binaries are not code-signed, so Windows may show a SmartScreen warning; check the file's SHA-256 against the release announcement before running it ([releasing.md](releasing.md)). Code: `crates/installer`; commands: `crates/broker/src/install_cmd.rs`.

The numbered list below describes Windows. Linux and macOS do the same steps with their own mechanisms.

The installer and the update commands print their texts in the language of the program: `--lang <id>` for one run, the environment variable `VW_MCP_BROKER_LANG`, the setting `language`, or the language of the operating system ([languages](i18n.md)). The messages quoted below are the English ones.

## What the installer does

1. Copies itself to `%LOCALAPPDATA%\Programs\vaultwarden-mcp-broker\vaultwarden-mcp-broker.exe`. A file already running from that directory is not copied. An installed version newer than the running one stays in place.
2. Starts the daemon from the installed file (a process without a window).
3. Autostart: the value `VaultwardenMcpBroker` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, with the command `"<path>\vaultwarden-mcp-broker.exe" daemon`.
4. An entry in "Installed apps": `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\vaultwarden-mcp-broker` (name, version, `UninstallString` = `"<path>" uninstall`).
5. A Start menu shortcut for the current user: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Vaultwarden MCP Broker.lnk`. Its target is the installed `vaultwarden-mcp-broker.exe`, the arguments are `open` (and `--data-dir` if it is set), the working directory is the program directory, the icon comes from the exe, and the tooltip is "Vaultwarden MCP Broker management window". It is created through COM (`IShellLink`, `IPersistFile`, the module `crates/installer/src/shortcut.rs`), with no external utilities. A repeated run compares the target, arguments, directory, icon and tooltip, and repairs the shortcut if they differ (for example, when the program moved); it does not create duplicates. The shortcut opens the management window and, if the broker is not running, starts it. A launch from the Start menu comes from `explorer.exe`, so the "agent among the ancestors" check lets it through. If the window cannot be opened, a message box shows the reason.
6. Connects the agents it finds, using their official commands: `claude mcp add --scope user vaultwarden-mcp-broker -- <path> mcp`, `codex mcp add vaultwarden-mcp-broker -- <path> mcp`, `qwen mcp add --scope user vaultwarden-mcp-broker <path> mcp`. The installer does not edit the agents' settings files and does not call `claude mcp list`. If there is no agent, the step is skipped with a status. Agent Hub has no such command and takes a server only after a person confirms it in the hub, so for it the step only reports the state (from the hub's registry cache, read only) and points to the entry that the window and `agents connect agent-hub` show; see [agent-hub.md](agent-hub.md).
7. Opens the management window in the browser. On a machine without a screen (session 0, setting `headless=true`; [cli.md](cli.md), [headless.md](headless.md)) the window is not opened: the installer prints the next step, which is to run `vaultwarden-mcp-broker unlock` in a terminal (or `unlock --password-stdin` from a script); watch requests with `vaultwarden-mcp-broker watch`, or list and answer them with `approvals` and `approve`. `--no-open` still disables opening.

On a restart, the "Starting the broker" step reports the state of the vault: "restarted, the saved key was restored without a password" or "restarted, the vault is locked: enter the password in the management window". The state is requested from the installed broker with the `status` command, always in English (`--lang en`), so the answer does not depend on the language of the user.

A repeated run checks every step and changes only what differs: it serves as both update and repair. Settings, the key and decisions are not touched.

## Linux and macOS

`./vaultwarden-mcp-broker-<os>-<arch> setup` (`--dry-run` shows the plan). Everything is per user, no `sudo`:

| Step | Linux | macOS |
|---|---|---|
| Program | `~/.local/bin/vaultwarden-mcp-broker` (mode 0755; a new file is written next to it and renamed over it, so a running daemon is never half-replaced) | same |
| Data | `$XDG_DATA_HOME/vaultwarden-mcp-broker`, else `~/.local/share/vaultwarden-mcp-broker` | `~/Library/Application Support/vaultwarden-mcp-broker` |
| Autostart | the systemd user unit `~/.config/systemd/user/vaultwarden-mcp-broker.service`, enabled with `systemctl --user enable`; where the user manager is not reachable (no systemd, a container), the XDG autostart entry `~/.config/autostart/vaultwarden-mcp-broker.desktop` | the LaunchAgent `~/Library/LaunchAgents/io.github.jonasasx.vaultwarden-mcp-broker.plist` (`RunAtLoad`, restarted only after a crash); launchd loads it at the next login |
| Launcher | `~/.local/share/applications/vaultwarden-mcp-broker.desktop` (name «Vaultwarden MCP Broker», runs `vaultwarden-mcp-broker open`) | none: the window is opened by `vaultwarden-mcp-broker open` |
| "Installed apps" entry | none | none |
| Window | `xdg-open` from the `open` command (the daemon does not open the browser by itself without a screen) | `open` from the `open` command |

Notes:

- **Start at boot without a login (a server).** A user unit starts with the user's manager, which exists while the user is logged in. To have it at boot, the administrator runs `loginctl enable-linger <user>`; `setup` does not do it. Without a screen the window is not opened; use the terminal commands ([cli.md](cli.md)). Servers, containers and services: [headless.md](headless.md).
- **The daemon outside systemd.** `setup` starts the daemon itself, in a process group of its own, so that the first run needs no login. The unit takes over at the next login. A second start finds the lock of the data directory and exits at once with a success code, so the unit does not loop.
- **Stop and update.** The installer stops the daemon with SIGTERM (it removes its socket and closes the files) and with SIGKILL when it is still there after about four seconds. On Windows the installer ends the daemon with `taskkill /F` and takes the exit code of the process as the proof of the stop: a process that has ended stays in the system, with its id and its image name, as long as another process (the one that started it, a monitor) holds a handle to it, so a missing image name is not required. `update --from <file> --sha256 <hash>` makes a private copy, checks the hash, gives the copy the right to run (a download has none), asks it for its `version`, and only then replaces the program and restarts the daemon. A file without the right to run is no reason to fail: that is what the copy is for.
- **Automatic update.** The daemon looks for a new release a minute and a half after it starts and then every hour; an open window also looks when the last check is more than ten minutes old (policy `auto`, `notify` or `off`: `settings set update_policy notify`). Under `auto` it installs by itself when no request waits for an answer and the key is stored (retention above 0). It starts a helper, the old program file with `update --from <downloaded file>`, in a process group of its own and the unit has `KillMode=process`, so the helper survives the stop of the daemon it replaces. A version that was rolled back, or that failed less than a day ago, is not tried again by itself. Details and the trust model: [releasing.md](releasing.md#the-client-the-automatic-update).
- **Removal.** `uninstall` removes the program file but never `~/.local/bin` itself, the unit (`systemctl --user disable` first) or the entry, and the launcher; the data and the key stay, `--purge` also deletes the key from the Keychain, the Secret Service or the kernel keyring.
- **Sandbox of the tests.** An installer configuration with its own agent directories (the tests, `VW_MCP_BROKER_CLI_PATH`) writes into those directories and never calls `systemctl` or `launchctl`.
- **Key store.** Where the key of the saved session lives (Secret Service, kernel keyring, Keychain, memory) and what that means after a restart: [daemon.md](daemon.md#platforms-windows-linux-macos).
- **Gatekeeper on macOS.** A downloaded binary carries a quarantine mark: until the release is signed and notarized ([releasing.md](releasing.md)), clear it with `xattr -d com.apple.quarantine <file>` after checking the SHA-256, or allow the file in System Settings, Privacy and Security.

## Commands

| Command | Action |
|---|---|
| `vaultwarden-mcp-broker` | same as `setup` |
| `unlock`, `watch`, `approvals`, `approve`, `log`, `decisions`, `settings`, `status`, `lock`, `send`, `receive` | work on a machine without a screen, from a terminal or from a script ([cli.md](cli.md), [headless.md](headless.md)) |
| `setup [--no-open] [--no-agents] [--dry-run] [--approval-mode ask\|allow_all [--for 1h\|24h\|7d\|forever]] [--update-policy notify\|auto\|off]` | install or repair; `--dry-run` shows the plan and changes nothing. `--approval-mode` sets the approval mode and `--update-policy` the update policy before the daemon starts ([unattended-mode.md](unattended-mode.md)). Without `--for` the unattended mode has no end. In the default mode these flags need no screen, no terminal and no typed phrase, so a provisioning script, a Dockerfile or a service unit can use them; the change is written to the audit trail (`initiator: installer`). In the strict mode (opt-in, [user-verification.md](user-verification.md)) `allow_all` and `auto` are weakenings that ask the person on the screen |
| `update [--dry-run] [--yes]` | (the program tells about a new version by default and installs it on this command or on the button of the window; the policy `auto` installs it by itself) download the latest release from GitHub, verify it ([releasing.md](releasing.md)), install it, restart the daemon, check that the new program answers and go back to the old one if it does not. Not while a request waits for an answer; with the key kept in memory only (retention 0) it needs `--yes`, because the restart locks the vault |
| `update --check [--json]` | ask the release server and verify the manifest, change nothing. Exit code 0: nothing newer; 10: a newer version is published; 1: the check failed |
| `rollback [--yes] [--dry-run]` | put back the program file that the last update replaced (a copy is kept in the data directory); the automatic update then leaves that version alone |
| `update --from <file> (--sha256 <hash> or --manifest <file>) [--force] [--dry-run]` | replace the program with a file: the file is not run or installed until its SHA-256 is verified (the hash from the release announcement or a signed manifest, [releasing.md](releasing.md)); then it is checked with the `version` command and the daemon is restarted; an older version only with `--force`. It needs no screen and no prompt in the default mode and is written to the audit trail; in the strict mode the person is asked first when the hash is given with `--sha256` (a file listed in a signed manifest needs no question) |
| `uninstall [--purge] [--dry-run] [--quiet]` | uninstall; without `--purge` the data stays |
| `agents status` | how the agents are connected (reads their settings; for Agent Hub, its registry cache) |
| `agents connect\|disconnect <claude-code\|codex\|qwen-code\|all>` | connect or disconnect an agent; only the `vaultwarden-mcp-broker` entry is removed |
| `agents connect\|disconnect agent-hub` | changes nothing: prints the state and the entry to add in the hub (exit code 3 while a manual step remains); [agent-hub.md](agent-hub.md). `all` does not include the hub |
| `agents wrap [<agent:server>]`, `agents unwrap <agent:server\|all>` | wrapping of other MCP servers (Playwright and others); without an argument it lists them; off by default |

When started without a console (double-click, "Installed apps"), the result is shown in a message box; from a terminal it is printed as text.

## Where it writes

| Place | What |
|---|---|
| `%LOCALAPPDATA%\Programs\vaultwarden-mcp-broker\` | the program |
| `%LOCALAPPDATA%\vaultwarden-mcp-broker\` | data: settings, "Always allow" decisions, the audit trail, the saved key (protected by Windows), `wrap-backups.json` |
| `HKCU\...\Run`, `HKCU\...\Uninstall\vaultwarden-mcp-broker` | autostart, the uninstall entry |
| `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Vaultwarden MCP Broker.lnk` | the Start menu shortcut |
| agents' settings | only through their `mcp add` and `mcp remove` commands |
| Agent Hub's state directory (`~/.agent-hub`) | read only: the registry cache `mcp-registry.json`; nothing is written there |

## How to uninstall

"Settings → Apps → Installed apps → Vaultwarden MCP Broker → Uninstall", or `vaultwarden-mcp-broker uninstall`. Uninstalling first restores the original entries of wrapped servers, removes the `vaultwarden-mcp-broker` entry from the agents, stops the daemon, removes autostart, the uninstall entry and the Start menu shortcut, and deletes the files (after the program itself exits, a few seconds later). The data and the saved key stay; `uninstall --purge` erases them too.

## Disconnect an agent without uninstalling the broker

`vaultwarden-mcp-broker agents disconnect claude-code`, or the "Disconnect" button in the window. To restore a wrapped server, use `agents unwrap <agent:server>`.

## Variables for tests and portable installs

Only a debug build (feature `dev-env`) reads these variables (tests, portable installs); a release build ignores them: `VW_MCP_BROKER_INSTALL_DIR` (the program directory), `VW_MCP_BROKER_DATA_DIR`, `VW_MCP_BROKER_REGISTRY_ROOT` (instead of `Software`; tests use `Software\vaultwarden-mcp-broker-test\…`), `VW_MCP_BROKER_HOME` (the profile where the agents' settings are read), `VW_MCP_BROKER_SESSION` (`screen` or `headless`: whether there is a screen), `VW_MCP_BROKER_SSH` (a program used instead of `ssh` by `send`), `VW_MCP_BROKER_ASSUME_TTY` (the standard streams are treated as a terminal), `VW_MCP_BROKER_CLI_PATH` (directories with the agents' programs separated by `;`, replacing `PATH`), `VW_MCP_BROKER_START_MENU_DIR` (the Start menu folder with the shortcut; if one of `INSTALL_DIR`, `HOME`, `REGISTRY_ROOT` is set and this one is not, the shortcut goes to `<program directory>\.start-menu` and the real Start menu is not touched).

## Testing

`cargo test --workspace` (the built examples are required: `fakecli` from `crates/installer/examples` plays the agents' CLIs and records the calls). The tests write only to a temporary directory (the shortcut too, to their own "Start menu" folder) and to `HKCU\Software\vaultwarden-mcp-broker-test` on Windows; on Linux and macOS the unit, the launcher and the LaunchAgent go to directories of the sandbox (`crates/broker/tests/install.rs` runs the same scenarios on all three systems, `crates/installer/tests/autostart.rs` covers the files of Linux).

The temporary directory of the tests is `VW_MCP_BROKER_TMP`, by default the system one. On Windows leave it alone in CI: pointing it into the runner's `_temp` folder on drive D made the four shortcut tests fail there (the cause was not found); the system temporary directory on drive C works.
