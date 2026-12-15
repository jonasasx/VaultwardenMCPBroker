import { defineConfig } from '@playwright/test';

// E2E against the mock daemon (mock/server.mjs), which follows docs/daemon-api.md and serves dist.
// Run: `npm run e2e` (it builds dist first). Tests run one at a time: the mock keeps a single state.
// The locale is en-US: the window picks its language from navigator.languages, so the specs see the English interface.
const PORT = 4781;

export default defineConfig({
  testDir: 'e2e',
  testIgnore: ['**/real/**'],
  fullyParallel: false,
  workers: 1,
  timeout: 30_000,
  expect: { timeout: 8_000 },
  reporter: [['list']],
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    locale: 'en-US',
    timezoneId: 'UTC',
    trace: 'off',
  },
  projects: [
    { name: 'light', use: { colorScheme: 'light' } },
    { name: 'dark', use: { colorScheme: 'dark' } },
  ],
  webServer: {
    command: 'node mock/server.mjs',
    url: `http://127.0.0.1:${PORT}/favicon.svg`,
    env: { MOCK_PORT: String(PORT) },
    reuseExistingServer: false,
    timeout: 30_000,
  },
});
