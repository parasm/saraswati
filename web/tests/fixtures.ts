import { test as base, expect, type Page } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { startBackend, type Backend } from './backend';

/** One backend per worker. A failed test restarts the worker, so its retry gets a fresh server. */
export const test = base.extend<{ page: Page; realLab: boolean }, { backend: Backend; lanBackend: Backend }>({
  // Only tests/lab-real.spec.ts turns this on: it runs real fine-tune jobs on the GPU.
  realLab: [false, { option: true }],
  backend: [
    async ({}, use) => {
      const backend = await startBackend();
      await use(backend);
      await backend.stop();
    },
    { scope: 'worker', timeout: 120_000 },
  ],
  // Whatever a test does, the page may only say "allow" to a file write in the sandbox or to
  // Sauron's reload. Starting a program or any other Sauron action would act on the owner's real
  // desktop, so such an answer is stopped before it reaches the server and fails the test.
  page: async ({ page, realLab }, use) => {
    const stopped: string[] = [];
    await page.route('**/api/approvals/*', async (route) => {
      const request = route.request();
      const answer = request.method() === 'POST' ? (request.postDataJSON() as { allow?: boolean } | null) : null;
      if (!answer?.allow) return route.continue();
      const callId = decodeURIComponent(new URL(request.url()).pathname.split('/').pop() ?? '');
      const listing = await page.request.get(new URL('/api/approvals', request.url()).toString(), {
        headers: { Authorization: request.headers()['authorization'] ?? '' },
      });
      const pending = listing.ok()
        ? ((await listing.json()) as { pending: { call_id: string; tool: string; arguments: { id?: string } | null }[] }).pending
        : [];
      const asked = pending.find((p) => p.call_id === callId);
      const harmless =
        !asked || asked.tool === 'write_file' || (asked.tool === 'sauron__run_action' && asked.arguments?.id === 'sauron:reload');
      if (harmless) return route.continue();
      stopped.push(`${asked.tool} ${JSON.stringify(asked.arguments)}`);
      return route.abort();
    });
    // A Lab job takes the GPU for minutes to hours, and setup downloads several GB: the tests
    // only ever play jobs from tests/lab-mocks.ts. A start request that is not answered there is
    // stopped here, and so is a real comparison (it would load two models).
    await page.route(/\/api\/lab\/(setup|finetune|heretic|compare)$/, async (route) => {
      // The opt-in real run may fine-tune and compare; setup and Heretic stay out of every test.
      if (realLab && /\/(finetune|compare)$/.test(new URL(route.request().url()).pathname)) return route.continue();
      stopped.push(`${route.request().method()} ${new URL(route.request().url()).pathname}`);
      await route.abort();
    });
    await use(page);
    // Requests still in flight when a test ends (the page polls) are let go quietly.
    await page.unrouteAll({ behavior: 'ignoreErrors' });
    expect(stopped, 'a test tried something that acts on the real desktop or the GPU').toEqual([]);
  },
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
