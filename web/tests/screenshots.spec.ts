// Saves one screenshot per screen to docs/screenshots (1440x900, headless Chromium), from a
// private backend with a throwaway data folder. Run with `npm run screenshots`.

import fs from 'node:fs';
import path from 'node:path';
import { REPO } from './backend';
import { expect, openApp, send, test, waitForReply } from './fixtures';
import { failedJob, finishedFinetune, finishedHeretic, interruptedJob, mockLab, runningFinetune } from './lab-mocks';

const OUT = path.join(REPO, 'docs', 'screenshots');

test('screenshots of every screen', async ({ page, backend }) => {
  test.setTimeout(600_000);
  fs.mkdirSync(OUT, { recursive: true });
  const shot = async (name: string) => {
    // Let fonts and transitions settle so the picture is the resting state.
    await page.evaluate(() => document.fonts.ready);
    await page.waitForTimeout(350);
    await page.screenshot({ path: path.join(OUT, `${name}.png`) });
  };

  // A few older conversations so the list looks like a used app rather than an empty one.
  for (const title of ['Notes on reading a schematic', 'Draft: letter to the housing society', 'Raga Yaman practice plan', 'Why is my build slow']) {
    await backend.api('/conversations', { body: { title } });
  }

  await page.setViewportSize({ width: 1440, height: 900 });
  await openApp(page, backend);

  // --- chat: empty state ---------------------------------------------------------------------
  await expect(page.getByTestId('empty-chat')).toBeVisible();
  await expect(page.getByTestId('model-current')).not.toHaveText(/Loading/, { timeout: 30_000 });
  await shot('chat-empty');

  // --- chat: a finished exchange with tool cards ----------------------------------------------
  fs.writeFileSync(path.join(backend.outDir, 'notes.txt'), 'The lotus opens at dawn.\n');
  await send(
    page,
    'Read notes.txt with the read_file tool, then use the write_file tool to save its text in upper case as shout.txt (relative path shout.txt).',
  );
  const write = page.locator('[data-testid="tool-card"][data-tool="write_file"]').first();
  await expect(write).toHaveAttribute('data-state', 'waiting', { timeout: 60_000 });
  await shot('chat-approval');
  await write.getByTestId('tool-allow').click();
  await expect(write).toHaveAttribute('data-state', 'done', { timeout: 60_000 });
  await waitForReply(page);

  await send(
    page,
    'Thank you. Now, without tools: give me a markdown table of three Indian classical instruments (name, family, one-line description), and a five-line Python function that converts a frequency in hertz to the nearest note name.',
  );
  // Mid-reply: the thinking block open, or the answer arriving with its caret.
  await expect(page.locator('[data-testid="assistant-message"][data-streaming="true"]')).toBeVisible({ timeout: 120_000 });
  await page.screenshot({ path: path.join(OUT, 'chat-streaming.png') });
  await waitForReply(page);
  // Show the tool cards and the start of the formatted answer.
  await page.getByTestId('thread').evaluate((el) => el.scrollTo(0, 0));
  await shot('chat');
  await page.getByTestId('thread').evaluate((el) => el.scrollTo(0, el.scrollHeight));
  await shot('chat-answer');

  // --- menus and the shortcut list -------------------------------------------------------------
  await page.getByTestId('model-picker').click();
  await expect(page.getByTestId('model-menu')).toBeVisible();
  await shot('chat-model-picker');
  await page.keyboard.press('Escape');
  await page.getByTestId('tools-picker').click();
  await expect(page.getByTestId('toolset-files')).toBeVisible();
  await shot('chat-tools-picker');
  await page.keyboard.press('Escape');
  await page.getByTestId('preset-picker').click();
  await expect(page.getByTestId('preset-option').first()).toBeVisible();
  await shot('chat-preset-picker');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Control+/');
  await expect(page.getByTestId('shortcut-help')).toBeVisible();
  await shot('shortcuts');
  await page.keyboard.press('Escape');
  await page.getByTestId('tool-card').first().locator('.toolcard-head').click();
  await page.getByTestId('thinking').first().locator('.thinking-head').click();
  await shot('chat-tool-open');
  await page.getByTestId('tool-card').first().locator('.toolcard-head').click();
  await page.getByTestId('thinking').first().locator('.thinking-head').click();

  // --- chat at 200% ---------------------------------------------------------------------------
  await page.getByTestId('nav-settings').click();
  await page.getByTestId('scale-200').click();
  await expect(page.getByTestId('scale-value')).toHaveText('200%');
  await shot('settings-200');
  await page.getByTestId('nav-chat').click();
  await expect(page.getByTestId('assistant-message').first()).toBeVisible();
  await page.getByTestId('tool-card').first().scrollIntoViewIfNeeded();
  await shot('chat-200');

  // --- a 1080p television at 300% -------------------------------------------------------------
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.getByTestId('nav-settings').click();
  await page.getByTestId('scale-300').click();
  await expect(page.getByTestId('scale-value')).toHaveText('300%');
  await page.getByTestId('nav-chat').click();
  await expect(page.getByTestId('assistant-message').first()).toBeVisible();
  await shot('chat-tv-300');
  await page.getByTestId('nav-models').click();
  await expect(page.getByTestId('installed-model').first()).toBeVisible({ timeout: 30_000 });
  await shot('models-tv-300');

  // --- back to 100% for the other screens -----------------------------------------------------
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.getByTestId('nav-settings').click();
  await page.getByTestId('scale-100').click();
  await expect(page.getByTestId('scale-value')).toHaveText('100%');

  await page.getByTestId('nav-models').click();
  await expect(page.getByTestId('installed-model').first()).toBeVisible({ timeout: 30_000 });
  await expect(page.getByTestId('recommended-model').first()).toBeVisible();
  await shot('models');
  await page.getByTestId('recommended-model').last().scrollIntoViewIfNeeded();
  await shot('models-recommended');
  await page.getByTestId('import-form').scrollIntoViewIfNeeded();
  await page.getByTestId('edit-defaults').first().click();
  await page.getByTestId('defaults-editor').scrollIntoViewIfNeeded();
  await shot('models-defaults');

  await page.getByTestId('nav-machine').click();
  await expect(page.getByTestId('machine-summary')).toContainText('memory', { timeout: 30_000 });
  // Let the sparklines collect a few readings.
  await page.waitForTimeout(14_000);
  await shot('machine');

  await page.getByTestId('nav-tools').click();
  await expect(page.getByTestId('tool-row').first()).toBeVisible();
  await expect(page.getByTestId('audit-row').first()).toBeVisible();
  await shot('tools');
  await page.getByTestId('audit-table').scrollIntoViewIfNeeded();
  await shot('tools-audit');

  await page.getByTestId('nav-settings').click();
  await expect(page.getByTestId('storage-paths')).toBeVisible();
  await expect(page.getByTestId('provider-status').first()).not.toContainText('Checking', { timeout: 30_000 });
  await shot('settings');
  await page.getByTestId('storage-paths').scrollIntoViewIfNeeded();
  await shot('settings-lower');
  await page.getByTestId('scale-slider').scrollIntoViewIfNeeded();

  // --- light theme, and a laptop-sized window -------------------------------------------------
  await page.getByTestId('theme-light').click();
  await shot('settings-light');
  await page.getByTestId('nav-models').click();
  await expect(page.getByTestId('installed-model').first()).toBeVisible({ timeout: 30_000 });
  await shot('models-light');
  await page.getByTestId('nav-machine').click();
  await expect(page.getByTestId('machine-summary')).toContainText('memory', { timeout: 30_000 });
  await shot('machine-light');
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.getByTestId('nav-chat').click();
  await expect(page.getByTestId('assistant-message').first()).toBeVisible();
  await page.getByTestId('tool-card').first().scrollIntoViewIfNeeded();
  await shot('chat-light-1280');
  await page.getByTestId('nav-settings').click();
  await page.getByTestId('theme-dark').click();

  // --- the token screen -----------------------------------------------------------------------
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.evaluate(() => localStorage.clear());
  await page.goto(backend.origin);
  await expect(page.getByTestId('token-screen')).toBeVisible();
  await shot('token');
});

