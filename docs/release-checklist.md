# Single real release test record

**Latest local result (2026-11-28):** official Steam completed manifest 2934106283677526882 on C:. Both original signed UE4 and EAC installers returned 0. This supersedes the earlier disk-full acquisition blocker below. Supported separate-location Steam launch, headset readiness and player joining remain unverified. See [acquisition evidence](evidence/client-acquisition-2026-11-28.json).

Run `.\scripts\release-check.ps1 -RunAutomated` from PowerShell for automated tool checks plus the ordered manual checklist. Use a clean Windows x64 PC, a Steam owner, the matching server on another independently operated machine and a second player on another network. One player must never have subscribed to the selected original map.

**First blocked step is #2: completed authenticated acquisition.** The last observed download ended in disk full. Step #3, supported separate-location Steam launch alongside current Pavlov, is independently unverified. Do not edit readiness flags or use a simulation to skip either.

| # | Action and expected result | Observed result | Status |
| --- | --- | --- | --- |
| 1 | Owner signs into official Steam/Steam Guard on the clean PC; tools never see credentials | Previous test used the owner's already signed-in Steam; no new clean PC/account used in this run | blocked for clean-PC release |
| 2 | Wizard uses a verified acquisition flow for app 555160 / depot 555161 / manifest 2934106283677526882, build 8076838; Steam reports completion and content validates | Prior download failed `(Disk Full) (Not enough disk space)`; no complete authenticated original client verified | failed / release blocker |
| 3 | Launch legacy through a supported separate-location Steam path; current Pavlov also still launches | Path unverified; wizard refuses side-by-side game installation/import readiness and Launch | blocked |
| 4 | Official verified UE4/EAC prerequisite steps complete with required consent; headset reaches original lobby | Steam/SteamVR and shared VC++ detected; exact UE4/EAC installation and VR launch unknown. No prerequisite installer executed | blocked |
| 5 | Second Linux host validates server build 8076883/manifest 6227886927471103421, configures, enrolls and publishes | Real local WSL server validation/native startup and lifecycle tested; independent second host/systemd reboot not tested. Directory integration uses real API with fixture operator identity | partial; second host blocked |
| 6 | Both players discover/join native server using exact documented tested steps; local and external paths recorded separately | No original player connection. WSL NAT, active VPN route and missing original registration-key verification remain | blocked |
| 7 | Cold player obtains original Workshop item and dependencies through verified Steam/game flow; both enter same match | Public Steam metadata checked. Host/player file availability and match load remain separate and unverified; record any finite server-side diagnostic in evidence only | blocked |
| 8 | Change to a second original Workshop map and retain/reconnect both players | Server-only Laser Tag Small 2252266456 → Dust II 1664873782 download/load completed; zero players, no reconnect | blocked for players |
| 9 | Test a supported gameplay mod/custom mode and dependencies separately | No eligible accessible custom-mode item with a complete original-client test pair established | blocked |
| 10 | Verified native lobby/listen mode OR same-PC dedicated friends flow passes startup/join/shutdown across networks | Native dedicated startup/shutdown works locally; no joining. Friends flow remains disabled | blocked |
| 11 | Cancel install, repair incomplete state, remove tools with/without retaining settings; current Pavlov files/settings and Steam launch remain intact | Isolated Windows fixture tests pass cancellation/repair/removal/current-file sentinel preservation. Real current Pavlov dual-launch unavailable on this machine | tool fixtures live-tested; real release blocked |

For every real step record UTC timestamp, tester aliases/machine IDs, exact client/server manifests, runtime/headset versions, game log excerpt and exact error. Redact account tokens/keys and private identifiers before sharing. For each original Workshop item record ID, type, Steam availability, dependencies, host acquisition, cold-player path, load and post-change reconnect separately. Do not mark a map loaded in a match merely because it has metadata or a server changes its current-map label.

No playable-release pass, external reachability pass or friends-session pass is claimed by the installer preview. Complete each blocked row with real evidence before opening the corresponding gate in code and rebuilding/signing the release.
