# Compatibility and local lobby evidence

## Current native lobby result - 2026-11-29

This section supersedes the dated baseline below. Native lobby hosting remains an isolated developer pilot, separate from the published directory release. Update 28 client manifest 2934106283677526882 and server manifest 6227886927471103421 have real local player joins through native lobby Start in Datacenter/SND and Datacenter/TDM. Update 22 client manifest 5248439082244650066 is installed and fingerprinted; its matching server manifest 7227586504867893056 accepted a native assignment and reported readiness. The new Update 22 native client test is pending manual helper opening.

| Native capability | Update 28 | Update 22 |
| --- | --- | --- |
| Client launch | live-tested | original build previously launched; new native lobby run pending |
| Dedicated startup | live-tested | live-tested |
| Lobby-to-worker assignment | live-tested | live-tested server-side; client request run pending |
| Player connection | live-tested locally, one player, SND and TDM | blocked pending client/headset test |
| Original Workshop loading through native lobby | blocked pending test | blocked pending test |
| Workshop map change and reconnect | blocked pending test | blocked pending test |
| Two players / outside network | blocked pending tester and route test | blocked pending tester and route test |
| Steam identity / protected-session compatibility | unverified | unverified |

Update 28 fixes addressed native text/json rejection, an expired temporary backend, a missing open prefix in the original ConsoleCommand handoff, and a mode-filtered worker queue. Update 22's original worker uses a different legacy URL protocol; its server assignment, ready and report requests were captured without credentials. See [Update 28 evidence](evidence/native-lobby-create-2026-11-29.json), [Update 22 evidence](evidence/native-update22-2026-11-29.json), and [repeatable instance setup](native-instance-hosting.md). Simulator evidence does not pass the playable-revival release gate.

<details>
<summary>Earlier investigation (November 24-28)</summary>

# Update 28 compatibility — 2026-11-24

## Follow-up — 2026-11-28

**Later server-side progress:** Valve SteamCMD has now downloaded and validated legacy server build 8076883 / depot manifest 6227886927471103421. Real WSL startup probes initialized the engine, loaded ServerIdle and then native Datacenter/DM, called StartPlay, listened on game port 7777, and logged Steam/EOS connection success. They also reported a missing server key and HTTP 404 for the legacy version resource. Socket inspection found all-interface WSL UDP bindings despite the requested MULTIHOME setting; the probes were stopped. See [revival-protocol.md](revival-protocol.md) for evidence and limits. Dedicated-server **engine and native-map startup are live-tested**; public registration, player connection, discovery and Workshop tests remain unverified. This supersedes earlier statements below that no server binary was available. The client remains incomplete and untested.

**Real telemetry and native rotation:** RCON ServerInfo, local RotateMap (Datacenter → Sand), actual Python agent reporting, anonymous directory updates and report expiry are now **live-tested server-side** on this build. This supersedes the earlier fixture-only RCON result. It does not pass Workshop rotation/player reconnect, public reachability or two independent hosts. The user selected this PC/home connection as the first public host and asked to continue server-side because the headset is unavailable; [home-host.md](home-host.md) records the measured WSL NAT and ProtonVPN routing constraints.

### Current capability matrix

Client target: build 8076838 / manifest 2934106283677526882 (partial download, not launched). Actual server: build 8076883 / manifest 6227886927471103421. The dated baseline farther below is retained for history; this matrix is the current result.

| Capability | Current result | Measured evidence / exact blocker |
| --- | --- | --- |
| Client launch | blocked | Steam download ended with `(Disk Full) (Not enough disk space)`; headset unavailable; no client launch attempted |
| Dedicated startup | live-tested | WSL engine initialization, native Datacenter StartPlay, Steam/EOS initialization and real ServerInfo on build 8076883 |
| Server discovery | blocked | No running original client browser; registration key not supplied; local listing does not prove game discovery |
| Player connection | blocked | No complete client/VR tester, no verified join path and no outside UDP reachability test; WSL NAT and ProtonVPN route remain unresolved |
| Original Workshop loading | blocked | No original item loaded; example Laser Tag Small's Steam page flags removed/incompatible; other sample-item access remains unknown |
| Workshop rotation and player reconnect | blocked | No initial Workshop match or player connection |
| Native server rotation (separate subtest) | live-tested | Local RCON RotateMap acknowledgment, ServerInfo `datacenter` → `sand`, anonymous directory status change |
| Real agent telemetry (separate subtest) | live-tested | Real RCON → Python agent → public API; expiry to unknown; same listing and enrollment reused |

