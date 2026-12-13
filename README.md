# vaultwarden-mcp-broker

An MCP broker for [Vaultwarden](https://github.com/dani-garcia/vaultwarden) (and other Bitwarden-compatible servers). AI agents such as Claude Code, Codex, Qwen Code and [Agent Hub](https://github.com/jonasasx/agent-hub) sessions use passwords and tokens from your vault without ever seeing them.

## Why

An agent that needs a password usually gets it pasted into the chat, an environment variable or a file. From then on the value sits in transcripts, logs and tool output. The broker keeps the value out of the agent's reach: the agent writes a placeholder, the broker substitutes the real value at the last moment and scrubs it from whatever comes back.

## How it works

1. You unlock your vault once in the broker's local window (or in a terminal on a machine without a screen). The broker talks to the Vaultwarden server itself; there is no `bw` CLI involved.
2. The broker registers itself with your agents as an MCP server named `vaultwarden-mcp-broker`, with three tools: `http_request`, `exec` and `write_file`.
3. The agent writes a placeholder instead of a secret: `{{vw:item}}` (the password of the item) or `{{vw:item:field}}` (`username`, `totp`, `notes`, `uri` or a custom field).
4. The broker looks the item up by exact name and asks you in the window: allow once, deny, or (for requests to a site) always.
5. A request goes only to the host named in the item's URI. The value is placed into the request, the command's environment or the file at the last step.
6. Everything that comes back (the response, the command output and stderr) is scrubbed of the value in about forty encodings (percent, base64, hex, JSON, reversed and others) before the agent sees it.
7. Every use is written to a local audit log without values.
8. The key is stored under OS protection (DPAPI on Windows) for the period you choose and is wiped when it ends or when you lock the vault.
9. A background daemon holds the unlocked vault; the MCP clients that agents start are thin and never get the master password or the vault key.
10. Other MCP servers (for example Playwright) can be wrapped, so that placeholders in their arguments are substituted and their output is scrubbed.

## Works with Claude Code, Codex, Qwen Code and Agent Hub

The installer connects Claude Code, Codex and Qwen Code through the official `mcp add` command of each. [Agent Hub](https://github.com/jonasasx/agent-hub), an open-source hub for agent sessions on all of your machines, adds an MCP server to its registry only after a person confirms it in the hub, so the broker cannot connect it by itself. The window and `agents connect agent-hub` show the ready entry to add and read from the hub's registry cache on the machine whether the broker is listed; they never write to the hub. Details and limits: [docs/agent-hub.md](docs/agent-hub.md).

## Quick start (Windows)

1. Download `vaultwarden-mcp-broker-windows-x64.exe` from the [releases page](https://github.com/jonasasx/vaultwarden-mcp-broker/releases). The file is not code-signed yet, so Windows SmartScreen asks for confirmation. Check the release's checksum and attestation as described in [docs/releasing.md](docs/releasing.md#verifying-a-download).
2. Double-click it, or run it with the `setup` argument. It installs for the current user without administrator rights: copies itself to `%LOCALAPPDATA%\Programs\vaultwarden-mcp-broker`, starts the daemon, adds autostart and a Start menu shortcut, and connects the agents it finds. `setup --dry-run` prints the plan and changes nothing.
3. A page opens in your browser. Enter the address of your vault (for example `https://vault.example.com`), your e-mail and your master password. A second factor code is requested if your account has one. The master password goes only to your server.
4. Restart your agents so that they pick up the new MCP server.
5. Ask an agent to use a password from the vault, for example: "call `https://api.example.com/v1/me` with the token from the item `Example API`". The agent sends `Authorization: Bearer {{vw:Example API:token}}`; the broker shows you a request card; after you click "Allow once" the request goes out and the agent receives the response with the token scrubbed.

On a machine without a screen use the terminal commands (`unlock`, `watch`, `send`, `receive`, ...): see [docs/cli.md](docs/cli.md). How the daemon, the window and the policy work: [docs/daemon.md](docs/daemon.md). Releases, signing and updates: [docs/releasing.md](docs/releasing.md).

## Status and limitations

- Windows is the only platform that is built, tested and checked by hand. Linux and macOS compile, but their code paths (key store, IPC socket, process checks) are in development; the CI jobs for them are expected to fail until the port is done.
- Binaries are not code-signed yet. Updates are meant to be verified with an Ed25519 signed manifest; the automatic update flow in the client is not finished.
- Tested against Vaultwarden 1.37.x. Other Bitwarden-compatible servers may work. Not supported: WebAuthn, Duo and YubiKey second factors, SSO login, writing to the vault.
- The Agent Hub integration is tested against a fake hub directory and registry cache, not against a running hub.
- The documentation is currently in Russian; an English translation is planned.
- The project is young and has had no independent security audit.

## Security model

The broker keeps secrets away from an agent that behaves normally or is misled by a prompt: values never reach the model's context, tool results, logs or the audit trail, and requests are bound to the host of the vault item. It does not defend against an agent that is actively hostile and runs as the same operating-system user. Such a process can read the files of the same user, start its own tools and click in the same session, so anything that relies only on the OS account can be bypassed. What would change that is a second factor outside the OS (for example Windows Hello or a hardware key), which is not implemented yet.

Known limits, accepted decisions and the threat model are listed in [docs/daemon.md](docs/daemon.md). To report a vulnerability see [SECURITY.md](SECURITY.md).

## Building from source

See [CONTRIBUTING.md](CONTRIBUTING.md). In short: `cd ui && npm ci && npm run build`, then `cargo build --release --locked -p broker`.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
