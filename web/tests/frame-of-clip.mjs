// Saves one frame of a clip as a PNG, using the same headless browser the UI tests use, so a
// clip made by the Studio can be looked at without a desktop video player:
//   node tests/frame-of-clip.mjs <clip.webm> <out.png> [seconds]
// It also prints what the browser reports about the clip (size, length), which is the check
// that the file plays in a <video> element at all.

import { chromium } from '@playwright/test';
import fs from 'node:fs';

const [clip, out, at = '1'] = process.argv.slice(2);
if (!clip || !out) {
  console.error('usage: node tests/frame-of-clip.mjs <clip.webm> <out.png> [seconds]');
  process.exit(2);
}
const data = fs.readFileSync(clip).toString('base64');
const browser = await chromium.launch();
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
  await page.setContent('<body style="margin:0;background:#000"><video id="v" muted playsinline style="display:block;max-width:100vw;max-height:100vh"></video></body>');
  const info = await page.evaluate(
    async ({ data, at }) => {
      const video = document.getElementById('v');
      const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
      video.src = URL.createObjectURL(new Blob([bytes], { type: 'video/webm' }));
      await new Promise((resolve, reject) => {
        video.onloadedmetadata = resolve;
        video.onerror = () => reject(new Error(`the browser cannot play this file (code ${video.error?.code})`));
      });
      video.currentTime = Math.min(Number(at), Math.max(0, video.duration - 0.05));
      await new Promise((resolve) => (video.onseeked = resolve));
      return { width: video.videoWidth, height: video.videoHeight, seconds: Number(video.duration.toFixed(2)) };
    },
    { data, at },
  );
  await page.locator('#v').screenshot({ path: out });
  console.log(JSON.stringify(info));
} finally {
  await browser.close();
}
