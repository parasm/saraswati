// The Studio, end to end in a browser against the real backend: the models are listed with what
// a person needs to know about them, a real picture is made on the GPU and shown, it lands in
// the gallery, and it can be deleted. Run with `npm run test:studio`.
//
// The picture uses the fastest downloaded model at its smallest size, so the test takes well
// under a minute once the model is in memory. Screenshots go to docs/screenshots.

import fs from 'node:fs';
import path from 'node:path';
import { REPO } from './backend';
import { expect, openApp, test } from './fixtures';

const OUT = path.join(REPO, 'docs', 'screenshots');

interface StudioModelRow {
  id: string;
  kind: string;
  installed: boolean;
  licence: string;
  licence_note: string | null;
}

test('the Studio lists its models, makes a real picture and keeps it', async ({ page, backend }) => {
  test.setTimeout(420_000);
  fs.mkdirSync(OUT, { recursive: true });
  const status = await backend.api<{ runtime: { installed: boolean }; models: StudioModelRow[] }>('/studio/status');
  expect(status.runtime.installed, 'stable-diffusion.cpp is unpacked in tools/sd.cpp').toBe(true);
  const fast = ['flux2-klein-4b', 'z-image-turbo', 'flux3-klein']
    .map((id) => status.models.find((m) => m.id === id))
    .find((m) => m?.installed);
  expect(fast, 'at least one picture model is downloaded').toBeTruthy();

  await page.setViewportSize({ width: 1440, height: 900 });
  await openApp(page, backend);
  await page.getByTestId('nav-studio').click();
  await expect(page.getByTestId('studio-screen')).toBeVisible();
  await expect(page.getByTestId('studio-stage')).toContainText('Nothing has been made yet');

  // Every model is listed with its licence; one that is not plainly open says so in words.
  const rows = page.getByTestId('studio-model-row');
  await expect(rows).toHaveCount(status.models.length);
  for (const model of status.models) {
    const row = page.locator(`[data-testid="studio-model-row"][data-model="${model.id}"]`);
    await expect(row).toContainText(model.licence);
    await expect(row).toHaveAttribute('data-installed', String(model.installed));
    await expect(row.getByTestId('studio-licence-note')).toHaveCount(model.licence_note ? 1 : 0);
  }
  // Clips are a separate tab with their own models.
  await page.getByTestId('studio-kind-video').click();
  for (const model of status.models) {
    await expect(page.getByTestId(`studio-model-${model.id}`)).toHaveCount(model.kind === 'video' ? 1 : 0);
  }
  await page.getByTestId('studio-kind-image').click();

  // Nothing can be asked for without a description.
  await page.getByTestId(`studio-model-${fast!.id}`).click();
  await expect(page.getByTestId('studio-make')).toBeDisabled();
  await page.getByTestId('studio-prompt').fill('A white lotus floating on a still pond at dawn, soft golden light, mist over the water');
  await page.getByRole('radio', { name: 'Small square' }).click();
  await page.locator('.studio-more > summary').click();
  await page.getByTestId('studio-seed').fill('7');
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: path.join(OUT, 'studio-form.png') });

  await page.getByTestId('studio-make').click();
  await expect(page.getByTestId('studio-progress')).toBeVisible({ timeout: 30_000 });
  await expect(page.getByTestId('nav-studio-running')).toBeVisible({ timeout: 30_000 });
  // While it works, a second one cannot be started.
  await expect(page.getByTestId('studio-make')).toBeDisabled();
  await page.screenshot({ path: path.join(OUT, 'studio-working.png') });

  const picture = page.getByTestId('studio-result-image');
  await expect(picture).toBeVisible({ timeout: 300_000 });
  // A real picture of the size that was asked for, not a broken or empty one.
  await expect.poll(() => picture.evaluate((img: HTMLImageElement) => `${img.naturalWidth}x${img.naturalHeight}`)).toBe('768x768');
  const stage = page.getByTestId('studio-stage');
  await expect(stage).toHaveAttribute('data-status', 'succeeded');
  await expect(stage).toContainText('seed 7');
  await expect(page.getByTestId('studio-thumb')).toHaveCount(1);
  await expect(page.getByTestId('nav-studio-running')).toHaveCount(0);
  await page.evaluate(() => document.fonts.ready);
  await page.evaluate(() => document.querySelector('.screen')?.scrollTo(0, 0));
  await page.waitForTimeout(400);
  await page.screenshot({ path: path.join(OUT, 'studio.png') });
  await page.getByTestId('studio-models').scrollIntoViewIfNeeded();
  await page.waitForTimeout(200);
  await page.screenshot({ path: path.join(OUT, 'studio-models.png') });

  // The server holds the file and serves it only with the token.
  const id = await stage.getAttribute('data-generation');
  const open = await page.request.get(`${backend.origin}/api/studio/generations/${id}/file`);
  expect(open.status(), 'no token, no file').toBe(401);
  const held = await page.request.get(`${backend.origin}/api/studio/generations/${id}/file`, {
    headers: { Authorization: `Bearer ${backend.token}` },
  });
  expect(held.status()).toBe(200);
  expect(held.headers()['content-type']).toBe('image/png');
  expect((await held.body()).subarray(1, 4).toString()).toBe('PNG');

  // "Use these settings again" fills the form; deleting removes it from the gallery and the disk.
  await page.getByTestId('studio-prompt').fill('');
  await page.getByTestId('studio-reuse').click();
  await expect(page.getByTestId('studio-prompt')).toHaveValue(/white lotus/);
  await page.getByTestId('studio-delete').click();
  await page.getByTestId('confirm').click();
  await expect(page.getByTestId('studio-thumb')).toHaveCount(0);
  await expect(page.getByTestId('studio-stage')).toContainText('Nothing has been made yet');
  const gone = await page.request.get(`${backend.origin}/api/studio/generations/${id}/file`, {
    headers: { Authorization: `Bearer ${backend.token}` },
  });
  expect(gone.status()).toBe(404);
});

