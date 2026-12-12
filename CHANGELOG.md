# 0.9.22 — failed-join feedback beta (2026-12-11)

- Explain recognized failed joins with a cause and next step: passwords, capacity, game builds, missing/mismatched map packages, Steam authorization, ended lobbies, worker failures and timeouts. Unknown errors explicitly remain unknown.
- Add explanations beneath the original U28 native message-box text, using a locally generated overlay from the owner's game UI; preserve original controls and messages. U22/U28 lobby preparation errors also use the shorter reason text.
- Retain sanitized failed-join notices in Commons with bounded repeat notification and a validated support reference. Metadata lookups and cancellation do not produce join-failure popups.
- Explain ActorChannelFailure in recent host-console output without calling it a confirmed ban or revision mismatch.
- Include selected Workshop package fingerprints and actual installed Steam-copy comparisons in opt-in support reports, with no local paths, raw logs or account identifiers. These checks concern files on disk, not packages already mounted by a running game.
- Automated checks and read-only original U28 asset generation pass; the new VR presentation still needs a live headset check.

# 0.9.21 — Steam client download beta (2026-12-11)

- Add an experimental game-build download option using the signed-in Steam desktop client and its `+download_depot` command; no separate downloader QR login.
- Track only new completion messages for the requested manifest, retain monitoring state across restart, and prevent overlapping Commons requests for Steam's shared depot.
- Copy only pinned inventory files and lengths, verify every file hash and the original executables, then commit the separate library installation with a backup of any previous folder. Never delete Steam's cache.
- Label external transfers as Stop waiting: Steam continues independently. Current Steam command dispatch was checked locally; full U22/U28 transfers through this new flow still require live testing.
- Retain DepotDownloader for the existing cancellation/resume flow and historical Workshop revisions.

# 0.9.20 — download recovery beta (2026-12-11)

- Show download phases, elapsed time, recent process activity and explicitly labeled completed-file percentages. Quiet validation is not treated as a failed transfer.
- Retry transient Steam connection failures at most twice, resuming verified partial downloads with reduced concurrency. Keep authentication, access, missing-content and disk-space errors actionable.
- Add download connection tuning (1–32, default 8) and preserve the previous local download log.
- Own download processes so Cancel, closing the console or exiting Commons does not leave its downloader running. Disable accidental Quick Edit selection in the worker console.
- Keep Steam authorization, exact manifest selection and content verification unchanged. Real large-build throughput still needs testing on the affected PC.

# 0.9.19 — Steam QR console hotfix (2026-12-03)

- Render Steam login QR blocks through Unicode console output and give the isolated download worker a UTF-8 console.
- Keep reading after non-UTF-8 output instead of silently hiding the QR and every later message. Legacy OEM block-only QR rows are decoded without writing authentication data to download logs.
- Keep this hotfix separate from the fresh Steam desktop sign-in investigation; two-PC release gates remain open.

# 0.9.18 — release-readiness beta (2026-12-02)

- Build a complete Windows client ZIP in CI, including verified Steam download and Workshop history tools; no helper copying from older installs.
- Add an opt-in, allowlisted support report under Settings, without raw logs, addresses, local paths or account credentials.
- Retry interrupted cancellation of the exact owned lobby with bounded background work; never retry Create automatically or bypass revoked authorization.
- Distinguish capacity, rate limits, queue timeout and original worker crashes in VR feedback. Keep relay errors visually distinct and public listing optional.
- Add private five-minute VPS health checks and isolated backup-restore verification, plus explicit stable-release evidence gates and updated beta/hosting guides.
- Preserve both temporary in-game lobby creation and launcher-managed Direct/relay dedicated hosting. Stable 1.0 remains gated on the real two-PC playtest results.

# 0.7.2 — Windows game connections (2026-11-29)

## 0.9.23 - Update 23 beta

- Add a separate U23 build card, exact Steam client/server manifest inventories and original executable verification.
- Enable U23 install/import, original-client launch, classic Steam Workshop SDK and saved map selections.
- Keep bundled builds visible when an older community returns a smaller build catalog.
- Add build-isolated U23 dedicated discovery and publishing support for updated directories.
- Mark U23 beta. Headset startup and multiplayer require verification; temporary lobbies remain disabled until a matching worker/content adapter is verified. Existing U22/U28 progress patches are never applied to U23.

## 0.8.0 — Optional community relay

- New host profiles default to Automatic relay; existing profiles retain Direct connection and their enrollment.
- Added an integrated Rust QUIC tunnel for game/status UDP, scoped short-lived authorization, revocation and stable public relay ports. No separate tunnel account or helper download.
- Added a separate unprivileged Ubuntu relay service and repeatable simulated-game demo covering two clients, independent restarts and revoked credentials.
- Relay status is separate from game observations and join verification. Failed tunnels never silently advertise the host's home IP. The community VPS must enable the relay; public VR matches through it remain unverified.

