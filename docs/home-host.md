# First public pilot on this Windows PC

## What works now

Original Linux server build 8076883 starts under Ubuntu 22.04 WSL. Local RCON reports the actual native map and player count. A local operator `RotateMap` request changed Datacenter to Sand; a subsequent ServerInfo response confirmed Sand. The real-server directory pilot reads this interface through the Python agent, publishes actual telemetry, then checks expiry. It never substitutes simulator traffic for failed real RCON.

This does not yet mean an outside player can join. A real VR client and a verified join path are still required. The existing client download on F: is incomplete after a disk-full error; no headset is currently connected. Workshop items remain listed-only until individually loaded in a real test. In particular, the checked Steam page for Laser Tag Small flags it as removed/incompatible; do not treat that example as a vetted playable map.

## Reproduce the real-server reporting pilot

From the repository root, inside Ubuntu WSL or a Linux test host:

1. Install the original server through Valve SteamCMD into `.local/legacy-server`, using app 622970 and the `legacy` beta. Validate that the installed appmanifest says build **8076883**, depot 622971 manifest **6227886927471103421**. Do not substitute the current public server branch. A normal Linux SteamCMD invocation is `steamcmd +force_install_dir <absolute-path> +login anonymous +app_update 622970 -beta legacy validate +quit`.
2. Run `sh scripts/prepare-linux-runtime.sh` on Ubuntu 22.04 to extract the needed C++ libraries locally, or install the matching runtime through your host's normal package management.
3. Run `python3 scripts/prepare-local-pilot.py`. It creates only the native Datacenter/Sand test rotation and a local RCON secret. Existing non-pilot operator settings are not overwritten. RCON is port **19100**; never forward it to the internet.
4. With Node 22.13+ available, run `npm run pilot:local -- --start-server --rotate-native`. On this machine a locally extracted runtime is also available: `.local/linux-node/node-v22.14.0-linux-x64/bin/node scripts/pilot-directory.mjs --start-server --rotate-native`. `scripts/prepare-linux-node.sh` can reproduce that optional development runtime.

The finite pilot owns and stops its game/directory processes. It waits for a nonempty real map report, reuses persistent state under `.local/pilot`, performs one native map change, checks the anonymous public API, and verifies timeout to unknown. Reruns reuse the listing and enrollment file. State includes secrets and is ignored by Git. A failed authentication or missing real server causes a failure, not a simulator fallback. The first pilot attempt returned unknown after its separately timed game process had stopped. A later attempt returned HTTP 400 during startup; the rejected payload was not captured, so the exact cause is unconfirmed. Inspection found that an empty map label could trigger this validation failure; that gap is now fixed and regression-tested. With the readiness wait and normalization in place, the pilot passed.

On this already prepared PC, run the complete finite pilot from PowerShell in the repository directory:

```powershell
wsl -d Ubuntu-22.04 --cd "$PWD" -- .local/linux-node/node-v22.14.0-linux-x64/bin/node scripts/pilot-directory.mjs --start-server --rotate-native
```

For a sustained local game process, run `sh scripts/run-legacy-server.sh` in the repository root. This is a game process wrapper, not a verified public-hosting switch. Keep the existing agent service separate; use its RCON mode only after the local RCON check passes. The wrapper and pilot guard against starting a conflicting second game instance.

## Measured home networking

Read-only diagnostics on 2026-11-28 found:

| Layer | Observed state | Remaining work |
| --- | --- | --- |
| Windows | Windows 11 Pro, WSL 3.0.5 | Supported platform for considering mirrored networking |
| WSL | NAT mode, private virtual-subnet address | Establish UDP delivery between the LAN and WSL |
| Home LAN | Ethernet via the home router | Reserve a stable host LAN address before router forwarding |
| Outbound route | ProtonVPN interface | Choose and validate a game-server return path; home-router forwarding alone is insufficient evidence |
| Game | UDP 7777 and 8177 bound inside WSL | Verify packets from another LAN device, then a separate external network |
| RCON | Local diagnostic TCP 19100 | Keep inaccessible from LAN/WAN; do not include it in game port-forward rules |
| Public address / ISP NAT | Not verified | Compare router WAN address with the intended public endpoint; determine whether ISP CGNAT prevents inbound hosting |

`scripts/diagnose-home.ps1` records these local facts into `.local/home-network.json` without changing network state. It does not claim internet reachability. Exact local addresses remain in the ignored snapshot because virtual addresses may change.

Microsoft documents [WSL NAT and mirrored networking](https://learn.microsoft.com/en-us/windows/wsl/networking). Ordinary `netsh interface portproxy` is TCP-based and cannot carry the observed UDP game sockets. A proposed `[wsl2] networkingMode=mirrored` file is staged at `.local/wslconfig.proposed` when there is no existing user config. It has **not** been applied: changing this setting requires restarting WSL and can interrupt other Linux workloads. Preserve the existing config if one exists, and evaluate the VPN/Hyper-V firewall behavior before enabling outside traffic. Mirrored mode by itself does not prove game reachability.

Proton documents [VPN port forwarding](https://protonvpn.com/support/port-forwarding), including its plan/server requirements and dynamically assigned port. An active VPN is not evidence that the game's two-port path is forwarded. No VPN disconnect, routing exception, router rule, firewall opening, WSL mode change or public listing with a join link was applied during this work.

## Ordered public acceptance test

1. Complete and validate the licensed original client on a drive with enough staging space. Confirm a normal VR launch before changing any client networking behavior.
2. Start this exact server build on native Datacenter with real telemetry. Keep its separate game-server registration key on the host; the directory does not need it. No original-build key or public registration has been verified yet.
3. Establish the selected home/VPN return route and LAN-to-WSL UDP path. Allow only the required game traffic, leaving RCON and the private operator directory outside router forwarding.
4. Verify LAN reachability and the actual join method with a second PC. Then test from outside the home network; a successful TCP port-check website cannot establish this UDP game path.
5. Only after a real connection succeeds, publish the measured address and exact build-scoped join instructions through the compatibility review gate.
6. Select accessible original Steam Workshop items. Record server acquisition and actual map load, then test a cold player, two players in one match and reconnect after a Workshop map change. Do not bypass removed/private-item access restrictions or redistribute map files.

Until these steps pass, the game can be running locally while public joining correctly remains blocked. A local WSL test is not the two-independent-host release gate, and a native map change is not the Workshop/player reconnect gate.
