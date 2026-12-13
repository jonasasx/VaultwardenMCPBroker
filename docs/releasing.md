# Releasing

How a release is built, signed and published on GitHub Actions, how the updater can trust it, and what to do when a key or a platform needs attention.

Files: `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `.github/dependabot.yml`, `deny.toml`, `release/` (scripts, tests, public keys).

## Overview

```text
git tag vX.Y.Z && git push origin vX.Y.Z
        |
        v
  build (matrix)   windows-x64 | linux-x64 | macos-arm64 | macos-x64        no secrets
        |             UI build -> cargo build --release --locked -p <package>
        |             `build-info` must print "release"; binary version == tag
        v
  sign-windows / sign-macos   optional, off by default                       code-signing secrets
        v
  publish   (environment `release`: manual approval)                         UPDATE_SIGNING_KEY
        - SHA256SUMS, latest.json, latest.json.sig (Ed25519)
        - verify the manifest and every file the way the client does
        - build-provenance attestation of the binaries and the manifest
        - GitHub Release (draft -> published after all assets are up)
        - download the published release and verify it again
```

`ci.yml` runs on every push and pull request: `cargo fmt --check`, `clippy -D warnings`, `cargo test --workspace --no-fail-fast`, `cargo audit`, `cargo deny`, UI lint, unit tests and build, and the tests of the release scripts. It also runs weekly, because advisories appear without code changes.

A release build is made only one way: UI first (`cd ui && npm ci && npm run build`), then `cargo build --release --locked -p broker`. Never `--workspace`, `--all-targets` or `--features`: the debug switches of the `dev-env` feature must not reach a shipped binary. The workflow stops if `build-info` does not print `release`.

### Names are variables, nothing is hard-coded

| Name | Where | Default | Meaning |
|---|---|---|---|
| `BIN_NAME` | repository variable | `vaultwarden-mcp-broker` | name of the release files: `<BIN_NAME>-<os>-<arch>[.exe]` |
| `CARGO_BIN` | repository variable | `BIN_NAME` | file name cargo produces (`[[bin]] name` in `crates/broker/Cargo.toml`) |
| `CARGO_PACKAGE` | repository variable | `broker` | package built with `-p` |
| repository | `github.repository` | | owner/name, used for download URLs, `gh release`, attestations |

Set the variables only if the names differ from the defaults. The update address `https://github.com/<owner>/<repo>/releases/latest/download/latest.json` follows the repository, so a transfer or rename needs no workflow change.

Release file names: `<BIN_NAME>-windows-x64.exe`, `<BIN_NAME>-linux-x64`, `<BIN_NAME>-macos-arm64`, `<BIN_NAME>-macos-x64`. The manifest calls the architectures `x86_64` and `aarch64`.

### Runners

`windows-latest`, `ubuntu-22.04` (older glibc for the Linux binary), `macos-15` (Apple silicon) and `macos-15-intel` (the Intel macOS runner; `macos-13` and `macos-14` are no longer offered by GitHub).

## Releasing a version

1. Raise `version` in `[workspace.package]` of `Cargo.toml`, run `cargo build` so `Cargo.lock` follows, merge to the default branch. Tests green on `ci`.
2. Tag and push:

   ```text
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```

   The tag must equal the workspace version (`v0.2.0` for `0.2.0`); a pre-release suffix (`v0.2.0-rc.1`) publishes a pre-release that `releases/latest` never points to.
3. The `build` jobs run without approval. When they finish, `publish` waits for a reviewer of the environment `release` (Actions -> the run -> Review deployments). Look at the build logs and the Windows artifact first.
4. After approval `publish` signs, verifies, attests and creates the release. The last step downloads the published files and runs `verify_manifest.py` on them; a red step there means the release must be investigated before anyone updates.
5. A release is immutable: `publish` refuses to touch an existing tag. A mistake is fixed by a new version. Delete a broken release together with its tag only before anyone downloaded it.

