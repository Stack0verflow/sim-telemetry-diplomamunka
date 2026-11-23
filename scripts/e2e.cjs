const { spawnSync } = require('node:child_process');

const isWindows = process.platform === 'win32';
const pnpm = isWindows ? 'pnpm.cmd' : 'pnpm';
const scripts = ['e2e:build', 'e2e:test'];

for (const script of scripts) {
  const command = isWindows ? (process.env.ComSpec || 'cmd.exe') : pnpm;
  const args = isWindows ? ['/d', '/s', '/c', `${pnpm} ${script}`] : [script];
  const result = spawnSync(command, args, {
    cwd: process.cwd(),
    env: process.env,
    stdio: 'inherit',
  });

  if (result.error) {
    console.error(`Failed to run ${script}: ${result.error.message}`);
    process.exit(1);
  }

  if (result.status !== 0) {
    process.exit(result.status ?? 1);
  }
}
