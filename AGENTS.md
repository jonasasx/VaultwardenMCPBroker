# AGENTS.md

Instructions for AI coding agents (and a quick map for people) working in this repository.

## What this is

`vaultwarden-mcp-broker`: a single Rust binary that lets AI agents use passwords and tokens from a Vaultwarden vault without seeing them. The agent writes placeholders such as `{{vw:item:field}}`; the broker substitutes the value at the last step and scrubs it from the output. Windows, Linux and macOS are supported; the CI runs the same checks on all three.

## Layout

Cargo workspace, crates in `crates/`:

| Crate | Role |
|---|---|
| `vwclient` | Vaultwarden/Bitwarden protocol client: login, KDF, decryption, sync. No `bw` CLI. `forbid(unsafe_code)`. |
| `engine` | Placeholders, output scrubbing, approvals, audit, the tools `http_request`, `exec`, `write_file`, `find_items`, the item lookup (`lookup.rs`), the MCP server and the `wrap` shell for other MCP servers. |
| `daemon` | Holds the unlocked vault and its key lifetime, the policy gate, approvals, IPC for clients, the management window over HTTP on 127.0.0.1, the opt-in strict mode (`verify.rs`: with `user_verification = ask` the operating system asks the person on the screen before the key leaves or a protection is weakened, `docs/user-verification.md`; the default model is `docs/trusted-user.md`). |
| `i18n` | Embedded dictionaries and language selection for the terminal, installer, daemon and engine texts: ten languages, English source (`locales/<id>/<namespace>.json`), see `docs/i18n.md`. Library code never detects the language; entry points call `set_language`. |
| `cli` | Terminal commands, with or without a screen and a terminal (`docs/headless.md`): `unlock`, `watch`, `approvals`, `approve`, `log`, `decisions`, `settings`, `send`, `receive`. |
| `installer` | Per-user installation without administrator rights: copy, autostart, uninstall entry, Start menu shortcut, connecting agents through their CLIs, wrapping, the automatic update (`update.rs`: fetch, verify, download; `lifecycle.rs`: replace, restart, rollback). |
| `broker` | The binary `vaultwarden-mcp-broker` (subcommands `mcp`, `wrap`, `daemon`, `setup`, `update`, `rollback`, `uninstall`, `agents`, the terminal commands). |

Other directories: `ui/` (React 19 + Vite + Tailwind v4, the management window; the daemon embeds `ui/dist`), `release/` (manifest signing and verification scripts, public keys), `docs/` (design and operation notes in English; `docs/trusted-user.md` is the security model, `docs/headless.md` the operation without a screen, `docs/i18n.md` the ten interface languages), `scripts/` (`verify-cross-session.ps1`: daemon and clients in different Windows sessions, see `docs/sessions.md`), `assets/icon/`, `.github/workflows/` (CI and release).

## Commands

```text
cd ui && npm ci && npm run build                       # needed before building the daemon with the real window
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --no-fail-fast                  # takes minutes; installer tests need the examples built by the workspace run
cd ui && npm run lint && npm test                      # UI checks; npm run e2e for Playwright against the mock daemon
python -m unittest discover -s release/tests -v        # release scripts (pip install -r release/requirements.txt)
cargo build --release --locked -p broker               # the only way to build a release binary
```

Use a separate target directory if other builds run on the machine (`CARGO_TARGET_DIR`). Temporary files of the tests go to `VW_MCP_BROKER_TMP`, by default a folder in the system temp directory.

## Security rules

- A secret value never goes into a log, an error text, the audit trail, a parent environment variable or a file. Use the zeroizing types; their `Debug` and `Display` print `[REDACTED]`.
- Do not add real secrets, accounts, hosts or personal data to code, tests, docs or fixtures. Use `example.com`, `vault.example.test` and obviously fake values.
- Tests do not use a real Vaultwarden. Live tests are behind the `live` feature and are run by a human who types the password.
- Never build a release binary with `--workspace`, `--all-targets` or `--features`: the `dev-env` feature enables debug environment switches (`VW_MCP_BROKER_*`) that a shipped binary must not read. `build-info` must print `release`.
- Do not weaken a protection (host binding, approval on first use, output scrubbing, window-opening checks, path deny lists of `write_file`) without a test that fails when the protection is removed, and a note in `docs/`.
- The default model is the trusted same-user one (`docs/trusted-user.md`): in `user_verification = off` nothing refuses by the identity of the caller (a terminal flag, a process name, an agent among the parents, a window session) and every settings change, answer, key export and program replacement is journalled with its caller. Do not add a refusal that depends on who calls, and do not make a command need a screen or a terminal (`docs/headless.md`). In the strict mode (`ask`, opt-in or pinned by `policy.json`) the terminal flag, the process name and the window session are hints, never the authority: anything that hands out key material or weakens a protection goes through `Verifier::require` (`crates/daemon/src/verify.rs`, switch `App::strict`) and fails closed. A code that a dialog shows is never in an answer, a log or the audit trail. Programs that a backend starts are named by an absolute path, never through `PATH`.
- Keep `unsafe` confined to the existing modules (`cli/src/term.rs` (the terminal width on Unix, the console on Windows), `daemon/src/sys.rs`, `daemon/src/hello.rs` (Windows Hello), `engine/src/proc.rs`, `engine/src/ownacl.rs`, `installer/src/console.rs`, `installer/src/shortcut.rs`, `i18n/src/oslang.rs` (the user interface language on Windows)), each block with a `SAFETY` comment. `vwclient` and `broker` forbid it, the other crates deny it by default.
- The code that talks to the operating system is split by `cfg` (`windows`, `target_os = "linux"`, `target_os = "macos"`); every platform builds and tests in CI. Tests never touch the real key store of the user: the keys stay in memory or in a file (`VW_MCP_BROKER_KEY_STORE`).
- Do not start or install anything on the user's real machine from tests: installer tests use sandbox directories, a test registry root and fake agent CLIs.

## Conventions

- Rust edition 2024. Lints are strict (`clippy -D warnings`); no `unwrap`/`expect` in library code of `vwclient`.
- User-facing texts in the window, the terminal and the agent-facing error messages follow `docs/ui-glossary.md` and live in the dictionaries (`ui/src/i18n/messages`, `crates/i18n/locales`): English is the source, every language has exactly the keys of English (tests check it). No text a person reads is hardcoded in code; machine-readable output (`--json`, codes, audit fields) never depends on the language. Details: `docs/i18n.md`.
- Commit messages: English, short imperative first line. Do not add co-author trailers for tools.
- Keep changes small and tested. Update `docs/` when behaviour or the contract of the window API (`docs/daemon-api.md`) changes.
