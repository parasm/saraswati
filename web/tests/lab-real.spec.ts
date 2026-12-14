// REAL Lab jobs, through the UI, on the GPU. Opt-in: `npm run test:lab-real` (it sets LAB_REAL=1).
// One fine-tune of the built-in example runs to the end (about 2.5 minutes with the base model
// already downloaded), a second is cancelled during training. Nothing here is mocked. The
// screenshots it takes are the ones in docs/screenshots that show real numbers.
//
// The models the jobs make are written to ~/.saraswati/models/gguf/lab under the two names
// below; this spec removes exactly those files when it ends.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { FAST_MODEL, REPO } from './backend';
import { expect, openApp, send, test, waitForReply } from './fixtures';

const OUT = path.join(REPO, 'docs', 'screenshots');
const MODEL = 'ui-real-signoff';
const CANCELLED = 'ui-real-cancel';
const SIGN_OFF = 'That is all from the riverbank.';
const LAB_MODELS = path.join(os.homedir(), '.saraswati', 'models', 'gguf', 'lab');

async function shot(page: Page, name: string): Promise<void> {
  fs.mkdirSync(OUT, { recursive: true });
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(OUT, `${name}.png`) });
}

interface Status {
  tools: { tool: string; ready: boolean }[];
  converter_ready: boolean;
  running_job: { id: string; status: string } | null;
}

