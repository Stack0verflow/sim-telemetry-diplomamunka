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
  // llama.cpp's nested Vulkan shader project is unreliable with parallel MSBuild.
  environment.CARGO_BUILD_JOBS = '1';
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