// A 1 x 1 PNG, for the test below.
const DOT = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==', 'base64');

test('a result is shown even when the status check is the first to see that it is finished', async ({ page, backend }) => {
  // Found by a failed run. While something is being made the page asks "how is it going"
  // every 0.8 s, and all the time it asks "what is the Studio doing" every 4 s. When the
  // second was first to learn that a picture was done, the first stopped asking and the
  // screen stayed on "Finishing the picture" for good, although the picture had been made.
  // This plays exactly that order, with the page's clock under the test's control and a
  // stand-in for the Studio's answers (nothing is made on the GPU). The stand-in behaves like
  // the real server: once the picture is done, every answer says so.
  const real = await backend.api<Record<string, unknown>>('/studio/status');
  const id = '11111111-2222-4333-8444-555555555555';
  const generation = (status: string) => ({
    id,
    kind: 'image',
    model: 'z-image-turbo',
    prompt: 'A stand-in picture',
    params: { width: 1024, height: 1024, steps: 9, seed: 7 },
    status,
    progress: { stage: status === 'running' ? 'vae_decode' : 'done' },
    file: status === 'succeeded' ? `${id}.png` : null,
    error: null,
    created_at: Date.now(),
    started_at: Date.now(),
    finished_at: status === 'succeeded' ? Date.now() : null,
  });
  let state: 'none' | 'running' | 'done' = 'none';
  const now = () => (state === 'done' ? 'succeeded' : 'running');
  let progressAsked = 0;
  let statusAnswers = 0;
  await page.route('**/api/studio/status', async (route) => {
    await route.fulfill({ json: { ...real, active: state === 'running' ? generation('running') : null } });
    statusAnswers += 1;
  });
  await page.route('**/api/studio/generate', async (route) => {
    state = 'running';
    await route.fulfill({ json: { generation: generation('running') } });
  });
  await page.route(`**/api/studio/generations/${id}`, async (route) => {
    progressAsked += 1;
    await route.fulfill({ json: { generation: generation(now()) } });
  });
  await page.route('**/api/studio/generations?*', async (route) => {
    await route.fulfill({ json: { generations: state === 'none' ? [] : [generation(now())] } });
  });
  await page.route(`**/api/studio/generations/${id}/file`, async (route) => {
    await route.fulfill({ contentType: 'image/png', body: DOT });
  });

  await page.clock.install();
  await openApp(page, backend);
  // From here the page's timers move only when the test says so.
  await page.clock.pauseAt(new Date(Date.now() + 60_000));

  // The Studio is opened (its 4 s status check starts now), and half a second later a picture
  // is asked for (the 0.8 s progress questions start then, out of step with the status check,
  // as they are whenever a person presses the button).
  await page.getByTestId('nav-studio').click();
  await expect(page.getByTestId('studio-model-z-image-turbo')).toBeVisible();
  await page.clock.runFor(500);
  await page.getByTestId('studio-model-z-image-turbo').click();
  await page.getByTestId('studio-prompt').fill('A stand-in picture');
  await page.getByTestId('studio-make').click();
  await expect(page.getByTestId('studio-progress')).toContainText('Finishing the picture');

  // Progress is asked for 1.3, 2.1, 2.9 and 3.7 s after the screen opened: still working.
  await page.clock.runFor(3400);
  await expect.poll(() => progressAsked).toBeGreaterThanOrEqual(4);
  await expect(page.getByTestId('studio-progress')).toBeVisible();

  // The picture is finished at 3.9 s. The status check at 4.0 s is the first to find out; the
  // next progress question would have been at 4.5 s, and the clock is stopped before it.
  const askedBeforeTheEnd = progressAsked;
  const answersBeforeTheEnd = statusAnswers;
  state = 'done';
  await page.clock.runFor(200);
  await expect.poll(() => statusAnswers).toBeGreaterThan(answersBeforeTheEnd);

  await expect(page.getByTestId('studio-result-image')).toBeVisible({ timeout: 10_000 });
  await expect(page.getByTestId('studio-stage')).toHaveAttribute('data-status', 'succeeded');
  await expect(page.getByTestId('nav-studio-running')).toHaveCount(0);
  expect(progressAsked, 'the page asked once more how the generation ended').toBeGreaterThan(askedBeforeTheEnd);
});

