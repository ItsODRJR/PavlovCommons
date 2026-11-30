# Self-hosted Update 28 revival investigation

This is interoperability research against a locally owned client and an independently downloaded dedicated server. A self-hosted game backend is **not implemented or verified yet**. The directory remains a separate, working component.

## Measured inputs — 2026-11-28

| Component | Identity | Evidence |
| --- | --- | --- |
| Windows client target | App 555160 / depot 555161 / build 8076838 / manifest 2934106283677526882 | User's SteamDB manifest screenshot and partial local files; Steam log ends with disk-full failure |
| Linux server | App 622970 / depot 622971 / build 8076883 / manifest 6227886927471103421 | Valve SteamCMD `app_update 622970 -beta legacy validate` reported fully installed; installed appmanifest confirms exact build, beta and manifest |
| Steam SDK shared depot | Depot 1006 / manifest 4559160656493359681 | Installed server appmanifest; current shared dependency, not historical SDK pinning |
| Server binary | SHA-256 `67f625779f0459625935b9c4a85d26c964c4ea34e61537f911f349b1690f0c2e` | Local file fingerprint; not an independently authenticated release hash |

Local binaries and SteamCMD are ignored under `.local/`; they are not part of the repository or demo package. No original executable, authentication system or anti-cheat file was patched. Server configuration changes are recorded separately from binary changes.

## Static client findings

Run `py scripts/inspect_legacy_client.py F:\Pavlov\depot_555161` (`python3` on Linux with an appropriate path). This only reads the executables and installer, extracting fingerprints and endpoint/property strings. The checked-in metadata is [client-static-2026-11-28.json](evidence/client-static-2026-11-28.json); no executable bytes or credentials are included.

The shipping executable contains:

- `MasterServerURL`, `MasterServerUrl`, `MasterServerSessionId`, `RetrieveMasterServerSessionId`, `FindServer`, `JoinServer`.
- `https://pavlov-ms.vankrupt.com` and routes `/servers/v1/heartbeat`, `/servers/v1/list`.
- Session routes `/sessions/v1/create`, `/sessions/v1/join`, `/sessions/v1/status`, `/sessions/v1/cancel`, `/sessions/v1/server/report`.
- Other versioned server routes and a PlayFab API URL template, whose active roles remain unknown.
- The legacy version-resource template `http://cdn.pavlov-vr.com/version/%s`.

These are **candidates**, not a protocol specification. Strings can be unused or inherited engine code. They do not establish HTTP methods, JSON fields, authentication requirements, cryptographic checks, response semantics, or an exposed override setting. In particular, the presence of `MasterServerURL` does not prove an INI edit can redirect the client.

## First real server startup probe

Environment: Ubuntu 22.04 WSL, normal non-root user. Initial `ldd` reported `libc++.so.1 => not found`. `scripts/prepare-linux-runtime.sh` downloaded Ubuntu's `libc++1-14`, `libc++abi1-14` and `libunwind-14` packages and extracted them under `.local/linux-runtime`; no system packages or global library links were changed.

`scripts/probe-legacy-server.sh` checks for installed build 8076883 and runs the stock executable with a process-local library search path and `-MULTIHOME=127.0.0.1`. The initial probes used a 35-second limit; the script now defaults to 60 seconds, configurable from 20 to 300 seconds. **The requested loopback binding was not honored:** live `ss -lnup` showed UDP `0.0.0.0:7777` and `0.0.0.0:8177` owned by PavlovServer inside WSL. Do not treat this flag as network isolation for this build. No RCON administration was enabled, no router forwarding or firewall settings were changed, and the diagnostic server was stopped. Future probes require a host/network environment intended for game-server testing. The baseline had an empty generated Game.ini.

Observed log evidence:

