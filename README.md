<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/banner-dark.svg">
  <img alt="Vaultwarden MCP Broker: AI agents use the passwords and tokens from your vault without ever seeing them" src="docs/images/banner-light.svg" width="880">
</picture>

[![ci](https://github.com/jonasasx/vaultwarden-mcp-broker/actions/workflows/ci.yml/badge.svg)](https://github.com/jonasasx/vaultwarden-mcp-broker/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-0F7F8C)](#license)
[![Release](https://img.shields.io/github/v/release/jonasasx/vaultwarden-mcp-broker?include_prereleases&color=0F7F8C)](https://github.com/jonasasx/vaultwarden-mcp-broker/releases)
[![Platform: Windows](https://img.shields.io/badge/platform-Windows%20(Linux%20and%20macOS%20in%20progress)-555)](#status-and-limitations)
[![MCP](https://img.shields.io/badge/MCP-server-2BC6D1)](https://modelcontextprotocol.io)

[**Download**](https://github.com/jonasasx/vaultwarden-mcp-broker/releases) &nbsp;&middot;&nbsp; [**Quick start**](#quick-start-windows) &nbsp;&middot;&nbsp; [**Documentation**](docs/README.md) &nbsp;&middot;&nbsp; [**Security model**](#why-you-can-trust-it)

</div>

**vaultwarden-mcp-broker** lets AI agents (Claude Code, Codex, Qwen Code, [Agent Hub](https://github.com/jonasasx/agent-hub) sessions) use the passwords and tokens from your [Vaultwarden](https://github.com/dani-garcia/vaultwarden) vault. The agent writes a placeholder such as `{{vw:GitHub token}}`. The broker, a local program on your machine, puts the real value into the request at the last step, asks you when it matters, and removes the value from whatever comes back. The password never enters the model's context, the transcript or the logs.

- **One small binary, no `bw` CLI.** It speaks the Bitwarden protocol itself and works with your own vault: no service account, no API key.
- **You stay in control.** Commands, file writes and items without an address wait for your click, with the exact request on the card.
- **Honest about its limits.** It stops mistakes and prompt injection. It does not stop a hostile program running as you; [the list is below](#what-it-does-not-protect-against).

## The problem

An agent that needs a password usually gets it pasted into the chat, an environment variable or a file. From then on the value sits in the transcript, in logs, in tool output and in shell history, and it stays there after the task is done.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/problem-dark.svg">
  <img alt="A password pasted to an agent is copied into the chat transcript, session logs, tool output, and files or shell history" src="docs/images/problem-light.svg" width="860">
</picture>
</p>

## The idea

The agent never holds the secret. It holds a name for it.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/idea-dark.svg">
  <img alt="The agent writes a placeholder; the broker looks up the item, checks or asks, substitutes the value outside the model and scrubs the answer" src="docs/images/idea-light.svg" width="900">
</picture>
</p>

```text
You     Check which issues are assigned to me on GitHub.
Agent   http_request  GET https://api.github.com/issues
                      Authorization: Bearer {{vw:GitHub token}}
Broker  asks you in its window: "Claude Code asks to send a request to api.github.com
        with your password «GitHub token»".   You click: Allow once.
Agent   gets: 200 OK, the list of issues. The token is not in the reply, and an echo of it
        would read [REDACTED:GitHub token:password].
```

Placeholders: `{{vw:item}}` is the item's password; `{{vw:item:field}}` is `username`, `totp` (the current one-time code), `notes`, `uri` or a custom field; `{{vw:id:<uuid>}}` names an item by its id. The agent has four tools: `http_request` (instead of `curl`), `exec` (a command that needs a secret, which becomes an environment variable of that command only), `write_file` (a `.env` or a config with a secret) and `find_items` (the exact names, ids, field names and addresses of the items, no values).

## What it looks like

The window is a page served by the local daemon on `127.0.0.1`. The screenshots come from a demo stand with a fake vault and made-up items (`scripts/screenshots.mjs`). The window and the terminal come in ten languages (see [Languages](#languages)); the screenshots show the English interface. Labels are explained in [docs/ui-glossary.md](docs/ui-glossary.md).

**An agent asks to use a token.** The card shows who, which item, where and what exactly, with a five-minute timer. "Always allow" is offered for this site only.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/ui/request-dark-desktop.png">
  <img alt="Approval card: Claude Code asks to send a request to api.github.com with the password of the item GitHub token; buttons Allow once, Deny, Always allow for api.github.com" src="docs/images/ui/request-light-desktop.png" width="880">
</picture>
</p>

**Warnings are written out in the card.** On the left, the agent calls itself Codex, but the broker found Claude Code running, and the request is a command, so there is no "Always allow". On the right, the request goes to an address that is not the item's own (possible only with the address binding switched off, which the window flags as "Protection weakened"). The window works on a phone-sized screen too.

<table>
<tr>
<td align="center" width="50%">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/ui/request-warning-dark-mobile.png">
  <img alt="Approval card with a yellow warning: the agent introduced itself as Codex, but the process found is Claude Code; the request is a command" src="docs/images/ui/request-warning-light-mobile.png" width="300">
</picture>
</td>
<td align="center" width="50%">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/ui/request-address-dark-mobile.png">
  <img alt="Approval card with a yellow warning: the request address example.com does not match the item address staging.example.com" src="docs/images/ui/request-address-light-mobile.png" width="300">
</picture>
</td>
</tr>
</table>

<details>
<summary><b>More screens</b>: first run, second factor, the activity log, permissions, settings</summary>

<table>
<tr>
<td width="50%" valign="top">

**First run.** One form: the address of your vault, e-mail, vault password, and how long not to ask again.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/ui/wizard-dark-desktop.png">
  <img alt="First-run wizard: vault address, e-mail, vault password and retention period" src="docs/images/ui/wizard-light-desktop.png" width="100%">
</picture>

</td>
<td width="50%" valign="top">

**Second factor.** The authenticator and e-mail codes are supported.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/ui/two-factor-dark-desktop.png">
  <img alt="Verification code form" src="docs/images/ui/two-factor-light-desktop.png" width="100%">
</picture>

</td>
</tr>
<tr>
<td width="50%" valign="top">

**The activity log.** Who used which item, where, and what was decided. No values.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/ui/journal-dark-desktop.png">
  <img alt="Activity log with filters and a table of agent requests and decisions" src="docs/images/ui/journal-light-desktop.png" width="100%">
</picture>

</td>
<td width="50%" valign="top">

**Permissions.** Every "Always allow" in one list, revocable.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/ui/permissions-dark-desktop.png">
  <img alt="List of Always allow decisions with a revoke button" src="docs/images/ui/permissions-light-desktop.png" width="100%">
</picture>

</td>
</tr>
<tr>
<td width="50%" valign="top">

**Settings.** Retention period, protections, signals, connected agents.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/ui/settings-dark-desktop.png">
  <img alt="Settings page" src="docs/images/ui/settings-light-desktop.png" width="100%">
</picture>

</td>
<td width="50%" valign="top">

**Unattended mode (optional).** For a machine where nobody answers. It is off by default and you turn it on yourself, for 1 hour, 24 hours, 7 days or until you turn it off; the banner stays on every page until it is off, and the log marks every call it let through.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/ui/unattended-dark-desktop.png">
  <img alt="The banner Unattended mode is on: agents get secrets without asking you, with the button Turn questions back on, above the settings card with the risk text and the durations" src="docs/images/ui/unattended-light-desktop.png" width="100%">
</picture>

</td>
</tr>
</table>

</details>

## Languages

The window, the terminal commands, the installer and the messages that agents receive come in ten languages: English, Russian, Chinese (Simplified), Spanish, Portuguese (Brazil), German, French, Japanese, Korean and Thai.

- **Window:** Settings, then Language. The default is "System default", the first supported language of the browser.
- **Terminal:** `vaultwarden-mcp-broker settings set language de`, `--lang de` for one command, or the environment variable `VW_MCP_BROKER_LANG=de`. Without them the operating system language is used, then English.

English is the source. The other translations were written without a review by native speakers, and corrections are welcome as pull requests that change one dictionary file. How it works and the glossary: [docs/i18n.md](docs/i18n.md).

## Features

| | |
|---|---|
| 🌐 **HTTP, commands, files** | Placeholders work in `http_request` (URL, headers, body, Basic auth), in `exec` and in `write_file`. |
| ✅ **Confirmations with context** | The card shows the method and path, the command or the file, the agent and a timer. Answers: once, deny, always (for a site only). |
| 🎯 **Bound to the item's address** | A token goes only to the host in the item's URI. A request elsewhere is refused. Redirects drop the credentials. |
| 🔑 **Log in, then work with the token** | A login with placeholders returns a session token that is not in the vault. The next calls name the item with `destination_item`: its URI admits the address (an internal host included), nothing of the item is sent. See [the recipe](docs/user-guide.md#log-in-then-use-the-token-on-an-internal-host). |
| 🔎 **Errors that say why** | A placeholder that does not resolve answers with a code (`item_not_found`, `field_not_found`, `item_ambiguous`, `host_not_allowed`, `vault_locked`) and a hint: the closest item names with their ids, the fields the item has, the addresses it allows. A name that differs in case, dashes or spaces still resolves when one item matches; `find_items` gives the exact names and `{{vw:id:<uuid>}}` placeholders. See [docs/engine.md](docs/engine.md). |
| 🧼 **Output scrubbing** | The response, command output and stderr lose the value in about 40 encodings (percent, base64, hex, JSON, reversed and others). |
| ⏱️ **Key lifetime you choose** | 1 to 30 days, or until restart. The key sits under OS protection and is wiped at the end or on "Lock now". |
| 🧾 **Activity log without values** | Every use is logged: who, which item, where, what was decided; a refused lookup says why ("Item not found: "X"; closest: A, B"). Kept 90 days, filterable, CSV export. |
| 🤖 **Unattended mode (optional)** | For a machine where nobody answers: `approval_mode` is switched to `allow_all` (for 1 hour, 24 hours, 7 days or until turned off) and agents get values without a question. Host binding, the locked vault and scrubbing stay; every call is logged as `allowed_auto`. See the risk below. |
| 🖥️ **Machines without a screen** | Servers, containers and services are a normal deployment: `setup`, `unlock --password-stdin`, `approve`, `settings` and `log` work from scripts and services; `watch` gives a bell and a card in tmux ([docs/headless.md](docs/headless.md)). |
| 🔒 **Strict mode (opt-in)** | `settings set user_verification ask`: the operating system asks you on the screen (Windows Hello, the password prompt, polkit) before the key leaves, a protection is weakened or an agent is let in. For desktops and managed machines, not for servers ([docs/user-verification.md](docs/user-verification.md)). |
| 🔑 **Send the key, not the password** | `send` moves the unlocked state to a remote machine over `ssh`, protected by a one-time 8-digit code. |
| 🔌 **Wraps other MCP servers** | Playwright and others get placeholders substituted in their arguments and their output scrubbed. |
| 🤝 **Several agents** | Claude Code, Codex and Qwen Code are connected by the installer; Agent Hub is added by hand in the hub. |
| 🪟 **Windows today** | Built, tested and checked by hand on Windows. Linux and macOS are being ported ([status](#status-and-limitations)). |
| 📦 **One binary** | Rust, no runtime. Installs per user, without administrator rights. |

## Architecture

```mermaid
flowchart LR
    agent["Agent<br/>Claude Code, Codex, Qwen Code,<br/>Agent Hub: writes placeholders"]

    subgraph proc["Thin client, started by the agent"]
        mcp["broker mcp<br/>http_request, exec, write_file<br/>substitutes and scrubs"]
        wrap["broker wrap<br/>for another MCP server"]
    end

    target["Target<br/>HTTPS API, command, file"]
    other["Other MCP server<br/>for example Playwright"]

    subgraph daemon["Daemon: one per user, holds the unlocked vault"]
        gate["Policy gate<br/>address binding, approvals"]
        vault["Vault key<br/>OS-protected, time-limited"]
        audit[("Audit log<br/>no values")]
    end

    vw["Vaultwarden server<br/>end-to-end encrypted"]
    ui["Management window<br/>browser on 127.0.0.1<br/>or terminal: unlock, watch"]
    remote["Daemon on a machine<br/>without a screen"]

    agent -->|"stdio MCP"| mcp
    agent -->|"stdio MCP"| wrap
    mcp -->|"value of one field,<br/>after the check"| target
    wrap --> other
    mcp <-->|"IPC"| gate
    wrap <-->|"IPC"| gate
    gate --> vault
    gate --> audit
    vault <-->|"sync, no bw CLI"| vw
    ui <-->|"you answer requests"| gate
    vault -. "send / receive over ssh:<br/>the key, not the password" .-> remote
```

The MCP clients that agents start are thin. They never receive the vault password or the vault key; the daemon gives a client the value of one field of one item, and only after the client check and the policy gate. More: [docs/daemon.md](docs/daemon.md).

### One call, step by step

```mermaid
sequenceDiagram
    autonumber
    participant A as Agent (model)
    participant C as Broker client
    participant D as Daemon
    actor U as You
    participant S as Target service

    A->>C: http_request with {{vw:GitHub token}}
    Note over A,C: only the placeholder exists here
    C->>D: resolve: item, field, address, what exactly
    Note over D,U: a request to the item's own address needs no click,<br/>to another address it is refused
    D->>U: card in the window or in the terminal (no values)
    U-->>D: Allow once
    D-->>C: the value of that one field
    rect rgba(43, 198, 209, 0.18)
        Note over C,S: the value exists here, and only here
        C->>S: GET /user with the real token
        S-->>C: response, which may echo the token
    end
    C->>C: scrub about 40 encodings of the value
    C-->>A: response with [REDACTED:GitHub token:password]
    D->>D: audit entry: who, what, where, decision
```

## Why you can trust it

Trust here means checkable claims, not a promise. The design, the threat model and the accepted risks are written down in [docs/daemon.md](docs/daemon.md) and [docs/trusted-user.md](docs/trusted-user.md); the code is small enough to read.

The model is a trusted same-user one: the broker keeps the secret values out of the agent's context, transcripts, logs and tool output, and it does not try to defend the vault against a process that runs as you, because nothing can. What an agent may do with the broker's own interfaces is governed by its instructions and by the approvals. Every settings change, answer and key export is written to the activity log with its caller. The opt-in strict mode adds a question on the screen.

| What is protected | How | The limit |
|---|---|---|
| The value in the model's context, transcripts, logs | Placeholders in, scrubbing out (~40 encodings, plus fuzzy matches for long values) | Scrubbing catches mistakes and accidental leaks. A command that is allowed to run can transform the value (ROT13, base32) and slip it past |
| Sending a token to the wrong host | Binding to the item's URI: scheme, host and port; subdomains only with `*.`; no `https` to `http` downgrade; private ranges and cloud metadata blocked; redirects drop credentials | A request to the right host may use any method, including `DELETE`. Items without an address, or with binding off, ask instead. A call that names an item with `destination_item` carries no value of it: the item's URIs are the only authority for the address, and the token the server gave is not tracked, so the call is never redirected to an address those URIs do not admit |
| Use without your knowledge | Commands, files and wrapped tools ask (unless the unattended mode is on); "Always allow" exists only for a site; a card shows what exactly will run; every answer and every mode change is in the activity log with its caller | You have to read the card. The questions are a workflow control for the agent's behaviour: a process of yours that can run the broker's commands can answer them too |
| The vault password and key | Only the daemon holds them; the password is never saved; the key is stored under OS protection (DPAPI) for the period you choose | While unlocked, the key lives in the daemon's memory |
| The window and approvals | The window listens on `127.0.0.1` only, checks `Host` and `Origin`, and signs in with a one-time token; the session lives in the tab's memory and a header, not in a cookie. Who opened the window is written to the activity log (the agent seen among the parents is named) | In the default mode the window opens for any process of yours, an agent's included. The strict mode refuses a window that an agent opened, a hint that a detached process gets around, and asks you on the screen for the answers that let an agent in |
| The key and the settings that weaken protection | The key is sent to another computer only by `send`, the protections that weaken (the unattended mode, `bind_host`, retention, updates, the server address) are settings, and each is written to the activity log with the way in and the caller. In the **strict mode** (`user_verification = ask`, opt-in, or pinned by an administrator's `policy.json`) the **operating system asks you on the screen** (Windows Hello, the password prompt of macOS, polkit; a dialog with a code where the system has only that) before any of them, and the answer comes to the daemon, not through a program that an agent could run. A machine with no screen refuses what it would ask | Without the strict mode a process of yours can change these settings and send the key: it can read the key store anyway. The dialog with a code of the strict mode is the weak one: a program of yours that can see and drive the screen can answer it; Hello, the password prompt and polkit are the strong ones. [docs/trusted-user.md](docs/trusted-user.md), [docs/user-verification.md](docs/user-verification.md) |
| Updates and downloads | SHA-256 and attestation for each release. The program checks for a new version itself and installs it only if the manifest carries a valid Ed25519 signature of the release key built into the program, is not expired, is not older than the installed version, and the downloaded file matches the size and SHA-256 in it ([docs/releasing.md](docs/releasing.md)). A new version that does not start is replaced by the old one | The release key is a single point of trust: whoever holds it can ship code. Binaries are not code-signed yet. A check shows GitHub your IP address |
| Secrets in code and tests | Zeroizing types that print `[REDACTED]`; `vwclient` forbids `unsafe`; no real secrets in the repository; tests run against a fake Vaultwarden | |

### What it does not protect against

- **A hostile process that runs as the same operating-system user.** It can read the saved key with its entropy (DPAPI binds it to the account, not to the program; the Keychain, the Secret Service and the kernel keyring answer the same user), the program file and the data folder, and reach the vault without the broker. No setting of the broker changes that, the strict mode included: it closes the paths through the broker, not the key store. An agent is such a process when it can run a shell. What an agent does is governed by its instructions and by the approvals, which control the agent's behaviour but are not a barrier against your own processes. If that matters, run the agent as another operating system user, in a container or in a virtual machine, and use the strict mode on a machine with a screen ([docs/trusted-user.md](docs/trusted-user.md), [docs/daemon.md](docs/daemon.md#threat-model-and-limits)).
- **An agent that changes the settings or answers its own request.** In the default mode nothing stops an agent that can run the `vaultwarden-mcp-broker` commands from turning the unattended mode on, switching host binding off, answering "Allow once" or sending the key: these are the same operations that you do, and every one is in the activity log with its caller. Host binding, output scrubbing and the private-range blocks stay on for every call that the broker handles.
- **The unattended mode, once it is on.** It is off by default. While it is on, any agent and any text an agent reads (prompt injection) can pull every secret the vault holds, and you see it only in the activity log afterwards. Items without an address are not bound to any host. Keep it for machines and times where that is acceptable, and prefer a limited duration ([docs/unattended-mode.md](docs/unattended-mode.md)).
- **A command you allowed.** "Allow once" for `exec` or `write_file` reveals the value to that command.
- **No independent security audit yet.** Findings are welcome: see [SECURITY.md](SECURITY.md).
- **No code signing yet.** Windows SmartScreen asks for confirmation; verify the checksum.
- **A copy of the saved key** taken before you lock stays valid until the retention period ends or the server revokes the session.

## How it compares

| | Paste the secret into the chat | Env var, or `bw` in the agent's shell | Password-manager MCP that returns values | **This project** |
|---|---|---|---|---|
| Value reaches the model's context | Yes | Yes, if the agent prints the variable or the command output | Yes: the value is the tool result | No: the agent holds a placeholder |
| A person confirms the use | No | No | Only the agent client's own tool prompt | Yes, for commands, files and unbound items |
| Bound to the service's address | No | No | Usually not | Yes, to the item's URI |
| Output is scrubbed | No | No | No | Yes, ~40 encodings |
| Local audit of each use | No | No | Depends on the server | Yes, without values |
| Works with your own vault, no service account | Not applicable | Yes, but the session key sits in the agent's environment | Varies: some need a service account or an API key | Yes: you unlock with your own login |

This describes how each approach generally works; individual tools differ. The broker is also not magic: see the limits above.

## Quick start

1. Download the file for your system from the [releases page](https://github.com/jonasasx/vaultwarden-mcp-broker/releases): `vaultwarden-mcp-broker-windows-x64.exe`, `vaultwarden-mcp-broker-linux-x64`, `vaultwarden-mcp-broker-macos-arm64` (Apple silicon) or `vaultwarden-mcp-broker-macos-x64`. The files are not code-signed yet, so Windows SmartScreen and macOS Gatekeeper ask for confirmation. Check the release's checksum and attestation as described in [docs/releasing.md](docs/releasing.md#verifying-a-download). Check the checksum and attestation first ([how](docs/releasing.md#verifying-a-download)).
2. Windows: double-click it, or run it with the `setup` argument. Linux and macOS: `chmod +x <file>`, then `<file> setup`. It installs for the current user without administrator rights: copies itself (Windows `%LOCALAPPDATA%\Programs\vaultwarden-mcp-broker`, elsewhere `~/.local/bin`), starts the daemon, adds autostart (the `Run` key; a systemd user unit or an XDG autostart entry; a LaunchAgent) and a menu entry (Start menu, `.desktop` launcher; none on macOS), and connects the agents it finds. `setup --dry-run` prints the plan and changes nothing. The first-run window asks how requests are handled ("Ask me for every request", preselected, or "Never ask me"); `setup --approval-mode ask|allow_all [--for 1h|24h|7d|forever]` sets it at install time (without `--for` the unattended mode has no end), and `setup --update-policy notify|auto|off` sets the update policy; both work with no screen, no terminal and no prompt, so a provisioning script can use them. In the strict mode they ask you on the screen. An update keeps the chosen mode and its end. Details: [docs/install.md](docs/install.md), [docs/unattended-mode.md](docs/unattended-mode.md).
3. A page opens in your browser. Enter the address of your vault, your e-mail and the vault password. The password goes only to your server.
4. Restart your agents so that they pick up the MCP server `vaultwarden-mcp-broker`.
5. Ask an agent to use a password from the vault, for example: "call `https://api.example.com/v1/me` with the token from the item `Example API`". Answer the card, if one appears.

An item that has an address (its "Website" field) is used without a click for requests to that address and refused for any other. An item without an address asks every time. Add the address to the item when you want hands-off use.

<details>
<summary><b>On a machine without a screen</b> (SSH, a server, a container, a service)</summary>

Everything the window does is available as commands: unlock, answer requests, the activity log, settings. They work from a terminal, a script, a service or an agent's shell, and nothing asks for a screen ([docs/headless.md](docs/headless.md)). `watch` rings a bell and shows each request as a card; keep it in a tmux window. Without a terminal use `approvals` and `approve <number> once`. The keys for the answers are `o`, `a`, `d`, `s` (once, always, deny, skip) in English; other languages have their own letters and the English ones keep working.

<p align="center"><img alt="Terminal: vaultwarden-mcp-broker watch shows a request card for the item GitHub token; the person answers once; a second request to run a command is denied" src="docs/images/terminal-watch.svg" width="720"></p>

```text
vaultwarden-mcp-broker setup        # on the server: installs, connects the agent, opens no window
vaultwarden-mcp-broker unlock       # asks for the address, e-mail, vault password, 2FA code, retention
                                    # from a script: printf '%s\n' "$PW" | vaultwarden-mcp-broker unlock --password-stdin
vaultwarden-mcp-broker watch        # the queue of requests
vaultwarden-mcp-broker send me@server --days 3   # or unlock on your laptop and send the key
```

`send` runs `receive` on the server over `ssh`. The server prints an 8-digit code; you type it on the laptop. The key travels encrypted with a key derived from that code (Argon2id, AES-256-GCM); the vault password is not transferred. Details and the residual risks: [docs/cli.md](docs/cli.md).

<p align="center"><img alt="Terminal: vaultwarden-mcp-broker unlock asks for the vault address, e-mail, retention period and the vault password, then reports Unlocked until a date" src="docs/images/terminal-unlock.svg" width="720"></p>

</details>

<details>
<summary><b>Wrap another MCP server</b> (for example the browser tools of an agent)</summary>

`vaultwarden-mcp-broker agents wrap claude-code:playwright` puts the broker in front of that server. Placeholders in the arguments of its tools are substituted, and everything it returns is scrubbed; the agent can then fill a login form with `{{vw:Staging API:password}}` without seeing the password. `agents wrap` without an argument lists the candidates, `agents unwrap <agent:server|all>` restores them. It is off by default. A wrapped tool always asks, and "Always allow" is not offered for it. Details: [docs/install.md](docs/install.md).

</details>

<details>
<summary><b>FAQ</b></summary>

**Does the agent ever see my password?** Not through the broker's tools: the agent writes a placeholder and receives scrubbed output. The agent's own shell is a different matter: an agent that can run commands as you can also read your files. The broker removes the *need* to hand secrets to the model; it does not sandbox the agent.

**What happens if the agent is prompt-injected?** It can ask for any item by name, but a request to a host that is not the item's address is refused, a command or file write shows you exactly what will run, and "Always allow" is not offered for them. You are the check, and the card is made for that. A confirmed command can still leak the value.

**Which Vaultwarden versions work?** Tested against Vaultwarden 1.37.x, including live tests against 1.37.5. Other versions are not tested.

**Does it work with Bitwarden cloud or the official Bitwarden server?** Not tested. The protocol is the same family, so it may work; do not rely on it. SSO login, WebAuthn, Duo and YubiKey second factors are not supported; TOTP and e-mail codes are.

**Does it write to my vault?** No. It reads and decrypts items; there is no write path.

**Where is the key kept, and for how long?** In the daemon's memory and, if you choose a period, in an encrypted file under OS protection (DPAPI on Windows). 1 to 30 days or until restart; "Lock now" wipes it at once. The vault password itself is never stored.

**Can I use it on Linux or macOS?** It compiles, but those code paths are not finished; see the status below.

</details>

## Status and limitations

- Windows, Linux and macOS are built and tested by the CI on every push (format, `clippy -D warnings`, the test suite). By hand the program was run on Windows 11 and on Ubuntu 24.04 (WSL: the installer, the daemon, the kernel keyring); macOS is covered by the CI only. Not tried by hand anywhere: the real macOS Keychain and a real Secret Service (the CI runners have neither; the tests use the kernel keyring and a key kept in memory or in a file), the window in a desktop session on Linux and macOS (`xdg-open`, `open`, the launcher), and the start at login through systemd, XDG autostart and launchd.
- Binaries are not code-signed yet. The program tells you about a new version and installs it on your click by default (`notify`; `auto`, installing by itself, is an explicit choice, and `off` does not look). A new version is verified with the Ed25519 signed manifest; the flow is tested end to end against a local release server with a test key, but no real release has been installed through it yet: the first real update will be the first run against GitHub. An install never starts while a request waits for an answer, and when the key is kept in memory only (retention 0) it waits for your consent, because the restart locks the vault.
- Tested against Vaultwarden 1.37.x. Other Bitwarden-compatible servers may work. Not supported: WebAuthn, Duo and YubiKey second factors, SSO login, writing to the vault.
- The Agent Hub integration is tested against a fake hub directory and registry cache, not against a running hub.
- The interface and the terminal messages come in ten languages. English is the source; the other nine translations were not reviewed by native speakers. The documentation is in English.
- The project is young and has had no independent security audit.

## Roadmap

- [ ] Linux and macOS support (in progress)
- [x] Interface in ten languages (English, Russian, Chinese, Spanish, Portuguese, German, French, Japanese, Korean, Thai)
- [x] Automatic updates verified with the signed manifest (`update`, `update --check`, `rollback`, the Updates section of the window)
- [ ] Code signing of Windows binaries
- [x] An opt-in strict mode: the operating system asks on the screen (Windows Hello, the password prompt, polkit) before the key leaves or a protection weakens
- [ ] A key held outside the reach of the user's own processes (a TPM or a hardware key bound to Windows Hello, a service under a separate account)

## Documentation

| | |
|---|---|
| [User guide](docs/user-guide.md) | Install, connect the vault and the agents, answer requests, troubleshooting |
| [Terminal mode](docs/cli.md) | The commands, the key transfer scheme |
| [Running without a screen](docs/headless.md) | Servers, containers and services: install, unlock, approvals and settings from scripts |
| [The trusted same-user model](docs/trusted-user.md) | What the broker protects, what it does not, what is journalled |
| [Strict mode](docs/user-verification.md) | The opt-in question on the screen: what is asked, the limits |
| [Daemon and threat model](docs/daemon.md) | Key lifetime, policy gate, approvals, known limits |
| [Install and uninstall](docs/install.md) | What the installer writes and changes, agents, wrapping |
| [Releasing](docs/releasing.md) | How a release is built, signed and verified |
| [Agent Hub](docs/agent-hub.md) | Using the broker from Agent Hub |
| [Languages](docs/i18n.md) | The ten languages, the dictionaries, the glossary, how to add a language |
| [All documents](docs/README.md) | Engine, client, window API, glossary |

## Contributing

Bug reports, questions and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). Build from source: `cd ui && npm ci && npm run build`, then `cargo build --release --locked -p broker`. For a security problem, do not open a public issue: see [SECURITY.md](SECURITY.md). The map of the code for people and for coding agents is in [AGENTS.md](AGENTS.md).

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

## Acknowledgements

[Vaultwarden](https://github.com/dani-garcia/vaultwarden) and [Bitwarden](https://bitwarden.com), whose open protocol makes this possible; the official Bitwarden SDK test vectors that keep the client honest; the [RustCrypto](https://github.com/RustCrypto) crates for AES, HMAC, PBKDF2, Argon2 and RSA; [Model Context Protocol](https://modelcontextprotocol.io); [Base UI](https://base-ui.com), [React](https://react.dev) and [Tailwind CSS](https://tailwindcss.com) for the window.