test('a real fine-tune from the Lab: live view, result, compare, chat; then a cancelled one', async ({ page, backend, browser }) => {
  test.setTimeout(25 * 60_000);
  const status = await backend.api<Status>('/lab/status');
  test.skip(!status.tools.find((t) => t.tool === 'finetune')?.ready || !status.converter_ready, 'fine-tuning is not set up on this PC');
  expect(status.running_job, 'another Lab job is running on this PC').toBeNull();

  try {
    await openApp(page, backend);
    await page.getByTestId('nav-lab').click();
    await expect(page.getByTestId('lab-tool-finetune')).toHaveAttribute('data-ready', 'true');

    // --- start the built-in example -------------------------------------------------------------
    await page.getByTestId('lab-smoke').check();
    await page.getByTestId('lab-finetune-name').fill(MODEL);
    await expect(page.getByTestId('lab-finetune-start')).toBeEnabled();
    await page.getByTestId('lab-finetune-start').click();
    const job = page.getByTestId('lab-job');
    await expect(job).toHaveAttribute('data-kind', 'finetune');
    await expect(job).toHaveAttribute('data-status', /queued|running/);

    // Everything the live view shows is recorded as it changes, to check afterwards that it moved.
    await page.evaluate(() => {
      const seen = { steps: [] as string[], points: [] as number[], logLengths: [] as number[] };
      (window as unknown as { __seen: typeof seen }).__seen = seen;
      const sample = () => {
        const step = document.querySelector('[data-testid="lab-step"] strong')?.textContent ?? '';
        if (/^Step \d+ of \d+$/.test(step) && seen.steps[seen.steps.length - 1] !== step) seen.steps.push(step);
        const points = Number(document.querySelector('[data-testid="loss-chart"]')?.getAttribute('data-points') ?? 0);
        if (points > 0 && seen.points[seen.points.length - 1] !== points) seen.points.push(points);
        const log = document.querySelector('[data-testid="lab-log"]')?.textContent?.length ?? 0;
        if (log > 0 && seen.logLengths[seen.logLengths.length - 1] !== log) seen.logLengths.push(log);
      };
      new MutationObserver(sample).observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true });
      sample();
    });
    const seen = () => page.evaluate(() => (window as unknown as { __seen: { steps: string[]; points: number[]; logLengths: number[] } }).__seen);

    await expect(job).toHaveAttribute('data-status', 'running', { timeout: 60_000 });
    await expect(page.getByTestId('lab-indicator')).toContainText('Lab job running', { timeout: 30_000 });
    await expect(job.getByTestId('lab-step')).toContainText(/Step \d+ of \d+/, { timeout: 60_000 });
    await expect(page.getByTestId('lab-log')).not.toHaveText('Waiting for the first lines.', { timeout: 60_000 });

    // --- chat is refused while the job holds the GPU, in the server's own words ------------------
    const chat = await page.context().newPage();
    await openApp(chat, backend);
    await send(chat, 'Reply with the single word: hello');
    const refused = chat.getByTestId('turn-error');
    await expect(refused).toBeVisible({ timeout: 30_000 });
    await expect(refused).toContainText('a Lab job');
    await expect(refused).toContainText('is using the GPU');
    await expect(refused).toContainText('cancel it in the Lab');
    await expect(chat.getByTestId('assistant-text')).toHaveCount(0);
    await chat.close();

    // --- training: loss points arrive and the chart draws ----------------------------------------
    const chart = page.getByTestId('loss-chart');
    await expect(chart).toBeVisible({ timeout: 6 * 60_000 });
    await expect(chart.locator('polyline.loss-line')).toHaveCount(1);
    await expect.poll(async () => Number(await chart.getAttribute('data-points')), { timeout: 3 * 60_000 }).toBeGreaterThanOrEqual(8);
    const log = page.getByTestId('lab-log');
    await expect(log).toHaveAttribute('data-following', 'true');
    expect(await log.evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight), 'the log is at its end').toBeLessThanOrEqual(4);
    if ((await job.getAttribute('data-status')) === 'running') {
      await shot(page, 'lab-running');
      // The same running job on a phone-sized screen.
      const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true });
      const small = await phone.newPage();
      await small.goto(backend.url);
      await expect(small.getByTestId('chat-screen')).toBeVisible();
      await small.goto(`${backend.origin}/${new URL(page.url()).hash}`);
      await expect(small.getByTestId('loss-chart')).toBeVisible({ timeout: 30_000 });
      await shot(small, 'phone-lab-job');
      await phone.close();
    }

    // --- the end: succeeded, with a model ---------------------------------------------------------
    await expect(job).toHaveAttribute('data-status', 'succeeded', { timeout: 10 * 60_000 });
    const record = await seen();
    expect(record.steps.length, `the step counter advanced: ${record.steps.join(', ')}`).toBeGreaterThanOrEqual(3);
    expect(record.points.length, `loss points arrived in several batches: ${record.points.join(', ')}`).toBeGreaterThanOrEqual(2);
    for (let i = 1; i < record.points.length; i++) expect(record.points[i]!).toBeGreaterThan(record.points[i - 1]!);
    expect(record.logLengths.length, 'the log grew while the job ran').toBeGreaterThanOrEqual(5);

    const result = page.getByTestId('lab-finetune-result');
    await expect(result).toBeVisible();
    await expect(result.getByTestId('lab-added')).toContainText(`Added to models as ${MODEL}`);
    await expect(result.getByTestId('lab-added').getByTestId('model-label')).toHaveText('fine-tuned');
    await expect(page.getByTestId('lab-indicator')).toHaveCount(0, { timeout: 30_000 });
    await expect(page.getByTestId('loss-latest')).toHaveText(/^\d+\.\d+$/);

    // The habit: (almost) never before, (almost) always after.
    const habit = page.getByTestId('lab-habit');
    await expect(habit).toContainText(SIGN_OFF);
    const rates = (await habit.locator('.lab-habit-rows b').allTextContents()).map((t) => Number(t.replace('%', '')));
    expect(rates).toHaveLength(2);
    expect(rates[0]!, 'base answers that end with the line (%)').toBeLessThanOrEqual(10);
    expect(rates[1]!, 'tuned answers that end with the line (%)').toBeGreaterThanOrEqual(80);

    // Before and after, on the same prompts.
    await page.getByTestId('lab-job').evaluate((el) => el.scrollIntoView({ block: 'start' }));
    await shot(page, 'lab-finetune-result');
    if (await page.getByTestId('lab-samples-all').count()) await page.getByTestId('lab-samples-all').click();
    const samples = page.getByTestId('lab-sample');
    const count = await samples.count();
    expect(count).toBeGreaterThanOrEqual(3);
    let tunedWithLine = 0;
    for (let i = 0; i < count; i++) {
      const replies = await samples.nth(i).locator('.lab-reply').allTextContents();
      expect(replies).toHaveLength(2);
      expect(replies[0]!.trim().endsWith(SIGN_OFF), `base answer ${i + 1} does not end with the line`).toBe(false);
      if (replies[1]!.trim().endsWith(SIGN_OFF)) tunedWithLine += 1;
    }
    expect(tunedWithLine / count, 'share of tuned answers that end with the line').toBeGreaterThanOrEqual(0.8);
    await page.getByTestId('lab-samples-all').click();
    await page.getByTestId('lab-samples').evaluate((el) => el.scrollIntoView({ block: 'start' }));
    await shot(page, 'lab-finetune-samples');

    // --- compare on a prompt of our own, against an installed model --------------------------------
    const compare = page.getByTestId('lab-compare');
    await compare.getByTestId('lab-compare-prompt').fill('Name one river in India and say one thing about it.');
    await compare.getByTestId('lab-compare-model').selectOption(FAST_MODEL);
    await compare.getByTestId('lab-compare-go').click();
    const answers = page.getByTestId('lab-compare-answers');
    await expect(answers).toBeVisible({ timeout: 4 * 60_000 });
    const cards = answers.locator(':scope > div');
    await expect(cards).toHaveCount(2);
    await expect(cards.nth(0)).toContainText(MODEL);
    await expect(cards.nth(0).getByTestId('model-label')).toHaveText('fine-tuned');
    await expect(cards.nth(0).locator('.lab-reply')).toContainText(SIGN_OFF);
    await expect(cards.nth(1)).toContainText(FAST_MODEL);
    await expect(cards.nth(1).locator('.lab-reply')).not.toContainText(SIGN_OFF);
    await expect(answers.locator('.lab-reply-error')).toHaveCount(0);

    // --- open it in chat and talk to it ------------------------------------------------------------
    await result.getByTestId('lab-open-chat').click();
    await expect(page.getByTestId('chat-screen')).toBeVisible();
    await expect(page.getByTestId('model-current')).toHaveText(MODEL);
    await expect(page.getByTestId('model-picker').getByTestId('model-label')).toHaveText('fine-tuned');
    // It was trained with thinking off, so the chat opens with thinking off for it.
    await page.getByTestId('model-picker').click();
    await expect(page.getByTestId('think-off')).toHaveAttribute('aria-checked', 'true');
    await page.keyboard.press('Escape');
    await send(page, 'What is a river delta? Answer in one sentence.');
    await waitForReply(page, 5 * 60_000);
    const reply = page.getByTestId('assistant-message').last();
    await expect(reply.getByTestId('reply-model')).toContainText(MODEL);
    await expect(reply.getByTestId('reply-model').getByTestId('model-label')).toHaveText('fine-tuned');
    await expect(reply.getByTestId('assistant-text')).toContainText(SIGN_OFF);
    await page.getByTestId('model-picker').click();
    await expect(page.locator(`[data-testid="model-option"][data-model="${MODEL}"]`).getByTestId('model-label')).toHaveText('fine-tuned');
    await page.keyboard.press('Escape');
    await page.getByTestId('nav-models').click();
    await expect(page.locator(`[data-testid="installed-model"][data-model="${MODEL}"]`).getByTestId('model-label')).toHaveText('fine-tuned', { timeout: 30_000 });

    // --- a second job, cancelled during training -----------------------------------------------------
    await page.getByTestId('nav-lab').click();
    await page.getByTestId('lab-smoke').check();
    await page.getByTestId('lab-finetune-name').fill(CANCELLED);
    await page.getByTestId('lab-finetune-start').click();
    await expect(job).toHaveAttribute('data-status', 'running', { timeout: 60_000 });
    await expect(page.getByTestId('loss-chart')).toBeVisible({ timeout: 6 * 60_000 });
    await page.getByTestId('lab-cancel').click();
    await page.getByRole('dialog', { name: 'Cancel this job?' }).getByTestId('confirm').click();
    await expect(job).toHaveAttribute('data-status', 'cancelled', { timeout: 60_000 });
    await expect(job.getByTestId('lab-job-status')).toHaveText('cancelled');
    await expect(page.getByTestId('lab-finetune-result')).toHaveCount(0);
    await page.getByTestId('lab-back').click();
    // Start is available again.
    await page.getByTestId('lab-smoke').check();
    await expect(page.getByTestId('lab-finetune-start')).toBeEnabled({ timeout: 30_000 });
    await expect(page.getByTestId('lab-running')).toHaveCount(0);

    const rows = page.getByTestId('lab-history-row');
    await expect(rows).toHaveCount(2);
    await expect(rows.nth(0)).toHaveAttribute('data-status', 'cancelled');
    await expect(rows.nth(1)).toHaveAttribute('data-status', 'succeeded');
    await expect(rows.nth(1)).toContainText(`Added as ${MODEL}`);
    await page.getByTestId('lab-history').evaluate((el) => el.scrollIntoView({ block: 'end' }));
    await shot(page, 'lab-history');

    // Deleting the cancelled job takes it out of the list (and off the server).
    await page.locator('.lab-history-item').filter({ hasText: 'cancelled' }).getByTestId('lab-history-delete').click();
    await page.getByRole('dialog', { name: 'Delete this job?' }).getByTestId('confirm').click();
    await expect(rows).toHaveCount(1);
    const left = await backend.api<{ jobs: { job: { status: string } }[] }>('/lab/jobs');
    expect(left.jobs.map((j) => j.job.status)).toEqual(['succeeded']);
  } finally {
    // Leave nothing running on the GPU, and none of this run's model files behind.
    const now = await backend.api<Status>('/lab/status').catch(() => null);
    if (now?.running_job) await backend.api(`/lab/jobs/${now.running_job.id}/cancel`, { method: 'POST', body: {} }).catch(() => undefined);
    await backend.api('/machine/unload-all', { method: 'POST', body: {} }).catch(() => undefined);
    for (const name of [MODEL, CANCELLED]) {
      for (const file of fs.existsSync(LAB_MODELS) ? fs.readdirSync(LAB_MODELS) : []) {
        // Only files this run named: `<name>-<quantization>.gguf`.
        if (new RegExp(`^${name}-[A-Za-z0-9_]+\\.gguf$`).test(file)) fs.rmSync(path.join(LAB_MODELS, file), { force: true });
      }
    }
  }
});
