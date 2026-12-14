// Draws Saraswati's icon as a 1024x1024 PNG with no dependencies: a white lotus over two
// saffron ripples on deep river blue. Symbolic only; it does not depict the goddess.
// Usage: node make-icon.mjs app-icon.png   then: npx tauri icon app-icon.png
import { writeFileSync } from "node:fs";
import { deflateSync, crc32 } from "node:zlib";

const SIZE = 1024;
const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * Math.min(1, Math.max(0, t)));

const inRounded = (x, y, r) => {
  const dx = Math.max(r - x, 0, x - (SIZE - r));
  const dy = Math.max(r - y, 0, y - (SIZE - r));
  return dx * dx + dy * dy <= r * r;
};

// A petal: a pointed leaf shape growing from (bx, by) at `angle` (0 = straight up), `length` long.
// Returns how far along the petal the point is (0 base, 1 tip), or -1 when outside.
const petal = (x, y, bx, by, angle, length, width) => {
  const dx = x - bx, dy = by - y;
  const along = dx * Math.sin(angle) + dy * Math.cos(angle);
  const across = dx * Math.cos(angle) - dy * Math.sin(angle);
  const t = along / length;
  if (t <= 0 || t >= 1) return -1;
  const half = width * Math.pow(Math.sin(Math.PI * Math.pow(t, 0.82)), 0.9);
  return Math.abs(across) <= half ? t : -1;
};

const BASE_X = 512, BASE_Y = 668;
const PETALS = [
  // outer pair, then inner pair, then the centre: later entries are drawn on top.
  { angle: -1.08, length: 330, width: 84, from: [226, 201, 214], to: [247, 229, 236] },
  { angle: 1.08, length: 330, width: 84, from: [226, 201, 214], to: [247, 229, 236] },
  { angle: -0.56, length: 400, width: 98, from: [238, 226, 226], to: [252, 246, 240] },
  { angle: 0.56, length: 400, width: 98, from: [238, 226, 226], to: [252, 246, 240] },
  { angle: 0, length: 452, width: 108, from: [246, 238, 226], to: [255, 255, 252] },
];
const GOLD = [240, 174, 58];

// A shallow arc (a ripple under the flower): the lower edge of a wide ellipse.
const ripple = (x, y, cy, halfWidth, depth, thickness) => {
  const u = (x - 512) / halfWidth;
  if (Math.abs(u) >= 1) return false;
  const curve = cy + depth * (1 - u * u);
  return Math.abs(y - curve) <= thickness * (1 - 0.55 * u * u);
};

const sample = (x, y) => {
  if (!inRounded(x, y, 224)) return [0, 0, 0, 0];
  let colour = mix([30, 38, 96], [11, 14, 44], y / SIZE);
  // A faint glow behind the flower.
  const glow = Math.hypot(x - 512, y - 470) / 420;
  colour = mix(mix(colour, [70, 86, 168], 0.55), colour, glow);
  if (ripple(x, y, 716, 300, 44, 11) || ripple(x, y, 782, 214, 34, 9)) colour = GOLD;
  for (const p of PETALS) {
    const t = petal(x, y, BASE_X, BASE_Y, p.angle, p.length, p.width);
    if (t >= 0) {
      // A thin darker edge separates overlapping petals.
      const edge = petal(x, y, BASE_X, BASE_Y, p.angle, p.length, p.width - 7) < 0;
      colour = edge ? mix(p.from, [150, 132, 160], 0.45) : mix(p.from, p.to, t);
    }
  }
  // The golden seed at the heart of the lotus.
  if (Math.hypot(x - 512, (y - 652) * 1.5) <= 34) colour = GOLD;
  return [...colour, 255];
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
