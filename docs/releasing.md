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

`ci.yml` runs on every push and pull request: `cargo fmt --check`, `clippy -D warnings`, `cargo test --workspace --no-fail-fast`, `cargo audit`, `cargo deny`, UI lint, unit tests and build, the UI end-to-end tests (Playwright against the mock daemon), and the tests of the release scripts. It also runs weekly, because advisories appear without code changes.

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

`windows-latest`, `ubuntu-22.04` (older glibc for the Linux binary) and `macos-15-intel` (the Intel macOS runner; `macos-13` and `macos-14` are no longer offered by GitHub).

Both macOS binaries are built on `macos-15-intel`. The Apple-silicon file (`macos-arm64`) is cross-compiled there: the leg adds the target `aarch64-apple-darwin` (`targets:` of the toolchain step), builds with the same command plus `--target aarch64-apple-darwin`, and takes the file from `target/aarch64-apple-darwin/release/`. The reason is capacity: the hosted Apple-silicon runners (`macos-15`) are often not acquired ("The job was not acquired by Runner of type hosted ... capacity constraints") and the job is cancelled, as happened to v0.2.6. The C code of `aws-lc` is compiled for arm64 by the Xcode toolchain of the runner, no extra flags.

An Intel runner cannot run an arm64 binary, so the check step differs on that leg: it does not run `build-info` and `version`. It runs `lipo -info` on every macOS file and fails unless the file is a single-architecture binary of the architecture in its name (`arm64` or `x86_64`), and for the cross leg it also looks for the workspace version inside the binary. The flavour (`release`) is proven by the `macos-x64` leg, which builds the same commit with the same command and runs `build-info`. The arm64 binary is run for the first time on a real Apple-silicon Mac (the self-update test of a release, or `status` after an update). The optional job `sign-macos` still runs on `macos-15`; it only signs and does not run the files, so it can move to `macos-15-intel` the same way if its runner is not acquired.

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

The same applies to the environment that `REFRESH_ENVIRONMENT` names (it may be `release`): it needs **required reviewers** and a **deployment branch or tag policy** (a signing key must not be reachable from a branch that anyone can push, or without a person who approves the run). The weekly refresh therefore needs an approval each time. The check is `release/check_environment.py` (tests: `release/tests/test_check_environment.py`): it reads `GET /repos/{repo}/environments/{name}` and refuses the run unless both are shown.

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

Unknown fields are ignored by validation, so schema 1 can grow optional fields. The workflow requires all four builds (`--require` for every platform): a failed leg stops the release, and the manifest always has an entry for each of them.

### Signature

`latest.json.sig` is the Ed25519 signature over the exact bytes of `latest.json` (UTF-8, LF, as stored in the release; no canonicalisation, nothing is re-serialised), written as base64 with a final newline. A client also accepts 64 raw bytes. It is what `openssl pkeyutl -sign -rawin -inkey key.pem -in latest.json | base64` produces.

Trusted public keys are committed to the repository:

- `release/update-public.key`: one key, base64 of the 32 raw bytes. Current value: `SCoHZy7YHFMBF4iiBDLqMIH8L8udWBkMuGXtCbFsjcY=`.
- `release/update-public-keys.json`: the list the client trusts (`{"schema": 1, "keys": [{"id": "…", "public_key": "…"}]}`); several entries during a rotation.

One schema: the client (`crates/installer/src/release.rs`) and the scripts (`release/make_manifest.py`, `verify_manifest.py`) both use `assets[]`. An earlier client expected a map `files`; that is gone. `release/testdata/` holds one manifest, its signature and a test key; `release/tests` (Python) and a unit test of the Rust client both verify it, so the two cannot drift apart.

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

