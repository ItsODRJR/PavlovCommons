# Verification evidence — 2026-11-24

## Latest tools preview — 2026-11-28

This section supersedes the earlier baseline below. The current target matrix is [installer compatibility](installer-compatibility.md). The [server Workshop evidence](evidence/workshop-server-2026-11-28.json) records original Steam acquisition and actual engine loading of items 2252266456 and 1664873782, plus server-only map change. No players were connected.

`scripts/release-check.ps1 -RunAutomated` built the unsigned Windows wizard and passed its cancellation/repair/removal/preservation/redaction self-tests. Windows Node passed 5 tests with 1 Linux-only skip; Python passed 11 with 5 Linux-only skips. Native wizard inspection confirmed the three entry points, disabled Launch, staging-disk warning and a separately labeled simulator directory result. The final rebuilt executable passed its self-test again.

Fresh Linux clone `/tmp/pavlov-clean-VYQ1nv/checkout`: 6 Node + 16 Python tests passed, including host enrollment reuse and failed-configuration rollback. The finite demo passed three-map publication, Python simulator enrollment/reporting and timeout, without npm dependencies. These checks verify tools, not game readiness.

The host CLI also validated the real server with official anonymous SteamCMD, applied/restored native configuration and exercised unprivileged start/run/restart/stop with real StartPlay. Root firewall changes and systemd installation/reboot were not attempted. A second independently operated real host is unavailable. API/fixture tests cover credential replacement/revocation; they do not pass the two-real-host gate.

First blocked release step: finish the owner-authenticated client acquisition; the observed attempt failed `Disk Full`. A supported separate-location Steam launch preserving current Pavlov is independently unverified. No headset/player test was attempted. Follow [the single runnable release checklist](release-checklist.md). The packages contain tools/configuration/docs only, without local game, Workshop, runtime or secret files.

## Real-server pilot follow-up — 2026-11-28

Version 0.1.2 verified actual legacy server → localhost RCON → Python agent → directory behavior, including a native Datacenter → Sand map change reflected in the anonymous public API and an eight-second pilot heartbeat timeout. The same persistent local pilot was run again with the same listing ID and byte-identical enrollment file; no duplicate listing was created. Evidence is in [real-directory-pilot-2026-11-28.json](evidence/real-directory-pilot-2026-11-28.json). Game assets and credentials are excluded under `.local/`.

The first attempt correctly failed after its independently timed game process had ended. A subsequent attempt returned HTTP 400 during startup. Its rejected payload was not captured, so the precise cause is unconfirmed; code inspection identified empty map labels as a validation gap. Empty labels are now normalized to null, covered by a regression fixture, and the pilot waits for a real nonempty map before asserting ready telemetry. The real pilot then passed, including the repeat with native rotation. The game child process group and directory were stopped after the finite check; follow-up process inspection found no running PavlovServer.

After these changes, all four Node integration tests and eight Python tests passed from a fresh disposable Git checkout, along with the simulator enrollment/reporting/timeout demo. The real pilot was run separately against locally downloaded original server assets; those assets and RCON/enrollment secrets were not copied into the clean checkout.

Read-only home diagnostics confirmed Windows 11 Pro / WSL 3.0.5 in NAT mode and a default outbound route via ProtonVPN. No public UDP mapping or router WAN address has been verified. No global networking, VPN, router or firewall settings were changed. Native rotation is server-side evidence only: the headset remains unavailable, the client download incomplete, and no outside player, cold Workshop download or reconnect has been tested.

## Platform patch follow-up — 2026-11-28

Later, a real original Linux server was obtained and startup-probed. The separate [revival investigation](revival-protocol.md) records exact build/manifest IDs, the static client inventory, runtime dependency setup, startup observations and diagnostic timeout. This is the first non-simulator game-server startup evidence; it is not evidence of a player connection or a replacement backend.

Version 0.1.1 adds API/agent regression tests and documents the failed partial client download in compatibility.md. Four Node integration tests passed on Windows: lifecycle, persistent-agent recovery, malformed-request/route isolation and split UTF-8 handling. Seven Python tests passed on both Windows and Ubuntu 22.04 WSL, covering the original RCON fixtures plus redirect rejection, failed one-shot exit status, missing heartbeat acknowledgment, response limits and directory URL validation. `npm.cmd run verify:clean` passed all eleven tests and the enrollment/reporting/timeout simulator demo from a disposable Git clone. JavaScript syntax checks also passed. No game tests are inferred from these checks.