Dry run (no release is created, nothing is published): Actions -> release -> Run workflow -> keep `dry_run` on, optionally set `ref` to a branch, tag or commit. The job `publish` still asks for approval and uses the real signing key; the files of the run (binaries, `SHA256SUMS`, `latest.json`, `latest.json.sig`, notes) are kept as the artifact `release-dry-run` for 7 days.

### Environment `release`

Create it once: Settings -> Environments -> `release`:

- Required reviewers: the release owner (and one more person).
- Deployment branches and tags: only tags matching `v*`. Without this rule any branch could run the workflow against the secrets after an approval.
- Secret `UPDATE_SIGNING_KEY`: the Ed25519 private key in PEM (PKCS#8), see "Signing key".
- Prevent self-review if there are two or more reviewers.

On GitHub Free a private repository has no required reviewers: make the repository public or use a paid plan before the first release.

## Update manifest

`latest.json` is published as a release asset, next to `latest.json.sig`. The updater downloads `https://github.com/<owner>/<repo>/releases/latest/download/latest.json` and the `.sig` next to it.

```json
{
  "schema": 1,
  "version": "0.2.0",
  "released_at": "2026-12-13T12:00:00Z",
  "expires_at": "2027-03-13T12:00:00Z",
  "min_version": "0.1.5",
  "notes": "Plain text, at most 2000 characters",
  "assets": [
    {
      "os": "windows",
      "arch": "x86_64",
      "name": "vaultwarden-mcp-broker-windows-x64.exe",
      "url": "https://github.com/<owner>/<repo>/releases/download/v0.2.0/vaultwarden-mcp-broker-windows-x64.exe",
      "sha256": "<64 lowercase hex digits>",
      "size": 8123456
    }
  ]
}
```

| Field | Rules |
|---|---|
| `schema` | integer `1`. A client that does not know the schema refuses the manifest. |
| `version` | `x.y.z` or `x.y.z-suffix` (semantic-version precedence; a pre-release is lower than its release). |
| `released_at`, `expires_at` | RFC 3339 with a time zone. `expires_at` is after `released_at`; default `released_at` + 90 days. A clock more than 10 minutes behind `released_at` is rejected. |
| `min_version` | optional. A client older than this updates without asking. Not above `version`. |
| `notes` | optional text for the user. |
| `assets[]` | non-empty; one entry per (`os`, `arch`). `os`: `windows`, `linux`, `macos`; `arch`: `x86_64`, `aarch64`. |
| `assets[].name` | plain file name (letters, digits, `.`, `_`, `-`). |
| `assets[].url` | `https://`, no query or fragment, the last path segment equals `name`. |
| `assets[].sha256`, `size` | hash and size in bytes of the file. |

Unknown fields are ignored by validation, so schema 1 can grow optional fields. The workflow lists only the platforms that were built and are allowed to be published: a failed experimental leg leaves its entry out, a missing Windows build stops the release. While the Linux and macOS port is not ready (`PUBLISH_EXPERIMENTAL` is not `true`) the manifest has the Windows entry only.

### Signature

`latest.json.sig` is the Ed25519 signature over the exact bytes of `latest.json` (UTF-8, LF, as stored in the release; no canonicalisation, nothing is re-serialised), written as base64 with a final newline. A client also accepts 64 raw bytes. It is what `openssl pkeyutl -sign -rawin -inkey key.pem -in latest.json | base64` produces.

Trusted public keys are committed to the repository:

- `release/update-public.key`: one key, base64 of the 32 raw bytes. Current value: `SCoHZy7YHFMBF4iiBDLqMIH8L8udWBkMuGXtCbFsjcY=`.
- `release/update-public-keys.json`: the list the client trusts (`{"schema": 1, "keys": [{"id": "…", "public_key": "…"}]}`); several entries during a rotation.

### What the client must do (`release/verify_manifest.py` is the reference)

1. Check the signature over the received bytes with each trusted key. No match: stop. Nothing is parsed before this.
2. Parse as strict UTF-8 JSON, validate against schema 1 (table above).
3. `released_at` not later than now + 10 minutes; `expires_at` later than now. An expired manifest is refused: an attacker who can only replay old files cannot freeze a client on an old version for longer than the validity period.
4. The version is not lower than the installed one (rollback protection). Equal: nothing to do. Higher: an update is available; if the installed version is below `min_version`, it is forced.
5. Download the asset for the client's platform from `url`, compare `size` and SHA-256 with the manifest before running or installing anything.

Command line of the reference implementation:

```text
python release/verify_manifest.py latest.json [--signature latest.json.sig]
       [--keys release/update-public-keys.json | --public-key release/update-public.key]
       [--installed-version 0.1.1] [--allow-downgrade] [--ignore-expiry]
       [--assets-dir DIR | --file FILE --os windows --arch x86_64]
```

Exit code 0 and a JSON line on success; 1 and `FAIL: <reason>` otherwise. Requires Python 3.11+ and `pip install -r release/requirements.txt`.

### Freshness

The manifest expires after 90 days. It is re-signed with a new expiry in two cases: a new release (new manifest), and the scheduled job `refresh` of `release.yml` (every Monday; it renews `latest.json` of the latest release when less than 45 days of validity are left, keeping version, assets and notes). The job also runs on demand: Run workflow -> `refresh_manifest`. It needs the same signing key, so it waits for approval in `release` each time; for an unattended refresh create a second environment without reviewers (deployment only from the default branch), put a copy of `UPDATE_SIGNING_KEY` there and set the repository variable `REFRESH_ENVIRONMENT` to its name. If nobody refreshes the manifest, clients stop updating after the expiry and show an error. They keep working.

## Signing key

Generate on a trusted machine, not on a developer laptop that clones untrusted code:

```text
openssl genpkey -algorithm ed25519 -out update-signing.pem
python release/sign_manifest.py --key-file update-signing.pem --print-public-key      # base64 public key
```

- Put the PEM in the secret `UPDATE_SIGNING_KEY` of the environment `release` (and `REFRESH_ENVIRONMENT`, if used). Paste the whole PEM including the `-----BEGIN/END-----` lines.
- Backup: the password manager of the release owner (an attachment of a dedicated entry) plus an offline copy (encrypted drive in a safe), held by a second person. Never in the repository, in CI logs, in chat, or in an unencrypted file on a work machine. Delete the working file after the upload.
- The public key goes to `release/update-public.key` and to `release/update-public-keys.json`, and into the client (`RELEASE_PUBLIC_KEYS` in `crates/installer/src/release.rs`). The workflow verifies the signature against the committed list before it publishes, so a secret that does not match the repository key fails the run instead of shipping a manifest nobody accepts.
- The scripts never print the private key, including in error messages (covered by tests).

### Rotation (planned)

1. Generate a new key. Add its public key to `release/update-public-keys.json` next to the old one and to the client's key list.
2. Release a version (signed with the old key) that contains both keys. Wait until most installations updated to it.
3. Replace the secret `UPDATE_SIGNING_KEY` with the new key. The next releases and manifest refreshes are signed with it.
4. Release a version that drops the old public key. Remove it from `update-public-keys.json` after that.

Clients that skipped step 2 cannot verify manifests signed by the new key and must be updated by hand.

### Compromise (unplanned)

1. Remove the secret and disable the workflow. Delete the compromised key from the environment.
2. If manifests signed with it may be forged, the clients that trust that key cannot be told to switch by a signed file: nothing they accept is trustworthy. Publish an announcement through a channel other than the release page, and a new client build with the new key to be installed manually (`update --from … --sha256 …` with a hash from the announcement).
3. Make the new key per "Rotation", step 1, but ship only the new key.
4. Review the audit log of the repository and of Actions for who ran `release` since the last known good release.

## Code signing (off by default)

The scripts above protect updates through the manifest. Code signing is a second, independent layer for the operating system (SmartScreen, Gatekeeper). Each is switched on with a repository variable and does nothing until then.

### Windows (Authenticode)

Set the variable `WINDOWS_SIGNING` to `true`. The job `sign-windows` (environment `release`) signs `*.exe` with **Azure Artifact Signing** (formerly Trusted Signing) and fails the release if `Get-AuthenticodeSignature` is not `Valid`. Needed:

| Kind | Name | Value |
|---|---|---|
| secret | `AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `AZURE_SUBSCRIPTION_ID` | app registration with a federated credential: issuer `https://token.actions.githubusercontent.com`, subject `repo:<owner>/<repo>:environment:release` |
| variable | `AZURE_SIGNING_ENDPOINT` | regional endpoint of the signing account, e.g. `https://weu.codesigning.azure.net` |
| variable | `AZURE_SIGNING_ACCOUNT` | account name |
| variable | `AZURE_SIGNING_PROFILE` | certificate profile name |

The app registration needs the role "Artifact Signing Certificate Profile Signer" on the profile. Identity validation of the publisher takes days: start before the first public release. For SignPath instead, replace the two steps of the job with `SignPath/github-action-submit-signing-request` (secret `SIGNPATH_API_TOKEN`, variables for organization, project, signing policy). A certificate on a hardware token cannot be used from a hosted runner.

The signature changes the file, so its hash differs from the unsigned build: the manifest and `SHA256SUMS` are computed after signing. The Windows build embeds the signature only once; the client should not re-sign.

### macOS (Developer ID and notarization)

Set the variable `MACOS_SIGNING` to `true`. The job `sign-macos` imports the certificate into a temporary keychain, runs `codesign --options runtime --timestamp`, submits each binary to `notarytool --wait` and verifies with `codesign --verify --strict`. A bare executable cannot carry a stapled ticket; Gatekeeper checks it online. Needed:

| Kind | Name | Value |
|---|---|---|
| secret | `MACOS_CERT_P12_BASE64` | Developer ID Application certificate with its private key, exported as .p12, base64 |
| secret | `MACOS_CERT_PASSWORD` | password of the .p12 |
| secret | `APPLE_API_KEY_P8` | text of the App Store Connect API key (.p8) |
| secret | `APPLE_API_KEY_ID`, `APPLE_API_ISSUER` | key ID and issuer ID |
| variable | `MACOS_SIGNING_IDENTITY` | `Developer ID Application: Name (TEAMID)` |

The Apple Developer Program membership is required. None of this was tested: the macOS port does not build yet (below).

## Verifying a download

Replace `<owner>/<repo>` and the file name. All commands are for a person with the files in the current directory.

- Provenance (built by this repository's workflow from a given commit):

  ```text
  gh attestation verify vaultwarden-mcp-broker-windows-x64.exe --repo <owner>/<repo>
  ```

- Checksum from the release page:

  ```text
  sha256sum -c SHA256SUMS --ignore-missing          # Linux, macOS (shasum -a 256 -c)
  Get-FileHash vaultwarden-mcp-broker-windows-x64.exe -Algorithm SHA256     # Windows PowerShell, compare by eye
  ```

  A checksum from the same page as the file protects against a damaged download, not against a replaced release. The checks below do.

- Manifest signature, expiry and file hashes (needs the repository files `release/` and Python):

  ```text
  python release/verify_manifest.py latest.json --file vaultwarden-mcp-broker-windows-x64.exe --os windows --arch x86_64
  ```

- Authenticode (when signing is on): `Get-AuthenticodeSignature .\vaultwarden-mcp-broker-windows-x64.exe`. macOS: `codesign --verify --strict -vv <file>` and `spctl -a -t exec -vv <file>`.

## Threat model of updates

| Threat | What stops it |
|---|---|
| Files on the hosting are replaced (a release asset, a CDN, a man in the middle) | The manifest is signed with a key that is not on GitHub. A replaced binary has another SHA-256 than the signed entry; a replaced manifest fails the signature. TLS is not the only protection. |
| A full takeover of the GitHub repository or account | Release assets can be swapped, but without `UPDATE_SIGNING_KEY` no manifest verifies. The key lives in an environment with required reviewers and a tag-only rule; two people approve. Attestations show which workflow and commit built a file. Not covered: a malicious change merged and released through the normal process. That is a review problem. |
| Freeze: an attacker serves an old, valid manifest so clients never see updates | `expires_at` (90 days) and the weekly refresh. A client refuses an expired manifest and reports it. The window of a freeze is bounded by the validity period. |
| Rollback: an old, still valid manifest or binary offers a vulnerable version | The client rejects a manifest whose version is lower than the installed one; `update` with an older file needs `--force`. A manifest for a version with a known hole is replaced by a new release; `min_version` forces clients up. |
| Mix-and-match: a valid manifest with swapped files | Every file is checked against the hash and size in the signed manifest before it runs. The URL must end with the file name from the same entry. |
| Compromise of the signing key | See "Compromise". Reduces to: keep the key out of the repository and the laptops, two reviewers, a backup held by a second person, rotation without a flag day. |
| Compromise of a CI action or a dependency | Actions pinned to commit SHAs, bumped by Dependabot; `cargo audit`, `cargo deny` and `npm audit` on every push and weekly; `--locked` builds; secrets only in jobs with a protected environment; `permissions: contents: read` everywhere else; no `pull_request_target`. The build job holds no secret, so a compromised build step cannot sign. It can, however, change the binary that `publish` then signs: the reviewer's approval and the provenance attestation are the controls. |
| A clock set far back on the client | Expiry is only checked against the local clock. A client whose clock is wrong can accept an expired manifest. Rollback protection still applies. |

## Platform status and the port

The code is written and tested on Windows only. `ci.yml` and `release.yml` already contain the Linux and macOS legs, marked `experimental: true` / `continue-on-error`; their checks fail today and do not block a release.

What was observed on 2026-12-13 (Rust 1.94.1). The code compiles and the release binaries build on all four runners; what fails is the quality gate.

| Platform | Result |
|---|---|
| Linux (ubuntu-22.04, ubuntu-latest) | `cargo build --release` and `cargo check --workspace --all-targets` pass. `clippy -D warnings` fails. Tests: 210 passed, 67 failed. |
| macOS (macos-15 arm64, macos-15-intel x64) | Release builds pass on both. `clippy -D warnings` fails. Tests do not finish: some hang (below). |
| Windows | Passes `clippy` and the tests in the first full run. Two flaky points below. |

Tasks for the Linux and macOS port, in the order they block the gate:

1. `crates/engine/src/exec.rs:17`: `unused import: Zeroize` outside Windows (the trait is only used under `cfg(windows)`). First error of `clippy -D warnings` on both systems; it stops clippy before the other crates are checked, so more lints may follow.
2. `crates/broker/tests/wrap.rs:6`: `unused import: Instant` outside Windows.
3. `crates/installer/src/console.rs:99`, `:102`, `:105`: three `missing documentation for a function` outside Windows.
4. Linux key store: 66 of the 67 failed tests panic in `zbus-4.4.0/src/utils.rs:49` with "Cannot start a runtime from within a runtime". The cause is the dependency `keyring` with `async-secret-service` and `tokio` (`crates/daemon/Cargo.toml:71`): a blocking call into zbus is made on a Tokio worker thread. It needs `spawn_blocking` or the async API at the call site. A runner has no Secret Service and no D-Bus session either, so the store must fall back or be replaceable in tests.
5. `crates/broker/tests/daemon.rs:509` (`the_client_starts_the_daemon_and_the_key_survives_its_death`): the client reports that the secret source is unavailable, the daemon did not start. Fails on Linux and macOS; probably the same key store.
6. macOS: `crates/broker/tests/hardening.rs`, tests `window_access_*` and `state_file_integrity_*` ran longer than 60 seconds without finishing (a 15-minute wait was cancelled). Not diagnosed. The `apple-native` keychain backend in a session without a user interface is the first suspect.
7. Not checked: the installer, autostart, "Installed apps" entry, Start-menu shortcut and `update` flow are described for Windows only; their Linux and macOS counterparts (XDG autostart, systemd user unit or LaunchAgent, `.app`/`.pkg`) need a decision.
8. Flaky tests, Windows runners (unrelated to the port):
   - `vwclient` `tests::flow::session_lock_during_restore_discards_it` (`crates/vwclient/src/tests/flow.rs:942`): the assertion gets `Ok(())`. A 100 ms sleep races a 300 ms server delay; failed in 2 of 3 full runs.
   - `daemon` `hardening` `approval_scope_decisions_for_exec_and_write_file_left_by_an_older_version_are_dropped` (`crates/daemon/tests/common/mod.rs:181`): `daemon starts: AlreadyRunning`, tests share a lock or endpoint when they run in parallel; failed in 1 of 3 full runs.
   - The shortcut tests (`crates/installer/tests/shortcut.rs`, 4 tests) failed when `VW_MCP_BROKER_TMP` pointed into the runner's temp folder (`D:\a\_temp\...`) and passed with the previous default location. The cause is not understood; the default is now the system temporary directory, check this on the next run.

   `ci.yml` repeats a failed `cargo test` once and prints a warning; a test that fails twice fails the job. Remove the retry when the first two are fixed.

Both legs are `experimental` in `ci.yml` and `release.yml`. In the release workflow their binaries are also built but **left out of the release** until the repository variable `PUBLISH_EXPERIMENTAL` is `true`, so that a binary that only compiled is not shipped. The ready path for a platform: fix the tasks above, remove `experimental` for the leg in both workflows, add its `OS-ARCH` to `--require` of the step "Build the update manifest", and drop the variable.

## Secrets and variables to create

| Where | Kind | Name | Required | Purpose |
|---|---|---|---|---|
| environment `release` | secret | `UPDATE_SIGNING_KEY` | yes | Ed25519 key (PEM) for the manifest |
| environment `release` | protection | required reviewers, tags `v*` only | yes | gate before secrets are exposed |
| repository | variable | `BIN_NAME` (and `CARGO_BIN`, `CARGO_PACKAGE` if they differ) | no | file names |
| repository | variable | `PUBLISH_EXPERIMENTAL` = `true` | no | publish the Linux and macOS files too (only after the port is ready) |
| repository | variable | `SKIP_ATTESTATION` = `true` | never on the real repository | only for a private test repository, where GitHub offers no attestations |
| repository | variable | `REFRESH_ENVIRONMENT` | optional | environment of the unattended manifest refresh |
| repository | variable | `UPDATE_PUBLIC_KEYS_FILE` | no | alternative key list for tests; default `release/update-public-keys.json` |
| repository | variable | `WINDOWS_SIGNING` = `true` and the Azure items above | optional | Authenticode |
| repository | variable | `MACOS_SIGNING` = `true` and the Apple items above | optional | Developer ID, notarization |
| repository | setting | Actions: allow only actions pinned to a SHA; workflow permissions read-only by default | recommended | |

## Working on the scripts

```text
pip install -r release/requirements.txt
python -m unittest discover -s release/tests -v       # keys are generated by the tests; the real key is never used
```

Tests cover a valid manifest, a replaced or truncated file, a foreign key, key rotation, an expired and a future-dated manifest, a rollback, a forced update, schema violations (21 cases), a signing key that must not leak into output, and the committed key files.
