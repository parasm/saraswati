import { defineConfig } from '@playwright/test';

// Both projects start their own backend (tests/backend.ts) and drive headless Chromium against
// the built UI it serves. One worker: there is one GPU, and one model runs at a time.
export default defineConfig({
  testDir: './tests',
  outputDir: './test-results',
  workers: 1,
  fullyParallel: false,
  // Small models are not deterministic: each test gets one retry, then fails honestly.
  retries: 1,
  timeout: 240_000,
  expect: { timeout: 20_000 },
  reporter: [['list']],
  use: {
    browserName: 'chromium',
    headless: true,
    viewport: { width: 1440, height: 900 },
    actionTimeout: 20_000,
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [
    { name: 'ui', testMatch: 'ui.spec.ts' },
    { name: 'flows', testMatch: 'flows.spec.ts' },
    { name: 'screenshots', testMatch: 'screenshots.spec.ts' },
  ],
});
