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

The threat model, the accepted risks and the limits of the protection are described in [docs/daemon.md](docs/daemon.md) and [docs/engine-rust.md](docs/engine-rust.md). In short, the broker does not protect a secret from an agent that is hostile and runs as the same operating-system user. Reports that rely on that are known limits, not vulnerabilities, unless they show that a documented defence does not work.

The unattended mode (`approval_mode = allow_all`) removes the approval question on purpose, so "an agent got a secret without a question while the mode was on" is its documented effect, not a vulnerability. Reports that an agent can switch the mode on, send the key away (`send`) or weaken another protection without an answer of the person on the screen of the computer ([docs/user-verification.md](docs/user-verification.md)), that the answers to requests fall back to the hints on a machine an agent made unable to ask, that an edit of `settings.json` keeps it on, that a timed mode does not end (a clock put back across a restart is a known limit), or that the host binding of an item with URIs is bypassed in it are in scope ([docs/unattended-mode.md](docs/unattended-mode.md)).

Reports about the update signing keys, the release workflow and the verification scripts (`release/`) are in scope; see [docs/releasing.md](docs/releasing.md).
