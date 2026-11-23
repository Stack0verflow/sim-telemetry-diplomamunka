const { spawnSync } = require('node:child_process');
const path = require('node:path');

const isWindows = process.platform === 'win32';
const pnpm = isWindows ? 'pnpm.cmd' : 'pnpm';
const repositoryRoot = path.resolve(__dirname, '..');
const commonStages = [
  ['Angular', 'test:angular'],
  ['Rust', 'test:rust'],
];
const allStages = [
    ...commonStages,
    ['Python', 'test:python'],
    ['E2E', 'e2e'],
]
const stages = process.argv.includes('--common') ? commonStages : allStages;
const failures = [];

for (const [name, script] of stages) {
  console.log(`\n=== ${name} tests ===`);

  const command = isWindows ? process.env.ComSpec || 'cmd.exe' : pnpm;
  const args = isWindows ? ['/d', '/s', '/c', `${pnpm} ${script}`] : [script];
  const result = spawnSync(command, args, {
    cwd: repositoryRoot,
    env: process.env,
    stdio: 'inherit',
  });

  if (result.error) {
    console.error(`Failed to start ${name} tests: ${result.error.message}`);
    failures.push(name);
    continue;
  }

  if (result.status !== 0) {
    failures.push(name);
  }
}

if (failures.length > 0) {
  console.error(`\nFailed test suites: ${failures.join(', ')}`);
  process.exit(1);
}

console.log('\nAll test suites passed.');
