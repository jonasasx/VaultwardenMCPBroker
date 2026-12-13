# vwclient: Vaultwarden protocol client

A Vaultwarden/Bitwarden client that does not use `bw`. This text was written from the first implementation in Go, which is not part of this repository: the names in parentheses are historical. For the current code, see [vwclient-rust.md](vwclient-rust.md). Tested against Vaultwarden 1.37.5 (web-vault 2026.6.0).

## What is supported

- Login: prelogin, KDF PBKDF2-SHA256 and Argon2id (parameter bounds as in the Bitwarden clients, so a server cannot lower the cost), `connect/token` (grant `password`, scope `api offline_access`, device parameters), refresh by `refresh_token`, retry after 401.
- Login with a personal API key (`client_credentials`, `user.<id>`), unlocking with the vault password; 2FA is not requested in this mode.
- 2FA: authenticator (0) and e-mail (1) through the `TwoFactorPrompt` callback (up to 3 code attempts); for e-mail, `SendEmail` calls `/api/two-factor/send-email-login`. Other providers return `ErrTwoFactorRequired`. A remember token is neither requested nor stored.
- Decryption: EncString types 0 and 2 (MAC checked in constant time, before decryption), type 4 (RSA-OAEP SHA-1) for organization keys, per-item keys (`key`), organization items. Names and values are kept as ciphertext and decrypted on demand: `FindExact` decrypts names one at a time and does not retain them, `Resolve` decrypts a single field.
- API: `Unlock`, `Lock`, `Sync`, `FindExact`, `FindOne`, `Resolve`, `ResolveName`, `TOTP`, `ExportSession`, `UnlockFromSession`. `Resolve` fields: `password`, `username`/`login`, `notes`, `uri`, `totp`, or the name of a custom field; the `field:` prefix selects a custom field that is named like a built-in one. Names match exactly; deleted items are invisible; identical names give `ErrAmbiguous`.
- TOTP: RFC 6238, `otpauth://` and bare base32, SHA1/256/512, 6–8 digits, any period; the seed is parsed from bytes.
- Errors: `ErrLocked`, `ErrNotSynced`, `ErrNotFound`, `ErrAmbiguous`, `ErrTwoFactorRequired`, `ErrAuthFailed`, `ErrServer`, `ErrDecrypt`, `ErrUnsupported`, `ErrBadSession`, `ErrNewDeviceVerification`. The texts contain no item names, values or server response bodies. `Secret` prints as `[REDACTED]` (fmt, JSON).
- Transport: configurable URLs, timeout, a custom root certificate, `InsecureSkipVerify` (tests only), `http://` for loopback only, redirects are not followed, a response size limit.

## Not supported

WebAuthn, Duo, YubiKey, U2F; new-device confirmation by e-mail (`ErrNewDeviceVerification` is returned, not verified); Send; attachments; organization policies; creating and modifying items; cards, identities and SSH keys (only `notes` and custom fields are read); EncString types 1, 3, 5, 6; Steam TOTP; XChaCha20/COSE; SSO login.

## Protocol assumptions

- KDF salt: the normalized e-mail; if prelogin returned `salt`, that is used. Argon2id salt: SHA-256 of the salt.
- The user key is taken from `Key` in the token response, then from `UserDecryptionOptions.MasterPasswordUnlock`, then from `/api/accounts/profile`.
- Organization keys are decrypted during `Sync`; the private RSA key exists only for the duration of `Sync`. Organization items without a key are skipped (`SyncStats.Skipped`).
- Vaultwarden 1.37.5 does not rotate the refresh token on refresh; other servers may. `SessionDirty()` reports that the saved copy of the session must be exported again.
- Go limitation: tokens and JSON responses pass through `string` and `encoding/json` buffers, which cannot be wiped. These are ciphertext and access tokens; the user key, master key, field values and the TOTP seed are held in `[]byte` and wiped.

## Session format (`ExportSession`)

JSON with `version` = 1; byte fields are base64. It contains the user key in the clear: store it only under OS protection (DPAPI/Keychain) and wipe it after use. There is no vault password and no master key in it.

`version`, `identity_url`, `api_url`, `email`, `kdf` (`type`, `iterations`, `memory_mb`, `parallelism`; informational), `device_id`, `user_key` (32 or 64 bytes), `private_key` (EncString, as issued by the server), `refresh_token`, `client_id` and `client_secret` (API-key login only), `exported_at`.

`UnlockFromSession` does not run the KDF. The URLs in the state must match the configured ones (so the refresh token never goes to another server); the key is verified by decrypting `private_key`; a token refresh always follows. Damaged state: `ErrBadSession`, without contacting the server. Server rejection (expired or revoked refresh token, vault password change, API key rotation): `ErrAuthFailed`, everything is wiped. Server unreachable: `ErrServer`, everything is wiped, the saved copy remains usable.
