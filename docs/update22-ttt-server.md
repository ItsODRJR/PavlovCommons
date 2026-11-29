# Update 22 with September 2019 ttt_town

The original Update 22 client and server now **load the September 2019 map and support one local player's sustained connection and movement**. The tester selected the community listing and confirmed staying connected for at least 30 seconds. This supersedes the earlier inference that the script warnings establish a permanent whole-server stall. Full TTT rounds, two independent machines, rotation and reconnect remain unverified. See [retest evidence](evidence/update22-community-2026-11-28.json).

The retest uses matching original historical map files on both sides. A separate loopback directory on port 3111 serves the Update 22 client; the Update 21 listing and server remain unchanged. The launcher writes a quoted native `MasterServerUrl` setting, retains the previous value, and selects the appropriate per-build directory. The server still emits the TTT script warning and Steam initialization errors documented below. No authentication response or Steam identity is fabricated.

## Exact inputs

- Client: app 555160, depot 555161, manifest 5248439082244650066.
- Server: app 622970, depot 622971, manifest 7227586504867893056, seen November 5, 2019 at 01:44:30 UTC in the signed-in [SteamDB server history](https://steamdb.info/depot/622971/manifests/). Server executable SHA256: `6f4a36d6d9571d61905710d0ec577c84268e6f3031fdb5e5cbc423c90fdc995d`.
- Map: Workshop 1773275497, historical content 5120556982375226963. Linux package SHA256: `06384e77d7757096fc3147bca0713e5fd61112a9c9ae69762906dba65891435b`.

Anonymous DepotDownloader received 401/no manifest request code. The user's already signed-in Steam console successfully downloaded the exact server with `download_depot 622970 622971 7227586504867893056`. All 34 server files (964,299,639 bytes) matched the Steam cached manifest's sizes and SHA1. An existing official SDK1006 steamclient.so supplied the runtime; a historical 2019 SDK runtime has not been separately verified.

## Local diagnostic

The unmodified server ran as the unprivileged WSL user, separately from Cooking, with game port 7788. The owned map package was manually copied into the test server's Paks folder as `pakchunk999-LinuxServer.pak`. The bytes were unchanged. This uses the engine's existing package mounting, not binary patching or an internet content mirror. A prior arbitrary filename was ignored; that initial attempt failed to find the map and crashed. Renaming the local copy to the native pakchunk naming convention made it mount.

The direct map URL `/Game/CustomMaps/UGC1773275497/town/br_town?game=CUSTOM` then loaded `CustomGameMode_C`, bound UDP 7788, changed Match State to InProgress and logged `StartPlay was called`. [Epic documents this engine map URL syntax](https://dev.epicgames.com/documentation/en-us/unreal-engine/command-line-arguments-in-unreal-engine); this local test does not verify a Pavlov player join path.

The map then repeatedly emitted:

```text
Attempted to access index 0 from array 'SelectedSpecialRoundWeapon' of length 0
/Game/CustomMaps/UGC1773275497/TTTGamemode/TTTGameLogic.TTTGameLogic_C
```

The log stopped progressing at frame 88 while CPU activity continued. Normal SIGTERM did not stop the stalled test within five seconds, so only the identified test process was force-stopped. Steam initialization also reported `SteamGameServer_Init() failed`, `Workshop: SteamUGC is null!`, and a backend request returned HTTP 404. Supplying the real app context and changing the URL default port did not resolve these errors. The Steam failure's root cause remains unverified; the test does not prove authentication can be skipped or that a particular replacement runtime would work.

## Gates

| Test | Result |
| --- | --- |
| Exact server acquisition | Live-tested, signed-in Steam |
| Original dedicated process / game socket | Live-tested |
| Historical map mounting and asset load | Live-tested, manually installed owned package |
| TTT gameplay | Map traversal live-tested for one local player; complete rounds unverified; script warning remains |
| Steam-backed discovery | Blocked by initialization errors |
| Community directory integration | Live-tested native client request and listing selection, local only |
| Player connection | Live-tested, tester confirmed connected and moving for at least 30 seconds with matching 2019 content |
| Map change and reconnect | Blocked; no joined players |

No playable TTT listing was published. Cooking's listing, rotation and enrollment remain unchanged. See [structured evidence](evidence/update22-ttt-2026-11-28.json). A compatible map revision or a source-level fix and recook from the map author may be necessary; neither is established by this test.

A control startup using the original default ServerIdle map reached StartPlay without the TTT warnings. Steam initialization still failed and the backend still returned HTTP 404. All Update 22 diagnostic processes were stopped after testing; Cooking was verified online and reporting.
