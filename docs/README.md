# Documentation

| Document | What it covers |
|---|---|
| [user-guide.md](user-guide.md) | Getting started for end users: install, connect the vault, connect agents, answer requests, troubleshooting, headless servers. |
| [install.md](install.md) | Per-user installation, agent connection, updates and uninstall in detail. |
| [trusted-user.md](trusted-user.md) | The trusted same-user model: the decision, what `user_verification` does, what stays in both modes, the audit trail, where the code is. |
| [headless.md](headless.md) | Servers, containers, services and machines without a screen: install, unlock, approvals and settings from scripts. |
| [user-verification.md](user-verification.md) | The opt-in strict mode (`user_verification = ask`): what the operating system asks on the screen (Windows Hello, the password prompt, polkit, a dialog with a code), what is asked, the limits, the administrator's pin. |
| [unattended-mode.md](unattended-mode.md) | The unattended mode (`approval_mode = allow_all`): what it removes and keeps, who may switch it and for how long, the end of a timed mode, the audit marker. |
| [cli.md](cli.md) | Terminal commands: `unlock`, `watch`, `approve`, `send`, `receive` and others; they work with or without a screen and a terminal. |
| [ui.md](ui.md) | Design and behaviour of the management window (React app embedded in the daemon). |
| [ui-glossary.md](ui-glossary.md) | Glossary of interface terms (English term first, the Russian term, usage rules). |
| [i18n.md](i18n.md) | The ten languages, where the dictionaries live, how to choose the language, the glossary, how to add a language. |
| [daemon.md](daemon.md) | The daemon: unlocked vault and key lifetime, policy gate, approvals, IPC, saved sign-in, settings. |
| [daemon-api.md](daemon-api.md) | HTTP API of the management window on 127.0.0.1: endpoints, errors, authentication. |
| [engine.md](engine.md) | Engine behaviour: placeholders, output scrubbing, policy, `http_request`, `exec`, `write_file`, MCP server, `wrap` (written from the first, Go, implementation). |
| [engine-rust.md](engine-rust.md) | The current Rust engine (`crates/engine`): architecture and differences from `engine.md`. |
| [vwclient.md](vwclient.md) | Vaultwarden/Bitwarden protocol client: what is supported and what is not (written from the first, Go, implementation). |
| [vwclient-rust.md](vwclient-rust.md) | The current Rust client (`crates/vwclient`): architecture and differences from `vwclient.md`. |
| [sessions.md](sessions.md) | Sessions. |
| [agent-hub.md](agent-hub.md) | Using the broker from [Agent Hub](https://github.com/jonasasx/agent-hub): the manual connection step, the ready entry, how the state is read, how the hub appears in approvals, limits. |
| [releasing.md](releasing.md) | How a release is built, signed and published; update manifest trust; key rotation. |
