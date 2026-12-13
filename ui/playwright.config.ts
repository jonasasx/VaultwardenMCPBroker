import { defineConfig } from '@playwright/test';

// E2E против мок-демона (mock/server.mjs), который повторяет docs/daemon-api.md и раздаёт dist.
// Запуск: `npm run e2e` (сначала собирает dist). Тесты идут по одному: мок держит одно состояние.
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
    locale: 'ru-RU',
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
