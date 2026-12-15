/// <reference types="vitest/config" />
import path from 'node:path';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

// The unit tests format dates; the time zone of the machine must not change a result (e2e pins it the same way).
process.env.TZ = 'UTC';

// Dev: `npm run mock` starts the mock daemon on 4780, Vite proxies /api to it.
// Prod: `npm run build` puts the build in dist; crates/daemon embeds it (docs/ui.md).
export default defineConfig({
  plugins: [react()],
  resolve: { alias: { '@': path.resolve(__dirname, 'src') } },
  server: { port: 5173, proxy: { '/api': { target: 'http://127.0.0.1:4780', changeOrigin: false } } },
  build: { outDir: 'dist', sourcemap: false, assetsInlineLimit: 0, chunkSizeWarningLimit: 800, cssCodeSplit: false },
  test: {
    environment: 'jsdom',
    setupFiles: ['src/test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}'],
    css: false,
    // the dictionary tests import ten languages through the transformer; a loaded CI machine needs more than 5 s
    testTimeout: 30_000,
  },
});