```text
LogNetVersion: Set ProjectVersion to 0.95.30. Version Checksum will be recalculated on next use.
LogTemp: Warning: SteamGameServer needs a server key to run
LogTemp: SteamGameServer LogOnAnonymous
PavlovOnlineLog: [EOS] Platform created!
PavlovLog: Requstion build version to http://cdn.pavlov-vr.com/version/0.95.30
LogNet: GameNetDriver IpNetDriver_0 IpNetDriver listening on port 7777
PavlovLog: Build version asnwered with Succeeded and code: 404 data: ... NoSuchKey ...
PavlovOnlineLog: [EOS SDK] LogEOSConnect: ConnectClientAuthTask Success
PavlovLog: Steam Servers Connected
LogTemp: Starting Server Status Helper on Port 8177 Server
```

The native `/Game/Maps/ServerIdle` level loaded and engine initialization completed. The old version resource returned HTTP 404; this is a real obsolete-service symptom, **not yet proven to prevent joining**. The server-key warning did not prevent the observed anonymous Steam/EOS initialization; public registration and player authentication remain unverified.

A subsequent probe configured `bEnabled=true`, `MaxPlayers=2`, `bSecured=true`, `bEnableBots=false` and a single native rotation entry `MapRotation=(MapId="datacenter", GameMode="DM")` in the initially empty Game.ini. It loaded `/Game/Maps/datacenter/datacenter`, called `StartPlay`, and listened on game port 7777. In the longer repeat, those events occurred at `2026-11-28 22:12:34 UTC`; socket inspection confirmed the all-interface bindings above. The longer probe ended at its time limit with exit 124, and follow-up process/socket inspection confirmed it had stopped. The metadata and selected logs are in [server-startup-2026-11-28.json](evidence/server-startup-2026-11-28.json). This is **live-tested native-map startup**, not a player match, Workshop loading, or a working community session backend. No server key was fabricated and anti-cheat remained unchanged.

The diagnostic timeout requested shutdown; it ultimately returned 137 after the five-second kill grace. The log showed an outstanding HTTP request to `http://tv.pavlov-vr.com/find/any?dummy=0` during shutdown. This forced diagnostic stop is not evidence of an unprompted server crash or an anti-cheat rejection.

## What a compatible service still requires

### Later real-host reporting progress

The original server's documented RCON interface is now live-tested. On a local WSL run it returned native `datacenter`, zero players, and unknown build ID (the adapter does not invent a BuildID from ServerInfo). A local `RotateMap` command returned success and subsequent ServerInfo reported native `sand`. The Python agent then delivered these real fields to the directory; the anonymous public API reflected the map change, followed by timeout to unknown without enrollment changes or duplicate listings. See [real-directory-pilot-2026-11-28.json](evidence/real-directory-pilot-2026-11-28.json) and [the current hosting guide](host-a-server.md).

This establishes server-side telemetry and native rotation only. No player connected. Empty startup map labels are now normalized to null, preserving unknown rather than making the directory reject them; this is regression-tested, although the exact payload from the earlier HTTP 400 was not captured. A simple GET availability check also reproduced the version-resource 404; the legacy master list URL failed from this host with `_ssl.c:990: The handshake operation timed out`. The read-only results are in [backend-get-2026-11-28.json](evidence/backend-get-2026-11-28.json). Neither result establishes the client/session request contract or proves a replacement backend is complete.

1. Establish a complete playable client and record a real request/response flow from the stock client and server. Capture only owner-controlled traffic and redact tokens from shared evidence.
2. Determine which discovered route family is active in this build, and whether a game-supported endpoint override exists. Do not treat guessed INI keys as working integration.
3. Specify observed discovery, heartbeat and session message contracts; preserve the distinction between directory listing, a real game endpoint, and a successfully authenticated session.
4. Implement and test the observed contracts on an isolated community backend. Do not invent successful responses or mark an authentication exchange as verified without a real client completing it.
5. Validate two licensed clients joining one independently operated server, cold Workshop acquisition and map-change reconnect. Only that closes the playable-revival gate.

The current blockers are the incomplete client, no connected VR tester, no supplied server key, and unknown active message/redirect contracts. Static inspection and a running idle server do not remove these blockers. No need to bypass anti-cheat has been established by the measured startup; it was not the failure seen here.