- Forward the selected Windows game UDP port and port 400 higher to the owned WSL server, with a fixed destination, bounded client sockets and automatic cleanup on stop.
- Use localhost for your own active listing in the local game discovery response. Public directory addresses remain unchanged; this avoids depending on router hairpin NAT when playing on the host PC.
- Show forwarded packet/reply counts in Console so a connection that never reaches the PC can be distinguished from traffic reaching Linux.
- Preserve unknown player counts and unverified outside connectivity. No firewall, router, VPN or WSL networking settings are changed.

# 0.7.1 — pinned map startup and game status (2026-11-29)

- Fix Update 22 single-map startup replacing a historical Workshop selection with the latest upload: preinstall the selected package and disable native automatic rotation before starting its level directly.
- Use Update 28's native loopback Workshop-cache interface for pinned single-map startup. Do not expose the cache publicly; map/build compatibility still needs testing.
- Keep multi-map drafts, but gate starting/exporting them until pinned map-change behavior is verified.
- Observe the owned process and its current log segment for map startup, crashes and shutdown. Report those states using the existing listing credential; keep player counts unknown.
- Exclude explicitly offline game reports from native discovery after the directory is updated. Outside connectivity and successful player joins remain separate checks.

# Directory update — clearer connection warnings (2026-11-29)

- Show prominent red warnings for missing/expired reports and explicitly offline game servers on public pages and directory cards.
- Keep outside connectivity amber and unverified unless a recent evidence-backed check is recorded; never diagnose a blocked port from a missing heartbeat alone.
- Add a collapsible host checklist with the actual game UDP port and port 400 higher, firewall/WSL routing guidance, and an outside-player test.
- Fix Update 22 pages displaying an Update 28 join warning. This is a directory/web update; no Windows app download is required.

# 0.7.0 — Steam server publishing (2026-11-29)

- Publish from Host through Steam browser sign-in and a public-details review, without a Commons email/password account.
- Link a verified Steam profile; resolve the public persona name when the VPS has a Steam Web API key.
- Filter server names, bound publication requests, reject replayed sign-ins, and limit listings per Steam profile.
- Detect the host connection's public IPv4; keep listing identity and scoped credentials across republishing/address changes. UDP forwarding and gameplay remain explicitly unverified.
- Report from the host supervisor without exposing administration; add Unpublish and cancellation controls.
- Requires the matching directory update. Real Steam browser sign-in and external joining remain deployment/playtest gates.

# 0.6.1 — Workshop downloads and server console (2026-11-29)

- Download public historical Workshop manifests anonymously, avoiding the signed-in SteamCloud handle lookup. Verified the September 2019 ttt_town upload through Steam.
- Remember the Steam account after QR sign-in and reuse the download tool's locally stored session for game/server downloads; add an optional account override in Settings.
- Keep download output in a local log, show a useful failure message, and leave failed download windows visible briefly.
- Add a live, read-only console for every local server, including game output and startup errors.

# 0.6.0 — server editor and Workshop rotations (2026-11-29)

- Create and edit servers with an explicit build picker, map picker, rotation order and game mode.
- Browse/download Workshop uploads from a server draft, then add or replace rotation entries directly.
- Switch server builds without overwriting the other build's files; retain stable profile identity.
- Remove saved servers with confirmation and keep downloaded files; block edits/removal while running.
- Apply saved rotations on start and clean up only map packages recorded as installed by this server setup.
- Includes the player-interface cleanup and ZIP dependency security fixes prepared for 0.5.2.

# 0.5.2 — simpler player app (2026-11-29)

- Remove manual helper controls and diagnostic commands from the normal app.
- Simplify server rows to game, map, players and status; move extra server details behind an expandable section.
- Replace developer/test phrasing with concise player-facing labels and a useful empty-server screen.
- Hide idle status chatter while retaining progress, actionable errors, and automatic file checks.
- Update the ZIP dependency to a patched version and bound tool archive extraction.

# 0.5.1 — default community (2026-11-29)

- Use https://pavlov.itsodrjr.dev as the default directory and discovery community for both builds.
- Replace separate game-connection addresses with one community setting; download helper choices are under Advanced tools.
- Migrate the old default loopback setup while preserving installed builds and intentional custom communities.
- Verified VPS health and both discovery endpoints over HTTPS; the directory currently has no registered hosts. Real public joining remains unverified.

# 0.5.0 — public community preview (2026-11-29)

- Rust Windows launcher with independent Update 22/28 install locations, paginated Workshop search/history and compact server browser.
- HTTPS VPS community selection with a loopback-only, read-only discovery helper. No player authentication or remote game administration is implemented by that helper.
- Production signup closed by default; offline operator provisioning, bounded request/auth work, origin/body checks, service sandbox, consistent backups and public-address discovery filtering.
- Ubuntu deployment templates, VPS Codex handoff, source/license audit and Linux/Windows CI.
- Public joining, full TTT rounds, two-player matches and rotation/reconnect remain unverified release gates. Windows app is unsigned.

