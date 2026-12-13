# Contributing

Thank you for looking at the project. Bug reports, questions and pull requests are welcome. For security problems see [SECURITY.md](SECURITY.md) and do not open a public issue.

## Build

Requirements: Rust (the toolchain version used by CI is `RUST_TOOLCHAIN` in `.github/workflows/ci.yml`), Node.js 22 or newer. The full test run works on Windows, Linux and macOS (the CI runs all three); a developer on Windows can reproduce the Linux run in WSL. On Linux a machine without a desktop session is enough: the tests use the kernel keyring and files, never the Secret Service.

```text
cd ui && npm ci && npm run build        # the window; the daemon embeds ui/dist
cd ..
cargo build --release --locked -p broker
```

The release binary is built only this way: never with `--workspace`, `--all-targets` or `--features`, because the debug switches of the `dev-env` feature must not reach a shipped binary. `vaultwarden-mcp-broker build-info` prints `release` for a correct build.

## Checks before a pull request

```text
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --no-fail-fast
cd ui && npm run lint && npm test
python -m unittest discover -s release/tests -v      # needs: pip install -r release/requirements.txt
```

The interface tests against a mock daemon run with `cd ui && npm run e2e` (Playwright; browsers are installed on first use). The layout of the repository and the crates is described in [AGENTS.md](AGENTS.md).

## Secrets in code and tests

The project handles passwords, so these rules are strict:

- Never commit a real secret: a password, token, key, vault export, session file, or a personal address or host. Use fake values (`example.com`, `vault.example.test`, `SPIKE-...`, `test-password`).
- Tests must not need a real Vaultwarden account. Tests against a real server are behind the `live` feature and ask a human for the password at run time; do not add them to CI.
- A secret value must never end up in a log, an error message, the audit trail, an environment variable of the parent process or a file. Secret buffers use `zeroize` and types whose `Debug` and `Display` print `[REDACTED]`.
- Keep `unsafe` out of the crates that forbid it (`vwclient`, `broker`). The few `unsafe` modules (`term`, `sys`, `proc`, `ownacl`, `console`, `shortcut`) stay small and every block has a `SAFETY` comment.
- A change that weakens a protection (the host binding, the approval for a first use, output scrubbing) needs a test that fails without the protection, and an entry in the docs.

## Images in the README

The screenshots, the diagrams and the terminal pictures are generated, so they can be retaken after the interface changes (for example after the English localization). Everything runs on made-up data; nothing real is involved.

```text
cd ui && npm ci && cd ../scripts && npm ci && cd ..
node scripts/screenshots.mjs                 # docs/images/ui/*.png from a demo stand (add --locale en-US after localization)
node scripts/make-diagrams.mjs               # banner, problem and idea pictures, social preview source
node scripts/make-social.mjs                 # docs/images/social-preview.png
CAPTURE_DIR=docs/images/terminal cargo test -p cli --test capture -- --ignored
node scripts/terminal-svg.mjs                # docs/images/terminal-*.svg from the captured transcripts
```

## Pull requests

- One topic per pull request, with tests for new behaviour and for each fixed bug.
- Describe what changed and why; link the issue if there is one.
- Commit messages in English, a short imperative first line.
- Keep user-facing texts consistent with the glossary in [docs/ui-glossary.md](docs/ui-glossary.md).
- By submitting a contribution you agree to license it under the terms of the project: MIT or Apache-2.0, at the user's option.
