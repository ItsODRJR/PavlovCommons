param([switch]$RunAutomated, [switch]$RequireStableGates)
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
        & cargo test --locked --manifest-path relay-core/Cargo.toml
        if ($LASTEXITCODE -ne 0) { throw 'Encrypted relay tests failed' }
        & node scripts/relay-demo.mjs --check --private
        if ($LASTEXITCODE -ne 0) { throw 'Private relay lifecycle checks failed' }
        Write-Output 'Automated checks passed. Real client, Steam, outside-player and map-change tests remain separate.'
    }
    & python scripts/check-release-readiness.py --report-only
    if ($LASTEXITCODE -ne 0) { throw 'Release evidence is invalid' }
    if ($RequireStableGates) {
        & python scripts/check-release-readiness.py
        if ($LASTEXITCODE -ne 0) { throw 'Stable release playtest gates are still open' }
    }
    Write-Output 'Follow docs/release-checklist.md for the real two-machine release gates and docs/compatibility.md for the current evidence.'
} finally { Pop-Location }
