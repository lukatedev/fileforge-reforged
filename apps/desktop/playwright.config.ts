import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'tests',
  // The tests share one engine and change its data.
  workers: 1,
  reporter: './tests/libtest-reporter.ts',
  timeout: 60_000,
  use: {
    baseURL: 'http://127.0.0.1:1430',
    viewport: { width: 960, height: 640 },
    launchOptions: process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {},
  },
  webServer: [
    { command: 'cargo run --locked -q -p reforged-app --example bridge', port: 1431, timeout: 600_000 },
    { command: 'pnpm dev', port: 1430 },
  ],
});
