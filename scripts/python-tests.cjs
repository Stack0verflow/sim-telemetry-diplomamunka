const { existsSync } = require('node:fs');
const { spawnSync } = require('node:child_process');
const path = require('node:path');

const isWindows = process.platform === 'win32';
const repositoryRoot = path.resolve(__dirname, '..');
const configuredPython = process.env.SIM_TELEMETRY_ANALYZER_PYTHON;
const virtualEnvironmentPython = path.join(
  repositoryRoot,
  'src-tauri',
  'target',
  'analyzer-venv',
  isWindows ? 'Scripts' : 'bin',
  isWindows ? 'python.exe' : 'python',
);
const pythonExecutable = configuredPython || virtualEnvironmentPython;

if (!configuredPython && !existsSync(pythonExecutable)) {
  console.error(
    `Python analyzer environment not found at ${pythonExecutable}. ` +
      'Create it using the instructions in README.md or set ' +
      'SIM_TELEMETRY_ANALYZER_PYTHON to a compatible Python executable.',
  );
  process.exit(1);
}

const result = spawnSync(
  pythonExecutable,
  [
    '-m',
    'unittest',
    'discover',
    '-s',
    'src-tauri/analysis',
    '-p',
    'test_analyzer.py',
    '-v',
  ],
  {
    cwd: repositoryRoot,
    env: process.env,
    stdio: 'inherit',
  },
);

if (result.error) {
  console.error(`Failed to run Python tests: ${result.error.message}`);
  process.exit(1);
}

process.exit(result.status ?? 1);