// Needs no model: the Hugging Face section and its token card.
test('screenshots of the Hugging Face screens', async ({ page, backend }) => {
  test.setTimeout(180_000);
  fs.mkdirSync(OUT, { recursive: true });
  const shot = async (name: string) => {
    await page.evaluate(() => document.fonts.ready);
    await page.waitForTimeout(350);
    await page.screenshot({ path: path.join(OUT, `${name}.png`) });
  };
  await page.setViewportSize({ width: 1440, height: 900 });
  await openApp(page, backend);

  await page.getByTestId('nav-models').click();
  await expect(page.getByTestId('recommended-model').first()).toBeVisible({ timeout: 30_000 });
  await page.getByTestId('hf-search').fill('qwen3.5 2b');
  await page.getByTestId('hf-search').press('Enter');
  const repo = page.locator('[data-testid="hf-repo"][data-repo="unsloth/Qwen3.5-2B-GGUF"]');
  await repo.locator('.hf-repo-head').click({ timeout: 30_000 });
  await expect(repo.getByTestId('hf-file').first()).toBeVisible({ timeout: 30_000 });
  await page.getByTestId('hf-section').scrollIntoViewIfNeeded();
  await page.getByTestId('hf-section').evaluate((el) => el.scrollIntoView({ block: 'start' }));
  await shot('models-huggingface');

  // The small form that a Download button opens.
  const row = repo.locator('[data-testid="hf-file"][data-file="Qwen3.5-2B-Q4_K_M.gguf"]');
  await row.getByTestId('hf-download').click();
  await row.getByTestId('hf-form').evaluate((el) => el.scrollIntoView({ block: 'center' }));
  await shot('models-huggingface-download');

  await page.getByTestId('nav-settings').click();
  await expect(page.getByTestId('hf-token-status')).not.toHaveAttribute('data-set', 'unknown');
  await page.getByTestId('hf-token-status').evaluate((el) => el.scrollIntoView({ block: 'center' }));
  await shot('settings-huggingface');
});

