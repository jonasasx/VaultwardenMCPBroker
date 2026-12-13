## What and why

<!-- What changes and why. Link the issue. -->

## Checks

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [ ] `cargo test --workspace --no-fail-fast`
- [ ] UI changes: `cd ui && npm run lint && npm test`
- [ ] Tests added or updated for the new behaviour or the fixed bug
- [ ] No real secrets, personal addresses or hosts in code, tests, docs or screenshots
- [ ] If a protection changes (approvals, host binding, scrubbing, key storage): documented in `docs/` and covered by a test that fails without it
