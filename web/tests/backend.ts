// Starts and stops a private copy of the backend for the tests: its own port, its own data
// folder, its own sandbox for tool calls. The owner's real conversations are never touched.

import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
export const REPO = path.resolve(here, '..', '..');

// --- the three things that change when the backend is renamed ------------------------------------
/**
 * The test copy of the server binary. Never target/release itself: Windows locks a running
 * program, which would block the next build. `scripts/accept.sh` copies the fresh build to
 * target/ui-test/current and points SARASWATI_UI_BINARY at it.
 */
const BINARY = process.env.SARASWATI_UI_BINARY || path.join(REPO, 'target', 'ui-test', 'v6', 'saraswati.exe');
/** Prefix of the environment variables: <PREFIX>_DATA_DIR, <PREFIX>_PROJECT_DIR, <PREFIX>_WEB_DIR. */
const ENV_PREFIX = 'SARASWATI';
/** The line `serve` prints once it is listening. */
const SERVING_LINE = /Saraswati is serving at (http:\/\/127\.0\.0\.1:(\d+)\/#token=([0-9a-fA-F]+))/;
// --------------------------------------------------------------------------------------------------

export const FAST_MODEL = 'qwen3.5:4b-q4_K_M';
export const SECOND_MODEL = 'qwen3.5:9b-q4_K_M';

export interface Backend {
  /** The address to open, with the token in the fragment. */
  url: string;
  origin: string;
  token: string;
  /** Folder tools may read. */
  sandbox: string;
  /** Folder tools may write (the workspace). */
  outDir: string;
  api<T>(route: string, init?: { method?: string; body?: unknown }): Promise<T>;
  /** Runs the command-line program against this backend's data folder (for example `tool call`). */
  cli(args: string[]): void;
  stop(): Promise<void>;
}

function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.unref();
    server.on('error', reject);
    server.listen(0, '127.0.0.1', () => {
      const address = server.address();
      const port = typeof address === 'object' && address ? address.port : 0;
      server.close(() => resolve(port));
    });
  });
}

function run(env: NodeJS.ProcessEnv, args: string[]): void {
  const result = spawnSync(BINARY, args, { env, encoding: 'utf8', windowsHide: true });
  if (result.status !== 0) {
    throw new Error(`\`${path.basename(BINARY)} ${args.join(' ')}\` failed (${result.status}): ${result.stderr || result.stdout}`);
  }
}

export interface BackendOptions {
  /** Start with `--lan`: also listen on this PC's home-network address (tests still use 127.0.0.1). */
  lan?: boolean;
}

export async function startBackend(options: BackendOptions = {}): Promise<Backend> {
  if (!fs.existsSync(BINARY)) throw new Error(`The test backend is missing: ${BINARY}`);
  const webDir = path.join(REPO, 'web', 'dist');
  if (!fs.existsSync(path.join(webDir, 'index.html'))) {
    throw new Error('web/dist is missing. Run `npm run build` first (the test scripts do this for you).');
  }

  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'saraswati-ui-'));
  const dataDir = path.join(root, 'data');
  const sandbox = path.join(root, 'sandbox');
  const outDir = path.join(sandbox, 'out');
  fs.mkdirSync(dataDir, { recursive: true });
  fs.mkdirSync(outDir, { recursive: true });
  fs.writeFileSync(path.join(sandbox, 'notes.txt'), 'The lotus opens at dawn.\n');

  const env: NodeJS.ProcessEnv = {
    ...process.env,
    [`${ENV_PREFIX}_DATA_DIR`]: dataDir,
    [`${ENV_PREFIX}_PROJECT_DIR`]: REPO,
    [`${ENV_PREFIX}_WEB_DIR`]: webDir,
  };

  run(env, ['models', 'default', FAST_MODEL]);
  run(env, ['models', 'set', FAST_MODEL, '--ctx', '16384']);
  run(env, ['config', 'folders', '--read', sandbox, '--write', outDir]);

  const port = await freePort();
  const serve = ['serve', ...(options.lan ? ['--lan'] : []), '--port', String(port)];
  const child: ChildProcess = spawn(BINARY, serve, {
    env,
    stdio: ['ignore', 'pipe', 'pipe'],
    windowsHide: true,
  });

  let output = '';
  const found = await new Promise<RegExpExecArray>((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`The backend did not start within 30 s. Output so far:\n${output}`)), 30_000);
    const onData = (chunk: Buffer) => {
      output += chunk.toString('utf8');
      const match = SERVING_LINE.exec(output);
      if (match) {
        clearTimeout(timer);
        resolve(match);
      }
    };
    child.stdout?.on('data', onData);
    child.stderr?.on('data', onData);
    child.once('exit', (code) => {
      clearTimeout(timer);
      reject(new Error(`The backend exited early (code ${code}). Output:\n${output}`));
    });
  });

  const url = found[1]!;
  const token = found[3]!;
  const origin = `http://127.0.0.1:${found[2]}`;

  // The line is printed a moment before the port answers: wait until it does.
  for (let attempt = 0; ; attempt++) {
    try {
      if ((await fetch(`${origin}/api/health`)).ok) break;
    } catch {
      // not listening yet
    }
    if (attempt >= 100) throw new Error(`The backend printed its address but does not answer at ${origin}.`);
    await new Promise((resolve) => setTimeout(resolve, 100));
  }

  const api = async <T>(route: string, init: { method?: string; body?: unknown } = {}): Promise<T> => {
    const response = await fetch(`${origin}/api${route}`, {
      method: init.method ?? (init.body === undefined ? 'GET' : 'POST'),
      headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' },
      body: init.body === undefined ? undefined : JSON.stringify(init.body),
    });
    if (!response.ok) throw new Error(`${route} answered ${response.status}: ${await response.text()}`);
    return (await response.json()) as T;
  };

  const stop = async () => {
    // Only the process started above is stopped.
    if (child.exitCode === null) {
      const exited = new Promise<void>((resolve) => child.once('exit', () => resolve()));
      child.kill();
      await Promise.race([exited, new Promise((resolve) => setTimeout(resolve, 5000))]);
    }
    try {
      fs.rmSync(root, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
    } catch {
      // A file still held open on Windows: the temp folder is cleaned up by the system later.
    }
  };

  return { url, origin, token, sandbox, outDir, api, cli: (args) => run(env, args), stop };
}