// Needs no model: the Lab, with jobs played from tests/lab-mocks.ts (the readiness panel and the
// dataset check are the real server's answers; the jobs and their numbers are stand-ins).
test('screenshots of the Lab', async ({ page, backend }) => {
  test.setTimeout(180_000);
  fs.mkdirSync(OUT, { recursive: true });
  const shot = async (name: string) => {
    await page.evaluate(() => document.fonts.ready);
    await page.waitForTimeout(350);
    await page.screenshot({ path: path.join(OUT, `${name}.png`) });
  };
  const good = path.join(backend.sandbox, 'river-answers.jsonl');
  fs.writeFileSync(
    good,
    Array.from({ length: 48 }, (_, i) =>
      JSON.stringify({
        messages: [
          { role: 'user', content: `Tell me about river number ${i + 1}.` },
          { role: 'assistant', content: `River ${i + 1} runs to the sea.\n\nThat is all from the riverbank.` },
        ],
      }),
    ).join('\n') + '\n',
  );
  const running = runningFinetune();
  await mockLab(page, { jobs: [finishedHeretic(), finishedFinetune(), interruptedJob(), failedJob()], startAs: running });
  await page.setViewportSize({ width: 1440, height: 900 });
  await openApp(page, backend);
  await page.getByTestId('nav-lab').click();
  await expect(page.getByTestId('lab-readiness')).toBeVisible();
  await expect(page.getByTestId('lab-base').first()).toBeVisible();
  await shot('lab');

  await page.getByTestId('lab-dataset-path').fill(good);
  await page.getByTestId('lab-dataset-check').click();
  await expect(page.getByTestId('lab-dataset-result')).toHaveAttribute('data-ok', 'true');
  await page.getByTestId('lab-dataset-result').evaluate((el) => el.scrollIntoView({ block: 'center' }));
  await shot('lab-dataset');

  await page.getByTestId('lab-tab-heretic').click();
  await page.locator('[data-testid="lab-heretic-preset"][data-preset="default"]').click();
  await page.getByTestId('lab-heretic-form').evaluate((el) => el.scrollIntoView({ block: 'start' }));
  await shot('lab-heretic');

  await page.getByTestId('lab-history').evaluate((el) => el.scrollIntoView({ block: 'end' }));
  await shot('lab-history');

  await page.getByTestId('lab-history-row').filter({ hasText: 'Fine-tune' }).filter({ hasText: 'finished' }).click();
  await expect(page.getByTestId('lab-finetune-result')).toBeVisible();
  await shot('lab-finetune-result');
  await page.getByTestId('lab-samples').evaluate((el) => el.scrollIntoView({ block: 'start' }));
  await shot('lab-finetune-samples');
  await page.getByTestId('lab-back').click();

  await page.getByTestId('lab-history-row').filter({ hasText: 'Modify' }).click();
  await expect(page.getByTestId('lab-heretic-result')).toBeVisible();
  await shot('lab-heretic-result');
  await page.getByTestId('lab-back').click();

  await page.getByTestId('lab-history-row').filter({ hasText: 'interrupted' }).click();
  await expect(page.getByTestId('lab-interrupted')).toBeVisible();
  await shot('lab-interrupted');
  await page.getByTestId('lab-back').click();

  // A running job: start the built-in example (answered by the stand-in) and let the chart fill.
  await page.getByTestId('lab-tab-finetune').click();
  await page.getByTestId('lab-smoke').check();
  await page.getByTestId('lab-finetune-start').click();
  await expect(page.getByTestId('lab-job')).toHaveAttribute('data-status', 'running');
  await expect.poll(async () => Number(await page.getByTestId('loss-chart').getAttribute('data-points')), { timeout: 30_000 }).toBeGreaterThanOrEqual(30);
  await shot('lab-running');
});