---

# Platform patches

## 0.2.1-playtest — 2026-11-28

- Original client acquisition completed through official Steam. UE4 and EAC prerequisite installers returned 0. Original protected launch failed on its obsolete 32-bit EAC bootstrapper; official x64 SDK bootstrapper testing stopped at a missing deployment ID.
- Reproduced SteamLauncher's basic child-process Steam app context with the real Steam client and original Steam API DLL. The exact original v0.95.30 main menu loaded. No Steam emulator was deployed and no game binary was patched.
- Added a fingerprint-checked **Launch test** action and standalone PowerShell diagnostic. Production readiness stays false; no automatic join, protected-session pass or multiplayer claim is made.
- Directory API/UI now separates main-menu launch evidence from blocked joining. Added a tools-only player playtest package and repeatable steps for a second Steam owner. Public home-host joining still requires live verification.

## 0.2.0-preview — 2026-11-28

- Added a single native Windows setup wizard with Install/Repair/Remove, Steam/library/disk inspection, redacted diagnostics, directory browsing and current-install preservation fixtures. Acquisition and Launch stay disabled until authenticated content and a supported separate-location Steam launch are verified.
- Added guided Linux host configuration, exact official SteamCMD validation receipts, unprivileged lifecycle commands, config backups/rollback/restore, service templates and existing-account/agent enrollment. Administration is disabled by default; optional RCON requires verified local-only firewall protection.
- Added original Workshop URL/ID validation and official metadata checks, preserving rotation order and separate availability/installation/match states. Added published region/capacity snapshots without leaking draft edits.
- Live-tested original server Steam Workshop download, pak mounting and engine LoadComplete/StartPlay for Laser Tag Small 2252266456, then Dust II 1664873782. Zero players; client acquisition and multiplayer remain blocked.
- Verified 22 automated cases in a fresh Linux Git clone plus finite simulator enrollment/reporting/expiry. Windows checks pass 16 platform-applicable cases with 6 Linux-only skips, plus installer safety fixtures and native UI inspection. Root firewall changes, systemd reboot, second real host and real player tests remain unverified.
- Added tools-only packaging, signing instructions, player/operator guides and one runnable release checklist. No game/Workshop redistribution or anti-cheat/authentication changes.

## 0.1.2 — 2026-11-28

- Connected the existing agent adapter to a real legacy build 8076883 server. Verified native map reporting and a Datacenter → Sand operator rotation through RCON and the anonymous public directory API.
- Added a finite Linux real-server pilot with owned-process cleanup, persistent listing/enrollment reuse and report expiry checks. It rejects missing real telemetry instead of substituting a simulator.
- Added repeatable native pilot configuration, a persistent game wrapper, local Node runtime preparation and read-only home-network/backend probes.
- Fixed empty startup map labels and unparseable player counts to remain null. Added regression coverage for startup unknowns; no database migration required.
- Documented the observed home-host constraints: WSL NAT, ProtonVPN outbound routing, unverified router/public UDP path, incomplete client and no connected headset. No VPN, router, firewall or WSL networking settings changed.
- Server-side native-map rotation is live-tested. Player connection, cold Workshop acquisition, public hosting and the two-independent-host release gate remain unverified.

## 0.1.1 — 2026-11-28

Scope: directory and agent code. Original Pavlov binaries, anti-cheat, and Workshop files are untouched. The real-client playtest is deferred at the user's request.

- Strict API route matching prevents extra path segments from reaching enrollment, revocation, heartbeat and listing handlers.
- Malformed rotations return HTTP 400 instead of an internal error, without partially saving edits.
- Request limits count bytes and JSON decoding preserves Unicode split across TCP chunks.
- Accounts reject blank/invalid email addresses; expired sessions are removed on sign-in.
- Newly registered servers return the correct private-preview state.
- Invalid heartbeat timeout settings fail startup clearly; `/api/health` provides a minimal database readiness check.
- Agent enrollment codes and bearer tokens are never forwarded through HTTP redirects. Directory URLs reject embedded credentials, query strings and fragments.
- Directory responses are size-limited, heartbeat acknowledgment is checked, and failed one-shot reports exit nonzero.
- Agent intervals reject non-finite values. Existing IDs, credentials, database schema and rotations remain compatible; no database migration is needed.
- Added regression coverage for request validation, route isolation, Unicode, agent redirects, acknowledgment failures, response limits and URL validation.

Reproduce all checks and the simulator from a disposable Git clone with `npm run verify:clean` (`npm.cmd` on Windows). No dependency installation is required. Operator setup remains in `docs/operator-setup.md`.
