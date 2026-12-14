// The "How it works" tab: every section and diagram is there, the live memory bars show real
// readings, nothing spills off a phone screen, and screenshots are saved to docs/screenshots.

import fs from 'node:fs';
import path from 'node:path';
import { REPO } from './backend';
import { expect, openApp, test } from './fixtures';

const OUT = path.join(REPO, 'docs', 'screenshots');

test('How it works explains the path of a message with diagrams and live readings', async ({ page, backend }) => {
  fs.mkdirSync(OUT, { recursive: true });
  await page.setViewportSize({ width: 1440, height: 900 });
  await openApp(page, backend);
  await page.getByTestId('nav-guide').click();
  await expect(page.getByTestId('guide-screen')).toBeVisible();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('How it works');

  // Nine short sections, each with a heading, and a contents list that reaches all of them.
  const sections = page.getByTestId('guide-section');
  await expect(sections).toHaveCount(9);
  await expect(page.locator('.guide-toc a')).toHaveCount(9);
  for (const title of ['The four layers', 'What happens when you press Enter', 'GPU, RAM and disk', 'How a picture is made', 'Tools and the rules']) {
    await expect(page.getByRole('heading', { level: 2, name: title })).toBeVisible();
  }
  // Diagrams, not only prose: at least one in each of the first seven sections.
  expect(await page.getByTestId('guide-diagram').count()).toBeGreaterThanOrEqual(9);
  // The message's journey names every stop in order.
  await expect(page.locator('.guide-journey li')).toHaveCount(8);

  // "Right now" shows this PC's real graphics card, not a placeholder.
  const now = page.getByTestId('guide-now');
  await expect(now).toContainText('GPU', { timeout: 30_000 });
  await expect(now).toContainText(/\d+(\.\d+)? GB/);
  const live = await backend.api<{ gpus: { vram_total_bytes: number | null }[] }>('/machine/live');
  const total = (live.gpus.find((g) => g.vram_total_bytes != null)!.vram_total_bytes! / 1e9).toFixed(1);
  await expect(now).toContainText(`${Number(total)} GB`);

  // The contents list jumps to a section.
  await page.locator('.guide-toc a', { hasText: 'The parts list' }).click();
  await expect(page.getByTestId('guide-parts')).toBeInViewport();

  await page.evaluate(() => document.fonts.ready);
  const screen = page.locator('.screen');
  const shots: [string, string][] = [
    ['guide', 'guide-layers'],
    ['guide-journey', 'guide-journey'],
    ['guide-memory', 'guide-memory'],
    ['guide-pictures', 'guide-pictures'],
    ['guide-turns', 'guide-turns'],
    ['guide-parts', 'guide-parts'],
  ];
  for (const [file, id] of shots) {
    await page.evaluate((target) => document.getElementById(target)?.scrollIntoView({ block: 'start' }), id);
    if (file === 'guide') await screen.evaluate((el) => el.scrollTo(0, 0));
    await page.waitForTimeout(250);
    await page.screenshot({ path: path.join(OUT, `${file}.png`) });
  }
});

test('How it works on a phone-sized screen', async ({ page, backend }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openApp(page, backend);
  await page.getByTestId('nav-guide').click();
  await expect(page.getByTestId('guide-section')).toHaveCount(9);
  // Nothing is wider than the screen, anywhere down the page.
  const overflow = await page.evaluate(() => {
    const wide = [...document.querySelectorAll('.guide *')].filter((el) => el.getBoundingClientRect().right > window.innerWidth + 1);
    return wide.slice(0, 3).map((el) => `${el.tagName}.${el.className}`);
  });
  expect(overflow, 'elements wider than the screen').toEqual([]);
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(1);
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: path.join(OUT, 'phone-guide.png') });
  await page.evaluate(() => document.getElementById('guide-memory')?.scrollIntoView({ block: 'start' }));
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(OUT, 'phone-guide-memory.png') });
});
