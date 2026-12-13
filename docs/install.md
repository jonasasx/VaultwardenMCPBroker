# Installing the broker

A single file, `vaultwarden-mcp-broker.exe`. Double-clicking it with no arguments starts a wizard that installs the program for the current user, without administrator rights. Windows is the supported platform; Linux and macOS are in development. The release binaries are not code-signed, so Windows may show a SmartScreen warning; check the file's SHA-256 against the release announcement before running it ([releasing.md](releasing.md)). Code: `crates/installer`; commands: `crates/broker/src/install_cmd.rs`.

Some messages quoted below are in Russian today (the UI will be localized later); each is followed by an English translation.

## What the installer does

1. Copies itself to `%LOCALAPPDATA%\Programs\vaultwarden-mcp-broker\vaultwarden-mcp-broker.exe`. A file already running from that directory is not copied. An installed version newer than the running one stays in place.
2. Starts the daemon from the installed file (a process without a window).
3. Autostart: the value `VaultwardenMcpBroker` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, with the command `"<path>\vaultwarden-mcp-broker.exe" daemon`.
4. An entry in "Installed apps": `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\vaultwarden-mcp-broker` (name, version, `UninstallString` = `"<path>" uninstall`).
5. A Start menu shortcut for the current user: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Vaultwarden MCP Broker.lnk`. Its target is the installed `vaultwarden-mcp-broker.exe`, the arguments are `open` (and `--data-dir` if it is set), the working directory is the program directory, the icon comes from the exe, and the tooltip is «Окно управления Vaultwarden MCP Broker» ("Vaultwarden MCP Broker management window"). It is created through COM (`IShellLink`, `IPersistFile`, the module `crates/installer/src/shortcut.rs`), with no external utilities. A repeated run compares the target, arguments, directory, icon and tooltip, and repairs the shortcut if they differ (for example, when the program moved); it does not create duplicates. The shortcut opens the management window and, if the broker is not running, starts it. A launch from the Start menu comes from `explorer.exe`, so the "agent among the ancestors" check lets it through. If the window cannot be opened, a message box shows the reason.
6. Connects the agents it finds, using their official commands: `claude mcp add --scope user vaultwarden-mcp-broker -- <path> mcp`, `codex mcp add vaultwarden-mcp-broker -- <path> mcp`, `qwen mcp add --scope user vaultwarden-mcp-broker <path> mcp`. The installer does not edit the agents' settings files and does not call `claude mcp list`. If there is no agent, the step is skipped with a status. Agent Hub has no such command and takes a server only after a person confirms it in the hub, so for it the step only reports the state (from the hub's registry cache, read only) and points to the entry that the window and `agents connect agent-hub` show; see [agent-hub.md](agent-hub.md).
7. Opens the management window in the browser. On a machine without a screen (session 0, setting `headless=true`; [cli.md](cli.md)) the window is not opened: the installer prints the next step, which is to run `vaultwarden-mcp-broker unlock` in a terminal; watch requests with `vaultwarden-mcp-broker watch`. `--no-open` still disables opening.

On a restart, the "Starting the broker" step reports the state of the vault: «сохранённый ключ восстановлен без пароля» ("the saved key was restored without a password") or «хранилище заблокировано: пароль нужно ввести в окне управления» ("the vault is locked: the password must be entered in the management window"). The state is requested from the installed broker with the `status` command.

A repeated run checks every step and changes only what differs: it serves as both update and repair. Settings, the key and decisions are not touched.

## Commands

| Command | Action |
|---|---|
| `vaultwarden-mcp-broker` | same as `setup` |
| `unlock`, `watch`, `approvals`, `approve`, `log`, `decisions`, `settings`, `status`, `lock`, `send`, `receive` | work from a terminal, including on a machine without a screen ([cli.md](cli.md)) |
| `setup [--no-open] [--no-agents] [--dry-run]` | install or repair; `--dry-run` shows the plan and changes nothing |
| `update --from <file> (--sha256 <hash> or --manifest <file>) [--force] [--dry-run]` | replace the program with a file: the file is not run or installed until its SHA-256 is verified (the hash from the release announcement or a signed manifest, [releasing.md](releasing.md)); then it is checked with the `version` command and the daemon is restarted; an older version only with `--force` |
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

`vaultwarden-mcp-broker agents disconnect claude-code`, or the «Отключить» ("Disconnect") button in the window. To restore a wrapped server, use `agents unwrap <agent:server>`.

## Variables for tests and portable installs

Only a debug build (feature `dev-env`) reads these variables (tests, portable installs); a release build ignores them: `VW_MCP_BROKER_INSTALL_DIR` (the program directory), `VW_MCP_BROKER_DATA_DIR`, `VW_MCP_BROKER_REGISTRY_ROOT` (instead of `Software`; tests use `Software\vaultwarden-mcp-broker-test\…`), `VW_MCP_BROKER_HOME` (the profile where the agents' settings are read), `VW_MCP_BROKER_SESSION` (`screen` or `headless`: whether there is a screen), `VW_MCP_BROKER_SSH` (a program used instead of `ssh` by `send`), `VW_MCP_BROKER_ASSUME_TTY` (the standard streams are treated as a terminal), `VW_MCP_BROKER_CLI_PATH` (directories with the agents' programs separated by `;`, replacing `PATH`), `VW_MCP_BROKER_START_MENU_DIR` (the Start menu folder with the shortcut; if one of `INSTALL_DIR`, `HOME`, `REGISTRY_ROOT` is set and this one is not, the shortcut goes to `<program directory>\.start-menu` and the real Start menu is not touched).

## Testing

`cargo test --workspace` (the built examples are required: `fakecli` from `crates/installer/examples` plays the agents' CLIs and records the calls). The tests write only to a temporary directory (the shortcut too, to their own "Start menu" folder) and to `HKCU\Software\vaultwarden-mcp-broker-test`.
