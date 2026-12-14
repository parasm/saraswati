import { defineConfig } from '@playwright/test';

// Both projects start their own backend (tests/backend.ts) and drive headless Chromium against
// the built UI it serves. One worker: there is one GPU, and one model runs at a time.
const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, deviceScaleFactor: 2 };

export default defineConfig<{ realLab: boolean }>({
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
    { name: 'ui', testMatch: ['ui.spec.ts', 'guide.spec.ts'] },
    { name: 'flows', testMatch: ['flows.spec.ts', 'lab.spec.ts'] },
    // A phone in the hand: 390x844, touch, and the browser's mobile viewport rules.
    { name: 'phone', testMatch: 'phone.spec.ts', use: PHONE },
    { name: 'screenshots', testMatch: 'screenshots.spec.ts' },
    // A real picture made on the GPU through the Studio screen (under a minute once the model is loaded).
    // No retry: nothing here depends on what a chat model happens to answer, and a retry once hid
    // a real fault (a finished picture that the screen never showed).
    { name: 'studio', testMatch: 'studio.spec.ts', retries: 0 },
    // Real fine-tune jobs on the GPU (minutes). Opt-in: listed only when LAB_REAL=1, which
    // `npm run test:lab-real` sets.
    ...(process.env.LAB_REAL === '1' ? [{ name: 'lab-real', testMatch: 'lab-real.spec.ts', retries: 0, use: { realLab: true } }] : []),
    { name: 'phone-screenshots', testMatch: 'phone-screenshots.spec.ts', use: PHONE },
  ],
});
