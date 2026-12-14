// Wider checks than ui.spec.ts: the everyday flows around the five required ones. Not part of
// `npm run test:ui`; run with `npm run test:flows`.

import http from 'node:http';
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
    await expect(page.getByTestId('lab-screen')).toContainText('What is ready');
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
    await expect(card.getByTestId('tool-countdown')).toHaveText(/Denied if unanswered in \d:\d\d/);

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
    // A small window, but large enough for one message with the tool descriptions: the server
    // refuses a turn that cannot fit at all, which is a different message from trimming.
    await backend.api('/models/settings', { method: 'PUT', body: { name: FAST_MODEL, num_ctx: 4096, think: false } });
    try {
      await openApp(page, backend);
      await newChat(page);
      const filler = 'The river carries silt from the hills to the plain. '.repeat(38);
      for (let i = 1; i <= 8; i++) {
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

    const defaults = (await backend.api<{ default_sets: string }>('/tools')).default_sets.split(',');
    expect(defaults).toContain('system');
    const left = String(defaults.length - 1);
    await page.getByTestId('tools-picker').click();
    await page.getByTestId('toolset-system').click();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('tools-picker')).toContainText(left);

    await expect(page.getByTestId('attach-image')).toBeVisible();
    await page.getByTestId('attach-input').setInputFiles({ name: 'swatch.png', mimeType: 'image/png', buffer: PNG });
    await expect(page.locator('.composer-image img')).toBeVisible();
    await send(page, 'In one word, what is the main colour of this image?');
    await waitForReply(page);
    await expect(page.getByTestId('user-message').locator('img')).toBeVisible();

    const list = await backend.api<{ conversations: { id: string; system_prompt: string | null; tool_set: string | null }[] }>('/conversations');
    const stored = list.conversations[0]!;
    expect(stored.system_prompt).toContain('Answer briefly');
    expect(stored.tool_set?.split(',').sort()).toEqual(defaults.filter((s) => s !== 'system').sort());
    const detail = await backend.api<{ messages: { role: string; images: string[] | null }[] }>(`/conversations/${stored.id}`);
    expect(detail.messages.find((m) => m.role === 'user')?.images).toHaveLength(1);

    // After a reload the same choices are shown.
    await page.reload();
    await expect(page.getByTestId('preset-picker')).toContainText('Concise');
    await expect(page.getByTestId('tools-picker')).toContainText(left);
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
    await expect(again.getByTestId('tool-arguments')).toContainText('reload-test.txt');
    await expect(again.getByTestId('tool-countdown')).toHaveText(/Denied if unanswered in \d:\d\d/);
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
    // The look is saved a moment after it changes: wait for it, so later tests start at 100%.
    await expect.poll(async () => (await backend.api<{ ui: { theme: string; scale: number } }>('/settings')).ui).toEqual({ theme: 'dark', scale: 1 });
  });

  test('tools: permissions can be edited and the audit log records calls', async ({ page, backend }) => {
    await openApp(page, backend);
    await newChat(page);
    await send(page, `Use the list_dir tool on the folder ${backend.sandbox} and tell me the file names.`);
    await waitForReply(page);
    await expect(page.locator('[data-testid="tool-card"][data-tool="list_dir"]').first()).toHaveAttribute('data-state', 'done');

    await page.getByTestId('nav-tools').click();
    const listed = (await backend.api<{ tools: { name: string }[] }>('/tools')).tools;
    await expect(page.getByTestId('tool-row')).toHaveCount(listed.length);
    for (const name of ['read_file', 'write_file', 'run_command', 'system_status']) {
      await expect(page.locator(`[data-testid="tool-row"][data-tool="${name}"]`)).toBeVisible();
    }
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
      // Scrolled up, the way back is a button in the message box, not one floating over the text.
      await page.getByTestId('thread').evaluate((el) => el.scrollTo(0, 0));
      const jump = page.getByTestId('jump-latest');
      if (await page.getByTestId('thread').evaluate((el) => el.scrollHeight - el.clientHeight > 260)) {
        await expect(jump).toBeVisible();
        expect(await jump.evaluate((el) => Boolean(el.closest('.composer')))).toBe(true);
        await jump.click();
        await expect(jump).toBeHidden();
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
    // The look is saved a moment after it changes: wait for it, so later tests start at 100%.
    await expect.poll(async () => (await backend.api<{ ui: { scale: number } }>('/settings')).ui.scale).toBe(1);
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
    // The folders are sent along unchanged.
    expect(saved!.read_roots).toContain(backend.sandbox);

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

// These talk to huggingface.co through the server and never make a model generate, so they can
// run while the GPU is busy: `npx playwright test --project=flows --grep "Hugging Face"`.
test.describe('Saraswati and Hugging Face', () => {
  const REPO = 'unsloth/Qwen3.5-2B-GGUF';
  // Already in the owner's download folder, so "downloading" it costs nothing.
  const FILE = 'Qwen3.5-2B-Q4_K_M.gguf';

  test('search lists GGUF repositories, on Enter and after a pause in typing', async ({ page, backend }) => {
    await openApp(page, backend);
    await page.getByTestId('nav-models').click();
    const section = page.getByTestId('hf-section');
    await expect(section).toContainText('Nothing is ever uploaded');
    await expect(section).toContainText('Find a model to download');

    const box = page.getByTestId('hf-search');
    await box.fill('qwen3.5 2b');
    await box.press('Enter');
    const rows = page.getByTestId('hf-repo');
    await expect(rows.first()).toBeVisible({ timeout: 30_000 });
    const wanted = page.locator(`[data-testid="hf-repo"][data-repo="${REPO}"]`);
    await expect(wanted).toBeVisible();
    await expect(wanted).toContainText(/[\d.]+[kM]? downloads/);
    await expect(wanted).toContainText(/[\d.]+[kM]? likes/);
    await expect(wanted).toContainText('apache-2.0');

    // Without Enter, the search runs by itself a moment after typing stops.
    await box.fill('gemma 12b');
    await expect(rows.first()).toContainText(/gemma/i, { timeout: 30_000 });

    await box.fill('zzqq-no-such-model-xxyy-98765');
    await box.press('Enter');
    await expect(page.getByTestId('hf-empty')).toBeVisible({ timeout: 30_000 });
  });

  test('a repository lists its files with size, quantisation and fit; projectors are not offered as models', async ({ page, backend }) => {
    await openApp(page, backend);
    await page.getByTestId('nav-models').click();
    await page.getByTestId('hf-search').fill('qwen3.5 2b');
    await page.getByTestId('hf-search').press('Enter');
    const repo = page.locator(`[data-testid="hf-repo"][data-repo="${REPO}"]`);
    await repo.locator('.hf-repo-head').click({ timeout: 30_000 });

    const files = repo.getByTestId('hf-files');
    await expect(files).toBeVisible({ timeout: 30_000 });
    await expect(files.getByTestId('hf-license')).toHaveText('apache-2.0');
    await expect(files.getByTestId('hf-context')).toContainText('256k');

    const rows = files.getByTestId('hf-file');
    const count = await rows.count();
    expect(count).toBeGreaterThanOrEqual(10);
    await expect(rows.getByTestId('fit-badge')).toHaveCount(count);
    await expect(rows.getByTestId('hf-download')).toHaveCount(count);
    const row = files.locator(`[data-testid="hf-file"][data-file="${FILE}"]`);
    await expect(row).toContainText('Q4_K_M');
    await expect(row).toContainText('1.3 GB');
    // Which verdict it gets depends on how much GPU memory is free at this moment.
    await expect(row.getByTestId('fit-badge')).toHaveText(/^(fits on GPU|needs RAM offload|won't fit)$/);
    await expect(row.getByTestId('hf-fit-explanation')).toContainText('GB needed');
    await expect(row.getByTestId('hf-downloaded')).toBeVisible();

    const others = files.getByTestId('hf-file-other');
    expect(await others.count()).toBeGreaterThanOrEqual(1);
    await expect(others.first()).toContainText('vision projector');
    await expect(others.getByTestId('hf-download')).toHaveCount(0);
    await expect(files).toContainText('models');
  });

  test('a file that is already downloaded is added as a model at once', async ({ page, backend }) => {
    const pulls: { repo: string; file: string; name?: string; provider?: string }[] = [];
    await page.route('**/api/hf/pull', async (route) => {
      const body = route.request().postDataJSON() as (typeof pulls)[number];
      pulls.push(body);
      // Only this one file may ever be asked for: there is a download budget.
      if (body.repo === REPO && body.file === FILE) await route.continue();
      else await route.abort();
    });

    await openApp(page, backend);
    await page.getByTestId('nav-models').click();
    await page.getByTestId('hf-search').fill('qwen3.5 2b');
    await page.getByTestId('hf-search').press('Enter');
    const repo = page.locator(`[data-testid="hf-repo"][data-repo="${REPO}"]`);
    await repo.locator('.hf-repo-head').click({ timeout: 30_000 });
    const row = repo.locator(`[data-testid="hf-file"][data-file="${FILE}"]`);
    // The file must already be on disk, or this would be a real 1.3 GB download.
    await expect(row.getByTestId('hf-downloaded')).toBeVisible({ timeout: 30_000 });

    await row.getByTestId('hf-download').click();
    const form = row.getByTestId('hf-form');
    await expect(form.getByTestId('hf-name')).toHaveValue('qwen3.5-2b-q4_k_m');
    await expect(form.getByTestId('hf-provider')).toHaveValue('llamacpp');
    await expect(form.getByTestId('hf-provider')).toContainText('llama.cpp (runs the file where it is)');
    await expect(form.getByTestId('hf-provider')).toContainText("Ollama (copies it into Ollama's store)");
    await form.getByTestId('hf-name').fill('bad name!');
    await form.getByTestId('hf-start').click();
    await expect(form.getByRole('alert')).toContainText('letters, digits');
    await form.getByTestId('hf-name').fill('ui-test-2b');
    await form.getByTestId('hf-ctx').fill('8192');
    await form.getByTestId('hf-start').click();

    const done = row.getByTestId('hf-done');
    await expect(done).toBeVisible({ timeout: 60_000 });
    await expect(done).toContainText('ui-test-2b');
    expect(pulls).toEqual([{ repo: REPO, file: FILE, name: 'ui-test-2b', ctx: 8192, provider: 'llamacpp' }]);

    await done.getByTestId('hf-show-installed').click();
    const card = page.locator('[data-testid="installed-model"][data-model="ui-test-2b"]');
    await expect(card).toBeInViewport();
    await expect(card).toContainText('llamacpp');
    await expect(card).toContainText('8k');
    const models = await backend.api<{ installed: { name: string; provider: string; origin: string | null }[] }>('/models');
    const stored = models.installed.find((m) => m.name === 'ui-test-2b');
    expect(stored?.provider).toBe('llamacpp');
    expect(stored?.origin).toBe(`huggingface:${REPO}/${FILE}`);
    // It is offered in the chat picker like any other model.
    await page.getByTestId('nav-chat').click();
    await page.getByTestId('model-picker').click();
    await expect(page.locator('[data-testid="model-option"][data-model="ui-test-2b"]')).toBeVisible();
    await page.unrouteAll({ behavior: 'ignoreErrors' });
  });

  test('a gated repository says so and points to Settings; the recommended llama.cpp entry has a Download button', async ({ page, backend }) => {
    await page.route('**/api/hf/files?*', async (route) => {
      if (route.request().url().includes('gated-example')) {
        await route.fulfill({
          status: 403,
          json: {
            error:
              'acme/gated-example is a gated or private repository. Accept its terms on huggingface.co, then add a read token (Settings, or `saraswati hf token set`)',
          },
        });
      } else await route.continue();
    });
    await page.route('**/api/hf/search?*', async (route) => {
      await route.fulfill({
        json: {
          models: [
            { id: 'acme/gated-example', downloads: 1234567, likes: 890, pipeline_tag: 'text-generation', tags: ['gguf'], gated: true, license: 'other', context_length: null, last_modified: null },
          ],
          token_set: false,
        },
      });
    });
    // Nothing in this test may start a download.
    let pulled = 0;
    await page.route('**/api/hf/pull', async (route) => {
      pulled += 1;
      await route.abort();
    });

    await openApp(page, backend);
    await page.getByTestId('nav-models').click();
    const recommended = page.getByTestId('recommended-model').filter({ has: page.getByTestId('hf-recommended-download') });
    await expect(recommended.first()).toBeVisible({ timeout: 30_000 });
    await expect(recommended.first()).toContainText('From Hugging Face');

    await page.getByTestId('hf-search').fill('gated example');
    await page.getByTestId('hf-search').press('Enter');
    const repo = page.locator('[data-testid="hf-repo"][data-repo="acme/gated-example"]');
    await expect(repo.getByTestId('hf-gated')).toBeVisible();
    await expect(repo).toContainText('1.2M downloads');
    await repo.locator('.hf-repo-head').click();
    const error = repo.getByTestId('hf-files-error');
    await expect(error).toContainText('gated or private repository');
    await error.getByRole('button', { name: 'Open Settings' }).click();
    await expect(page.getByTestId('settings-screen')).toBeVisible();
    await expect(page.getByTestId('hf-token-status')).toBeVisible();
    expect(pulled).toBe(0);
    await page.unrouteAll({ behavior: 'ignoreErrors' });
  });

  test('settings: a Hugging Face token can be saved and removed, and is never shown', async ({ page, backend }) => {
    await openApp(page, backend);
    await page.getByTestId('nav-settings').click();
    const status = page.getByTestId('hf-token-status');
    await expect(status).not.toHaveAttribute('data-set', 'unknown');
    await expect(page.getByTestId('settings-screen')).toContainText('Nothing is ever uploaded');
    const input = page.getByTestId('hf-token-input');
    await expect(input).toHaveAttribute('type', 'password');

    await input.fill('not-a-token');
    await page.getByTestId('hf-token-save').click();
    await expect(page.getByText('does not look like a Hugging Face token')).toBeVisible();

    const before = await backend.api<{ set: boolean; source: string | null }>('/hf/token');
    // If the owner already has a token in the environment or the project, leave it alone.
    test.skip(before.set, 'a Hugging Face token is already set outside the test data folder');

    const fake = `hf_${'A'.repeat(34)}`;
    await input.fill(fake);
    await page.getByTestId('hf-token-save').click();
    await expect(status).toHaveAttribute('data-set', 'true');
    await expect(status).toContainText('A token is saved on this computer');
    await expect(input).toHaveValue('');
    expect(await page.content()).not.toContain(fake);
    expect(await backend.api('/hf/token')).toEqual({ set: true, source: 'file' });

    await page.getByTestId('hf-token-remove').click();
    await expect(status).toHaveAttribute('data-set', 'false');
    await expect(status).toContainText('No token is saved');
    expect(await backend.api('/hf/token')).toEqual({ set: false, source: null });
  });
});

// Checks that need no model at all (the server's answers are real unless a comment says otherwise).
test.describe('Saraswati without a model', () => {
  test('the program list is saved by the server, which refuses a shell with its reason', async ({ page, backend }) => {
    await openApp(page, backend);
    await page.getByTestId('nav-tools').click();
    const programs = page.getByTestId('allowed-programs');
    await expect(programs).toBeVisible();
    await expect(programs).toContainText('git');
    await expect(programs).toContainText('there is no shell');
    await expect(programs).toContainText('interpreter such as python');
    // Built-in tools that act on the computer ask every time.
    await expect(page.locator('[data-testid="tool-row"][data-tool="run_command"]').getByTestId('always-allow-unavailable')).toBeVisible();
    await expect(page.locator('[data-testid="tool-row"][data-tool="run_command"]').getByTestId('always-allow')).toHaveCount(0);

    const add = async (name: string) => {
      await programs.getByRole('textbox').fill(name);
      await programs.getByRole('button', { name: 'Add' }).click();
      await page.getByTestId('save-folders').click();
    };
    const stored = async () => (await backend.api<{ policy: { allowed_programs: string[] } }>('/tools')).policy.allowed_programs;

    await add('robocopy');
    await expect.poll(stored).toContain('robocopy');

    await add('powershell');
    const alert = page.getByTestId('folder-editor').getByRole('alert');
    await expect(alert).toContainText('is a shell and can never be allowed');
    expect(await stored()).not.toContain('powershell');
  });

  test('a waiting Sauron action offers "Always allow this action", with a countdown', async ({ page, backend }) => {
    // A real Sauron call would act on the owner's desktop, so the server's answers for one
    // conversation are written here in the shapes the server uses, and the answer is caught.
    const id = 'mock-sauron-conversation';
    const call = { id: 'call_mock_1', name: 'sauron__run_action', arguments: { id: 'sauron:reload' } };
    const now = Date.now();
    const pending = {
      call_id: call.id,
      conversation_id: id,
      tool: call.name,
      arguments: call.arguments,
      reason: 'runs a Sauron action',
      requested_at: now,
      expires_at: now + 95_000,
    };
    const message = (seq: number, role: string, extra: object) => ({
      id: `m${seq}`, conversation_id: id, seq, role, content: '', thinking: null, tool_calls: null, tool_call_id: null,
      tool_name: null, images: null, model: null, stats: null, created_at: now, ...extra,
    });
    await page.route(`**/api/conversations/${id}`, (route) =>
      route.fulfill({
        json: {
          conversation: { id, title: 'Reload the launcher', model: null, system_prompt: null, tool_set: 'mcp:sauron', created_at: now, updated_at: now },
          messages: [
            message(1, 'user', { content: 'Reload Sauron, please.' }),
            message(2, 'assistant', { tool_calls: [call], model: 'qwen3.5:4b-q4_K_M' }),
          ],
          running: true,
          pending_approvals: [pending],
        },
      }),
    );
    await page.route('**/api/approvals', (route) => route.fulfill({ json: { pending: [pending] } }));
    const answers: unknown[] = [];
    await page.route(`**/api/approvals/${call.id}`, async (route) => {
      answers.push(route.request().postDataJSON());
      await route.fulfill({ json: { ok: true } });
    });
    const marks: unknown[] = [];
    await page.route('**/api/policy/always-allow', async (route) => {
      marks.push(route.request().postDataJSON());
      await route.fulfill({ json: { always_allow: [] } });
    });
    await page.route('**/api/tools', async (route) => {
      const response = await route.fetch();
      const body = (await response.json()) as { tools: { name: string }[]; sets: string[] };
      const row = {
        name: 'sauron__run_action', description: 'Run one Sauron action by its id.', parameters: { type: 'object' },
        set: 'mcp:sauron', tier: 'ask', source: 'sauron', always_allow: false, always_allow_eligible: true,
        always_allow_actions: ['sauron:reload'],
      };
      // With the Sauron bridge connected the tool is already listed: give that row the mark.
      const at = body.tools.findIndex((t) => t.name === row.name);
      if (at === -1) body.tools.push(row);
      else body.tools[at] = { ...body.tools[at], ...row };
      if (!body.sets.includes('mcp:sauron')) body.sets.push('mcp:sauron');
      await route.fulfill({ response, json: body });
    });

    await openApp(page, backend);
    // The request shows in the navigation before the conversation is even opened.
    await expect(page.getByTestId('nav-chat')).toContainText('1');
    await page.goto(`${backend.origin}/#/chat/${id}`);
    const card = page.locator('[data-testid="tool-card"][data-tool="sauron__run_action"]');
    await expect(card).toHaveAttribute('data-state', 'waiting');
    await expect(card.getByTestId('tool-arguments')).toContainText('sauron:reload');
    await expect(card.getByTestId('tool-countdown')).toHaveText(/Denied if unanswered in 1:\d\d/);
    await expect(card.getByTestId('tool-always')).toHaveText('Always allow this action');
    await card.getByTestId('tool-always').click();
    await expect.poll(() => answers).toEqual([{ allow: true, always: true }]);

    // On the Tools screen the action is listed under its tool and can be taken back.
    await page.getByTestId('nav-tools').click();
    const row = page.locator('[data-testid="tool-row"][data-tool="sauron__run_action"]');
    await expect(row.getByTestId('always-allow-actions')).toContainText('sauron:reload');
    // There is no switch for the whole tool: the mark is per action.
    await expect(row.getByTestId('always-allow')).toHaveCount(0);
    await expect(row.getByTestId('always-allow-scoped')).toContainText('one action at a time');
    await row.getByRole('button', { name: 'Stop always allowing sauron:reload' }).click();
    await expect.poll(() => marks).toEqual([{ tool: 'sauron__run_action:sauron:reload', allow: false }]);
    await page.unrouteAll({ behavior: 'ignoreErrors' });
  });

  test('a launch_app request shows the application and address plainly, and is denied', async ({ page, backend }) => {
    // Allowing a real launch_app call would start a program on the owner's desktop, so this
    // request exists only in the answers written here, and the reply to it is caught.
    const id = 'mock-launch-conversation';
    const call = { id: 'call_mock_app', name: 'launch_app', arguments: { app: 'Firefox', url: 'https://example.org/' } };
    const now = Date.now();
    const pending = {
      call_id: call.id, conversation_id: id, tool: call.name, arguments: call.arguments,
      reason: 'starts an application', requested_at: now, expires_at: now + 80_000,
    };
    const message = (seq: number, role: string, extra: object) => ({
      id: `a${seq}`, conversation_id: id, seq, role, content: '', thinking: null, tool_calls: null, tool_call_id: null,
      tool_name: null, images: null, model: null, stats: null, created_at: now, ...extra,
    });
    await page.route(`**/api/conversations/${id}`, (route) =>
      route.fulfill({
        json: {
          conversation: { id, title: 'Open the browser', model: null, system_prompt: null, tool_set: 'files,system,apps', created_at: now, updated_at: now },
          messages: [
            message(1, 'user', { content: 'Open Firefox at example.org.' }),
            message(2, 'assistant', { tool_calls: [call], model: 'qwen3.5:4b-q4_K_M' }),
          ],
          running: true,
          pending_approvals: [pending],
        },
      }),
    );
    await page.route('**/api/approvals', (route) => route.fulfill({ json: { pending: [pending] } }));
    const answers: unknown[] = [];
    await page.route(`**/api/approvals/${call.id}`, async (route) => {
      answers.push(route.request().postDataJSON());
      await route.fulfill({ json: { ok: true } });
    });

    await openApp(page, backend);
    // A new chat offers the app example only while the "apps" tools are on for it.
    const tools = await backend.api<{ sets: string[]; default_sets: string }>('/tools');
    const examples = page.getByTestId('example-prompt');
    if (tools.default_sets.split(',').includes('apps')) {
      await expect(examples.filter({ hasText: 'Open Firefox at example.org' })).toBeVisible();
      await page.getByTestId('tools-picker').click();
      await page.getByTestId('toolset-apps').click();
      await page.keyboard.press('Escape');
      await expect(examples.filter({ hasText: 'Open Firefox at example.org' })).toHaveCount(0);
      await expect(examples).toHaveCount(4);
    } else {
      await expect(examples.filter({ hasText: 'Open Firefox' })).toHaveCount(0);
    }

    await page.goto(`${backend.origin}/#/chat/${id}`);
    const card = page.locator('[data-testid="tool-card"][data-tool="launch_app"]');
    await expect(card).toHaveAttribute('data-state', 'waiting');
    await expect(card.getByTestId('tool-launch-app')).toHaveText('Firefox');
    await expect(card.getByTestId('tool-launch-target')).toHaveText('Address https://example.org/');
    // The name is the largest text on the card, and the address has a line to itself.
    const size = (testId: string) => card.getByTestId(testId).evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
    expect(await size('tool-launch-app')).toBeGreaterThan(await size('tool-launch-target'));
    const app = (await card.getByTestId('tool-launch-app').boundingBox())!;
    const target = (await card.getByTestId('tool-launch-target').boundingBox())!;
    expect(target.y).toBeGreaterThanOrEqual(app.y + app.height - 1);
    await expect(card.getByTestId('tool-arguments')).toContainText('"app": "Firefox"');
    await expect(card.getByTestId('tool-always')).toHaveText('Always allow this app');

    await card.getByTestId('tool-deny').click();
    await expect.poll(() => answers).toEqual([{ allow: false, always: false }]);
    await page.unrouteAll({ behavior: 'ignoreErrors' });
  });

  test('a download shows progress and speed, the SHA-256 step, and can be cancelled and resumed', async ({ page, backend }, testInfo) => {
    // A real download is not allowed here (there is a download budget), so the event stream of
    // POST /api/hf/pull is played by a small local server, in the server's own event shapes.
    const total = 2_000_000_000;
    let calls = 0;
    let closedEarly = false;
    const bodies: string[] = [];
    const fake = http.createServer((request, response) => {
      let text = '';
      request.on('data', (chunk: Buffer) => (text += chunk.toString()));
      request.on('end', () => {
        bodies.push(text);
        const first = ++calls === 1;
        response.writeHead(200, { 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-cache' });
        const send = (event: object) => response.write(`data: ${JSON.stringify(event)}\n\n`);
        let completed = first ? 0 : 900_000_000;
        const timer = setInterval(() => {
          // The first attempt crawls so that it can be cancelled; the second finishes.
          completed = Math.min(total, completed + (first ? 25_000_000 : 400_000_000));
          send({ type: 'progress', file: 'tiny-Q4_K_M.gguf', status: 'downloading', completed, total, bytes_per_sec: 12_500_000 });
          if (completed >= total) {
            clearInterval(timer);
            send({ type: 'progress', file: 'tiny-Q4_K_M.gguf', status: 'checking SHA-256', completed: total, total, bytes_per_sec: 0 });
            setTimeout(() => {
              send({ type: 'progress', file: 'tiny-Q4_K_M.gguf', status: 'done', completed: total, total, bytes_per_sec: 0 });
              send({ type: 'done', name: 'tiny-test', path: 'C:/models/tiny-Q4_K_M.gguf' });
              response.end();
            }, 1500);
          }
        }, 200);
        response.on('close', () => {
          clearInterval(timer);
          if (first) closedEarly = true;
        });
      });
    });
    await new Promise<void>((resolve) => fake.listen(0, '127.0.0.1', resolve));
    const port = (fake.address() as { port: number }).port;
    try {
      await page.route('**/api/hf/pull', (route) => route.continue({ url: `http://127.0.0.1:${port}/pull` }));
      await page.route('**/api/hf/search?*', (route) =>
        route.fulfill({
          json: {
            models: [{ id: 'acme/tiny-GGUF', downloads: 4321, likes: 12, pipeline_tag: 'text-generation', tags: ['gguf'], gated: false, license: 'mit', context_length: null, last_modified: null }],
            token_set: false,
          },
        }),
      );
      const fit = { fit: 'gpu', label: 'fits on GPU', need_gb: 4.1, usable_vram_gb: 12.5, ctx: 16384, explanation: '4.1 GB needed at 16384 tokens of context, 12.5 GB usable' };
      await page.route('**/api/hf/files?*', (route) =>
        route.fulfill({
          json: {
            model: { id: 'acme/tiny-GGUF', downloads: 4321, likes: 12, pipeline_tag: 'text-generation', tags: ['gguf'], gated: false, license: 'mit', context_length: 32768, last_modified: '2026-11-02T10:00:00.000Z' },
            files: [
              { file: { path: 'tiny-Q4_K_M.gguf', size_bytes: total, sha256: 'ab'.repeat(32), quant: 'Q4_K_M', is_projector: false, split_part: false }, fit, downloaded: false },
              { file: { path: 'tiny-00001-of-00002.gguf', size_bytes: total, sha256: null, quant: null, is_projector: false, split_part: true }, fit, downloaded: false },
            ],
            budget: { vram_total_gb: 17.1, vram_free_gb: 14, vram_budget_gb: 14.7, ram_total_gb: 33.4, ram_available_gb: 16 },
            folder: 'C:\\Users\\you\\.saraswati\\models\\gguf\\acme__tiny-GGUF',
          },
        }),
      );

      await openApp(page, backend);
      await page.getByTestId('nav-models').click();
      await page.getByTestId('hf-search').fill('tiny');
      await page.getByTestId('hf-search').press('Enter');
      const repo = page.locator('[data-testid="hf-repo"][data-repo="acme/tiny-GGUF"]');
      await repo.locator('.hf-repo-head').click();
      await expect(repo.getByTestId('hf-file-other')).toContainText('part of a split model');
      const row = repo.locator('[data-testid="hf-file"][data-file="tiny-Q4_K_M.gguf"]');
      await row.getByTestId('hf-download').click();
      await expect(row.getByTestId('hf-start')).toHaveText(/Download 2\.0 GB/);
      await row.getByTestId('hf-name').fill('tiny-test');
      await row.getByTestId('hf-start').click();

      const progress = row.getByTestId('hf-progress');
      await expect(progress).toContainText('Downloading');
      await expect(progress).toContainText('of 2.0 GB');
      await expect(progress).toContainText('12.5 MB/s');
      await expect(progress).toContainText(/about \d+ min left/);
      await expect(progress).toContainText(/\d+%/);
      await row.scrollIntoViewIfNeeded();
      await page.screenshot({ path: testInfo.outputPath('hf-progress.png') });

      await progress.getByTestId('hf-cancel').click();
      await expect(row.getByTestId('hf-cancelled')).toContainText('downloading again resumes');
      await expect.poll(() => closedEarly).toBe(true);

      await row.getByRole('button', { name: 'Resume' }).click();
      await expect(row.getByTestId('hf-progress')).toContainText('Checking the SHA-256', { timeout: 15_000 });
      await expect(row.getByTestId('hf-done')).toContainText('tiny-test', { timeout: 15_000 });
      expect(bodies.map((b) => JSON.parse(b))).toEqual([
        { repo: 'acme/tiny-GGUF', file: 'tiny-Q4_K_M.gguf', name: 'tiny-test', ctx: 16384, provider: 'llamacpp' },
        { repo: 'acme/tiny-GGUF', file: 'tiny-Q4_K_M.gguf', name: 'tiny-test', ctx: 16384, provider: 'llamacpp' },
      ]);
    } finally {
      await page.unrouteAll({ behavior: 'ignoreErrors' });
      fake.closeAllConnections();
      await new Promise((resolve) => fake.close(resolve));
    }
  });

  test('the Machine screen says which gigabytes it uses', async ({ page, backend }) => {
    await openApp(page, backend);
    await page.getByTestId('nav-machine').click();
    await expect(page.getByTestId('units-note')).toContainText('decimal gigabytes');
    await expect(page.getByTestId('units-note')).toContainText('17.1 GB');
  });
});
