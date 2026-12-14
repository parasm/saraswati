// `npm run test:lab-real`: the opt-in run of real Lab jobs (see tests/lab-real.spec.ts).
import { spawnSync } from 'node:child_process';

const result = spawnSync('npx', ['playwright', 'test', '--project=lab-real', ...process.argv.slice(2)], {
  stdio: 'inherit',
  shell: true,
  env: { ...process.env, LAB_REAL: '1' },
});
process.exit(result.status ?? 1);
