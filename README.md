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
|   `-- Telemetry: ACC shared memory and JSONL/Gzip files
|-- Session analyzer: Python, NumPy, SciPy, scikit-learn and joblib
|   `-- Packaging: PyInstaller standalone executable
`-- Testing: Jasmine/Karma, Python unittest and Cargo test
```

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
cargo test --manifest-path src-tauri/Cargo.toml
```

To run all Rust unit tests with coverage, install `cargo-llvm-cov` once and generate an HTML report:

```bash
cargo +stable install cargo-llvm-cov --locked
cargo llvm-cov --manifest-path src-tauri/Cargo.toml --all-features --html
```

The coverage report is generated at `src-tauri/target/llvm-cov/html/index.html`.

Run one test by name:

```bash
cargo test --manifest-path src-tauri/Cargo.toml analysis::tests::training_headers_filter_order_and_limit_sessions
```

To perform a complete local test pass, run the one-shot Angular command, the Python analyzer command and the Cargo command separately. There is currently no combined test script.

## Recommended IDE Setup

[VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer) + [Angular Language Service](https://marketplace.visualstudio.com/items?itemName=Angular.ng-template).
