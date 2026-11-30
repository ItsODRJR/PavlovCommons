param([switch]$RunAutomated)
$ErrorActionPreference = 'Stop'
$taskProject = Split-Path -Parent $PSScriptRoot
Push-Location $taskProject
try {
    if ($RunAutomated) {
        & cargo test --locked --manifest-path launcher/Cargo.toml
        if ($LASTEXITCODE -ne 0) { throw 'Launcher tests failed' }
        & cargo build --locked --release --manifest-path launcher/Cargo.toml
        if ($LASTEXITCODE -ne 0) { throw 'Launcher build failed' }
        & npm.cmd test
        if ($LASTEXITCODE -ne 0) { throw 'Directory tests failed' }
        & python -m unittest discover -s test -p 'test_*.py'
        if ($LASTEXITCODE -ne 0) { throw 'Host and agent tests failed' }
        & python scripts/audit-source.py
        if ($LASTEXITCODE -ne 0) { throw 'Source audit failed' }
        Write-Output 'Automated checks passed. Real client, Steam, outside-player and map-change tests remain separate.'
    }
    Write-Output 'Follow docs/release-checklist.md for the real two-machine release gates and docs/compatibility.md for the current evidence.'
} finally { Pop-Location }
