import { defineConfig } from '@playwright/test';

// E2E against the REAL daemon: global-setup builds and starts crates/daemon/examples/dev_stack.rs
// (the daemon in a temporary directory + a fake Vaultwarden) that prints the addresses and the sign-in token.
// The interface comes from the embedded build (`npm run build`, then cargo rebuilds the daemon).
// Run: `npm run e2e:real`. Your own Rust build directory: the variable CARGO_TARGET_DIR, temporary files: VW_MCP_BROKER_TMP.
export default defineConfig({
  testDir: 'e2e/real',
  fullyParallel: false,
  workers: 1,
  timeout: 90_000,
  expect: { timeout: 10_000 },
  reporter: [['list']],
  globalSetup: './e2e/real/global-setup.ts',
  use: { locale: 'en-US', timezoneId: 'UTC', trace: 'off' },
  projects: [{ name: 'light', use: { colorScheme: 'light' } }],
});
