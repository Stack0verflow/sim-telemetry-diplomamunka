# Packages the Python session analyzer as a standalone executable that Tauri includes with the desktop application
# Python and PyInstaller are required at build time, but end users do not need Python installed

param([string]$PythonExecutable = 'python')

$ErrorActionPreference = 'Stop'

$analysisDirectory = Split-Path -Parent $MyInvocation.MyCommand.Path
$targetDirectory = Join-Path (Split-Path -Parent $analysisDirectory) 'target\analyzer-build'
$analyzerPath = Join-Path $analysisDirectory 'session_analyzer.exe'

& $PythonExecutable -c "import joblib, numpy, scipy, sklearn, PyInstaller"
if ($LASTEXITCODE -ne 0) {
    throw 'Analyzer build dependencies are missing. Install src-tauri/analysis/requirements-analysis.txt first.'
}

& $PythonExecutable -m PyInstaller `
    --noconfirm `
    --clean `
    --onefile `
    --name session_analyzer `
    --hidden-import ml_analyzer `
    --exclude-module pandas `
    --exclude-module matplotlib `
    --exclude-module IPython `
    --exclude-module notebook `
    --exclude-module pytest `
    --exclude-module tkinter `
    --distpath $analysisDirectory `
    --workpath (Join-Path $targetDirectory 'work') `
    --specpath (Join-Path $targetDirectory 'spec') `
    (Join-Path $analysisDirectory 'session_analyzer.py')

if ($LASTEXITCODE -ne 0) {
    throw 'Failed to package the Python session analyzer.'
}
