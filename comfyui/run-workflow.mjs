// Runs a ComfyUI workflow from a terminal and saves the first picture it makes:
//
//   node comfyui/run-workflow.mjs comfyui/workflows/z-image-turbo.api.json out.png [--seed 7] [--port 8188]
//
// The workflow must be in ComfyUI's API format (in ComfyUI: Workflow, Export (API)). ComfyUI
// has to be running (`saraswati comfyui start`). Prints one line: how long it took and what
// the file is. Used by `scripts/accept.sh comfyui`.

import fs from 'node:fs';

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const at = args.indexOf(`--${name}`);
  return at >= 0 ? args.splice(at, 2)[1] : fallback;
};
const seed = option('seed', null);
const port = option('port', '8188');
const [file, out] = args;
if (!file || !out) {
  console.error('usage: node comfyui/run-workflow.mjs <workflow.api.json> <out.png> [--seed N] [--port 8188]');
  process.exit(2);
}

const base = `http://127.0.0.1:${port}`;
const prompt = JSON.parse(fs.readFileSync(file, 'utf8'));
if (seed !== null) {
  // ComfyUI answers a repeated request from its cache; a new seed makes it really work.
  for (const node of Object.values(prompt)) {
    if (node.inputs && 'seed' in node.inputs) node.inputs.seed = Number(seed);
  }
}

const started = Date.now();
const sent = await fetch(`${base}/prompt`, {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ prompt, client_id: 'saraswati-run-workflow' }),
});
const accepted = await sent.json();
if (!accepted.prompt_id) {
  console.log(`refused: ${JSON.stringify(accepted).slice(0, 900)}`);
  process.exit(1);
}

for (;;) {
  await new Promise((resolve) => setTimeout(resolve, 1000));
  const history = await (await fetch(`${base}/history/${accepted.prompt_id}`)).json();
  const entry = history[accepted.prompt_id];
  if (!entry) {
    if (Date.now() - started > 15 * 60_000) {
      console.log('gave up after 15 minutes');
      process.exit(1);
    }
    continue;
  }
  if (entry.status?.status_str === 'error') {
    const last = (entry.status.messages ?? []).filter((m) => m[0] === 'execution_error').pop();
    console.log(`failed: ${last?.[1]?.node_type ?? '?'}: ${String(last?.[1]?.exception_message ?? JSON.stringify(entry.status)).slice(0, 600)}`);
    process.exit(1);
  }
  const images = Object.values(entry.outputs ?? {}).flatMap((o) => o.images ?? []);
  if (images.length === 0) {
    console.log(`finished without a picture: ${JSON.stringify(entry.status).slice(0, 300)}`);
    process.exit(1);
  }
  const first = images[0];
  const query = new URLSearchParams({ filename: first.filename, subfolder: first.subfolder ?? '', type: first.type ?? 'output' });
  const bytes = Buffer.from(await (await fetch(`${base}/view?${query}`)).arrayBuffer());
  fs.writeFileSync(out, bytes);
  const png = bytes.subarray(1, 4).toString() === 'PNG';
  const size = png ? `${bytes.readUInt32BE(16)}x${bytes.readUInt32BE(20)}` : 'not a PNG';
  console.log(`ok ${((Date.now() - started) / 1000).toFixed(0)} s ${png ? 'PNG' : '???'} ${size} ${bytes.length} bytes ${first.filename}`);
  break;
}
