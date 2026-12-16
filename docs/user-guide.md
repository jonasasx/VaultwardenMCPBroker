# Vaultwarden MCP Broker: getting started

The broker lets your AI agent (Claude Code, Codex, Qwen Code, or their sessions in [Agent Hub](agent-hub.md)) use passwords and tokens from your Vaultwarden vault. The agent never sees the values: it asks the broker, and the broker substitutes the password at the last step.

Windows, Linux and macOS are supported; the steps below are for Windows, the differences for the other two systems are in [install.md](install.md#linux-and-macos). Release binaries are not code-signed, and the project has not had an independent security audit (see [SECURITY.md](../SECURITY.md)).

The window comes in ten languages ([Language](#language)). Screen labels are quoted below as they read in English.

## Installation in seven steps

1. Download `vaultwarden-mcp-broker-windows-x64.exe` from the releases page: https://github.com/jonasasx/vaultwarden-mcp-broker/releases. Open the topmost release, click the file under "Assets", then double-click the downloaded file. If Windows SmartScreen asks whether to trust the file (the binary is not code-signed), choose "More info" and then "Run anyway". Before running it, [check the file against its SHA-256 sum](#how-to-check-the-file-was-not-tampered-with).
2. Wait a few seconds. No installer window appears: the program works in the background. Administrator rights are not needed.
3. A message lists what was done. Click OK.
4. A browser page "Vaultwarden MCP Broker" opens. If nothing opens, start "Vaultwarden MCP Broker" from the Start menu: the installation adds a shortcut there (Start, then Vaultwarden MCP Broker; use "All apps" or search if needed).
5. On the page "Connect the broker", fill in one form: the vault address, your email, and your vault password. Choose how long the broker should not ask for the password on this computer (7 days by default) and click "Sign in to the vault". The broker checks the address first and only then sends the password. If the vault asks for a verification code, enter it.
6. On the second step, "Agents", your agent should show "Connected" or "Found, restart the agent". Close the agent and open it again.
7. Test it: ask the agent to do something with a password from the vault, for example sign in to a site. A request appears on the broker's home page. Read the "What exactly" block to see what the agent is about to do, then click "Allow once". "Deny" refuses.

## How to check the file was not tampered with

The release description lists the SHA-256 checksum. Open PowerShell in the folder with the downloaded file and run `Get-FileHash .\vaultwarden-mcp-broker-windows-x64.exe` (use the actual file name). The value in the `Hash` line must match the checksum in the release description. If it does not match, do not run the file and report it as described in [SECURITY.md](../SECURITY.md).

## Agent requests

- Each request waits 5 minutes for an answer. The countdown turns red for the last 30 seconds. If you do not answer in time, the agent gets a refusal saying that you did not respond, and the event appears in the log.
- When the window is closed or the tab is not visible, the broker shows a Windows notification "An agent is waiting for your answer". Click it and the window opens. On the "Settings" page you can enable a sound and a browser notification.
- "Always allow" is offered only for requests to a website, and only when the agent is verified and the address matches the address of the vault item. Commands, file writes and tools can only be allowed once. You can revoke an "always" decision on the "Permissions" page.
- A yellow banner in a request means that the agent introduced itself in a way the broker could not verify, or that the request address did not match the address of the item. If you did not ask the agent to do this, click "Deny".

## Language

The window, the terminal commands, the installer and the messages the agents receive come in ten languages: English, Russian, Chinese (Simplified), Spanish, Portuguese (Brazil), German, French, Japanese, Korean and Thai. The full list is in [i18n.md](i18n.md).

- **In the window:** open "Settings", then "Language". The default is "System default": the first language of your browser that the broker supports. The choice is saved in the broker, so every window and the terminal use it.
- **In the terminal:** `vaultwarden-mcp-broker settings set language de` saves the language; `--lang de` changes it for one command; the environment variable `VW_MCP_BROKER_LANG=de` sets it for a session. Without any of these the broker follows the language of the operating system, and falls back to English when that language is not supported. `settings set language auto` goes back to the system language.
- Machine-readable output (`--json`, exit codes) does not depend on the language.

## Where to find the program

Start, then Vaultwarden MCP Broker. The shortcut opens the management window; if the broker is not running, it starts by itself. You do not need to enter the vault password for this. The shortcut disappears together with the program on uninstall; running `vaultwarden-mcp-broker.exe` again restores it.

## If the window says "The window is out of date"

The window remembers its sign-in only in the open tab. After refreshing the page, closing the tab, or a long break, close the window and open "Vaultwarden MCP Broker" from the Start menu. You do not need to enter the password for this.

## If the agent says the secret cannot be sent to this address

A secret is bound to the addresses stored in its vault item. Open the item in your vault, add the needed address to the "Website" (URI) field, and repeat the request.

## When an agent cannot find an item

A placeholder that does not resolve is refused with a reason, not with a general "not found". The agent is told the code (`item_not_found`, `field_not_found`, `field_empty`, `item_ambiguous`, `host_not_allowed`, `vault_locked`) and what to do: the closest item names with their ids, the fields the item has, the addresses the item allows. The agent can also call `find_items`, which lists items by a word of the name, the folder, the address or a field name, and gives the placeholders to copy: `{{vw:Exact name}}` and `{{vw:id:<uuid>}}`. Item names, ids, folders, field names and the hosts of the addresses are shown to the agent; values never are, and `find_items` does not ask you.

- A name that differs from the item in case, dashes, spaces or in a typographic character still finds the item when exactly one item matches. When two do, the agent gets both with their ids and never the first.
- An item whose name has a colon or `}}` cannot be written by name; the agent uses `{{vw:id:<uuid>}}`.
- The log shows the reason in words, for example "Item not found: "ivolynkin sudo (Hetzner…"; closest: ivolynkin sudo (Hetzner/corp servers)" (the window, and `vaultwarden-mcp-broker log`).

## Log in, then use the token on an internal host

Many internal services (Metabase, Jira, GitLab, Grafana) answer a login with a session token that is not stored in the vault. The login uses the item's placeholders; the token is not a placeholder, so the next call has nothing that ties it to an address, and the broker refuses a local or private address that no item names (`the destination address is closed`).

Name the item whose URI is the service address in the `destination_item` argument of `http_request`. Example with a Metabase item whose URI is `https://metabase.corp.example`:

1. Login, with placeholders: `http_request` `POST https://metabase.corp.example/api/session` with the JSON `{"username": "{{vw:Metabase (prod):username}}", "password": "{{vw:Metabase (prod):password}}"}`. The answer holds the session token.
2. The work, with the token and the item's name: `http_request` `GET https://metabase.corp.example/api/card/254`, header `X-Metabase-Session: <token>`, `destination_item: "Metabase (prod)"`.

What the broker does with the second call: it asks the vault for the **addresses** of the item (no value is read or sent), checks that the address of the call (scheme, host and port) is one of them, and lifts the block on private addresses for exactly that host and port. Nothing else changes: the response is scrubbed of the values the session knows, a redirect to an address the item does not name is not followed, the cloud metadata addresses stay closed unless the item names them, and the activity log records the call with the item, the decision `uri_match` and the note that no secret was substituted. The questions are those of a placeholder of the item at that address (none by default). An item without a URI cannot be used this way: add the service address to its "Website" field. The argument exists in `http_request` only; `exec`, `write_file` and wrapped MCP tools do not take a destination from an item.

## What next

- The broker starts together with Windows. When the retention period expires, the page asks for the vault password again. While the vault is locked, agents cannot use items; the top of the page shows "Vault locked".
- To cut off access right now, click "Lock now" on the home page.
- If an agent stops seeing the broker, click "Connect" next to its name on the "Settings" page and restart the agent.
- The "Protection weakened" label on the home page means that the first-use confirmation or the address binding is turned off in the settings. You can turn the protection back on in the same place. In the default mode the switch works at once; with the strict mode on, the operating system asks you first.
- To uninstall the broker: "Settings, Apps, Installed apps, Vaultwarden MCP Broker, Uninstall" (Windows Settings).

If something did not work, click "Copy details for support" on the error page and attach the text to an issue in the project repository. Passwords and codes are never included in this text.

The window's unified vocabulary: [ui-glossary.md](ui-glossary.md).

## If your server has no screen

A server you only reach over SSH (no browser, no desktop) works without the window: everything is done with terminal commands, from a terminal or from a script. For provisioning, containers and services see [headless.md](headless.md); for details and the key transfer scheme, [cli.md](cli.md).

1. Install the broker on the server: `vaultwarden-mcp-broker setup`. No window opens; the command suggests the next step.
2. In the server's terminal: `vaultwarden-mcp-broker unlock`. Enter the vault address, your email, the vault password (input is hidden), a verification code if needed, and how long not to ask for the password.
3. Watch agent requests with `vaultwarden-mcp-broker watch` (convenient in a separate tmux window). When a request arrives, read the card and answer `o` (Allow once), `a` (Always allow, if available), `d` (Deny) or `s` (Skip). These are the English key letters; other languages have their own, and the English ones keep working (see [cli.md](cli.md)).
4. If you would rather not type the password on the server, unlock the vault on your own computer and run `vaultwarden-mcp-broker send you@server`. The server shows an 8-digit code; enter it on your computer. The vault password is not transferred.
5. If the agent asks you to run something on the server ("Ask the user to run `vaultwarden-mcp-broker watch`..."), open a terminal yourself and run the command. Without a terminal, `vaultwarden-mcp-broker approvals` and `vaultwarden-mcp-broker approve <number> once` do the same.
6. Status: `vaultwarden-mcp-broker status`; log: `vaultwarden-mcp-broker log --since 1h`; lock: `vaultwarden-mcp-broker lock`.
