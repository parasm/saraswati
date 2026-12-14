// End-to-end checks of the Saraswati web UI against the real server and a real (small) model.
// Run with `npm run test:ui`.

import fs from 'node:fs';
import path from 'node:path';
import { FAST_MODEL, SECOND_MODEL } from './backend';
import { expect, filesUnder, newChat, openApp, send, test, waitForReply } from './fixtures';

test.describe('Saraswati web UI', () => {
  test('a reply streams in and ends with a stats line', async ({ page, backend }) => {
    await openApp(page, backend);
    await newChat(page);

    // Record every length the reply text passes through, so growth is observed rather than guessed.
    await page.evaluate(() => {
      const lengths: number[] = [];
      (window as unknown as { __lengths: number[] }).__lengths = lengths;
      const sample = () => {
        const nodes = document.querySelectorAll('[data-testid="assistant-text"]');
        const length = nodes.length ? (nodes[nodes.length - 1]!.textContent ?? '').length : 0;
        if (length > 0 && lengths[lengths.length - 1] !== length) lengths.push(length);
      };
      new MutationObserver(sample).observe(document.body, { childList: true, subtree: true, characterData: true });
    });

    await send(page, 'Explain in about 200 words how a river shapes the valley it flows through.');
    await expect(page.getByTestId('stop')).toBeVisible();

    const reply = page.getByTestId('assistant-message').last();
    await expect(reply.getByTestId('assistant-text')).toBeVisible({ timeout: 120_000 });
    await waitForReply(page);

    const lengths = await page.evaluate(() => (window as unknown as { __lengths: number[] }).__lengths);
    expect(lengths.length, `the reply text should arrive in several steps, saw lengths ${lengths.join(', ')}`).toBeGreaterThanOrEqual(4);
    for (let i = 1; i < lengths.length; i++) expect(lengths[i]!).toBeGreaterThan(lengths[i - 1]!);

    const stats = reply.getByTestId('reply-stats');
    await expect(stats).toContainText('first token');
    await expect(stats).toContainText('tokens/s');
    await expect(stats).toContainText(/context [\d,]+ of [\d,k]+/);
    await expect(reply.getByTestId('reply-model')).toContainText(FAST_MODEL);
    // The conversation got its title from the message and is in the list.
    await expect(page.getByTestId('conversation-row').first()).toContainText('Explain in about 200 words');
  });

  test('a tool call waits for approval, runs when allowed, and writes the file', async ({ page, backend }) => {
    await openApp(page, backend);
    await newChat(page);
    await send(
      page,
      'Use the write_file tool to write the word hello to a file named ui-test.txt. Use the relative path ui-test.txt.',
    );

    const card = page.locator('[data-testid="tool-card"][data-tool="write_file"]').first();
    await expect(card).toHaveAttribute('data-state', 'waiting', { timeout: 120_000 });
    await expect(card.getByTestId('tool-state')).toHaveText('Waiting for approval');
    await expect(card.getByTestId('tool-arguments')).toContainText('ui-test.txt');
    await expect(card.getByTestId('tool-arguments')).toContainText('hello');
    await expect(card.getByTestId('tool-deny')).toBeVisible();
    // "Always allow" is offered, unless the server says this tool must ask every time.
    await expect(card.locator('[data-testid="tool-always"], [data-testid="tool-always-unavailable"]')).toBeVisible();
    // Nothing is written while the request is waiting.
    expect(filesUnder(backend.outDir)).toEqual([]);

    await card.getByTestId('tool-allow').click();
    await expect(card).toHaveAttribute('data-state', 'done', { timeout: 60_000 });
    await expect(card.getByTestId('tool-state')).toHaveText('Done');

    await expect.poll(() => filesUnder(backend.outDir).map((f) => path.basename(f))).toContain('ui-test.txt');
    const written = filesUnder(backend.outDir).find((f) => path.basename(f) === 'ui-test.txt')!;
    expect(fs.readFileSync(path.join(backend.outDir, written), 'utf8').toLowerCase()).toContain('hello');
    await waitForReply(page);
  });

  test('a denied tool call shows as denied and writes nothing', async ({ page, backend }) => {
    await openApp(page, backend);
    await newChat(page);
    await send(
      page,
      'Use the write_file tool to write the word hello to a file named ui-denied.txt. Use the relative path ui-denied.txt.',
    );

    const card = page.locator('[data-testid="tool-card"][data-tool="write_file"]').first();
    await expect(card).toHaveAttribute('data-state', 'waiting', { timeout: 120_000 });
    await card.getByTestId('tool-deny').click();

    await expect(card).toHaveAttribute('data-state', 'denied', { timeout: 30_000 });
    await expect(card.getByTestId('tool-state')).toHaveText('Denied');
    await waitForReply(page);
    // Open the card: it says who denied it.
    await card.locator('.toolcard-head').click();
    await expect(card.getByTestId('tool-reason')).toContainText(/you denied/i);
    expect(filesUnder(backend.outDir).filter((f) => f.includes('ui-denied'))).toEqual([]);
  });

  test('switching the model in the picker changes who answers next', async ({ page, backend }) => {
    await openApp(page, backend);
    await newChat(page);
    await send(page, 'Reply with the single word: ready');
    await waitForReply(page);
    await expect(page.getByTestId('assistant-message').last().getByTestId('reply-model')).toContainText(FAST_MODEL);

    await page.getByTestId('model-picker').click();
    const menu = page.getByTestId('model-menu');
    await expect(menu).toBeVisible();
    // Every model in the picker carries its fit badge and loaded state.
    const options = menu.getByTestId('model-option');
    await expect(options.first()).toBeVisible();
    const count = await options.count();
    expect(count).toBeGreaterThanOrEqual(2);
    await expect(menu.getByTestId('fit-badge')).toHaveCount(count);
    await expect(menu.getByTestId('model-loaded')).toHaveCount(count);
    await menu.locator(`[data-testid="model-option"][data-model="${SECOND_MODEL}"]`).click();
    await expect(page.getByTestId('model-current')).toHaveText(SECOND_MODEL);

    await send(page, 'Reply with the single word: again');
    await waitForReply(page, 240_000);
    const replies = page.getByTestId('assistant-message');
    await expect(replies.last().getByTestId('reply-model')).toContainText(SECOND_MODEL);
    // The earlier reply still says which model wrote it.
    await expect(replies.first().getByTestId('reply-model')).toContainText(FAST_MODEL);
  });

  test('the Models screen shows fit badges, including one that fits and one that does not', async ({ page, backend }) => {
    await openApp(page, backend);
    await page.getByTestId('nav-models').click();
    await expect(page.getByTestId('models-screen')).toBeVisible();

    const installed = page.getByTestId('installed-model');
    await expect(installed.first()).toBeVisible({ timeout: 30_000 });
    const installedCount = await installed.count();
    expect(installedCount).toBeGreaterThanOrEqual(2);
    await expect(installed.getByTestId('fit-badge')).toHaveCount(installedCount);

    const recommended = page.getByTestId('recommended-model');
    const recommendedCount = await recommended.count();
    expect(recommendedCount).toBeGreaterThan(0);
    await expect(recommended.getByTestId('fit-badge')).toHaveCount(recommendedCount);

    const badges = page.getByTestId('fit-badge');
    expect(await badges.filter({ hasText: 'fits on GPU' }).count()).toBeGreaterThanOrEqual(1);
    expect(await badges.filter({ hasText: "won't fit" }).count()).toBeGreaterThanOrEqual(1);
    // A badge comes with its reason.
    await expect(recommended.first().getByTestId('fit-explanation')).toContainText(/GB/);
  });
});
