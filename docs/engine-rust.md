# Broker engine (`crates/engine`)

The crates `crates/engine` (library) and `crates/broker` (the `vaultwarden-mcp-broker` binary: `mcp`, `wrap`). Behaviour is described in [engine.md](engine.md) (a historical description of the first Go implementation); the daemon and the management window are covered in [daemon.md](daemon.md).

## Architecture

`types` (contracts) · `support` (memory, `FileResolver`, `FileAuditor`) · `placeholder` · `json` (JSON that preserves key order and number literals) · `encode` + `scrub` (variants, Aho-Corasick, fuzzy matching, `Stream`) · `engine` (per-call lease of values, policy, errors) · `http` · `exec` · `proc` (the only `unsafe`: Job Object, process group) · `writefile` · `mcp` · `wrap`. Everything runs on tokio. A call is cancelled by dropping its future: the lease is wiped and the process tree is killed in `Drop`.

## Traits for the daemon

`Resolver::resolve(&Ref) -> Result<Secret, SecretError>` (value plus the item's URIs; async; a failure carries the class and, for a lookup, the names that explain it), `Resolver::find_items(query, limit, ctx)` (the metadata of the items for the tool `find_items`; the default refuses), `Approver::approve(&ApprovalRequest) -> Result<Decision, ApproveError>` (async; the engine sets the timeout, an error counts as a denial), `Auditor::audit(Event)`, `DecisionStore::{get,put}`, `SettingsSource::settings()` (read on every call). `Engine::new(Config)`, `set_approver`, `set_client`, `call_tool`, `Server::serve`, `run_wrap`. The daemon adapter is a `Resolver` on top of `vwclient`.

## Refusal texts shown to the agent

A failure is a structure with a stable `code`, a `message` (what happened) and a `hint` (what to do), in the language of the process (English by default; see [i18n.md](i18n.md)); the full table of codes, the lookup rules and `find_items` are in [engine.md](engine.md). Up to 0.2.5 a missing item and an address that is not allowed for the item produced **one** text, so that an agent could not enumerate the items and the addresses of the vault by trial. The trusted same-user model ([trusted-user.md](trusted-user.md)) made that protection moot: a process of the same user reads the vault without the broker, and the single text only made agents guess (they blamed the host binding for an item that has no URIs, and retried a shortened id). After 0.2.5 the names that explain a miss (the closest items with their ids, the fields an item has, the origins its URIs allow) are in the answer; a value never is.

`ToolErr::Placeholder { kind, where_, reference, detail }` carries the class (`ErrorKind`: `ItemNotFound`, `FieldNotFound`, `FieldEmpty`, `ItemAmbiguous`, `FieldAmbiguous`, `HostDenied`, `Locked`, ...) and the `LookupDetail` the source gave (`SecretError.detail`); `ToolErr::HostNotAllowed` is a refusal of the address, built by the engine from the item's URIs (`uri_origins`) or by the source (the daemon). `agent_error` turns them into an `AgentError` (`code`, `message`, `hint`, `at`, `reference`, the detail and the audit `Event`); `Engine::call_tool_reply` returns the structure next to the text, and the MCP server puts it into `structuredContent`. The audit record gets the English hint, so the journal does not depend on the language.

When the user denies a request, the agent must not repeat it without a new permission and must report the denial. When approval is unavailable, the agent should ask the user to open the broker window.

## Implementation notes

- Secrets live in zeroizing types (`zeroize`); `Debug`/`Display` print `[REDACTED]`. Wiped: the lease, copies in the scrubber, headers, body, environment variables and stdin before they are handed over, JSON strings after substitution in wrap, the child's output buffers. Not wiped: the internals of hyper/reqwest (header values, URL, a copy of the body), the `OsString` environment inside `std::process::Command` and the Windows environment block, the `aho-corasick` tables, the OS pipe read buffers.
- Wrap preserves key order and number literals when it rewrites a line.
- Scrubbing variants: serde-style JSON escaping (`\b`, `\f`) was added.
- `status_text` comes from the canonical status phrase; the port in the audit `host` is omitted if it is the default for the scheme.
- Connection errors are classified through the `source()` chain without reqwest's text (which contains the URL).
- Unix: process group and `kill(-pgid)`; kill-on-close when the broker is killed hard exists only on Windows.

## Dependencies

tokio and tokio-util (`CancellationToken`): runtime, processes, cancellation; async-trait: `dyn Resolver/Approver`; aho-corasick: matching; zeroize and sha2: wiping and sha256; serde/serde_json: audit trail, schemas, `secrets.json`; reqwest (rustls, http2, system-proxy; same as `vwclient`): HTTP; dunce: realpath without `\\?\` (`canonicalize` resolves junctions); windows-sys (JobObjects, Threading) and libc: `proc`. Base64, hex, percent-encoding and JSON parsing are implemented in the crate (byte-level control over the forms of a value, needed for scrubbing).

## Verification

`cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` are clean; `cargo test -p engine -p broker`, including a test with a real `@playwright/mcp` (marked `ignore`; it needs a local Chrome and a test site; run with `-- --ignored`). Mutation checks: disabling scrubbing, kill-on-close, host binding, or header stripping on redirects breaks the corresponding tests.

Measurements (release, i7-10510U class, Windows 11): scrubbing 1 MB takes 27 ms, 20 ms with no candidates; `http_request` 0.39 ms; `exec` bash 157 ms; a direct MCP call 0.31 ms, through wrap 1.06 ms (0.75 ms overhead for the intermediate process).

## Not verified

Linux/macOS (there is no cross-compiler for `aws-lc-sys`; the Unix `proc` code has not been built); the `.cmd` shim was tested only with a test `shim.cmd`, not with a live `npx.cmd`; HTTPS has not been run against a real server; the Windows system proxy for localhost addresses (reqwest does not exclude them itself); scrubbing of a value split across two notifications is not implemented.

## Fixes from the security review

What was done in the engine (the tests in `hardening.rs` carry an `sbNN_` prefix that refers to the finding numbering of the review; the review report itself is not published):

- **Audit trail and reply without substituted values.** The audit trail and the `final_url` of the reply contain the URL path **as typed** (placeholders unexpanded, no query or fragment); the text fields of an event (`path`, `error`, `note`, `host`, `at`) are passed through scrubbing.
- **What the user sees.** `CallContext.details` and `ApprovalRequest.details` (`CallDetails`) carry the scheme, method, path, command (300 characters), file, and the start of the template. "Always allow" is offered only for `http_request` (`always_allowed`); an "Always allow" answer for `exec`, `write_file` and `mcp_tool` is treated as "Allow once" and is not remembered, and stored decisions of that kind are not read.
- **Host binding (module `netguard`).** Scheme, host and port are compared with the item's URI; the host is normalized by URL rules; subdomains match only for `*.` entries; `user:pass@` in the request URL and `\` in the authority are rejected; the `Host` header is forbidden; a redirect to a non-http(s) scheme or one that carries credentials is not followed.
- **`destination_item`.** `Resolver::destination_uris(item, &CallContext)` returns the URIs of an item and never a value (the default refuses; `FakeResolver`, `FileResolver` and the daemon's `DaemonResolver`, over the IPC method `destination`, implement it). The lease keeps the item as a record that has URIs but no field: `authorize` requires the URIs to admit the origin whatever `bind_host` says, and then follows the rules of a placeholder of that record (`uri_match` with the binding on or in unattended mode, otherwise the question with no fields); `endpoint_named_by_record` sees its URIs, so an exact endpoint lifts the private-range block; a redirect to an origin the URIs do not admit is not followed (`engine.http.redirectNotAdmitted`). `Event.destination_item` records the item. Tests: `crates/engine/tests/destination.rs`, `crates/engine/src/destination_tests.rs` (a scripted name server: one lookup, the connection goes to the checked address), `crates/daemon/tests/destination.rs`.
- **Where connections may go.** `ip_blocked` and `resolve_checked`: closed address ranges are blocked, the engine resolves the name itself and connects to the checked address (`resolve_to_addrs`, a client per step, no connection pool). The exception is the endpoint from the item's URI or `Config.allow_private_hosts` (tests). Redirects are checked at every step.
- **`write_file`.** The hash is returned only when the content has no placeholders; Windows reserved names, 8.3 names and ADS are refused; the deny lists work on path components and were extended; the file is created exclusively or replaced by renaming a temporary file; the directory is re-checked after creation; the file gets an owner-only DACL (`ownacl`, the second module with `unsafe`).
- **Environment.** `BROKER_BASH` is read only with the `dev-env` feature.

Tests: `crates/engine/tests/hardening.rs` (see the prefix note above), unit tests of `netguard` and `writefile`.