The historical Windows client target is now identified as **app 555160, depot 555161, BuildID 8076838, manifest 2934106283677526882** (Update 28 Hotfix 2, January 24, 2022). The manifest was read from the user's SteamDB update screenshot; the [build entry](https://steamdb.info/patchnotes/8076838/) identifies the release. The Linux dedicated-server candidate is **app 622970, depot 622971, legacy BuildID 8076883**, listed in [SteamDB's branch metadata](https://steamdb.info/app/622970/depots/). These are identified historical candidates, not a live-verified client/server pair.

The client's download was attempted through Steam. Inspection of `console_log.txt` found **no completion message**; its last depot result was `Depot download failed : Failed updating depot 555161 while writing chunk, offset 3053445173 (Disk Full) (Not enough disk space)` at host log timestamp `2026-11-28 15:22:48`. The destination `F:\Pavlov\depot_555161` contained 99 files (25,661,141,205 bytes); file presence does not establish a complete build. The root executable's SHA-256 was `F7CA320FD71D65A25277CDD2944A1C2A01D9FD83908EA8C750FBA732E8E64A3F`; the shipping executable's SHA-256 was `52C9553164B026405E028213404578D6B971EDCFF5ACB0FBCB169840A0A17BF7`. These fingerprints identify inspected partial-download files, not verified release hashes.

Client acquisition: **failed**, exact Steam error above. Client launch: **blocked**, incomplete download and headset not connected. Dedicated server: **blocked**, no original server acquired or started. Discovery, connection, Workshop loading and rotation/reconnect: **blocked**, no running matching pair or two-player test. The user deferred game work to focus on platform patches. No game process was launched or patched. The original investigation below is retained as the dated baseline; its formerly unknown target IDs are superseded by this follow-up. All real-game verification gates remain closed.

## Original bounded investigation — 2026-11-24

### Independent-network feasibility follow-up — 2026-11-28

The user asked whether community hosts could connect through our own service and whether removing anti-cheat would make that work. The downloaded client's `installscript.vdf` explicitly invokes `EasyAntiCheat/EasyAntiCheat_EOS_Setup.exe`; this build contains Easy Anti-Cheat, not BattlEye. This is an installer observation, not proof that anti-cheat is the cause of a launch or connection failure. No supported anti-cheat-free multiplayer mode, configurable replacement master server or working external join path was established from the inspected files and documentation. No executable, authentication flow or anti-cheat component was modified.

The directory and outbound agent can operate independently and list separately hosted servers. They do not implement Pavlov's game protocol, Steam ownership/session authentication, publisher matchmaking, or anti-cheat services. Disabling one component would not by itself implement the others. A fully independent original-client network therefore remains **unverified**, distinct from a working directory demo. The next decisive test requires a complete original client, matching legacy Linux dedicated server and an actual supported connection attempt; preserve the exact failure before selecting a remedy. A publisher-supported community/offline mode could be used if established. An independent compatible implementation would be a separate engineering project, not a verified configuration switch in this release.

One bounded pass covered the empty repository, locally visible Steam manifests/tools, and public developer/interface documentation. No supplied build IDs, game binaries, server credentials, Workshop access proof, or VR testers were present. Investigation did not delay the directory build. No game launch or network join was attempted without binaries.

## Builds and supported paths

Client target: original PCVR Pavlov, Steam app **555160**, historical `legacy` / “Update 28 with Workshop” branch. **Exact client Steam BuildID and depot manifests: unresolved; no testable installed build identified.** The developer's [February 2023 Update 29 FAQ](https://store.steampowered.com/news/posts/?appgroupname=Pavlov+VR&appids=555160&enddate=1683319732&feed=steam_community_announcements) promised legacy Workshop access and Update 28 server binaries. That historical statement does not verify present branch availability, backend registration, anti-cheat acceptance, or online play.

Server target: original Linux PCVR dedicated server, Steam app **622970**, version-matched to the client. **Exact server Steam BuildID and depot manifests: unresolved; no testable installed build identified.** Do not install the current default branch and assume Update 28 compatibility. Current [server documentation](https://pavlovwiki.com/index.php/Setting_up_a_dedicated_server) primarily describes newer builds/mod.io; its current master-list endpoints and server-key flow are not verified for legacy. No historical BuildID from third-party metadata is accepted as an available/tested binary here.

Documented candidate launch path: select the legacy branch in the licensed Steam client's Properties → Betas if available, record `buildid` from `appmanifest_555160.acf`, and launch normally through Steam with the supported VR runtime. No launch flag or launcher is supplied. On Linux, the documented server entry point is `./PavlovServer.sh`; capture its installed manifest and startup log first. A candidate SteamCMD request for an available legacy server branch would use app 622970 with `-beta legacy`, but **that branch request has not been validated here**. Stop if unavailable; request publisher-supported access. Do not force-download or redistribute historical depots.

Join path: the in-game browser is the candidate documented product interface; no Update 28 external `steam://connect`, console command, direct-IP launch flag, or functioning master backend was verified. The platform therefore exposes **no join button or verified connection instructions**. An operator address or heartbeat cannot open that gate.

Content: Steam documents [Workshop subscription and download mechanisms](https://partner.steamgames.com/doc/features/workshop/implementation). This is not evidence of Pavlov's exact cold-client behavior. Original Steam item IDs must stay separate from mod.io IDs even though both may use `UGC` map labels. Whether original Update 28 server downloads selected Workshop items automatically, which account/access is needed, whether cold clients auto-download on join, and whether subscription/manual steps are required are **blocked pending real binary tests**. Use only Steam/game-supported content delivery. No downloader, cache redistribution, or map deployment is implemented.

Telemetry: [documented RCON](https://pavlovwiki.com/index.php/Rcon_Overview_and_Commands) specifies a password prompt, MD5 password response, authentication line, `ServerInfo` command and JSON reply. The local agent implements that read-only interface. Protocol fixtures pass, but Update 28 support remains unverified. Administrative rotation commands described by documentation are for the operator to verify locally; the platform never executes them.

## Separate game capability results

All rows concern original Update 28, **client BuildID unknown / server BuildID unknown**. “Blocked” means no actual game execution; there is no fabricated game error or log.

| Capability | Result | Evidence / exact blocker | Runtime error |
| --- | --- | --- | --- |
| Client launch | blocked | No appmanifest_555160.acf in the inspected default Steam library; no client executable/build supplied; no VR tester available | Not run; no game error available |
| Dedicated-server startup | blocked | No app 622970 server in workspace; SteamCMD absent on inspected Linux runtime; exact accessible legacy server build unconfirmed | Not run; no server error available |
| Server discovery | blocked | No running original server or client; legacy master registration and browser operation unverified | Not run; no discovery response available |
| Connection | blocked | No version-matched client/server pair or two separate player machines/testers | Not run; no connection error available |
| Workshop loading | blocked | No running pair, selected-item access verification or cold client; neither server acquisition nor player download observed | Not run; no Workshop error available |
| Map rotation and reconnect | blocked | Initial match not established; no second original Workshop map loaded | Not run; no rotation/reconnect error available |

These environmental blockers are not game failures. Other Steam libraries were not exhaustively searched; existing licensed builds can be provided by their owners. No Steam account was accessed and no credentials were requested.

## Documentation versus live evidence

| Interface claim | Result | Scope |
| --- | --- | --- |
| Historical legacy Workshop branch intent | documented only | Developer FAQ; current availability not established |
| Linux server entry point | documented only | Current server guide; original binary not executed |
| RCON ServerInfo framing | documented only for real game | Windows/Linux protocol fixtures tested separately |
| Generic Workshop subscription/download | documented only | Steamworks API behavior; not cold-client Pavlov behavior |
| Original Update 28 join method | blocked | No live-verified method |

## Release decisions

**Directory demo: passed** with labeled simulation, including fresh Git clone, real Python enrollment/reporting, expiry and public rotation. **Host pilot: blocked** on two independently controlled real Linux hosts and real telemetry; fixture enrollment/rotation/revocation passes but does not substitute. **Playable revival: blocked** on publisher-supported exact client/server availability and two VR players, including one without the selected map.

Next action for the first match is to obtain authorized matching builds and record their manifests, not implement a launcher. Use [playtest.md](playtest.md) to capture launch, backend listing, cold-map acquisition, two-player match, rotation, and reconnect in order. Leave each gate closed unless its own evidence passes. If the original backend or anti-cheat rejects a supported build, preserve the exact error and seek publisher support; do not patch or bypass it.

</details>
