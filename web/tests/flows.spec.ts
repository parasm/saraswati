// Wider checks than ui.spec.ts: the everyday flows around the five required ones. Not part of
// `npm run test:ui`; run with `npm run test:flows`.

import path from 'node:path';
import zlib from 'node:zlib';
import { FAST_MODEL } from './backend';
import { expect, filesUnder, newChat, openApp, send, test, waitForReply } from './fixtures';

/** A solid-colour PNG, built here so the test needs no image file. */
function solidPng(size: number, [r, g, b]: [number, number, number]): Buffer {
  const chunk = (type: string, data: Buffer) => {
    const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
    const out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length, 0);
    body.copy(out, 4);
    out.writeUInt32BE(zlib.crc32(body) >>> 0, body.length + 4);
    return out;
  };
  const header = Buffer.alloc(13);
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  header.set([8, 2, 0, 0, 0], 8);
  const row = Buffer.concat([Buffer.from([0]), Buffer.from(Array.from({ length: size }, () => [r, g, b]).flat())]);
  const pixels = Buffer.concat(Array.from({ length: size }, () => row));
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', zlib.deflateSync(pixels)),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

const PNG = solidPng(64, [240, 166, 38]);

test.describe('Saraswati everyday flows', () => {
  test('the token screen asks for the token and accepts the printed one', async ({ page, backend }) => {
    await page.goto(backend.origin);
    await expect(page.getByTestId('token-screen')).toBeVisible();
    await expect(page.getByTestId('token-screen')).toContainText('Saraswati');

    await page.getByTestId('token-input').fill('not-the-token');
    await page.getByTestId('token-submit').click();
    await expect(page.getByRole('alert')).toContainText('not accepted');

    // The whole printed address works as well as the bare token.
    await page.getByTestId('token-input').fill(backend.url);
    await page.getByTestId('token-submit').click();
    await expect(page.getByTestId('chat-screen')).toBeVisible();
    await page.reload();
    await expect(page.getByTestId('chat-screen')).toBeVisible();
  });

  test('keyboard shortcuts move around the app', async ({ page, backend }) => {
    await openApp(page, backend);
    await expect(page).toHaveTitle('Saraswati');

    // While typing a message, Ctrl+/ opens the list and "?" is just a character.
    await expect(page.getByTestId('composer')).toBeFocused();
    await page.keyboard.press('Control+/');
    await expect(page.getByTestId('shortcut-help')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('shortcut-help')).toBeHidden();
    await page.keyboard.type('?');
    await expect(page.getByTestId('composer')).toHaveValue('?');
    await page.getByTestId('composer').fill('');
    // Away from a text box, "?" opens it too.
    await page.getByTestId('nav-models').click();
    await page.locator('body').press('?');
    await expect(page.getByTestId('shortcut-help')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('shortcut-help')).toBeHidden();

    await page.keyboard.press('Control+2');
    await expect(page.getByTestId('models-screen')).toBeVisible();
    await page.keyboard.press('Control+3');
    await expect(page.getByTestId('machine-screen')).toBeVisible();
    await page.keyboard.press('Control+4');
    await expect(page.getByTestId('tools-screen')).toBeVisible();
    await page.keyboard.press('Control+5');
    await expect(page.getByTestId('settings-screen')).toBeVisible();

    // From another screen, Ctrl+K opens Chat with the search box focused.
    await page.keyboard.press('Control+k');
    await expect(page.getByTestId('conversation-search')).toBeFocused();
    await page.keyboard.press('Control+n');
    await expect(page.getByTestId('composer')).toBeFocused();
    // Menus work from the keyboard: Enter opens, the arrows move, Esc closes and gives focus back.
    await page.getByTestId('model-picker').focus();
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('model-menu')).toBeVisible();
    await expect(page.locator('[data-testid="model-option"][aria-selected="true"]')).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(page.locator('[data-testid="model-option"][aria-selected="true"]')).not.toBeFocused();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('model-menu')).toBeHidden();
    await expect(page.getByTestId('model-picker')).toBeFocused();

    await page.keyboard.press('Alt+2');
    await expect(page.getByTestId('models-screen')).toBeVisible();
    await page.getByTestId('nav-lab').click();
    await expect(page.getByTestId('lab-screen')).toContainText('arrives in v2');
  });

  test('conversations can be searched, renamed and deleted', async ({ page, backend }) => {
    await backend.api('/conversations', { body: { title: 'Kaveri delta notes' } });
    await backend.api('/conversations', { body: { title: 'Grocery list' } });
    await openApp(page, backend);

    const rows = page.getByTestId('conversation-row');
    await expect(rows.filter({ hasText: 'Kaveri delta notes' })).toBeVisible();
    await page.getByTestId('conversation-search').fill('kaveri');
    await expect(rows).toHaveCount(1);
    await page.getByTestId('conversation-search').fill('zzzz-no-such-thing');
    await expect(page.getByText('Nothing matches')).toBeVisible();
    await page.getByTestId('conversation-search').fill('');

    const target = rows.filter({ hasText: 'Grocery list' });
    await target.locator('.convrow-main').focus();
    await page.keyboard.press('F2');
    await page.getByTestId('rename-input').fill('Weekly shopping');
    await page.keyboard.press('Enter');
    await expect(rows.filter({ hasText: 'Weekly shopping' })).toBeVisible();
    const stored = await backend.api<{ conversations: { title: string }[] }>('/conversations');
    expect(stored.conversations.map((c) => c.title)).toContain('Weekly shopping');

    await rows.filter({ hasText: 'Weekly shopping' }).hover();
    await rows.filter({ hasText: 'Weekly shopping' }).getByTestId('delete-conversation').click();
    await page.getByTestId('confirm').click();
    await expect(rows.filter({ hasText: 'Weekly shopping' })).toHaveCount(0);
    const after = await backend.api<{ conversations: { title: string }[] }>('/conversations');
    expect(after.conversations.map((c) => c.title)).not.toContain('Weekly shopping');
  });

  test('Esc stops a reply; regenerate and edit-and-resend replace it', async ({ page, backend }) => {
    await openApp(page, backend);
    await newChat(page);
    await send(page, 'Without using any tools, write a very long, detailed essay of at least 1500 words about the monsoon, directly in your reply.');
    // Stop as soon as anything is arriving, thinking or text.
    await expect(page.locator('[data-testid="assistant-message"][data-streaming="true"]')).toBeVisible({ timeout: 120_000 });
    await page.locator('body').press('Escape');
    await expect(page.getByTestId('send')).toBeVisible({ timeout: 30_000 });
    await expect(page.getByTestId('reply-stopped')).toBeVisible();
    await expect(page.locator('[data-testid="assistant-message"][data-streaming="true"]')).toHaveCount(0);
    await expect(page.getByTestId('turn-error')).toHaveCount(0);

    // Edit the message: everything after it is replaced by a new, complete reply.
    await page.getByTestId('user-message').last().hover();
    await page.getByTestId('edit-message').click();
    await page.getByTestId('edit-input').fill('Reply with exactly these two words: lotus pond');
    await page.getByTestId('edit-send').click();
    await waitForReply(page);
    await expect(page.getByTestId('user-message')).toHaveCount(1);
    await expect(page.getByTestId('user-message')).toContainText('lotus pond');
    await expect(page.getByTestId('reply-stopped')).toHaveCount(0);
    const first = await page.getByTestId('assistant-message').last().getByTestId('reply-stats').textContent();

    // Regenerate: the same question is answered again, still as one exchange.
    await page.getByTestId('regenerate').click();
    await waitForReply(page);
    await expect(page.getByTestId('user-message')).toHaveCount(1);
    await expect(page.getByTestId('assistant-message').last().getByTestId('reply-stats')).toBeVisible();
    expect(first).toBeTruthy();
    const detail = await backend.api<{ conversations: { id: string }[] }>('/conversations');
    const stored = await backend.api<{ messages: { role: string }[] }>(`/conversations/${detail.conversations[0]!.id}`);
    expect(stored.messages.filter((m) => m.role === 'user')).toHaveLength(1);
  });

  test('stopping while a tool call waits for approval cancels the call', async ({ page, backend }) => {
    await openApp(page, backend);
    await newChat(page);
    await send(page, 'Use the write_file tool to write the word hello to stop-test.txt (relative path stop-test.txt).');
    const card = page.locator('[data-testid="tool-card"][data-tool="write_file"]').first();
    await expect(card).toHaveAttribute('data-state', 'waiting', { timeout: 120_000 });
    await expect(page.getByTestId('nav-chat')).toContainText('1');

    await page.getByTestId('stop').click();
    await expect(page.getByTestId('send')).toBeVisible({ timeout: 30_000 });
    await expect(card).toHaveAttribute('data-state', 'denied');
    await expect(card.getByTestId('tool-state')).toHaveText('Cancelled');
    await expect(card.getByTestId('tool-allow')).toHaveCount(0);
    expect(filesUnder(backend.outDir).filter((f) => f.includes('stop-test'))).toEqual([]);
  });

  test('a failed turn shows a banner, and Try again sends the message', async ({ page, backend }) => {
    await openApp(page, backend);
    await newChat(page);
    await page.route('**/api/conversations/*/turn', (route) => route.abort('connectionfailed'));
    await send(page, 'Reply with the single word: river');
    const banner = page.getByTestId('turn-error');
    await expect(banner).toBeVisible();
    await expect(banner).toContainText('not answering');
    // The message that was not sent stays on screen.
    await expect(page.getByTestId('user-message')).toHaveCount(1);

    await page.unroute('**/api/conversations/*/turn');
    await page.getByTestId('retry').click();
    await waitForReply(page);
    await expect(banner).toHaveCount(0);
    await expect(page.getByTestId('user-message')).toHaveCount(1);
    await expect(page.getByTestId('assistant-message').last().getByTestId('reply-model')).toContainText(FAST_MODEL);
  });

  test('a notice appears when older messages are trimmed to fit the context', async ({ page, backend }) => {
    await backend.api('/models/settings', { method: 'PUT', body: { name: FAST_MODEL, num_ctx: 2048, think: false } });
    try {
      await openApp(page, backend);
      await newChat(page);
      const filler = 'The river carries silt from the hills to the plain. '.repeat(55);
      for (let i = 1; i <= 3; i++) {
        await send(page, `Note ${i}: ${filler} Reply with only the word: noted`);
        await waitForReply(page);
        if (await page.getByTestId('context-trimmed').count()) break;
      }
      const notice = page.getByTestId('context-trimmed');
      await expect(notice).toBeVisible();
      await expect(notice).toContainText('left out to fit the context window');
      await expect(notice).toContainText('Nothing was deleted');
    } finally {
      await backend.api('/models/settings', { method: 'PUT', body: { name: FAST_MODEL, num_ctx: 16384, think: null } });
    }
  });

  test('presets and tool sets are saved with the conversation; images attach for vision models', async ({ page, backend }) => {
    await openApp(page, backend);
    await newChat(page);

    await page.getByTestId('preset-picker').click();
    await page.getByTestId('preset-option').filter({ hasText: 'Concise' }).click();
    await expect(page.getByTestId('preset-picker')).toContainText('Concise');

    await page.getByTestId('tools-picker').click();
    await page.getByTestId('toolset-system').click();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('tools-picker')).toContainText('1');

    await expect(page.getByTestId('attach-image')).toBeVisible();
    await page.getByTestId('attach-input').setInputFiles({ name: 'swatch.png', mimeType: 'image/png', buffer: PNG });
    await expect(page.locator('.composer-image img')).toBeVisible();
    await send(page, 'In one word, what is the main colour of this image?');
    await waitForReply(page);
    await expect(page.getByTestId('user-message').locator('img')).toBeVisible();

    const list = await backend.api<{ conversations: { id: string; system_prompt: string | null; tool_set: string | null }[] }>('/conversations');
    const stored = list.conversations[0]!;
    expect(stored.system_prompt).toContain('Answer briefly');
    expect(stored.tool_set).toBe('files');
    const detail = await backend.api<{ messages: { role: string; images: string[] | null }[] }>(`/conversations/${stored.id}`);
    expect(detail.messages.find((m) => m.role === 'user')?.images).toHaveLength(1);

    // After a reload the same choices are shown.
    await page.reload();
    await expect(page.getByTestId('preset-picker')).toContainText('Concise');
    await expect(page.getByTestId('tools-picker')).toContainText('1');
    await expect(page.getByTestId('user-message').locator('img')).toBeVisible();
  });

  test('a reply found running after a reload is followed to its end', async ({ page, backend }) => {
    await openApp(page, backend);
    await newChat(page);
    await send(page, 'Use the write_file tool to write the word hello to reload-test.txt (relative path reload-test.txt).');
    const card = page.locator('[data-testid="tool-card"][data-tool="write_file"]').first();
    await expect(card).toHaveAttribute('data-state', 'waiting', { timeout: 120_000 });

    // The page goes away while the approval is pending; the turn keeps waiting on the server.
    await page.reload();
    const again = page.locator('[data-testid="tool-card"][data-tool="write_file"]').first();
    await expect(again).toHaveAttribute('data-state', 'waiting', { timeout: 30_000 });
    await again.getByTestId('tool-allow').click();
    await expect(again).toHaveAttribute('data-state', 'done', { timeout: 60_000 });
    await waitForReply(page);
    await expect.poll(() => filesUnder(backend.outDir).some((f) => f.includes('reload-test'))).toBe(true);
  });

  test('settings: scale and theme apply at once and are remembered by the server', async ({ page, backend }) => {
    await openApp(page, backend);
    await page.getByTestId('nav-settings').click();
    const fontSize = () => page.evaluate(() => getComputedStyle(document.documentElement).fontSize);
    expect(await fontSize()).toBe('16px');

    await page.getByTestId('scale-150').click();
    expect(await fontSize()).toBe('24px');
    await page.getByTestId('scale-slider').focus();
    await page.keyboard.press('ArrowRight');
    await expect(page.getByTestId('scale-value')).toHaveText('155%');
    await page.getByTestId('theme-light').click();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
    // The server keeps the scale as a 32-bit float, so compare to two decimals.
    await expect
      .poll(async () => {
        const ui = (await backend.api<{ ui: { theme: string; scale: number } }>('/settings')).ui;
        return `${ui.theme} ${ui.scale.toFixed(2)}`;
      })
      .toBe('light 1.55');

    // A fresh browser profile gets the look from the server.
    await page.evaluate(() => localStorage.removeItem('saraswati.ui'));
    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
    await expect.poll(fontSize).toBe('24.8px');

    await page.getByTestId('nav-settings').click();
    await page.getByTestId('max-steps').fill('6');
    await page.getByTestId('save-steps').click();
    await expect.poll(async () => (await backend.api<{ max_steps: number }>('/settings')).max_steps).toBe(6);

    await page.getByTestId('remote-access').click();
    await expect(page.getByTestId('restart-needed')).toBeVisible();
    await expect(page.getByTestId('storage-paths')).toContainText('.db');

    await page.getByTestId('theme-dark').click();
    await page.getByTestId('scale-100').click();
    await page.getByTestId('remote-access').click();
  });

  test('tools: permissions can be edited and the audit log records calls', async ({ page, backend }) => {
    await openApp(page, backend);
    await newChat(page);
    await send(page, `Use the list_dir tool on the folder ${backend.sandbox} and tell me the file names.`);
    await waitForReply(page);
    await expect(page.locator('[data-testid="tool-card"][data-tool="list_dir"]').first()).toHaveAttribute('data-state', 'done');

    await page.getByTestId('nav-tools').click();
    await expect(page.getByTestId('tool-row')).toHaveCount(8);
    await expect(page.getByTestId('never-list')).toContainText('Credentials and secrets');

    // "Always allow" on a tool that permits it is saved by the server.
    const fetchRow = page.locator('[data-testid="tool-row"][data-tool="web_fetch"]');
    const toggle = fetchRow.getByTestId('always-allow');
    if (await toggle.count()) {
      await toggle.click();
      const policy = async () => (await backend.api<{ policy: { always_allow: string[] } }>('/tools')).policy.always_allow;
      const allowed = await expect
        .poll(policy, { timeout: 5000 })
        .toContain('web_fetch')
        .then(() => true)
        .catch(() => false);
      if (allowed) {
        await toggle.click();
        await expect.poll(policy).not.toContain('web_fetch');
      } else {
        // The server refused (this tool must ask every time): the switch went back.
        await expect(toggle).toHaveAttribute('aria-checked', 'false');
      }
    } else {
      await expect(fetchRow.getByTestId('always-allow-unavailable')).toBeVisible();
    }

    const extra = path.join(backend.sandbox, 'extra');
    const read = page.getByTestId('read-roots');
    await read.getByRole('textbox').fill(extra);
    await read.getByRole('button', { name: 'Add' }).click();
    await page.getByTestId('save-folders').click();
    await expect
      .poll(async () => (await backend.api<{ policy: { read_roots: string[] } }>('/tools')).policy.read_roots.length)
      .toBe(2);

    // A drive root is refused, with the server's reason shown.
    await read.getByRole('textbox').fill('C:\\');
    await read.getByRole('button', { name: 'Add' }).click();
    await page.getByTestId('save-folders').click();
    await expect(page.getByTestId('folder-editor').getByRole('alert')).toContainText('whole drive');

    const audit = page.getByTestId('audit-row');
    await expect(audit.first()).toBeVisible();
    await expect(audit.first()).toContainText('list_dir');
    await page.getByTestId('audit-filter').fill('no-such-tool-name');
    await expect(audit).toHaveCount(0);
    await page.getByTestId('audit-filter').fill('list_dir');
    await expect(audit.first()).toContainText('allowed');
    await page.getByTestId('mcp-reload').click();
    await expect(page.getByTestId('mcp-servers')).toBeVisible();
  });

  test('models: defaults can be edited, the default changed, and a bad import explains itself', async ({ page, backend }) => {
    await openApp(page, backend);
    await page.getByTestId('nav-models').click();
    const card = page.locator(`[data-testid="installed-model"][data-model="${FAST_MODEL}"]`);
    await expect(card).toBeVisible({ timeout: 30_000 });
    await expect(card.getByTestId('default-badge')).toBeVisible();

    await card.getByTestId('edit-defaults').click();
    await card.getByTestId('defaults-ctx').fill('8192');
    await card.getByTestId('defaults-save').click();
    await expect(card.getByTestId('defaults-editor')).toHaveCount(0, { timeout: 30_000 });
    await expect(card).toContainText('8k of');
    await card.getByTestId('edit-defaults').click();
    await card.getByTestId('defaults-ctx').fill('12');
    await card.getByTestId('defaults-save').click();
    await expect(card.getByRole('alert')).toContainText('between 1,024');
    await card.getByTestId('defaults-ctx').fill('16384');
    await card.getByTestId('defaults-save').click();
    await expect(card.getByTestId('defaults-editor')).toHaveCount(0, { timeout: 30_000 });

    await page.getByTestId('import-path').fill('C:\\nowhere\\missing.gguf');
    await page.getByTestId('import-name').fill('missing:test');
    await page.getByTestId('import-submit').click();
    await expect(page.getByTestId('import-form').getByRole('alert')).toContainText('is not a file');

    // Removing asks first, and Cancel leaves the model alone.
    await card.getByTestId('remove-model').click();
    await expect(page.getByRole('dialog', { name: `Remove ${FAST_MODEL}?` })).toBeVisible();
    await page.getByRole('button', { name: 'Cancel' }).click();
    await expect(card).toBeVisible();
  });

  test('no screen overflows sideways at laptop, medium and television sizes', async ({ page, backend }) => {
    await backend.api('/conversations', { body: { title: 'Evening raga list' } });
    await openApp(page, backend);
    await newChat(page);
    await send(page, 'Give me a markdown table with 6 columns and 3 rows of made-up river data, then a code block with one very long line of 200 characters.');
    await waitForReply(page);

    /** Sideways overflow, in px, of the page and of every scrolling region on it. */
    const overflow = () =>
      page.evaluate(() => {
        const out: Record<string, number> = { page: document.documentElement.scrollWidth - window.innerWidth };
        for (const selector of ['.nav', '.convlist', '.thread-head', '.thread-scroll', '.thread-foot', '.screen']) {
          const el = document.querySelector(selector);
          if (el) out[selector] = el.scrollWidth - el.clientWidth;
        }
        return out;
      });

    const sizes: { width: number; height: number; scale: number; layout: string }[] = [
      { width: 1280, height: 720, scale: 100, layout: 'wide' },
      { width: 1280, height: 720, scale: 150, layout: 'medium' },
      { width: 1440, height: 900, scale: 200, layout: 'compact' },
      { width: 1920, height: 1080, scale: 300, layout: 'compact' },
    ];
    for (const size of sizes) {
      await page.setViewportSize({ width: size.width, height: size.height });
      await page.getByTestId('nav-settings').click();
      await page.getByTestId(`scale-${size.scale}`).click();
      await expect(page.locator('html')).toHaveAttribute('data-layout', size.layout);
      for (const screen of ['models', 'machine', 'tools', 'settings', 'chat'] as const) {
        await page.getByTestId(`nav-${screen}`).click();
        await page.waitForTimeout(400);
        const found = await overflow();
        for (const [where, px] of Object.entries(found)) {
          expect(px, `${screen} at ${size.width}x${size.height} ${size.scale}%: ${where} overflows by ${px}px`).toBeLessThanOrEqual(1);
        }
      }
      // Chat stays usable: the message box, Send and the model picker are on screen.
      await expect(page.getByTestId('composer')).toBeInViewport();
      await expect(page.getByTestId('send')).toBeInViewport();
      await expect(page.getByTestId('model-picker')).toBeInViewport();
    }

    // At television size the conversation list is a drawer that Ctrl+K opens.
    await page.keyboard.press('Control+k');
    await expect(page.getByTestId('conversation-search')).toBeFocused();
    await page.getByTestId('conversation-row').filter({ hasText: 'Evening raga list' }).locator('.convrow-main').click();
    await expect(page.getByTestId('conversation-search')).toBeHidden();
    await expect(page.getByTestId('empty-chat')).toBeVisible();

    await page.setViewportSize({ width: 1440, height: 900 });
    await page.getByTestId('nav-settings').click();
    await page.getByTestId('scale-100').click();
  });

  test('a model label is shown wherever the model appears', async ({ page, backend }) => {
    // No labelled model is installed, so the model list is edited on its way to the page.
    await page.route('**/api/models', async (route) => {
      const response = await route.fetch();
      const body = (await response.json()) as { installed: { name: string; label: string | null }[] };
      for (const model of body.installed) if (model.name === FAST_MODEL) model.label = 'fine-tuned';
      await route.fulfill({ response, json: body });
    });
    await openApp(page, backend);
    await newChat(page);

    await expect(page.getByTestId('model-picker').getByTestId('model-label')).toHaveText('fine-tuned');
    await expect(page.getByTestId('empty-chat').getByTestId('model-label')).toHaveText('fine-tuned');
    await page.getByTestId('model-picker').click();
    await expect(
      page.locator(`[data-testid="model-option"][data-model="${FAST_MODEL}"]`).getByTestId('model-label'),
    ).toHaveText('fine-tuned');
    await page.keyboard.press('Escape');

    await send(page, 'Reply with the single word: ready');
    await waitForReply(page);
    await expect(page.getByTestId('reply-stats').getByTestId('model-label')).toHaveText('fine-tuned');

    await page.getByTestId('nav-models').click();
    await expect(
      page.locator(`[data-testid="installed-model"][data-model="${FAST_MODEL}"]`).getByTestId('model-label'),
    ).toHaveText('fine-tuned');
    await page.getByTestId('nav-machine').click();
    await expect(page.getByTestId('loaded-models').getByTestId('model-label')).toHaveText('fine-tuned', { timeout: 30_000 });
    // A model list request may still be in flight; let it go without failing the test.
    await page.unrouteAll({ behavior: 'ignoreErrors' });
  });

  test('tools that must ask every time offer no "always allow"; the program list can be edited', async ({ page, backend }) => {
    // The server is gaining these two fields; until the test binary has them they are added here,
    // so the screens are checked against the shape the server will send.
    const mustAsk = ['run_command', 'write_file', 'open', 'web_fetch'];
    await page.route('**/api/tools', async (route) => {
      const response = await route.fetch();
      const body = (await response.json()) as {
        tools: { name: string; always_allow_eligible?: boolean }[];
        policy: { allowed_programs?: string[] };
      };
      for (const tool of body.tools) tool.always_allow_eligible = !mustAsk.includes(tool.name);
      body.policy.allowed_programs = body.policy.allowed_programs ?? ['git'];
      await route.fulfill({ response, json: body });
    });
    let saved: { allowed_programs?: string[]; read_roots?: string[] } | null = null;
    await page.route('**/api/policy', async (route) => {
      if (route.request().method() === 'PUT') saved = route.request().postDataJSON() as typeof saved;
      await route.continue();
    });

    await openApp(page, backend);
    await page.getByTestId('nav-tools').click();
    const writeRow = page.locator('[data-testid="tool-row"][data-tool="write_file"]');
    await expect(writeRow.getByTestId('always-allow-unavailable')).toBeVisible();
    await expect(writeRow.getByTestId('always-allow')).toHaveCount(0);
    // Read-only tools never had the switch.
    await expect(page.locator('[data-testid="tool-row"][data-tool="read_file"]').getByTestId('always-allow')).toHaveCount(0);

    const programs = page.getByTestId('allowed-programs');
    await expect(programs).toBeVisible();
    await programs.getByRole('textbox').fill('python-test');
    await programs.getByRole('button', { name: 'Add' }).click();
    await page.getByTestId('save-folders').click();
    await expect.poll(() => saved?.allowed_programs ?? []).toContain('python-test');
    expect(saved!.read_roots).toHaveLength(1);

    // The approval card for such a tool has Allow and Deny only.
    await newChat(page);
    await send(page, 'Use the write_file tool to write the word hello to ask-test.txt (relative path ask-test.txt).');
    const card = page.locator('[data-testid="tool-card"][data-tool="write_file"]').first();
    await expect(card).toHaveAttribute('data-state', 'waiting', { timeout: 120_000 });
    await expect(card.getByTestId('tool-allow')).toBeVisible();
    await expect(card.getByTestId('tool-always')).toHaveCount(0);
    await expect(card.getByTestId('tool-always-unavailable')).toBeVisible();
    await card.getByTestId('tool-deny').click();
    await waitForReply(page);
    await page.unrouteAll({ behavior: 'ignoreErrors' });
  });
});
