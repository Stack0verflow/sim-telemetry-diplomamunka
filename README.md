# Sim Telemetry App

## Development tips

### Starting the app locally

Run `pnpm tauri dev` to start the application locally.

### Building the app

Install Python and PyInstaller, then run `pnpm tauri:bundle` to package the local telemetry analyzer and build the application. The built files are located in the ***src-tauri\target\release\bundle*** folder. For example on Windows, there will be an ***msi*** folder with a ***.msi*** file and an ***nsis*** folder with a  ***.exe*** file inside this bundle folder.

During development, the app uses `src-tauri/analysis/session_analyzer.py` through the system Python installation. Packaged builds use the generated standalone analyzer executable, so end users do not need Python installed.

## Recommended IDE Setup

[VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer) + [Angular Language Service](https://marketplace.visualstudio.com/items?itemName=Angular.ng-template).
