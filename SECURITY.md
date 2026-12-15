# Security policy

## Reporting a vulnerability

Please do not open a public issue for a security problem.

Report it privately through GitHub: open the **Security** tab of this repository, choose **Report a vulnerability** and fill in the form (GitHub Security Advisories). Include:

- what you found and which component it affects (daemon, engine, installer, window, release scripts);
- the version (`vaultwarden-mcp-broker version`) and the operating system;
- steps to reproduce, or a proof of concept;
- the impact as you see it.

Do not include real passwords, tokens or vault data in the report.

You can expect an acknowledgement within a few days. The project is maintained by one person in spare time, so a fix may take longer; you will get a status update at least every two weeks until the report is closed. Coordinated disclosure is preferred: please give a reasonable time to ship a fix before publishing details. Credit is given in the advisory unless you ask otherwise.

## Supported versions

Only the latest release receives security fixes. Until a 1.0 release there are no maintenance branches.

## Scope and known limits

The threat model, the accepted risks and the limits of the protection are described in [docs/daemon.md](docs/daemon.md), [docs/trusted-user.md](docs/trusted-user.md) and [docs/engine-rust.md](docs/engine-rust.md). The default model trusts the operating system user that runs the broker: the broker does not protect a secret from a hostile process of that user, which can read the key store and the vault without the broker.

**Out of scope (known limits, not vulnerabilities):**

- a hostile process of the same operating-system user that reads the saved key, the data folder or the memory of the daemon, replaces the program file or edits `settings.json` together with its checksum key;
- an agent that runs as that user and, in the default mode (`user_verification = off`), uses the broker's own interfaces as a person does: turns the unattended mode on, switches `bind_host` off, answers "Allow once", sends the key with `send`, opens the window, replaces the program with `update --from <file> --sha256 <hash>`. These actions are open by design and journalled with their caller;
- the documented effect of the unattended mode (`approval_mode = allow_all`): it removes the approval question on purpose, so "an agent got a secret without a question while the mode was on" is not a vulnerability;
- the weakness of the challenge dialog of the strict mode against a program that can see and drive the screen ([docs/user-verification.md](docs/user-verification.md), "Limits").

**In scope:**

- a secret value that reaches the agent, a log, an error text, the audit trail or the environment through the broker's tools: a bypass of output scrubbing (the encodings, the fuzzy match), of the host binding of an item with URIs, of the private-range, cloud-metadata and redirect rules, of the `write_file` deny lists, or of the TLS rules;
- a bypass of the integrity detector of `settings.json` and `decisions.json` (a crude edit that is not found at the start), and of the locked-vault refusal;
- a flaw in the web hygiene of the management window (the `Host` and `Origin` checks, the session header, the one-time token) that lets a page in a browser reach it;
- in the strict mode, or on a machine where the administrator's `policy.json` pins it: any way to make a sensitive operation (the key export, a weakening setting, an answer "allow", the program replacement from a file) succeed without the answer of the person on the screen, a code of a dialog that appears in an answer, a response or the audit trail, or a machine that is made unable to ask and then falls back to the hints ([docs/user-verification.md](docs/user-verification.md));
- in the unattended mode: the host binding of an item with URIs bypassed, a timed mode that does not end (a clock put back across a restart is a known limit), or an edit of `settings.json` that keeps the mode on ([docs/unattended-mode.md](docs/unattended-mode.md));
- the update signing keys, the release workflow and the verification scripts (`release/`): see [docs/releasing.md](docs/releasing.md).
