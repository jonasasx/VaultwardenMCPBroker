# crates/vwclient: Vaultwarden protocol client in Rust

A client that does not use `bw`; its behaviour is described in [vwclient.md](vwclient.md) (a historical description of the first Go implementation). Tested against Vaultwarden 1.37.5. The crate is `forbid(unsafe_code)`, and `unwrap`/`expect` in the library are forbidden by lint.

## What is supported

Prelogin; KDF PBKDF2-SHA256 and Argon2id with Bitwarden bounds; `connect/token` (password, refresh, retry after 401, `client_credentials`); 2FA authenticator and e-mail through `TwoFactorPrompt` (up to 3 attempts, `send_email()`); EncString types 0, 2, 4; per-item keys; organizations; lazy decryption (`find_exact`, `find_one`, `resolve`, `resolve_name`); TOTP RFC 6238; `lock` with wiping; `export_session`/`unlock_from_session`; typed errors (`thiserror`) without values, item names or response bodies; configurable URLs, timeout and root certificate; `http://` for loopback only; redirects are not followed; a response size limit.

Not supported: WebAuthn, Duo, YubiKey, U2F; new-device confirmation (`Error::NewDeviceVerification`); Send, attachments, policies, writing items; cards, identities, SSH keys; EncString 1, 3, 5, 6; Steam TOTP; XChaCha20/COSE; SSO.

## Implementation notes

- The API is async (tokio). `unlock`, `unlock_from_session` and `sync` are `async`; `lock`, `find_*`, `resolve*`, `export_session` and `stats` are synchronous. Cancellation is dropping the future, there is no `context.Context`; the timeout is `Config::timeout` or `tokio::time::timeout`.
- The KDF runs in `spawn_blocking` (the runtime is not blocked); for the duration of the computation the password is copied into a wiped buffer.
- Wiped: `Secret` (`Zeroizing<Vec<u8>>`; `Debug`/`Display`/`Serialize` give `[REDACTED]`), the user and organization keys, tokens, the API key secret, the master key, the password hash, the token request body and the `Authorization` header (`Bytes::from_owner` wipes the buffer on the last release), the response body (read as a stream into a pre-allocated wiped buffer, the size limit is checked while reading), the `export_session` session, the RSA key (`rsa` wipes it on drop), HMAC/SHA/AES state.
- Not wiped: the hyper/rustls/h2 buffers inside reqwest (copies of a token in network buffers), intermediate `String`s inside `serde_json` during parsing (ciphertext and tokens are in `Zeroizing<String>`, the rest is ciphertext), `rpassword` input in the live test. Decrypted item values do not live in shared structures.
- MAC is compared with `hmac::verify_slice` (constant time). RSA decryption uses OS-provided blinding.
- `Config::new(url)` instead of a struct literal; `Credentials::new(..).with_api_key(..).with_two_factor(..)`. There is no `Config.HTTPClient`: a custom client cannot be injected. Proxies come from the environment/system.
- `ItemRef::hosts()` parses URIs by hand: the port is preserved as written.
- Added relative to the Go version: `ServerErrorKind::TooLarge/Transport/Status/Malformed`, `Error::Prompt` (an error of the 2FA callback, with its cause), cancellation of `unlock` on a concurrent `lock` (the result is discarded and wiped), handling of `null` in `fields`/`uris`.

## Session format

Version 1. JSON, bytes in base64; fields `version`, `identity_url`, `api_url`, `email`, `kdf`, `device_id`, `user_key`, `private_key`, `refresh_token`, `client_id`, `client_secret`, `exported_at` (RFC 3339 UTC). The user key is stored in the clear: keep it under OS protection. `exported_at` is not checked on read. Failure behaviour: `BadSession` without contacting the server, `AuthFailed` when the server rejects, `Server` when it is unreachable.

## Dependencies

| Crate | Purpose |
|---|---|
| `zeroize` (serde), `subtle` | wiping; constant-time comparison |
| `aes`, `cbc`, `hmac`, `sha1`, `sha2`, `pbkdf2`, `argon2`, `hkdf`, `rsa` | RustCrypto: AES-CBC, HMAC-SHA256, TOTP (SHA1/256/512), PBKDF2, Argon2id, HKDF-Expand, RSA-OAEP SHA-1 (organization keys) |
| `reqwest` (rustls, http2, system-proxy), `tokio` (sync, time, rt) | HTTP without OpenSSL; OS roots through the platform verifier; the rustls crypto provider is aws-lc-rs |
| `serde`, `serde_json`, `base64` (without simd-unsafe), `bytes`, `getrandom`, `thiserror` | parsing, encoding, wiped request buffers, device UUID, errors |

Development: `rcgen`, `rustls`, `tokio-rustls` (a TLS server with a root certificate; the keys are generated during the run), `rpassword` (hidden input), `getrandom/sys_rng` (RSA in the testkit). `cargo tree -d -e normal`: the only duplicate is `windows-link` (0.2 and 0.101, transitive). With dev dependencies there is also `getrandom` 0.2 (through `ring` in `rcgen`). `cargo audit` (1641 advisories, 233 crates): no vulnerabilities. `cargo deny` was not installed at the time of this check.

## Tests

`cargo test -p vwclient` runs 37 in-process tests: vectors (official Bitwarden SDK, RFC 5869, RFC 6238, independent ones), a fake server (2FA, refresh, 401, API key, hostile server, redirects, response limit, wiping on `lock`, races of `lock` with `sync` and with restore, future cancellation, timeout), and TLS with a root certificate.

Real Vaultwarden: `VWCLIENT_TEST_URL=http://127.0.0.1:<port>` enables three integration tests (PBKDF2 and Argon2id; 2FA and API key; session export and restore).

Test bed: a temporary `vaultwarden/server:1.37.5` container with `SIGNUPS_ALLOWED=true`, `LOGIN_RATELIMIT_SECONDS=1`, `LOGIN_RATELIMIT_MAX_BURST=255`. The maximum is 255 (type `u8`): Vaultwarden discards a value of 100000 and uses 10. A full run consumes about 120 limiter requests, which refill at 1 per second; after a 429, wait a few minutes or recreate the container.

Live test (hidden input of the password and the 2FA code, reads only one dedicated test item, prints lengths): `cargo test -p vwclient --features live --test live -- --nocapture` with `VW_URL` and `VW_EMAIL`.

## Measurements

i7-10510U (no SHA-NI), release (`opt-level 3`, LTO), `cargo test --release -p vwclient --lib -- --ignored --nocapture bench_`:

| | Time |
|---|---|
| KDF PBKDF2 600,000 + hash + Unlock decryption | 0.86–1.3 s |
| Argon2id 64 MiB / 3 / 4 | 0.23–0.25 s |
| `resolve` by reference (1000 items) | 11 µs |
| `resolve_name`, 1000 items | 6.3 ms |
| TOTP | 3 µs |

The `argon2` crate is built without `parallel`: enabling it pulls in `rayon`, so it is off. Against a real Vaultwarden (debug build with optimization): `sync` 90–230 ms, 13 `resolve_name` calls 5–20 ms, `unlock_from_session` 110 ms.

Release binary size: the test binary `live` (harness, `lto`, `strip`, `panic=abort`, reqwest+rustls+aws-lc-rs) is 5.8 MB.
