param([switch]$RunAutomated)
$ErrorActionPreference = 'Stop'
$taskProject = Split-Path -Parent $PSScriptRoot
Push-Location $taskProject
try {
    if ($RunAutomated) {
        & (Join-Path $taskProject 'installer\windows\build.ps1')
        $taskExe = Join-Path $taskProject 'dist\player\PavlovCommonsSetup.exe'
        $taskTest = Start-Process -FilePath $taskExe -ArgumentList '--self-test' -WindowStyle Hidden -PassThru -Wait
        if ($taskTest.ExitCode -ne 0) { throw 'Installer safety fixtures failed' }
        & npm.cmd test
        if ($LASTEXITCODE -ne 0) { throw 'Directory tests failed' }
        & py -m unittest discover -s test -p 'test_*.py'
        if ($LASTEXITCODE -ne 0) { throw 'Agent/Workshop tests failed' }
        Write-Output 'Automated tools checks passed. These do not verify game acquisition, launch or multiplayer.'
    }
    Write-Output @'
REAL RELEASE CHECKLIST - STOP AT THE FIRST BLOCKED STEP
1. On a clean Windows x64 PC, an owner signs in inside official Steam/Steam Guard.
2. Complete an authenticated acquisition of app 555160 / depot 555161 / manifest 2934106283677526882 / target build 8076838.
   LOCAL RESULT: official Steam completed this manifest on 2026-11-28; see docs/evidence/client-acquisition-2026-11-28.json. Clean-PC wizard acquisition remains untested.
3. Verify a supported Steam launch of legacy in a separate location AND current Pavlov still launches. FIRST REMAINING LOCAL BLOCKER: this path is unverified; Launch remains disabled.
4. Install verified UE4 prerequisites/EAC through official signed Steam/game interfaces, recording each result and any consent prompts. Start the headset/runtime and reach the original lobby.
5. On a second Linux machine validate server 622970 / 622971 / build 8076883 / manifest 6227886927471103421, configure and enroll using hostctl, then preview/publish the listing.
6. Test native browser/direct/lobby interfaces individually. Record exact supported join steps; do not infer joining from a heartbeat. Test local and separate-network clients independently.
7. Check original Workshop item availability/dependencies. Use Steam/game-supported acquisition with one cold player, enter the same match, and record actual load evidence.
8. Change to a second original Workshop item and verify both players continue/reconnect. Test a gameplay mod/custom mode separately when one is available.
9. Test friends hosting separately only after its mode passes startup + join + shutdown across two networks. A private listing is not invite-only game access.
10. Repeat wizard cancellation, repair and removal with a real current Pavlov install; verify its files/settings and normal Steam launch still work.
Record observed build IDs, exact errors and evidence in docs/release-checklist.md. Simulation never passes steps 2-10's game assertions.
'@
} finally { Pop-Location }
