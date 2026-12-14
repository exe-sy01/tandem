# Builds Tandem in its own target folder, next to the source, away from other projects' builds.
#   .\build.ps1            release build
#   .\build.ps1 test       run the tests
#   .\build.ps1 install    release build, then replace Tandem.exe (a running Tandem keeps going)
param([string]$What = 'release')
$ErrorActionPreference = 'Stop'
$env:CARGO_TARGET_DIR = Join-Path $PSScriptRoot 'target'
Set-Location $PSScriptRoot
switch ($What) {
    'test' { cargo test; exit $LASTEXITCODE }
    'harness' { cargo build --release --features harness; exit $LASTEXITCODE }
    default {
        cargo build --release
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        if ($What -eq 'install') {
            $new = Join-Path $env:CARGO_TARGET_DIR 'release\tandem.exe'
            # A running program can be renamed but not replaced.
            if (Test-Path Tandem.old.exe) { Remove-Item Tandem.old.exe -Force -ErrorAction SilentlyContinue }
            if (Test-Path Tandem.old.exe) { Rename-Item Tandem.old.exe "Tandem.old.$(Get-Date -Format yyyyMMddHHmmss).exe" }
            if (Test-Path Tandem.exe) { Rename-Item Tandem.exe Tandem.old.exe }
            Copy-Item $new Tandem.exe
            'Installed Tandem.exe'
        }
    }
}