The manifest expires after 90 days. It is re-signed with a new expiry in two cases: a new release (new manifest), and the scheduled job `refresh` of `release.yml` (every Monday; it renews `latest.json` of the latest release when less than 45 days of validity are left, keeping version, assets and notes). The job also runs on demand: Run workflow -> `refresh_manifest`. It needs the same signing key, so it waits for the approval of a reviewer each time, in the environment that the repository variable `REFRESH_ENVIRONMENT` names (set it to `release`, or to a second environment with its own copy of the key). **There is no fallback and no unattended run**: the job `refresh-gate` refuses the run when the variable is not set, and both it and the `refresh` job (before the key is read) run `release/check_environment.py`, which accepts the environment only when the API shows required reviewers with at least one reviewer and a deployment branch or tag policy; an environment without them, an unreadable answer and an empty name all fail closed. If nobody refreshes the manifest, clients stop updating after the expiry and show an error. They keep working.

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

## The client (the automatic update)

Code: `crates/installer/src/update.rs` (fetch, verify, download, state), `release.rs` (the checks), `lifecycle.rs` (replace, restart, health check, rollback), `crates/daemon/src/updates.rs` (policy, the conditions of an install, the background task, the window routes).

```text
daemon (90 s after the start, then every hour; "check now"; an open window when the last check is older than 10 min; or the command)
  GET <release address>/latest.json and latest.json.sig       follows https redirects, at most 5
  verify signature -> schema -> dates -> version -> asset for this os/arch
  GET asset                                                      at most `size` bytes
  compare size and SHA-256 with the manifest
  conditions: no request waits for an answer; key in memory only -> consent
  helper (the running program file, in a process group of its own):
      update --from <file> --sha256 <h> --expect-version <v>
      copy to a private folder, compare the hash again, run `version` (must equal the manifest)
      rename the program aside, put the new one in place, stop the daemon, start the new one
      health check: it answers, serves `status` to its own program, reports the expected version
      failure -> stop it, put the old file back, start the daemon from it
      success -> keep the old file in <data>/previous for `rollback`, delete the leftovers
```

