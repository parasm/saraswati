// The phone layout: a 390x844 touch screen (see the `phone` project in playwright.config.ts).
// Tests whose names end in "(needs the model)" make a model generate; the others do not.

import path from 'node:path';
import type { Page } from '@playwright/test';
import { FAST_MODEL } from './backend';
import { expect, filesUnder, openApp, test, waitForReply } from './fixtures';
import { finishedFinetune, interruptedJob, mockLab, runningFinetune } from './lab-mocks';

const SCREENS = ['chat', 'models', 'machine', 'tools', 'settings', 'lab'] as const;

/** Sideways overflow, in px, of the page and of each scrolling region that is on screen. */
async function overflow(page: Page): Promise<Record<string, number>> {
  return page.evaluate(() => {
    const out: Record<string, number> = { page: document.documentElement.scrollWidth - window.innerWidth };
    for (const selector of ['.nav', '.thread-head', '.thread-scroll', '.thread-foot', '.screen', '.dialog']) {
      const el = document.querySelector(selector);
      if (el) out[selector] = el.scrollWidth - el.clientWidth;
    }
    return out;
  });
}

async function expectNoSidewaysScroll(page: Page, where: string): Promise<void> {
  for (const [region, px] of Object.entries(await overflow(page))) {
    expect(px, `${where}: ${region} is ${px}px wider than the screen`).toBeLessThanOrEqual(1);
  }
}

/** The smaller side of an element's box: what a thumb has to hit. */
async function smallerSide(page: Page, testId: string): Promise<number> {
  const box = await page.getByTestId(testId).first().boundingBox();
  if (!box) throw new Error(`${testId} is not on screen`);
  return Math.min(box.width, box.height);
}