## Directory lifecycle

Environment: Windows PowerShell, Node 22.14.0, Python 3.13 via `py`. Both Node integration tests passed. They launch the actual HTTP/SQLite server and Python agent subprocesses, using isolated temporary state. Assertions cover private draft preview, explicit publication, public rotation order and string IDs, unpublishing without credential loss, consumed codes, simulator labels, timeout to unknown, stable identity after address changes, persistence after directory restart, unchanged enrollment file, no duplicate listing, unknown/null telemetry, invalid reports, cross-account isolation, origin rejection, immediate credential rotation, revocation, and two separately enrolled **fixture** host identities. The running-agent test observes a directory-unavailable retry, recovery after directory restart, and independent agent restart with the identical enrollment file.

`py -m unittest discover -s test -p test_agent.py`: three tests passed. Fixtures exercise fragmented RCON framing and read-only command, rejected authentication, and unsuccessful ServerInfo. This is not a live Pavlov RCON test.

## Linux runtime

Ubuntu 22.04 WSL, Python 3.10.12, official Node 22.14.0 Linux x64 archive. SHA-256 checked against the release SHASUMS256.txt: `node-v22.14.0-linux-x64.tar.xz: OK`. Same lifecycle test and three protocol tests passed under Linux using actual Python 3 subprocesses. Two fixture identities on a shared host do not count as independently operated real hosts.

An initial attempt to connect from WSL loopback to the Windows loopback demo failed with `urllib.error.URLError: <urlopen error [Errno 111] Connection refused>`. No firewall/security settings were changed; tests instead run the directory and agent together inside Linux. This is a local networking limitation, not evidence of a Pavlov connection failure. Initial runtime setup also encountered missing `rg` and a WSL shell quoting error; checksum verification and tests succeeded after using available tooling and direct process invocation.

## Local simulator and UI

`npm.cmd run demo` passed real Python enrollment, three-map publication, heartbeat reporting, then six-second expiry. The disconnected demo remained available on loopback for browser QA. Browser inspection confirmed directory → server page, ordered Steam links, simulator labeling, agent timed out, game unknown, separate blocked join message, original-build requirement and last report. Operator sign-in with the disposable demo account succeeded. Narrow 474px browser screenshot showed readable stacked fields and rotation layout.

UI review identified a need for true saved drafts on an already published server. The implementation now stores a separate published snapshot and tests verify that private draft name edits stay out of anonymous public pages until republished. Last map and player values are explicitly labeled as last reported.

## Fresh Git checkout

`node scripts/clean-checkout.mjs` passed on Windows and Ubuntu 22.04 WSL. Each run built a disposable source snapshot, cloned it into a new directory and ran both integration tests, three protocol tests and the finite simulator demo without an installation step. Final Windows clone: `C:\Users\Administrator\AppData\Local\Temp\pavlov-clean-af6nu1\checkout` (Windows may display the account segment as `ADMINI~1`). The finite demo uses a free ephemeral port, so it works alongside the interactive preview. An initial finite-demo attempt hit `EADDRINUSE` on port 3000; selecting an ephemeral port corrected that reproducibility issue. Game compatibility remains blocked regardless of these passes.

## Real-host pilot

Blocked: no two independent operator-controlled Linux hosts, real supported game-server interfaces/endpoints or host credentials supplied. Not attempted; no fabricated SSH/RCON/game errors. Service templates are supplied; actual systemd installation/reboot supervision has not been exercised. Credential rotation/revocation behavior is verified at the directory API and fixture-agent level only.

## Real player playtest

Blocked: no original client/server binaries or exact BuildIDs, no authorized matching installed pair and no two available VR testers. No real game launch, discovery, connection, Workshop acquisition/load or rotation was executed. See the separate capability matrix in compatibility.md and the unfilled playtest record. No game or Workshop files were downloaded, redistributed or modified; no anti-cheat behavior was changed.