- **Address.** `https://github.com/<owner>/<repo>/releases/latest/download/latest.json` (`DEFAULT_MANIFEST_URL`). A development build reads `VW_MCP_BROKER_UPDATE_URL` instead and, without it, checks nothing; a release build ignores the variable. A file URL in the manifest must be `https` (a development build also takes `http://127.0.0.1`), end with the file name and carry no query.
- **What reaches GitHub.** An HTTPS request with the user agent `vaultwarden-mcp-broker/<version>` and the IP address, as for any download. Nothing about the vault, the machine or the user. A check is two small GETs (`latest.json` and `latest.json.sig`, which GitHub redirects to its download host, `release-assets.githubusercontent.com`), sent at once next to each other. No conditional request (`ETag`): the files are about 2 KB, the cost of a check is the two TLS handshakes, not the bytes.
- **When it looks.** The background task: 90 s after the daemon starts, then when the last successful check is an hour old (`CHECK_EVERY` in `crates/daemon/src/updates.rs`; a failed check is repeated after 10 minutes). The window: `GET /api/update` (the home page and the Updates section ask it) starts a check when the last one is older than 10 minutes (`OPEN_CHECK_AFTER`) and the policy is not `off`; an open window therefore costs at most one check in ten minutes. A release published a few minutes ago reaches an installation within an hour, or at once when its window is opened.
- **Check and install in the window are jobs.** `POST /api/update/check` and `POST /api/update/apply` start the work and answer `202` at once; the window reads the progress (`job`) from `GET /api/update` and is not bound by the time of one request, which a slow network exceeded ([daemon-api.md](daemon-api.md#get-apiupdate-post-apiupdatecheck-post-apiupdateapply---updates-of-the-program)). The command `update --check` waits for the check in the terminal as before.
- **The connection to the release server.** One HTTP client per process, trust anchors: the roots of the operating system plus the Mozilla list built in (`webpki-root-certs`), chain verification by rustls without revocation lookups. The verifier of the operating system (the default of `reqwest`) asks the CRL and OCSP servers of the certificate for every new host and waits up to 10 s for each; on a machine where those servers answer slowly or not at all a check took 12 s although `latest.json` itself loads in 0.7 s. The update does not need the revocation check from TLS: what is installed is protected by the Ed25519 signature of the manifest and the SHA-256 of the file, and a hostile or revoked server can at most refuse to serve. The company CA of a proxy that inspects traffic works, because the roots of the system are trusted too.
- **Policy** (`update_policy`): `notify` (the default) reports a new version (the banner on the home page with the button "Install update", the Updates section, `update --check`, exit code 10) and installs nothing by itself; the install is a click or the command `update`. `auto` installs by itself when nothing is in the way; it is an explicit choice (the setting, `setup --update-policy auto`, the "Updates" step of the first-run window) and a weakening, so the person is asked on the screen of the computer ([user-verification.md](user-verification.md)). `off` does not look. A manifest with `min_version` above the installed version is a forced update: it is **shown** under `notify` (the banner says it is required) and installed without asking only under `auto`, and still not while a request waits and not without consent when the key is in memory only. `off` switches even that off. An existing `settings.json` that says `auto` keeps `auto`; a file without the field gets the default.
- **Conditions of an install.** A request waiting for an answer postpones the install (the daemon checks again every minute; the helper checks once more right before it stops the daemon). When the key is kept in memory only (retention 0), a restart locks the vault: the window asks for consent (`allow_lock`), `update --yes` gives it, the timer never does.
- **Rollback on failure.** The old program file is not deleted until the new daemon has answered. A failed install is recorded in `update.json` (`last_apply.outcome: rolled_back`); the automatic update does not try the same version again for a day. `rollback` puts back the file that the last update replaced and the automatic update then skips the version it rolled back from, until a newer one is published.
- **Leftovers.** `<program>.old-<digits>` and `<program>.new-<digits>` are removed after a healthy start. Windows cannot delete the file of a program that is still running, such as the one that ran the update command itself: a helper deletes it a few seconds later; whatever remains goes at the next update.
- **Sessions on Windows.** The helper starts in the session of the daemon it replaces, with the same flags as the daemon (`DETACHED_PROCESS`, new process group, no window), and so does the new daemon: it stays in the session where the old one ran ([sessions.md](sessions.md)). The helper runs from the old file, renamed aside as `<name>.old-<digits>`: the daemon accepts it as a client of an outdated image, which is what that rule is for. On Linux the unit has `KillMode=process` so that the stop of the daemon does not kill the helper.
- **The state file** `update.json` in the data directory caches the last check, the last install, the kept previous version and the version to skip. An install never trusts it: it fetches and verifies again.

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

The Apple Developer Program membership is required. None of this was tested: no signing secrets exist yet. Until the binaries are signed and notarized, Gatekeeper asks the user to confirm a downloaded file (clear the quarantine mark with `xattr -d com.apple.quarantine <file>` after checking the SHA-256).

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
| Compromise of the signing key | See "Compromise". Reduces to: keep the key out of the repository and the laptops, two reviewers, a backup held by a second person, rotation without a flag day. What the key can then do to an installation is limited by the policy: the default `notify` shows a new or a required version and installs it only on the user's click; only `auto`, an explicit choice that needed the verification of the person, installs it by itself. |
| The refresh job signs without a reviewer | `refresh-gate` and `refresh` refuse unless `REFRESH_ENVIRONMENT` names an environment with required reviewers and a branch or tag policy; an unset variable runs nothing. |
| Compromise of a CI action or a dependency | Actions pinned to commit SHAs, bumped by Dependabot; `cargo audit`, `cargo deny` and `npm audit` on every push and weekly; `--locked` builds; secrets only in jobs with a protected environment; `permissions: contents: read` everywhere else; no `pull_request_target`. The build job holds no secret, so a compromised build step cannot sign. It can, however, change the binary that `publish` then signs: the reviewer's approval and the provenance attestation are the controls. |
| A clock set far back on the client | Expiry is only checked against the local clock. A client whose clock is wrong can accept an expired manifest. Rollback protection still applies. |

## Platforms

Windows, Linux and macOS are equal: `ci.yml` runs format, `clippy -D warnings` and the whole test suite on `windows-latest`, `ubuntu-latest` and `macos-latest`, and `release.yml` builds all four files (`windows-x64`, `linux-x64`, `macos-arm64`, `macos-x64`). A leg that fails fails the run: there is no half release, and `latest.json` is built with `--require` for every platform.

What each system gets from the tests, and what a person still has to try:

| | Checked by the CI | Checked by hand |
|---|---|---|
| Windows | everything, including DPAPI, named pipe, registry, shortcut | Windows 11 |
| Linux | everything, including the kernel keyring, the Unix socket, the systemd unit and launcher files of the installer (written into a sandbox; `systemctl` is never called) | Ubuntu 24.04 (WSL): the same suite |
| macOS | everything that does not need a window server: the Unix socket, `proc_pidpath`, the LaunchAgent file, the installer in a sandbox | nothing |
| none of them | | the real macOS Keychain, a real Secret Service, the browser opened from a desktop session (`xdg-open`, `open`), the start at login through `systemd --user`, XDG autostart and launchd, `systemctl --user enable` on a real user manager |

The CI runners have neither a Secret Service nor an interactive Keychain, so the tests never ask for them: a test or a development build keeps the keys in memory (`VW_MCP_BROKER_KEY_STORE`, see [daemon.md](daemon.md#the-key-of-the-stored-session-linux-and-macos)). The tests of the real stores are `#[ignore]`; run `cargo test -p daemon --lib keystore -- --ignored` in a desktop session before a release that touches the key store.

### Paths in the binaries

The release build replaces the paths of the runner (the checkout, the cargo and rustup homes) with `/build`, `/cargo` and `/rustup` (`RUSTFLAGS=--remap-path-prefix=...` in the step "Build the binary"), so that a binary carries no user name and no directory of the machine that built it. The step "No build paths in the binary" fails the leg when the binary still contains the checkout, a cargo or rustup home, the runner's temporary directory or the home directory of the user, in the Windows form or with slashes. A release that fails there is not a reason to loosen the check: find the path (`strings` and `grep`) and remap it.

### Flaky tests

Two tests failed now and then on Windows runners; both were fixed:

- `vwclient` `session_lock_during_restore_discards_it` locked the client after a pause of 100 ms and expected the restore to be waiting at the token endpoint; on a loaded machine the lock could come before the restore had started. The test now waits until the fake server reports that the token request has arrived, and the server holds it for 600 ms.
- `daemon` `approval_scope_decisions_for_exec_and_write_file_left_by_an_older_version_are_dropped` (and any test that restarts a daemon at once) failed with `AlreadyRunning`: Windows releases the lock of a file that was only closed when it has the resources, so a daemon started right after the previous one found the data directory still locked. The daemon now unlocks the file explicitly before it closes it (`File::unlock`, synchronous).

Each was run 40 times in a row after the fix without a failure (see the pull request). `ci.yml` no longer repeats a failed `cargo test`.

The shortcut tests (`crates/installer/tests/shortcut.rs`) failed when `VW_MCP_BROKER_TMP` pointed into the runner's `_temp` folder on drive D and pass with the system temporary directory. The default is the system one; do not set `VW_MCP_BROKER_TMP` in the workflow.

## Secrets and variables to create

| Where | Kind | Name | Required | Purpose |
|---|---|---|---|---|
| environment `release` | secret | `UPDATE_SIGNING_KEY` | yes | Ed25519 key (PEM) for the manifest |
| environment `release` | protection | required reviewers, tags `v*` only | yes | gate before secrets are exposed |
| repository | variable | `BIN_NAME` (and `CARGO_BIN`, `CARGO_PACKAGE` if they differ) | no | file names |
| repository | variable | `SKIP_ATTESTATION` = `true` | never on the real repository | only for a private test repository, where GitHub offers no attestations |
| repository | variable | `REFRESH_ENVIRONMENT` | yes, for the weekly refresh | the environment of the manifest refresh (`release`, or one with its own copy of the key); it needs required reviewers and a deployment branch or tag policy, otherwise the refresh refuses to run |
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