test('ComfyUI is started and stopped from the Studio screen', async ({ page, backend }) => {
  test.setTimeout(300_000);
  // "Open" puts a browser window on the owner's real desktop: never from a test.
  let openAsked = 0;
  await page.route('**/api/comfyui/open', async (route) => {
    openAsked += 1;
    await route.abort();
  });
  const before = await backend.api<{ installed: boolean; running: boolean; external: boolean; busy: boolean | null }>('/comfyui');
  expect(before.installed, 'ComfyUI is unpacked in tools/ComfyUI').toBe(true);
  expect(before.external, 'no ComfyUI started by hand is in the way').toBe(false);
  // One left running by an earlier run is stopped, unless it is working (then this test fails
  // with ComfyUI's own reason instead of destroying somebody's work).
  if (before.running) await backend.api('/comfyui/stop', { body: {} });

  await page.setViewportSize({ width: 1440, height: 900 });
  await openApp(page, backend);
  await page.getByTestId('nav-studio').click();
  const card = page.getByTestId('comfy-card');
  await expect(card).toHaveAttribute('data-installed', 'true');
  await expect(card).toHaveAttribute('data-running', 'false');
  await expect(card).toContainText('this computer only');
  // On the PC itself there is no "use it at the PC" note.
  await expect(page.getByTestId('comfy-remote-note')).toHaveCount(0);

  await page.getByTestId('comfy-start').click();
  await expect(page.getByTestId('comfy-running')).toBeVisible({ timeout: 240_000 });
  await expect(card).toHaveAttribute('data-running', 'true');
  // It really answers, on this computer.
  const stats = (await (await fetch('http://127.0.0.1:8188/system_stats')).json()) as { system: { comfyui_version: string } };
  expect(stats.system.comfyui_version).toMatch(/^\d+\.\d+/);
  await expect(card).toContainText(`ComfyUI ${stats.system.comfyui_version}`);
  await card.scrollIntoViewIfNeeded();
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(OUT, 'studio-comfyui.png') });
  await expect(page.getByTestId('comfy-open')).toBeEnabled();

  await page.getByTestId('comfy-stop').click();
  await expect(card).toHaveAttribute('data-running', 'false', { timeout: 30_000 });
  await expect(page.getByTestId('comfy-start')).toBeEnabled();
  await expect.poll(async () => fetch('http://127.0.0.1:8188/system_stats').then(() => 'answers', () => 'gone')).toBe('gone');
  expect(openAsked, 'the test never asked for a browser window').toBe(0);
});

test('the Studio on a phone-sized screen', async ({ page, backend }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openApp(page, backend);
  await page.getByTestId('nav-studio').click();
  await expect(page.getByTestId('studio-form')).toBeVisible();
  await expect(page.getByTestId('studio-model-row').first()).toBeAttached();
  // Nothing is wider than the screen.
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(overflow).toBeLessThanOrEqual(1);
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: path.join(OUT, 'phone-studio.png') });
});
