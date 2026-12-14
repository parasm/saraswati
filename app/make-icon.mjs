// Draws Hearth's icon (an ember on soot) as a 1024x1024 PNG with no dependencies.
// Usage: node make-icon.mjs app-icon.png   then: npx tauri icon app-icon.png
import { writeFileSync } from "node:fs";
import { deflateSync, crc32 } from "node:zlib";

const SIZE = 1024;
const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
const flame = (x, y, cx, top, bottom, scale) => {
  const t = (y - top) / (bottom - top);
  if (t <= 0 || t >= 1) return false;
  const half = scale * Math.pow(t, 0.9) * Math.pow(1 - t, 0.45);
  // A slight lean makes it read as a flame instead of a drop.
  const lean = Math.sin(t * Math.PI) * 26 * (1 - t);
  return Math.abs(x - cx - lean) <= half;
};
const inRounded = (x, y, r) => {
  const dx = Math.max(r - x, 0, x - (SIZE - r));
  const dy = Math.max(r - y, 0, y - (SIZE - r));
  return dx * dx + dy * dy <= r * r;
};
const sample = (x, y) => {
  if (!inRounded(x, y, 224)) return [0, 0, 0, 0];
  const soot = mix([34, 29, 24], [20, 17, 14], y / SIZE);
  if (flame(x, y, 512, 330, 830, 330)) return [...mix([255, 226, 150], [255, 190, 96], (y - 330) / 500), 255];
  if (flame(x, y, 512, 170, 850, 560)) return [...mix([255, 150, 58], [222, 78, 38], (y - 170) / 680), 255];
  return [...soot, 255];
};
const raw = Buffer.alloc(SIZE * (SIZE * 4 + 1));
for (let y = 0; y < SIZE; y++) {
  const row = y * (SIZE * 4 + 1);
  raw[row] = 0;
  for (let x = 0; x < SIZE; x++) {
    const acc = [0, 0, 0, 0];
    for (let sy = 0; sy < 3; sy++) for (let sx = 0; sx < 3; sx++) {
      const c = sample(x + (sx + 0.5) / 3, y + (sy + 0.5) / 3);
      const a = c[3] / 255;
      acc[0] += c[0] * a; acc[1] += c[1] * a; acc[2] += c[2] * a; acc[3] += c[3];
    }
    const alpha = acc[3] / 9;
    const o = row + 1 + x * 4;
    const k = alpha > 0 ? 255 / (alpha * 9) : 0;
    raw[o] = Math.round(acc[0] * k); raw[o + 1] = Math.round(acc[1] * k); raw[o + 2] = Math.round(acc[2] * k); raw[o + 3] = Math.round(alpha);
  }
}
const chunk = (type, data) => {
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const out = Buffer.alloc(body.length + 8);
  out.writeUInt32BE(data.length, 0); body.copy(out, 4); out.writeUInt32BE(crc32(body) >>> 0, body.length + 4);
  return out;
};
const ihdr = Buffer.alloc(13);
ihdr.writeUInt32BE(SIZE, 0); ihdr.writeUInt32BE(SIZE, 4); ihdr[8] = 8; ihdr[9] = 6;
writeFileSync(process.argv[2] ?? "app-icon.png", Buffer.concat([
  Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", ihdr), chunk("IDAT", deflateSync(raw, { level: 9 })), chunk("IEND", Buffer.alloc(0)),
]));
