# Packages the Python session analyzer as a standalone executable that Tauri includes with the desktop application
# Python and PyInstaller are required at build time, but end users do not need Python installed

$ErrorActionPreference = 'Stop'

$analysisDirectory = Split-Path -Parent $MyInvocation.MyCommand.Path
$targetDirectory = Join-Path (Split-Path -Parent $analysisDirectory) 'target\analyzer-build'

python -m PyInstaller `
    --noconfirm `
    --clean `
    --onefile `
    --name session_analyzer `
    --distpath $analysisDirectory `
    --workpath (Join-Path $targetDirectory 'work') `
    --specpath (Join-Path $targetDirectory 'spec') `
    (Join-Path $analysisDirectory 'session_analyzer.py')

if ($LASTEXITCODE -ne 0) {
    throw 'Failed to package the Python session analyzer.'
}
