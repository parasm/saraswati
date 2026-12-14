// The Lab screen. Jobs are played from tests/lab-mocks.ts (a real one needs the GPU for a long
// time); the readiness panel reads the real GET /api/lab/status, and the dataset check calls the
// real POST /api/lab/dataset/check on files written into the test server's readable folder.
// None of these tests makes a model generate.

import fs from 'node:fs';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { expect, openApp, test } from './fixtures';
import {
  failedJob,
  finishedFinetune,
  finishedHeretic,
  interruptedJob,
  mockLab,
  runningFinetune,
  runningHeretic,
} from './lab-mocks';

interface RealStatus {
  tools: { tool: string; ready: boolean; hint: string | null; about: string }[];
  converter_ready: boolean;
  gpu_free_mib: number | null;
  gpu_total_mib: number | null;
  disk_free_gb: number | null;
  bases: { repo: string; title: string; licence: string; finetune_vram_mib: number }[];
  heretic_presets: { id: string; title: string; about: string; harmless: boolean }[];
  heretic_version: string;
}

/** Both tools set up and nothing running, whatever this PC's real state is. */
function allReady(status: Record<string, unknown>): void {
  for (const tool of status['tools'] as { ready: boolean; hint: string | null }[]) {
    tool.ready = true;
    tool.hint = null;
  }
  status['converter_ready'] = true;
}

async function openLab(page: Page): Promise<void> {
  await page.getByTestId('nav-lab').click();
  await expect(page.getByTestId('lab-screen')).toBeVisible();
}

function exampleLine(i: number): string {
  return JSON.stringify({
    messages: [
      { role: 'user', content: `Tell me about river number ${i}.` },
      { role: 'assistant', content: `River ${i} runs to the sea.\n\nThat is all from the riverbank.` },
    ],
  });
}

