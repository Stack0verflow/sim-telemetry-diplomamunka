# Sim Telemetry App

## Description

Sim Telemetry is a local desktop application for recording and reviewing sim-racing telemetry. It tracks live sessions, stores lap and sector data and provides session history, lap comparisons, setup management and track-corner mapping tools. Its deterministic and local machine-learning analyzers calculate driving metrics and generate evidence-based feedback about braking, throttle, steering, consistency, racing line and potential time loss. The dashboard and AI Coach summarize recent performance to help drivers identify recurring weaknesses and measure improvement over time.

## Stack tree

```text
Sim Telemetry
|-- Desktop shell: Tauri 2
|-- Frontend: Angular, TypeScript, RxJS, Angular Material and SCSS
|   `-- Visualization: ApexCharts and Paper.js
|-- Backend: Rust, Tokio and Serde
|   |-- Storage: SQLite through rusqlite
|   |-- Telemetry: ACC shared memory and JSONL/Gzip files
|   `-- Local inference: llama.cpp through pinned llama-cpp-rs bindings
|-- Session analyzer: Python, NumPy, SciPy, scikit-learn and joblib
|   `-- Packaging: PyInstaller standalone executable
`-- Testing: Jasmine/Karma, Python unittest and Cargo test
```

## Thesis evaluation

The thesis evaluation uses a frozen 100-case test set and synthetic fixtures to compare the supported local models through the same prompts, parsers and runtime used by the application. The feature-gated evaluation CLI creates an immutable timestamp-and-commit directory for each run, including reproducibility metadata and raw results that can later be scored and reviewed without changing user data.

See the [thesis evaluation guide](evaluation/evaluation.md) for more info.

## Development tips

### Adding a telemetry source

Telemetry ingestion is organized under `src-tauri/src/telemetry`. The recorder, storage layer and Tauri commands consume only the normalized `SourceFrame` contract, game SDK types belong in that game's source adapter.

To add a game, implement `TelemetrySource`, declare its process names and connector in a `TelemetrySourceDescriptor` and add that descriptor to the source registry. Add the game dependency behind an optional Cargo feature and map its identifiers, lap timing, units, statuses and optional capabilities in the adapter. The generic runtime must not contain game-specific branches. Add adapter mapping fixtures plus recorder compatibility tests before enabling the source by default.

### Starting the app locally

Start the application locally:
```bash
pnpm tauri dev
```

### Building the app

Install Python and PyInstaller, then run `pnpm tauri:bundle` to package the local telemetry analyzer and build the application. The built files are located in the ***src-tauri\target\release\bundle*** folder. For example on Windows, there will be an ***msi*** folder with a ***.msi*** file and an ***nsis*** folder with a  ***.exe*** file inside this bundle folder.

During development, the app uses `src-tauri/analysis/session_analyzer.py` through the system Python installation. Packaged builds use the generated standalone analyzer executable, so end users do not need Python installed.

The in-process local AI runtime compiles llama.cpp from source and requires CMake, Clang/libclang and a native C++ compiler:

- Windows x64: LLVM/Clang, the Vulkan SDK, Ninja and Visual Studio Build Tools with the Desktop development with C++ workload. Enable Windows long-path support, set `LIBCLANG_PATH` to the directory containing `libclang.dll` if it is not discovered automatically, and ensure `VULKAN_SDK` points to the installed SDK. The Tauri scripts use a short Cargo target directory to keep generated native paths manageable.
- Linux x64: CMake, Clang, libclang development files, a C++ compiler, Vulkan development headers and `glslc`, in addition to the normal Tauri Linux prerequisites.
- Apple Silicon macOS: Xcode Command Line Tools, CMake and LLVM. Set `LIBCLANG_PATH="$(brew --prefix llvm)/lib"` when using Homebrew LLVM.

The runtime packages CPU and Vulkan backend modules separately on Windows and Linux, and uses Metal on Apple Silicon. Hardware acceleration is enabled by default, can be disabled in Settings, and automatically falls back to the existing CPU configuration when a compatible GPU or driver is unavailable. CUDA/ROCm-specific builds and OpenMP remain disabled. The optional GGUF model is downloaded from Settings and is not embedded in the application installer.

The `.gitlab-ci.yml` uses GitLab.com hosted runners to compile the native Rust and llama.cpp code and run the Rust library tests on Linux x64 and Windows x64 whenever `src-tauri` changes. The Windows runner is selected with GitLab's `saas-windows-medium-amd64` tag. Apple Silicon compilation is not part of this pipeline because GitLab.com's hosted macOS runners require separate runner access.

### Running tests

Install the JavaScript dependencies with `pnpm install` before running the frontend tests. The Python analyzer tests use the analyzer virtual environment described below, while the Rust tests require the Rust toolchain used by Tauri.

#### Angular/Jasmine tests

Angular component and service specifications (`*.spec.ts`) run with Jasmine through Karma and require an installed Chrome or Chromium browser.

