# Update 21 and September 2019 ttt_town

Update 21 was downloaded and tested with the same historical map. Its original dedicated server mounts the package, opens UDP 7799 and reaches StartPlay. The TTT script still emits the empty SelectedSpecialRoundWeapon array error. No player match, reconnect or rotation test passed.

## Exact builds and acquisition

Client: app 555160, depot 555161, manifest **2742163726686533655**, seen August 21, 2019 at 15:08:50 UTC. The client has 118 files totaling 12,165,073,380 installed bytes. Server: app 622970, depot 622971, manifest **457406272852580371**, seen August 21, 2019 at 16:47:18 UTC. Its 35 files total 443,013,904 bytes. Public entries were read from the user's signed-in SteamDB manifest pages. The official signed-in Steam console downloaded both; every file size and SHA1 matched Steam's cached decrypted manifests.

The client now resides in its own managed Update 21 folder, and the 0.3.3 launcher includes it alongside Updates 22 and 28. Each original build has its own executable/Steam DLL fingerprints, full manifest inventory, verification receipt and saved folder. Launch test uses the original client and real Steam context; community master integration is not implemented for Update 21. The previous Update 22 managed installation was preserved.

## Server tests

The original Update 21 server executable SHA256 is `81954bac62c77dfd2c88ed784e8409598a3f93c75db9c7267763351d6402f2b9`. An existing official SDK1006 steamclient.so supplies the runtime; a contemporary 2019 SDK runtime is not verified. No game or Steam library was patched.

Workshop item **1773275497**, content **5120556982375226963**, is the requested September 4, 2019 revision. The manually installed original package is mounted using the native pakchunk filename convention. Startup uses the engine's existing map travel URL `/Game/CustomMaps/UGC1773275497/town/br_town?game=CUSTOM`. This is a local diagnostic, not a verified public joining method.

Both the historical LinuxServer.pak and, in a separate diagnostic, the unchanged WindowsNoEditor.pak reached StartPlay and emitted the same error:

```text
Attempted to access index 0 from array 'SelectedSpecialRoundWeapon' of length 0
/Game/CustomMaps/UGC1773275497/TTTGamemode/TTTGameLogic.TTTGameLogic_C
```

The package comparison does not support the hypothesis that only the Linux map archive is missing the required data. The warnings prove a failing script operation; without a real match or a game-thread trace, they do not establish a permanent whole-process deadlock. The earlier description of the map as definitively stalled was stronger than the available evidence.

A further test briefly stopped the empty Cooking server, then started Update 21 alone. SteamGameServer_Init still failed, Workshop: SteamUGC is null still appeared, and the TTT script still reported the empty array after StartPlay. Concurrent Cooking is therefore not sufficient to explain these errors. Cooking was restarted with its previous listing identity, rotation and enrollment. All Update 21 server test processes were stopped afterward.

## Compatibility gates

| Capability | Status |
| --- | --- |
| Client acquisition and file verification | Live-tested |
| Original client process launch | Live-tested through launcher; menu/play unverified |
| Dedicated process and UDP socket | Live-tested |
| Pinned map mounting and asset loading | Live-tested, manual local setup |
| TTT special-weapon selection | Failed: empty array access |
| Native discovery / Steam initialization | Blocked: initialization failure, SteamUGC null, backend HTTP 404 |
| Community directory for Update 21 | Live-tested in a subsequent local test; see [community test](update21-community-test.md) |
| Player connection | Subsequent test reached Join succeeded, then disconnected; see [community test](update21-community-test.md) |
| Rotation and reconnect | Blocked; no joined players |

Changing Update 22 to Update 21 did not resolve the observed TTT script error. Next work should diagnose how that array is populated and the separate Steam initialization failure, rather than declaring an older version compatible from its date. An author-provided source project or another known-working revision would allow a proper script fix and recook; neither is available here. See [structured evidence](evidence/update21-ttt-2026-11-28.json).
