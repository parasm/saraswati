import { test as base, expect, type Page } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { startBackend, type Backend } from './backend';

/** One backend per worker. A failed test restarts the worker, so its retry gets a fresh server. */
export const test = base.extend<object, { backend: Backend; lanBackend: Backend }>({
  backend: [
    async ({}, use) => {
      const backend = await startBackend();
      await use(backend);
      await backend.stop();
    },
    { scope: 'worker', timeout: 120_000 },
  ],
  // A second server started with `--lan`, only for the tests that ask for it.
  lanBackend: [
    async ({}, use) => {
      const backend = await startBackend({ lan: true });
      await use(backend);
      await backend.stop();
    },
    { scope: 'worker', timeout: 120_000 },
  ],
});

export { expect };

/** Opens the app with the token in the address, the way `serve` prints it. */
export async function openApp(page: Page, backend: Backend): Promise<void> {
  await page.goto(backend.url);
  await expect(page.getByTestId('chat-screen')).toBeVisible();
  // The token has been taken out of the address bar.
  await expect.poll(() => page.url()).not.toContain('token=');
}

export async function newChat(page: Page): Promise<void> {
  await page.getByTestId('nav-chat').click();
  await page.keyboard.press('Control+n');
  await expect(page.getByTestId('empty-chat')).toBeVisible();
}

export async function send(page: Page, text: string): Promise<void> {
  const composer = page.getByTestId('composer');
  await composer.fill(text);
  await composer.press('Enter');
  await expect(page.getByTestId('user-message').last()).toContainText(text.slice(0, 40));
}

/** Waits until the reply has finished: the Stop button is gone and the last reply has its stats. */
export async function waitForReply(page: Page, timeout = 180_000): Promise<void> {
  await expect(page.getByTestId('send')).toBeVisible({ timeout });
  await expect(page.getByTestId('assistant-message').last().getByTestId('reply-stats')).toBeVisible({ timeout: 30_000 });
}

/** Every file under `dir`, as paths relative to it. */
export function filesUnder(dir: string): string[] {
  const out: string[] = [];
  const walk = (current: string) => {
    for (const entry of fs.readdirSync(current, { withFileTypes: true })) {
      const full = path.join(current, entry.name);
      if (entry.isDirectory()) walk(full);
      else out.push(path.relative(dir, full));
    }
  };
  if (fs.existsSync(dir)) walk(dir);
  return out;
}