test.describe('Saraswati Lab', () => {
  test('the readiness panel shows what is set up, and setting a tool up is a job', async ({ page, backend }) => {
    const real = await backend.api<RealStatus>('/lab/status');
    const mock = await mockLab(page, {
      // Fine-tuning stays as this PC really is; Heretic is shown as not set up.
      status: (status) => {
        const heretic = (status['tools'] as RealStatus['tools']).find((t) => t.tool === 'heretic')!;
        heretic.ready = false;
        heretic.hint = 'not set up yet: run `saraswati lab setup heretic` (downloads several GB)';
      },
    });
    await openApp(page, backend);
    await openLab(page);

    const panel = page.getByTestId('lab-readiness');
    const finetune = real.tools.find((t) => t.tool === 'finetune')!;
    await expect(panel.getByTestId('lab-tool-finetune')).toHaveAttribute('data-ready', String(finetune.ready));
    await expect(panel.getByTestId('lab-tool-finetune')).toContainText(finetune.about);
    await expect(panel.getByTestId('lab-converter')).toHaveAttribute('data-ready', String(real.converter_ready));
    if (real.gpu_total_mib != null) {
      await expect(panel.getByTestId('lab-gpu')).toContainText(`of ${((real.gpu_total_mib * 1048576) / 1e9).toFixed(1)} GB`);
    }
    if (real.disk_free_gb != null) await expect(panel.getByTestId('lab-disk')).toContainText(/\d+ GB/);

    const heretic = panel.getByTestId('lab-tool-heretic');
    await expect(heretic).toHaveAttribute('data-ready', 'false');
    await expect(heretic).toContainText('not ready');
    await expect(heretic).toContainText('downloads several GB');
    // Nothing can be started with a tool that is not set up, and the form says why.
    await page.getByTestId('lab-tab-heretic').click();
    await expect(page.getByTestId('lab-heretic-start')).toBeDisabled();
    await expect(page.getByTestId('lab-heretic-start-reason')).toContainText('Set up Heretic first');

    await heretic.getByTestId('lab-setup-heretic').click();
    const dialog = page.getByRole('dialog', { name: 'Set up Heretic?' });
    await expect(dialog).toContainText('downloads several GB');
    await dialog.getByTestId('confirm').click();
    await expect.poll(() => mock.started).toEqual([{ path: '/lab/setup', body: { tool: 'heretic' } }]);
    // The setup run opens as a job like any other.
    const job = page.getByTestId('lab-job');
    await expect(job).toHaveAttribute('data-kind', 'setup-heretic');
    await expect(job).toContainText('Set up Heretic');
    await expect(job.getByTestId('lab-step')).toContainText('Step 1 of 5');
  });

  test('a dataset is checked by the server: problems by line for a bad file, a preview for a good one', async ({ page, backend }) => {
    const bad = path.join(backend.sandbox, 'bad.jsonl');
    const good = path.join(backend.sandbox, 'good.jsonl');
    fs.writeFileSync(bad, [exampleLine(1), 'this line is not JSON', JSON.stringify({ messages: [{ role: 'user', content: 'no answer here' }] })].join('\n') + '\n');
    fs.writeFileSync(good, Array.from({ length: 25 }, (_, i) => exampleLine(i + 1)).join('\n') + '\n');
    const mock = await mockLab(page, { status: allReady });
    await openApp(page, backend);
    await openLab(page);

    const form = page.getByTestId('lab-finetune-form');
    await expect(form).toContainText('trains a small add-on');
    const start = page.getByTestId('lab-finetune-start');
    await expect(start).toBeDisabled();
    await expect(page.getByTestId('lab-finetune-start-reason')).toContainText('Check a dataset first');

    // Each base shows its size, what it needs, its licence and whether it fits this card.
    const bases = form.getByTestId('lab-base');
    await expect(bases).toHaveCount(3);
    // Either its download size, or that it is already on this PC (the server says which).
    await expect(bases.first()).toContainText(/GB download|already downloaded/);
    await expect(bases.first()).toContainText('of GPU memory');
    await expect(bases.first()).toContainText('Apache-2.0');
    await expect(bases.getByTestId('fit-badge')).toHaveCount(3);

    const field = page.getByTestId('lab-dataset-path');
    await field.fill(bad);
    await page.getByTestId('lab-dataset-check').click();
    const result = page.getByTestId('lab-dataset-result');
    await expect(result).toHaveAttribute('data-ok', 'false');
    await expect(result).toContainText('needs fixing');
    await expect(result).toContainText('1 usable example');
    await expect(result).toContainText('2 lines have a problem');
    const problems = page.getByTestId('lab-dataset-problems');
    await expect(problems).toContainText('Line 2');
    await expect(problems).toContainText('Not valid JSON');
    await expect(problems).toContainText('Line 3');
    await expect(problems).toContainText('assistant');
    await expect(start).toBeDisabled();

    // A file outside the allowed folders is refused, with the server's sentence.
    await field.fill('C:\\Windows\\win.ini');
    await page.getByTestId('lab-dataset-check').click();
    await expect(form.getByRole('alert')).toContainText('outside the allowed folders');
    await expect(start).toBeDisabled();

    await field.fill(good);
    await field.press('Enter');
    await expect(result).toHaveAttribute('data-ok', 'true');
    await expect(result).toContainText('25 usable examples');
    const preview = page.getByTestId('lab-dataset-preview');
    await expect(preview.locator('.lab-example')).toHaveCount(3);
    await expect(preview).toContainText('Tell me about river number 1.');
    await expect(preview).toContainText('That is all from the riverbank.');
    await expect(start).toBeEnabled();

    // Editing the path after the check takes the pass away again.
    await field.fill(`${good}x`);
    await expect(start).toBeDisabled();
    await field.fill(good);
    await expect(start).toBeEnabled();

    await page.getByTestId('lab-preset-standard').check();
    await page.getByTestId('lab-finetune-name').fill('river-guide');
    await start.click();
    await expect.poll(() => mock.started).toEqual([
      { path: '/lab/finetune', body: { base: 'unsloth/Qwen3.5-0.8B', preset: 'standard', dataset: good, name: 'river-guide' } },
    ]);
    await expect(page.getByTestId('lab-job')).toHaveAttribute('data-kind', 'finetune');
  });

  test('the built-in example needs no file', async ({ page, backend }) => {
    const mock = await mockLab(page, { status: allReady });
    await openApp(page, backend);
    await openLab(page);
    await expect(page.getByTestId('lab-finetune-start')).toBeDisabled();
    await page.getByTestId('lab-smoke').check();
    await expect(page.getByTestId('lab-smoke-label')).toContainText('150 made-up conversations');
    await expect(page.getByTestId('lab-dataset-path')).toBeDisabled();
    await page.getByTestId('lab-base').nth(1).click();
    await page.getByTestId('lab-finetune-start').click();
    await expect.poll(() => mock.started).toEqual([{ path: '/lab/finetune', body: { base: 'unsloth/Qwen3.5-2B', preset: 'quick', smoke: true } }]);
  });

  test('a running fine-tune shows its step, a growing loss chart and a log, and can be cancelled', async ({ page, backend }) => {
    const mock = await mockLab(page, { status: allReady, jobs: [runningFinetune()] });
    await openApp(page, backend);

    // The navigation says a job holds the GPU, on any screen, and leads to it.
    await expect(page.getByTestId('lab-indicator')).toContainText('Lab job running');
    await expect(page.getByTestId('nav-lab-running')).toBeAttached();
    await openLab(page);
    await expect(page.getByTestId('lab-running')).toContainText('A job is running');
    // Only one job at a time: both Start buttons are off, and say why.
    await page.getByTestId('lab-smoke').check();
    await expect(page.getByTestId('lab-finetune-start')).toBeDisabled();
    await expect(page.getByTestId('lab-finetune-start-reason')).toContainText('Another job is running');
    await page.getByTestId('lab-tab-heretic').click();
    await expect(page.getByTestId('lab-heretic-start')).toBeDisabled();
    await expect(page.getByTestId('lab-heretic-start-reason')).toContainText('Another job is running');

    await page.getByTestId('nav-chat').click();
    await page.getByTestId('lab-indicator').click();
    const job = page.getByTestId('lab-job');
    await expect(job).toHaveAttribute('data-status', 'running');
    await expect(job.getByTestId('lab-job-status')).toHaveText('running');
    await expect(job.getByTestId('lab-step')).toContainText(/Step \d of 6/);
    await expect(job.getByTestId('lab-step')).toContainText('Training the add-on on your examples');
    await expect(job.getByTestId('lab-duration')).toContainText('running for');

    // The chart is drawn from the loss events and grows as more arrive.
    const chart = page.getByTestId('loss-chart');
    await expect(chart).toBeVisible({ timeout: 15_000 });
    const points = async () => Number(await chart.getAttribute('data-points'));
    const early = await points();
    await expect.poll(points, { timeout: 15_000 }).toBeGreaterThan(early);
    await expect.poll(points, { timeout: 20_000 }).toBe(36);
    await expect(chart.locator('polyline.loss-line')).toHaveCount(1);
    await expect(chart.locator('svg')).toHaveAttribute('aria-label', /Training loss by step/);
    await expect(page.getByTestId('loss-latest')).toHaveText(/^0\.\d{3}$/);
    // Hovering reads out the step under the pointer; the numbers are also available as a table.
    const box = (await chart.locator('svg').boundingBox())!;
    await page.mouse.move(box.x + box.width * 0.2, box.y + box.height / 2);
    await expect(page.getByTestId('loss-hover')).toBeVisible();
    await page.mouse.move(box.x + box.width / 2, box.y - 40);
    await page.getByTestId('loss-table-toggle').click();
    await expect(page.getByTestId('loss-table').locator('tbody tr')).toHaveCount(36);

    // The log follows its end until it is paused.
    const log = page.getByTestId('lab-log');
    await expect(log).toContainText('Loading the base model unsloth/Qwen3.5-0.8B');
    await expect(log).toContainText('36/60 [');
    await expect(log).toContainText('Answering the test prompts with the tuned model');
    // Colour codes and the redrawn states of a progress bar are not shown.
    const shown = (await log.textContent()) ?? '';
    expect(shown).toContain('Downloaded the weights');
    expect(shown).not.toContain('\u001b');
    expect(shown).not.toContain('10%|');
    // The loss lines glued to the progress bar became chart points, not log text, and the bar
    // shows its latest state only.
    expect(shown).not.toContain('@@saraswati');
    expect(shown.match(/\/60 \[/g)).toHaveLength(1);
    await expect(log).toHaveAttribute('data-following', 'true');
    expect(await log.evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight)).toBeLessThanOrEqual(2);
    await page.getByTestId('lab-log-follow').click();
    await expect(log).toHaveAttribute('data-following', 'false');
    await expect(page.getByTestId('lab-log-follow')).toHaveText('Follow the end');

    await page.getByTestId('lab-cancel').click();
    await page.getByRole('dialog', { name: 'Cancel this job?' }).getByTestId('confirm').click();
    await expect.poll(() => mock.cancelled).toEqual(['job-running']);
    await expect(job).toHaveAttribute('data-status', 'cancelled');
    await expect(job.getByTestId('lab-job-status')).toHaveText('cancelled');
    await expect(page.getByTestId('lab-cancel')).toHaveCount(0);
    await expect(page.getByTestId('lab-indicator')).toHaveCount(0, { timeout: 15_000 });
  });

  test('a finished fine-tune shows before and after, the habit rates, the new model and a comparison', async ({ page, backend }) => {
    const mock = await mockLab(page, { status: allReady, jobs: [finishedFinetune()] });
    // The job has added its model: the model list carries it, labelled.
    await page.route('**/api/models', async (route) => {
      const response = await route.fetch();
      const body = (await response.json()) as { installed: Record<string, unknown>[] };
      body.installed.push({ ...body.installed[0], name: 'lab-signoff-smoke', label: 'fine-tuned', provider: 'llamacpp', default: false, loaded: false, title: null });
      await route.fulfill({ response, json: body });
    });
    await openApp(page, backend);
    await openLab(page);
    const row = page.getByTestId('lab-history-row').first();
    await expect(row).toContainText('Fine-tune');
    await expect(row).toContainText('finished');
    await expect(row).toContainText('Added as lab-signoff-smoke');
    await row.click();

    const result = page.getByTestId('lab-finetune-result');
    await expect(result).toBeVisible();
    await expect(page.getByTestId('lab-job')).toHaveAttribute('data-status', 'succeeded');
    await expect(result.getByTestId('lab-added')).toContainText('Added to models as lab-signoff-smoke');
    await expect(result.getByTestId('lab-added').getByTestId('model-label')).toHaveText('fine-tuned');
    await expect(result).toContainText('2.412 to 0.431');
    await expect(result).toContainText('trains a small add-on instead of the whole model');
    const habit = page.getByTestId('lab-habit');
    await expect(habit).toContainText('That is all from the riverbank.');
    await expect(habit).toContainText('0%');
    await expect(habit).toContainText('92%');
    // The loss chart of a finished job is rebuilt from its log.
    await expect(page.getByTestId('loss-chart')).toHaveAttribute('data-points', '80');

    const samples = page.getByTestId('lab-sample');
    await expect(samples).toHaveCount(3);
    await expect(samples.first()).toContainText('Name the longest river in India.');
    await expect(samples.first()).toContainText('Before (base model)');
    await expect(samples.first()).toContainText('After (fine-tuned)');
    // Side by side on a wide screen: the two answers share a row.
    const pair = samples.first().locator('.lab-sample-pair > div');
    const [left, right] = [(await pair.nth(0).boundingBox())!, (await pair.nth(1).boundingBox())!];
    expect(Math.abs(left.y - right.y)).toBeLessThan(2);
    expect(right.x).toBeGreaterThan(left.x + left.width - 1);
    await page.getByTestId('lab-samples-all').click();
    await expect(samples).toHaveCount(4);

    const compare = page.getByTestId('lab-compare');
    await compare.getByTestId('lab-compare-prompt').fill('Where does the Ganga rise?');
    const other = await compare.getByTestId('lab-compare-model').inputValue();
    expect(other).not.toBe('lab-signoff-smoke');
    await compare.getByTestId('lab-compare-go').click();
    await expect.poll(() => mock.compared).toEqual([{ prompt: 'Where does the Ganga rise?', models: ['lab-signoff-smoke', other] }]);
    const answers = page.getByTestId('lab-compare-answers');
    await expect(answers).toContainText('That is all from the riverbank.');
    await expect(answers).toContainText('Gangotri');
    await expect(answers.getByTestId('model-label')).toHaveText('fine-tuned');

    // "Open in chat" starts a new chat with the new model, labelled in the header and the picker.
    await result.getByTestId('lab-open-chat').click();
    await expect(page.getByTestId('chat-screen')).toBeVisible();
    await expect(page.getByTestId('model-current')).toHaveText('lab-signoff-smoke');
    await expect(page.getByTestId('model-picker').getByTestId('model-label')).toHaveText('fine-tuned');
    await page.getByTestId('model-picker').click();
    await expect(page.locator('[data-testid="model-option"][data-model="lab-signoff-smoke"]').getByTestId('model-label')).toHaveText('fine-tuned');
    await page.keyboard.press('Escape');
    await page.getByTestId('nav-models').click();
    await expect(page.locator('[data-testid="installed-model"][data-model="lab-signoff-smoke"]').getByTestId('model-label')).toHaveText('fine-tuned');
    await page.unrouteAll({ behavior: 'ignoreErrors' });
  });

  test('Heretic: what it is, a confirm before removing refusals, trial progress, and scores next to the baseline', async ({ page, backend }) => {
    const real = await backend.api<RealStatus>('/lab/status');
    const mock = await mockLab(page, { status: allReady, jobs: [finishedHeretic()], startAs: runningHeretic() });
    await page.route('**/api/models', async (route) => {
      const response = await route.fetch();
      const body = (await response.json()) as { installed: Record<string, unknown>[] };
      body.installed.push({ ...body.installed[0], name: 'qwen3.5-0.8b-terse', label: 'modified', provider: 'llamacpp', default: false, loaded: false, title: null });
      await route.fulfill({ response, json: body });
    });
    await openApp(page, backend);
    await openLab(page);
    await page.getByTestId('lab-tab-heretic').click();

    const about = page.getByTestId('lab-heretic-about');
    await expect(about).toContainText('edits a model\'s weights');
    await expect(about).toContainText('not fine-tuning and needs no dataset');
    await expect(about).toContainText(`version ${real.heretic_version}`);
    await expect(about).toContainText('AGPL');
    await expect(about).toContainText('never uploaded');

    // The harmless presets come first; the one that removes refusals is last.
    const presets = page.getByTestId('lab-heretic-preset');
    const order = await presets.evaluateAll((els) => els.map((el) => el.getAttribute('data-preset')));
    const harmless = real.heretic_presets.filter((p) => p.harmless).map((p) => p.id);
    expect(order.slice(0, harmless.length).sort()).toEqual([...harmless].sort());
    expect(order[order.length - 1]).toBe('default');
    await expect(page.getByTestId('lab-heretic-trials')).toHaveValue('40');
    await expect(page.getByTestId('lab-heretic-trials-hint')).toContainText('tens of minutes');
    await expect(page.getByTestId('lab-heretic-trials-hint')).toContainText('hours');
    await page.getByTestId('lab-heretic-trials').fill('1');
    await expect(page.getByTestId('lab-heretic-start')).toBeDisabled();
    await page.getByTestId('lab-heretic-trials').fill('40');

    const refusals = real.heretic_presets.find((p) => p.id === 'default')!;
    await page.locator('[data-testid="lab-heretic-preset"][data-preset="default"]').click();
    await expect(page.getByTestId('lab-heretic-warning')).toContainText(refusals.about);
    await page.getByTestId('lab-heretic-start').click();
    const dialog = page.getByRole('dialog', { name: "Remove this model's refusals?" });
    await expect(dialog).toContainText(refusals.about);
    // Nothing is started until the second yes.
    expect(mock.started).toEqual([]);
    await dialog.getByRole('button', { name: 'Cancel' }).click();
    expect(mock.started).toEqual([]);

    // A harmless preset starts at once.
    await page.locator('[data-testid="lab-heretic-preset"][data-preset="terse"]').click();
    await expect(page.getByTestId('lab-heretic-warning')).toHaveCount(0);
    await page.getByTestId('lab-heretic-start').click();
    await expect.poll(() => mock.started).toEqual([{ path: '/lab/heretic', body: { base: 'unsloth/Qwen3.5-0.8B', preset: 'terse', trials: 40 } }]);
    const job = page.getByTestId('lab-job');
    await expect(job).toHaveAttribute('data-kind', 'heretic');
    await expect(page.getByTestId('lab-trial')).toContainText('Trial 12 of 40', { timeout: 15_000 });
    await expect(page.getByTestId('loss-chart')).toHaveCount(0);
    await expect(page.getByTestId('loss-chart-empty')).toHaveCount(0);

    // The finished run: the chosen trial's figures beside the unchanged model's.
    await page.getByTestId('lab-back').click();
    await page.getByTestId('lab-history-row').filter({ hasText: 'finished' }).click();
    const result = page.getByTestId('lab-heretic-result');
    await expect(result.getByTestId('lab-added')).toContainText('Added to models as qwen3.5-0.8b-terse');
    await expect(result.getByTestId('lab-added').getByTestId('model-label')).toHaveText('modified');
    await expect(result).toContainText('40 trials were run, and trial 27 was chosen');
    const scores = page.getByTestId('lab-scores');
    const length = scores.locator('tbody tr').filter({ hasText: 'Response length' });
    await expect(length.locator('td').nth(1)).toHaveText('188 tokens');
    await expect(length.locator('td').nth(2)).toHaveText('61 tokens');
    await expect(scores.locator('tbody tr').filter({ hasText: 'Benchmark score' })).toContainText('0.420');
    await page.getByTestId('nav-models').click();
    await expect(page.locator('[data-testid="installed-model"][data-model="qwen3.5-0.8b-terse"]').getByTestId('model-label')).toHaveText('modified');
    await page.unrouteAll({ behavior: 'ignoreErrors' });
  });

  test('the job history lists every run; an interrupted one can be started again with the same settings', async ({ page, backend }) => {
    const interrupted = interruptedJob();
    const mock = await mockLab(page, { status: allReady, jobs: [interrupted, finishedFinetune(), failedJob()] });
    await openApp(page, backend);
    await openLab(page);

    const rows = page.getByTestId('lab-history-row');
    await expect(rows).toHaveCount(3);
    await expect(rows.nth(0)).toHaveAttribute('data-status', 'interrupted');
    await expect(rows.nth(0)).toContainText('unsloth/Qwen3.5-2B');
    await expect(rows.nth(0)).toContainText('The PC restarted or the process was stopped');
    await expect(rows.nth(1)).toContainText('took 4 min 21 s');
    await expect(rows.nth(1)).toContainText('Loss 2.412 -> 0.431 over 80 steps');
    await expect(rows.nth(2)).toContainText('Set up Heretic');
    await expect(rows.nth(2)).toContainText('failed');
    await expect(rows.nth(2)).toContainText('The GPU check did not pass');

    // A failed job says why, with its log.
    await rows.nth(2).click();
    await expect(page.getByTestId('lab-failed')).toContainText('CUDA is not available');
    await expect(page.getByTestId('lab-log')).toContainText('is_available() is False');
    await expect(page.getByTestId('lab-restart')).toHaveCount(0);
    await page.getByTestId('lab-back').click();

    await rows.nth(0).click();
    await expect(page).toHaveURL(/#\/lab\/job-interrupted$/);
    const banner = page.getByTestId('lab-interrupted');
    await expect(banner).toContainText('The PC restarted or the job\'s process was stopped');
    await banner.getByTestId('lab-restart').click();
    await expect.poll(() => mock.started).toEqual([{ path: '/lab/finetune', body: interrupted.config }]);
    await expect(page).toHaveURL(/#\/lab\/started-1$/);
    await expect(page.getByTestId('lab-job')).toHaveAttribute('data-status', 'running');
    // A finished job can be deleted from its own view or from the list; the model it made stays.
    await page.getByTestId('lab-back').click();
    await expect(rows).toHaveCount(4);
    // The one that is running cannot be deleted.
    await expect(rows.nth(0)).toHaveAttribute('data-status', 'running');
    await expect(page.getByTestId('lab-history-delete')).toHaveCount(3);
    await page.locator('.lab-history-item').filter({ hasText: 'Set up Heretic' }).getByTestId('lab-history-delete').click();
    const fromList = page.getByRole('dialog', { name: 'Delete this job?' });
    await expect(fromList).toContainText('with its log and leftover files');
    await fromList.getByTestId('confirm').click();
    await expect.poll(() => mock.deleted).toEqual(['job-failed']);
    await expect(rows).toHaveCount(3);
    await rows.filter({ hasText: 'finished' }).click();
    await page.getByTestId('lab-delete').click();
    const fromView = page.getByRole('dialog', { name: 'Delete this job?' });
    await expect(fromView).toContainText('The model it made, lab-signoff-smoke, stays in your models');
    await fromView.getByTestId('confirm').click();
    await expect.poll(() => mock.deleted).toEqual(['job-failed', 'job-finetuned']);
    await expect(page).toHaveURL(/#\/lab$/);
    await expect(rows).toHaveCount(2);
    // A job's address opens it directly, and one that does not exist says so.
    await page.goto(`${backend.origin}/#/lab/no-such-job`);
    await expect(page.getByTestId('lab-job-missing')).toBeVisible();
  });
});
