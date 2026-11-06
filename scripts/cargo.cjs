const { spawn } = require('node:child_process');
const path = require('node:path');

const environment = { ...process.env };
const cargoArguments = process.argv.slice(2);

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

if (
  process.platform === 'win32' &&
  cargoArguments[0] === 'llvm-cov' &&
  !environment.CMAKE_GENERATOR
) {
  // CMake's Visual Studio generator can run the nested shader build and install
  // steps out of order under coverage. Ninja preserves their dependency order.
  environment.CMAKE_GENERATOR = 'Ninja';
  console.log('Using Ninja for the Rust coverage build');
}

const child = spawn('cargo', cargoArguments, {
  env: environment,
  stdio: 'inherit',
});

child.on('error', (error) => {
  console.error(`Failed to start Cargo: ${error.message}`);
  process.exitCode = 1;
});

child.on('exit', (code) => {
  process.exitCode = code ?? 1;
});
