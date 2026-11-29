# September 2019 ttt_town server test

The server configuration was prepared and tested, but this exact map is **not currently playable on the tested Update 28 server**. Both the endpoint-modified community server and the unmodified original server crashed loading the map. The original-server retry excluded duplicate local-depot preloading. Download, transfer and pak mounting succeeded; map startup did not.

Target: Workshop `1773275497`, content manifest `5120556982375226963`, LinuxServer.pak SHA-256 `06384e77d7757096fc3147bca0713e5fd61112a9c9ae69762906dba65891435b`. Dedicated server: app 622970, build 8076883, manifest 6227886927471103421, visible version 0.95.30.

The native startup option `-WORKSHOP_CACHE=1` requests `http://127.0.0.1:6700/get/ugc/UGC1773275497`. `scripts/ttt-town-local-cache.py` serves only the locally owned, hash-verified historical Linux pak at that exact route. It listens on Linux loopback and is not a public Workshop mirror. Its received cache pak was hashed and matched the original download. This option was identified in the exact binary and live-tested; it is a diagnostic interface, not a claim of publisher-supported general map version management.

The attempted rotation was `MapRotation=(MapId="UGC1773275497", GameMode="TTT")`. The map's own definition selected `/Game/CustomMaps/UGC1773275497/town/br_town` with `game=CUSTOM`. It then failed with:

```text
Unhandled Exception: SIGSEGV: invalid attempt to read memory at address 0x0000000000000000
Original-server clean retry: SIGSEGV: invalid attempt to read memory at address 0x0000000000ffffff
```

The stack includes Unreal property and user-defined-struct deserialization. This suggests an asset/build compatibility issue; it does not establish that the pak is corrupt or that a particular older build will work. Its hashes match Steam's historical manifest. No map assets or client authentication were patched.

The prepared TTT config remains at `.local/ttt-town-2019.Game.ini`. Prior Cooking configuration and private test logs are preserved in `.local/ttt-town-backup-*`. The live configuration was restored to Cooking, and the temporary pinned cache service was stopped. The existing listing identity, rotation and agent enrollment were retained.

Further progress requires a compatible recook from the map's source project or testing a matched older client/server pair. Do not publish a playable 2019 TTT listing or install the current 2021 upload under a 2019 label. See [test evidence](evidence/ttt-town-2019-server-2026-11-28.json).
