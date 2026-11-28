# Run cargo with build output outside OneDrive (syncing target/ is slow and locks files).
#   .\cargo.ps1 build
#   .\cargo.ps1 test
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'xclient-rs\target' }
Push-Location $PSScriptRoot
try { & cargo @args; exit $LASTEXITCODE } finally { Pop-Location }
