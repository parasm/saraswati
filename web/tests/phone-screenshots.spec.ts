// Phone-sized screenshots (390x844 at 2x) into docs/screenshots as phone-*.png.
// Part of `npm run screenshots`. The first test needs no model; the second does.

import fs from 'node:fs';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { REPO } from './backend';
import { expect, openApp, test, waitForReply } from './fixtures';
import { finishedFinetune, mockLab, runningFinetune } from './lab-mocks';

const OUT = path.join(REPO, 'docs', 'screenshots');

async function shot(page: Page, name: string): Promise<void> {
  fs.mkdirSync(OUT, { recursive: true });
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(350);
  await page.screenshot({ path: path.join(OUT, `${name}.png`) });
}

test('phone screenshots: models, and settings with the QR tile', async ({ page, lanBackend }) => {
  test.setTimeout(180_000);
  await openApp(page, lanBackend);
  await page.getByTestId('nav-models').tap();
  await expect(page.getByTestId('installed-model').first()).toBeVisible({ timeout: 30_000 });
  await shot(page, 'phone-models');

  await page.getByTestId('nav-settings').tap();
  const card = page.getByTestId('lan-card');
  await expect(card).toBeVisible();
  // The code only exists when this PC has an address on a network.
  if ((await card.getAttribute('data-listening')) === 'true') {
    const qr = page.getByTestId('lan-qr');
    await expect.poll(() => qr.evaluate((img: HTMLImageElement) => img.complete && img.naturalWidth > 0)).toBe(true);
  }
  await card.evaluate((el) => el.closest('section')?.scrollIntoView({ block: 'start' }));
  await shot(page, 'phone-settings');
});

test('phone screenshots: chat, the conversation list and an approval card', async ({ page, backend }) => {
  test.setTimeout(300_000);
  for (const title of ['Notes on reading a schematic', 'Raga Yaman practice plan', 'Why is my build slow']) {
    await backend.api('/conversations', { body: { title } });
  }
  fs.writeFileSync(path.join(backend.outDir, 'notes.txt'), 'The lotus opens at dawn.\n');
  await openApp(page, backend);

  await page.getByTestId('composer').fill('In three sentences, what is a veena? Then a two-row markdown table of its parts.');
  await page.getByTestId('send').tap();
  await waitForReply(page);
  await page.getByTestId('thread').evaluate((el) => el.scrollTo(0, 0));
  await shot(page, 'phone-chat');

  await page.getByTestId('open-list').tap();
  await expect(page.getByTestId('conversation-row').first()).toBeVisible();
  await shot(page, 'phone-chat-list');
  await page.getByTestId('conversation-row').first().locator('.convrow-main').tap();

  await page.getByTestId('composer').fill('Use the write_file tool to save the words "Buy marigolds" as today.txt (relative path today.txt).');
  await page.getByTestId('send').tap();
  const card = page.locator('[data-testid="tool-card"][data-tool="write_file"]').first();
  await expect(card).toHaveAttribute('data-state', 'waiting', { timeout: 60_000 });
  await card.evaluate((el) => el.scrollIntoView({ block: 'end' }));
  await shot(page, 'phone-approval');
  await card.getByTestId('tool-allow').tap();
  await expect(card).toHaveAttribute('data-state', 'done', { timeout: 60_000 });
  await waitForReply(page);
});

test('phone screenshots: the Lab (jobs played from stand-ins)', async ({ page, backend }) => {
  test.setTimeout(120_000);
  await mockLab(page, { jobs: [finishedFinetune()], startAs: runningFinetune() });
  await openApp(page, backend);
  await page.getByTestId('nav-lab').tap();
  await expect(page.getByTestId('lab-base').first()).toBeVisible();
  await shot(page, 'phone-lab');
  await page.getByTestId('lab-smoke').check();
  await page.getByTestId('lab-finetune-start').tap();
  await expect.poll(async () => Number(await page.getByTestId('loss-chart').getAttribute('data-points')), { timeout: 30_000 }).toBeGreaterThanOrEqual(24);
  await shot(page, 'phone-lab-job');
});
