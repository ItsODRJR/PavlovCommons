# Installer and hosting compatibility — 2026-11-28

**Latest local result (2026-11-28):** official Steam completed manifest 2934106283677526882 on C:. Both original signed UE4 and EAC installers returned 0. This supersedes the earlier disk-full acquisition blocker below. Supported separate-location Steam launch, headset readiness and player joining remain unverified. See [acquisition evidence](evidence/client-acquisition-2026-11-28.json).

## Exact targets and evidence

| Target | App / depot | Build / manifest | Evidence strength |
| --- | --- | --- | --- |
| Original Windows x64 PCVR client, Update 28 Hotfix 2 | 555160 / 555161 | 8076838 / 2934106283677526882 | SteamDB update metadata and user screenshot of manifest change; a matching Steam depotcache manifest exists and an entitled download began. **Not a completed authenticated acquisition.** |
| Matching Linux x86_64 dedicated server | 622970 / 622971 | 8076883 / 6227886927471103421 | Official Valve SteamCMD anonymous `legacy` download/validate succeeded; installed appmanifest and binary fingerprint recorded |

Sources: [client release entry](https://steamdb.info/patchnotes/8076838/), [server branch metadata](https://steamdb.info/app/622970/depots/), original installscript and local Steam/engine logs recorded in the earlier compatibility/evidence reports. The current client public beta list does not expose the former legacy branch. The current shared Steam SDK depot is not pinned to its 2022 version; successful server startup does not establish all client/server compatibility.

## Separate results

| Capability | Status | Observed result / exact blocker |
| --- | --- | --- |
| Authenticated client acquisition | failed | Steam began 283-file/28,472 MB depot download, then `Failed updating depot 555161 while writing chunk, offset 3053445173 (Disk Full) (Not enough disk space)`. Partial files are not a complete validated install |
| Separate-location Steam launch | blocked | No supported side-by-side launch verified. Installer preserves normal Pavlov and disables game acquisition/import acceptance/Launch rather than overwriting it |
| Original client launch | failed | After completed Steam acquisition and successful signed UE4/EAC installation, original protected Pavlov.exe displayed: `32-bit start_protected_game.exe is not supported anymore. Please update it to the latest version from the EOS SDK 1.16 or newer.` No shipping game process started. SteamVR independently reported `Hmd Not Found (108)` after headset was plugged in. See `evidence/client-launch-attempt-2026-11-28.json` |
| UE4/EAC prerequisite installation | blocked | Original installscript identifies both bundles, but complete authenticated content/signature/source validation and the launch path have not passed. No unverified package executed |
| Linux server acquisition/startup | live-tested | Official SteamCMD validation, original engine startup, native Datacenter StartPlay, unprivileged run and guarded lifecycle commands |
| Local join | blocked | No complete original client or verified native join instructions |
| Internet join | blocked | No outside client test; home WSL NAT/VPN routing and original server registration remain unresolved |
| Native server map change | live-tested | Local RotateMap and real RCON/agent/public-directory Datacenter → Sand evidence from the previous pilot; no player connected |
| Workshop metadata | live-tested | Official GetPublishedFileDetails check: samples 1661803933 and 1758245796 returned missing; 2252266456 returned public Pavlov metadata. This does not prove downloadable files, original-engine compatibility or a map load |
| Workshop asset acquisition/server map load | live-tested, server only | Original server downloaded 2252266456 and 1664873782 through its Steam integration, mounted LinuxServer.pak and reached StartPlay/LoadComplete for both. Local RCON changed first item to second; zero players. See `evidence/workshop-server-2026-11-28.json` |
| Workshop player acquisition/map load/map change | blocked | No real players, completed client download, cold-player subscription/download test or two-item match change |
| Native lobby/listen hosting | blocked | No documented working original-build flow verified |
| Same-PC friends dedicated session | blocked | Same-PC Linux dedicated startup works, but client join/cross-network play has not passed; no friends-session feature is offered as ready |
| Current + legacy Steam launch coexistence | blocked | Current Pavlov is not registered on this test PC; isolated file-preservation fixtures pass, but real dual-version launch does not |

## What this preview ships

The unsigned native Windows setup wizard provides three entry points, environment/disk inspection, inspection-only import, redacted diagnostics and existing-directory browsing. Install/repair stage management metadata with a blocked game state. Cancellation and removal are isolated from current game data. Steam sign-in/entitlement/Steam Guard remain in Steam. The tool never uses copied files or an operator-supplied flag to open Launch.

The Linux CLI provides guided staged configuration, official server validation, unprivileged start/run/stop/restart/status/logs, backups/restore, systemd template generation, directory enrollment/reporting, and an explicit disabled friends-mode result. RCON is off by default; enabling it requires an exact verified non-loopback firewall drop rule. Root firewall mutation and actual systemd installation/reboot supervision were not performed in this run.

Workshop metadata is distinct from availability of assets, host installation, player installation and live match loading. Missing/private/wrong-game content has specific diagnostic states; unknown is preserved. The directory labels uploaded metadata as operator-reported and cannot be told to mark content as live-loaded via the rotation API.

**First blocked release step:** complete an owner-authenticated original Steam acquisition, then verify a supported separate-location Steam launch which leaves current Pavlov launchable. The runnable test driver is `scripts/release-check.ps1`; the single real-playtest record is `docs/release-checklist.md`. Signing the wizard or passing simulations does not pass this release gate.