Run all frontend tests in watch mode:

```bash
pnpm ng test
```

Run the tests once in headless Chrome, which is more suitable for CI or a full local check:

```bash
pnpm ng test --watch=false --browsers=ChromeHeadless
```

Run one specification file:

```bash
pnpm ng test --include='src/app/shared/elements/stat-card/stat-card.spec.ts'
```

Generate frontend coverage in the `coverage` directory:

```bash
pnpm ng test --watch=false --browsers=ChromeHeadless --code-coverage
```

#### Python analyzer tests

Create the analyzer virtual environment and install its pinned dependencies once:

```bash
python -m venv src-tauri/target/analyzer-venv
./src-tauri/target/analyzer-venv/Scripts/python.exe -m pip install -r src-tauri/analysis/requirements-analysis.txt
```

This Python virtual environment is independent of Cargo's target directory. The command creates `src-tauri/target` when it does not exist, and the directory remains ignored by Git.

Run all analyzer tests from the project root:

```bash
./src-tauri/target/analyzer-venv/Scripts/python.exe -m unittest discover -s src-tauri/analysis -p 'test_analyzer.py' -v
```

To run all analyzer tests with line and branch coverage, install the test-only `coverage` package once and execute the suite through it:

```bash
./src-tauri/target/analyzer-venv/Scripts/python.exe -m pip install coverage
./src-tauri/target/analyzer-venv/Scripts/python.exe -m coverage erase
./src-tauri/target/analyzer-venv/Scripts/python.exe -m coverage run --branch --source=src-tauri/analysis -m unittest discover -s src-tauri/analysis -p 'test_analyzer.py'
./src-tauri/target/analyzer-venv/Scripts/python.exe -m coverage report -m
./src-tauri/target/analyzer-venv/Scripts/python.exe -m coverage html
```

The terminal command prints the coverage summary and missing line numbers. The HTML report is generated at `htmlcov/index.html`.

Run one analyzer test:

```bash
./src-tauri/target/analyzer-venv/Scripts/python.exe -m unittest src-tauri.analysis.test_analyzer.AnalyzerTests.test_training_promotes_a_chronologically_valid_artifact
```

The real model-training integration test is skipped automatically when scikit-learn is unavailable. The other test cases still run.

#### Rust tests

Run all Rust unit and documentation tests from the project root:

```bash
pnpm cargo test --manifest-path src-tauri/Cargo.toml
```

On Windows, the `pnpm cargo` wrapper uses the same short Cargo target directory and reliable native-build settings as the Tauri scripts. Other platforms retain Cargo's normal target behavior.

To run all Rust unit tests with coverage, install `cargo-llvm-cov` once and generate an HTML report:

```bash
cargo +stable install cargo-llvm-cov --locked
pnpm cargo llvm-cov --manifest-path src-tauri/Cargo.toml --all-features --html
```

On Windows, the coverage command uses Ninja for llama.cpp's nested Vulkan shader build. If the coverage directory was previously generated by CMake's Visual Studio generator, clear that coverage-only cache once before rerunning:

```bash
pnpm cargo llvm-cov clean --manifest-path src-tauri/Cargo.toml --workspace
```

`cargo-llvm-cov` prints the generated coverage report path. On Windows it is under the short Cargo target directory; on other platforms it is under `src-tauri/target`.

Run one test by name:

```bash
pnpm cargo test --manifest-path src-tauri/Cargo.toml analysis::tests::training_headers_filter_order_and_limit_sessions
```

An ignored smoke test can verify that one real GGUF artifact loads, generates a health-check response and produces valid structured analysis output. Set `SIM_TELEMETRY_MODEL_PATH` to the artifact and run:

```bash
pnpm cargo test --manifest-path src-tauri/Cargo.toml local_ai::tests::real_model_health_check -- --ignored
```

The release smoke test covers every pinned catalogue artifact. Each path must point to the original, correctly named Q4_K_M file:

- `SIM_TELEMETRY_MODEL_2B_PATH`: `Qwen3.5-2B-Q4_K_M.gguf`
- `SIM_TELEMETRY_MODEL_4B_PATH`: `Qwen3.5-4B-Q4_K_M.gguf`
- `SIM_TELEMETRY_MODEL_9B_PATH`: `Qwen3.5-9B-Q4_K_M.gguf`

With all three variables set, disable networking and run:

```bash
pnpm cargo test --manifest-path src-tauri/Cargo.toml local_ai::tests::real_catalogue_models_health_check -- --ignored --nocapture
```

The test creates a fresh backend for each model, so models are released between checks and no download is attempted.

To perform a complete local test pass, run the one-shot Angular command, the Python analyzer command and the Cargo command separately. There is currently no combined test script.

## Recommended IDE Setup

[VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer) + [Angular Language Service](https://marketplace.visualstudio.com/items?itemName=Angular.ng-template).
