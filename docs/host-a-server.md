# Host a game server

You run your own game server and connect it to a community directory. Publishing a server running on this PC uses Steam sign-in; there is no separate Commons account to create. You do not need to host the central directory yourself.

## Set up your server

1. Open **Host → Create server**, or choose **Edit** on an existing stopped server.
2. Set the name, game build, player limit and port. Update 22 and Update 28 use separate server installation folders; switching back reuses the earlier files.
3. Choose **Add map** to pick a downloaded map version. If you need a map, choose **Find and download maps** or **Browse Workshop**. Search, select an upload date, download it, then choose **Add to server rotation** to return to your server draft.
4. Use **Change** to replace a map or its version, **↑ / ↓** to reorder, and **Remove** to take an entry out. The first entry is the starting map. The same map may appear again in a rotation, but a rotation cannot contain different versions of the same Workshop item.
5. Leave **Game mode** on **Map default** for maps that contain their own game mode, such as historical custom TTT. Select another mode only if the map supports it. With no maps selected, the server uses Datacenter deathmatch.
6. Choose **Save server**, then **Install server** if needed. **Start on this PC** applies the selected rotation before starting the server. Stop the server before editing its build or maps. Choose **Console** on the server card to see live output and startup errors; **Open log folder** gives you the saved files.
7. Windows hosting requires an existing Linux installation through WSL with Python 3. For a separate Linux machine, choose **Export Linux setup** and follow the exported instructions.

Start with **one selected map version**. Multi-map drafts can be saved, but starting/exporting them is gated while pinned map-change behavior is verified. Update 22 starts the preinstalled selected level directly with native automatic rotation disabled. Update 28 uses its native local Workshop-cache interface to avoid replacing the selection with today's Steam upload. That cache listens only inside Linux on `127.0.0.1:6700`; do not forward it. One Update 28 pinned-map host per Linux network namespace is currently supported. These startup paths do not establish map/build compatibility; players still obtain their matching map revision through Steam.

**Remove** on a server card removes that saved server from the launcher after confirmation. Downloaded files stay on disk, and a published directory listing must be unpublished separately. Removing a map from the rotation does not remove it from your Workshop library.

The app does not install WSL or configure your router automatically. Internet players need a reachable public game address and the ports required by the selected original server. If your connection uses carrier-grade NAT, a router port-forward alone may not provide that reachability; ask your provider or use a suitable Linux host.

On Windows, version 0.7.2 forwards your selected game UDP port and the port 400 higher into the WSL server while it runs. **Console** shows packets sent and replies received. When playing on the same PC, your own active listing automatically uses a local route in the game's discovery response; other players continue to receive your public address. Automatic relay sends this traffic through the community VPS without home-router forwarding. Direct mode still requires Windows firewall permissions and router forwarding. An outside-player test is required for either mode. The app does not change those settings or forward RCON.

## Let players find it

Choose **Publish listing**, sign in with Steam in the browser, review the server name, build, maps and detected public IP address, then press **Publish**. A name filter and per-profile listing limit apply. Your public Steam profile is linked to the listing; your private Steam login name and download session stay on your PC. Download QR sign-in does not prove your identity to the directory, so publishing uses Steam's browser sign-in separately.

The address comes from the game host PC's connection to the directory. Use this automatic flow for a server on that same PC, not a remote Linux export. VPN exits and carrier-grade NAT can make that address unsuitable for incoming players. The review page explicitly tells you that publishing makes the address public. Seeing an IP does not verify that game UDP ports are forwarded.

The launcher stores one server-scoped reporting credential locally and keeps the listing and credential when you republish. After updating the launcher, restart a server that was started by an older launcher so it can send the new background reports. Version 0.7.1 observes this server process and its current log segment to report map startup, crashes and shutdown. Player counts stay unknown without a supported player-count interface. These reports do not verify outside connectivity. **Unpublish** hides the listing while keeping the server, rotation and credential.

A community directory needs version 0.7.0 or later for this flow. Profile names use the directory operator's Steam Web API key; without it, the verified SteamID and profile link remain available with a generic public label. A name filter is a moderation baseline and can be extended by the community operator.

For a separate Linux host, [Linux enrollment](operator-setup.md) remains available through the community operator desk. The directory never receives your local RCON password.

Public in-game listings currently require a public IPv4 address. A running process or a visible listing does not prove outside players can join. Test with someone on another internet connection before inviting a larger group.

## Invite players

Give players your community address and server name. They should use the matching game build and map revision in the launcher. Some historical maps require a Steam subscription before the game can locate them; see [the launcher guide](rust-launcher.md).

Full public matches and historical TTT round behavior are still being verified. If something fails, tell the community which build and map version you used and what happened, without sharing passwords or tokens.

For Linux command-line setup, the older [guided host tools](host-tools.md) currently target Update 28. Use the launcher's exported setup for the build you selected.

## Connection choice

New servers use **Automatic relay**. Your community must first enable its relay; see [relay hosting](relay-hosting.md). Existing servers stay in **Direct connection**, and you can choose either mode in the server editor. Save and restart after changing the mode. Relay outages never silently switch your listing to your home IP.
