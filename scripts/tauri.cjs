const { spawn } = require('node:child_process');
const path = require('node:path');

const environment = { ...process.env };

if (process.platform === 'win32' && !environment.CARGO_TARGET_DIR) {
  environment.CARGO_TARGET_DIR = path.join(
    path.parse(process.cwd()).root,
    'sim-tgt',
  );

  console.log(`Using Cargo target directory: ${environment.CARGO_TARGET_DIR}`);
}

if (process.platform === 'win32' && !environment.CARGO_BUILD_JOBS) {
  // Keep the native dependency build conservative on Windows.
  environment.CARGO_BUILD_JOBS = '1';
}

if (process.platform === 'win32' && !environment.CMAKE_GENERATOR) {
  // Visual Studio/MSBuild can execute llama.cpp's nested Vulkan shader
  // configure, build, and install rules out of order. Ninja preserves them.
  environment.CMAKE_GENERATOR = 'Ninja';
  console.log('Using Ninja for Windows native builds');
}

const tauriCli = require.resolve('@tauri-apps/cli/tauri.js');
const child = spawn(process.execPath, [tauriCli, ...process.argv.slice(2)], {
  env: environment,
  stdio: 'inherit',
});

child.on('error', (error) => {
  console.error(`Failed to start the Tauri CLI: ${error.message}`);
  process.exitCode = 1;
});

child.on('exit', (code) => {
  process.exitCode = code ?? 1;
});
