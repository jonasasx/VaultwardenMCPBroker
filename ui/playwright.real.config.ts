import { defineConfig } from '@playwright/test';

// E2E против НАСТОЯЩЕГО демона: global-setup собирает и запускает crates/daemon/examples/dev_stack.rs
// (демон на временном каталоге + поддельный Vaultwarden), печатающий адреса и токен входа.
// Интерфейс берётся из встроенной сборки (`npm run build`, затем cargo пересобирает демон).
// Запуск: `npm run e2e:real`. Свой каталог сборки Rust — переменная CARGO_TARGET_DIR, временные файлы — VW_MCP_BROKER_TMP.
export default defineConfig({
  testDir: 'e2e/real',
  fullyParallel: false,
  workers: 1,
  timeout: 90_000,
  expect: { timeout: 10_000 },
  reporter: [['list']],
  globalSetup: './e2e/real/global-setup.ts',
  use: { locale: 'ru-RU', timezoneId: 'UTC', trace: 'off' },
  projects: [{ name: 'light', use: { colorScheme: 'light' } }],
});