test.describe('Saraswati on a phone', () => {
  test('a bottom tab bar moves between the screens, and no screen scrolls sideways', async ({ page, backend }) => {
    await openApp(page, backend);
    await expect(page.locator('html')).toHaveAttribute('data-phone', 'true');

    // The page is set up to be a full-screen app when added to the home screen.
    expect(await page.locator('meta[name="viewport"]').getAttribute('content')).toContain('viewport-fit=cover');
    const manifest = await page.request.get(`${backend.origin}/manifest.webmanifest`);
    expect(manifest.ok()).toBe(true);
    const app = (await manifest.json()) as { name: string; display: string; icons: { src: string; sizes: string }[] };
    expect(app.name).toBe('Saraswati');
    expect(app.display).toBe('standalone');
    expect(app.icons.map((i) => i.sizes)).toEqual(expect.arrayContaining(['192x192', '512x512']));
    for (const icon of ['/apple-touch-icon.png', '/icon-512.png']) {
      const response = await page.request.get(`${backend.origin}${icon}`);
      expect(response.headers()['content-type']).toContain('image/png');
    }
    expect(await page.locator('link[rel="apple-touch-icon"]').getAttribute('href')).toBe('/apple-touch-icon.png');

    // The tabs sit at the bottom edge, five of them, each big enough to tap.
    for (const screen of SCREENS) {
      const tab = page.getByTestId(`nav-${screen}`);
      const box = (await tab.boundingBox())!;
      expect(box.y, `${screen} tab is in the bottom bar`).toBeGreaterThan(844 - 90);
      expect(Math.min(box.width, box.height), `${screen} tab is at least 40 px`).toBeGreaterThanOrEqual(40);
      await expect(tab).toContainText(new RegExp(screen, 'i'));
    }
    // The keyboard-shortcut entry has no place on a phone.
    await expect(page.getByTestId('open-help')).toBeHidden();

    for (const screen of SCREENS) {
      await page.getByTestId(`nav-${screen}`).tap();
      await expect(page.getByTestId(`${screen}-screen`)).toBeVisible();
      await expect(page.getByTestId(`nav-${screen}`)).toHaveAttribute('aria-current', 'page');
      if (screen === 'models') await expect(page.getByTestId('installed-model').first()).toBeVisible({ timeout: 30_000 });
      if (screen === 'machine') await expect(page.getByTestId('machine-summary')).toContainText('memory', { timeout: 30_000 });
      if (screen === 'tools') await expect(page.getByTestId('tool-row').first()).toBeVisible();
      if (screen === 'settings') await expect(page.getByTestId('storage-paths')).toBeVisible();
      await page.waitForTimeout(300);
      await expectNoSidewaysScroll(page, screen);
      // The page itself never scrolls: only the screen inside it does.
      expect(await page.evaluate(() => document.documentElement.scrollHeight - window.innerHeight)).toBeLessThanOrEqual(1);
    }

    // A wide table scrolls inside its own box, never the page. One tool call is made from the
    // command line (no model) so that the audit log has a row.
    backend.cli(['tool', 'call', 'list_dir', '--args', JSON.stringify({ path: backend.sandbox }), '--approve', 'allow']);
    await page.getByTestId('nav-tools').tap();
    const table = page.getByTestId('audit-table');
    await table.scrollIntoViewIfNeeded();
    await expect(page.getByTestId('audit-row').first()).toContainText('list_dir');
    expect(await table.evaluate((el) => el.scrollWidth - el.clientWidth), 'the audit table is wider than the phone').toBeGreaterThan(50);
    await expectNoSidewaysScroll(page, 'tools with a wide audit table');

    // The message box: pinned above the tabs, 16 px text so iOS does not zoom, tappable buttons.
    await page.getByTestId('nav-chat').tap();
    const composer = page.getByTestId('composer');
    const tabs = (await page.getByTestId('nav-chat').boundingBox())!;
    const box = (await composer.boundingBox())!;
    expect(box.y + box.height).toBeLessThanOrEqual(tabs.y);
    expect(tabs.y - (box.y + box.height)).toBeLessThan(40);
    expect(parseFloat(await composer.evaluate((el) => getComputedStyle(el).fontSize))).toBeGreaterThanOrEqual(16);
    for (const id of ['send', 'open-list', 'options-button', 'new-chat-compact']) {
      expect(await smallerSide(page, id), `${id} is at least 40 px`).toBeGreaterThanOrEqual(40);
    }
    // A wide-screen scale from another device does not make the phone unusable.
    await backend.api('/settings', { method: 'PUT', body: { ui: { theme: 'dark', scale: 3 } } });
    await page.reload();
    await expect(page.getByTestId('chat-screen')).toBeVisible();
    expect(parseFloat(await page.evaluate(() => getComputedStyle(document.documentElement).fontSize))).toBeLessThanOrEqual(18);
    await expectNoSidewaysScroll(page, 'chat at a 300% setting');
    await backend.api('/settings', { method: 'PUT', body: { ui: { theme: 'dark', scale: 1 } } });
  });

  test('the conversation list is a slide-over panel and the pickers are one options sheet', async ({ page, backend }) => {
    const made = await backend.api<{ id: string }>('/conversations', { body: { title: 'Phone test notes' } });
    await backend.api('/conversations', { body: { title: 'Another conversation' } });
    await openApp(page, backend);

    // The list is not on screen until its button is tapped.
    await expect(page.getByTestId('conversation-search')).toBeHidden();
    await page.getByTestId('open-list').tap();
    await expect(page.getByTestId('conversation-search')).toBeVisible();
    const row = page.getByTestId('conversation-row').filter({ hasText: 'Phone test notes' });
    // Rename and delete are there without any hover.
    await expect(row.getByTestId('rename-conversation')).toBeVisible();
    await expect(row.getByTestId('delete-conversation')).toBeVisible();
    expect((await row.getByTestId('delete-conversation').boundingBox())!.height).toBeGreaterThanOrEqual(40);
    await expectNoSidewaysScroll(page, 'chat with the list open');

    await row.getByTestId('rename-conversation').tap();
    await page.getByTestId('rename-input').fill('Phone notes');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('conversation-row').filter({ hasText: 'Phone notes' })).toBeVisible();
    await page.getByTestId('conversation-row').filter({ hasText: 'Phone notes' }).locator('.convrow-main').tap();
    await expect(page.getByTestId('conversation-search')).toBeHidden();
    await expect(page).toHaveURL(new RegExp(`#/chat/${made.id}$`));
    // Tapping the conversation that is already open closes the panel too.
    await page.getByTestId('open-list').tap();
    await page.getByTestId('conversation-row').filter({ hasText: 'Phone notes' }).locator('.convrow-main').tap();
    await expect(page.getByTestId('conversation-search')).toBeHidden();

    // One sheet holds the model, the system prompt and the tools.
    await expect(page.getByTestId('model-picker')).toHaveCount(0);
    await page.getByTestId('options-button').tap();
    const sheet = page.getByTestId('options-sheet');
    await expect(sheet).toBeVisible();
    await expect(sheet.locator(`[data-testid="model-option"][data-model="${FAST_MODEL}"]`)).toBeVisible({ timeout: 30_000 });
    await expect(sheet.getByTestId('fit-badge').first()).toBeVisible();
    await expectNoSidewaysScroll(page, 'the options sheet');
    await sheet.getByTestId('preset-option').filter({ hasText: 'Concise' }).tap();
    await sheet.getByTestId('toolset-system').tap();
    const stored = async () =>
      (await backend.api<{ conversation: { system_prompt: string | null; tool_set: string | null } }>(`/conversations/${made.id}`)).conversation;
    await expect.poll(async () => (await stored()).system_prompt ?? '').toContain('Answer briefly');
    await expect.poll(async () => ((await stored()).tool_set ?? 'system').split(',')).not.toContain('system');
    expect((await stored()).tool_set?.split(',')).toContain('files');
    await page.getByTestId('options-done').tap();
    await expect(sheet).toBeHidden();

    // Deleting asks first; the dialog's buttons are thumb-sized.
    await page.getByTestId('open-list').tap();
    await page.getByTestId('conversation-row').filter({ hasText: 'Another conversation' }).getByTestId('delete-conversation').tap();
    expect((await page.getByTestId('confirm').boundingBox())!.height).toBeGreaterThanOrEqual(40);
    await page.getByTestId('confirm').tap();
    await expect(page.getByTestId('conversation-row').filter({ hasText: 'Another conversation' })).toHaveCount(0);
  });

  test('a message is sent and a tool call approved by tap (needs the model)', async ({ page, backend }) => {
    await openApp(page, backend);
    await page.getByTestId('new-chat-compact').tap();
    const composer = page.getByTestId('composer');
    await composer.fill('Give me a three-row markdown table of rivers and their lengths, then one short line of Python.');
    await page.getByTestId('send').tap();
    await expect(page.getByTestId('user-message').last()).toContainText('three-row markdown table');
    await waitForReply(page);
    await expect(page.getByTestId('assistant-message').last().getByTestId('reply-model')).toContainText(FAST_MODEL);
    await expectNoSidewaysScroll(page, 'chat with a table and code in the reply');
    // Copy and regenerate are on screen without hovering.
    await expect(page.getByTestId('regenerate')).toBeVisible();
    await expect(page.getByTestId('user-message').last().getByTestId('edit-message')).toBeVisible();

    await composer.fill('Use the write_file tool to write the word hello to phone-test.txt (relative path phone-test.txt).');
    await page.getByTestId('send').tap();
    const card = page.locator('[data-testid="tool-card"][data-tool="write_file"]').first();
    await expect(card).toHaveAttribute('data-state', 'waiting', { timeout: 120_000 });
    await expect(card.getByTestId('tool-arguments')).toContainText('phone-test.txt');
    for (const id of ['tool-allow', 'tool-deny']) {
      const box = (await card.getByTestId(id).boundingBox())!;
      expect(box.height, `${id} is at least 44 px tall`).toBeGreaterThanOrEqual(44);
      expect(box.width, `${id} is wide enough for a thumb`).toBeGreaterThanOrEqual(120);
    }
    await expect(card.getByTestId('tool-allow')).toBeInViewport();
    await expectNoSidewaysScroll(page, 'chat with an approval card');
    // The waiting request shows on the Chat tab.
    await expect(page.getByTestId('nav-chat')).toContainText('1');

    await card.getByTestId('tool-allow').tap();
    await expect(card).toHaveAttribute('data-state', 'done', { timeout: 60_000 });
    await expect.poll(() => filesUnder(backend.outDir).map((f) => path.basename(f))).toContain('phone-test.txt');
    await waitForReply(page);
    await expectNoSidewaysScroll(page, 'chat after the tool call');
  });

  test('Settings shows a QR code and link when the server listens on the home network', async ({ page, lanBackend, context }) => {
    const link = await lanBackend.api<{
      lan: string | null; lan_qr_svg: string | null; lan_listening: boolean; lan_address: string | null; port: number;
    }>('/remote/link');
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await openApp(page, lanBackend);
    await page.getByTestId('nav-settings').tap();
    const card = page.getByTestId('lan-card');
    await expect(card).toBeVisible();
    await expect(card).toContainText('Local network access');
    await expect(card).toContainText('plain HTTP inside your network');
    await expect(card).toContainText('access token is still required');
    await expect(page.getByTestId('lan-firewall')).toContainText('scripts\\admin-lan.ps1');
    await expect(page.getByTestId('lan-firewall')).toContainText('elevated PowerShell');
    await expect(page.getByTestId('settings-screen')).toContainText('Remote access over Tailscale');

    if (!link.lan_address) {
      // This PC is on no network: the card says so instead of showing a code.
      await expect(page.getByTestId('lan-no-address')).toBeVisible();
      await expect(page.getByTestId('lan-qr')).toHaveCount(0);
      return;
    }
    expect(link.lan_listening, 'a server started with --lan listens on the network').toBe(true);
    await expect(card).toHaveAttribute('data-listening', 'true');

    // The code is an image from a data: address (never injected markup), on a white tile.
    const qr = page.getByTestId('lan-qr');
    await expect(qr).toBeVisible();
    expect(await qr.getAttribute('src')).toMatch(/^data:image\/svg\+xml/);
    await expect.poll(() => qr.evaluate((img: HTMLImageElement) => img.complete && img.naturalWidth > 0)).toBe(true);
    expect(await page.locator('.lan-qr').evaluate((el) => getComputedStyle(el).backgroundColor)).toBe('rgb(255, 255, 255)');
    expect(await page.locator('.lan-qr svg').count()).toBe(0);
    const box = (await page.locator('.lan-qr').boundingBox())!;
    expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(150);

    // The address is shown without the token; the copied link has it.
    const address = page.getByTestId('lan-address');
    await expect(address).toHaveText(link.lan!.split('#')[0]!);
    // The address shown is the link's own, with the port this server really listens on.
    expect(new URL(link.lan!).port).toBe(new URL(lanBackend.origin).port);
    expect(await card.textContent()).not.toContain(lanBackend.token);
    await page.getByTestId('lan-copy').tap();
    await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe(link.lan);
    expect(link.lan).toContain(`#token=${lanBackend.token}`);
    expect(link.lan).toContain(link.lan_address);
    await expectNoSidewaysScroll(page, 'settings with the QR tile');
  });

  test('switching local network access on asks for a restart; no network address is explained', async ({ page, backend }) => {
    await openApp(page, backend);
    await page.getByTestId('nav-settings').tap();
    const card = page.getByTestId('lan-card');
    await expect(card).toHaveAttribute('data-listening', 'false');
    await expect(page.getByTestId('lan-qr')).toHaveCount(0);
    const toggle = page.getByTestId('lan-access');
    await expect(toggle).toHaveAttribute('aria-checked', 'false');
    const server = async () => (await backend.api<{ server: { lan_access: boolean; lan_address: string | null } }>('/settings')).server;

    await toggle.tap();
    await expect(toggle).toHaveAttribute('aria-checked', 'true');
    await expect.poll(async () => (await server()).lan_access).toBe(true);
    await expect(page.getByTestId('restart-needed')).toBeVisible();
    if ((await server()).lan_address) await expect(page.getByTestId('lan-restart')).toContainText('Restart Saraswati');
    else await expect(page.getByTestId('lan-no-address')).toBeVisible();
    await toggle.tap();
    await expect.poll(async () => (await server()).lan_access).toBe(false);

    // A PC that is on no network (the server's answer is replaced for this check).
    await page.route('**/api/settings', async (route) => {
      if (route.request().method() !== 'GET') return route.continue();
      const response = await route.fetch();
      const body = (await response.json()) as { server: Record<string, unknown> };
      body.server = { ...body.server, lan_access: true, lan_address: null, lan_listening: false };
      await route.fulfill({ response, json: body });
    });
    await page.route('**/api/remote/link', (route) =>
      route.fulfill({ json: { local: backend.url, lan: null, lan_qr_svg: null, lan_enabled: true, lan_listening: false, lan_address: null, port: 1 } }),
    );
    await page.reload();
    await page.getByTestId('nav-settings').tap();
    await expect(page.getByTestId('lan-no-address')).toContainText('no home-network address');
    await expect(page.getByTestId('lan-qr')).toHaveCount(0);
    await page.unrouteAll({ behavior: 'ignoreErrors' });
  });

  test('the Lab works on a phone: forms, a running job with its chart, and a result', async ({ page, backend }) => {
    const running = runningFinetune();
    const mock = await mockLab(page, {
      status: (status) => {
        for (const tool of status['tools'] as { ready: boolean; hint: string | null }[]) {
          tool.ready = true;
          tool.hint = null;
        }
        status['converter_ready'] = true;
      },
      jobs: [finishedFinetune(), interruptedJob()],
      startAs: running,
    });
    await openApp(page, backend);
    await page.getByTestId('nav-lab').tap();
    await expect(page.getByTestId('lab-screen')).toBeVisible();
    await expect(page.getByTestId('lab-readiness')).toBeVisible();
    await expectNoSidewaysScroll(page, 'the Lab');

    // Radio cards, the check box and the buttons are big enough to tap.
    for (const id of ['lab-base', 'lab-smoke-label', 'lab-finetune-start', 'lab-dataset-check', 'lab-tab-heretic', 'lab-history-row']) {
      expect(await smallerSide(page, id), `${id} is at least 40 px`).toBeGreaterThanOrEqual(40);
    }
    expect(parseFloat(await page.getByTestId('lab-dataset-path').evaluate((el) => getComputedStyle(el).fontSize))).toBeGreaterThanOrEqual(16);
    await page.getByTestId('lab-tab-heretic').tap();
    await expect(page.getByTestId('lab-heretic-form')).toBeVisible();
    await expectNoSidewaysScroll(page, 'the Heretic form');
    await page.getByTestId('lab-tab-finetune').tap();

    await page.getByTestId('lab-smoke').check();
    await page.getByTestId('lab-finetune-start').tap();
    await expect.poll(() => mock.started.length).toBe(1);
    const job = page.getByTestId('lab-job');
    await expect(job).toHaveAttribute('data-status', 'running');
    // The Lab tab shows that a job is running.
    await expect(page.getByTestId('nav-lab-running')).toBeAttached({ timeout: 15_000 });
    const chart = page.getByTestId('loss-chart');
    await expect(chart).toBeVisible({ timeout: 15_000 });
    await expect(page.getByTestId('lab-log')).toContainText('Loading the base model');
    expect(await smallerSide(page, 'lab-cancel')).toBeGreaterThanOrEqual(40);
    expect(await smallerSide(page, 'lab-log-follow')).toBeGreaterThanOrEqual(40);
    await expectNoSidewaysScroll(page, 'a running job');
    // Touching the chart reads out a step without scrolling the page sideways.
    await chart.locator('svg').tap({ position: { x: 120, y: 60 } });
    await expect(page.getByTestId('loss-hover')).toBeVisible();

    await page.getByTestId('lab-back').tap();
    await page.getByTestId('lab-history-row').filter({ hasText: 'finished' }).tap();
    await expect(page.getByTestId('lab-finetune-result')).toBeVisible();
    // On a phone the before and after answers stack instead of sitting side by side.
    const pair = page.getByTestId('lab-sample').first().locator('.lab-sample-pair > div');
    expect((await pair.nth(1).boundingBox())!.y).toBeGreaterThan((await pair.nth(0).boundingBox())!.y + 10);
    expect(await smallerSide(page, 'lab-open-chat')).toBeGreaterThanOrEqual(40);
    await expectNoSidewaysScroll(page, 'a finished job');
    await page.unrouteAll({ behavior: 'ignoreErrors' });
  });
});
