# Host a game server

You run your own game server and connect it to a community directory. Ask the community for its address and an operator account; public account registration may be closed. You do not need to host the central directory yourself.

## Set up your server

1. Open **Host → Create server**, or choose **Edit** on an existing stopped server.
2. Set the name, game build, player limit and port. Update 22 and Update 28 use separate server installation folders; switching back reuses the earlier files.
3. Choose **Add map** to pick a downloaded map version. If you need a map, choose **Find and download maps** or **Browse Workshop**. Search, select an upload date, download it, then choose **Add to server rotation** to return to your server draft.
4. Use **Change** to replace a map or its version, **↑ / ↓** to reorder, and **Remove** to take an entry out. The first entry is the starting map. The same map may appear again in a rotation, but a rotation cannot contain different versions of the same Workshop item.
5. Leave **Game mode** on **Map default** for maps that contain their own game mode, such as historical custom TTT. Select another mode only if the map supports it. With no maps selected, the server uses Datacenter deathmatch.
6. Choose **Save server**, then **Install server** if needed. **Start on this PC** applies the selected rotation before starting the server. Stop the server before editing its build or maps. Choose **Console** on the server card to see live output and startup errors; **Open log folder** gives you the saved files.
7. Windows hosting requires an existing Linux installation through WSL. For a separate Linux machine, choose **Export Linux setup** and follow the exported instructions.

**Remove** on a server card removes that saved server from the launcher after confirmation. Downloaded files stay on disk, and a published directory listing must be unpublished separately. Removing a map from the rotation does not remove it from your Workshop library.

The app does not install WSL or configure your router automatically. Internet players need a reachable public game address and the ports required by the selected original server. If your connection uses carrier-grade NAT, a router port-forward alone may not provide that reachability; ask your provider or use a suitable Linux host.

## Let players find it

Choose **Publish listing** to open your community's operator desk. Sign in, register the server with the correct build and public address, add your map rotation, preview, and publish it.

Enroll the host's status helper using [the Linux enrollment instructions](operator-setup.md). This lets the listing show recent status reports. Keep the enrollment token private. Published map rotations describe what you intend to run; configure the real server to use those same maps.

Public in-game listings currently require a public IPv4 address. A running process or a visible listing does not prove outside players can join. Test with someone on another internet connection before inviting a larger group.

## Invite players

Give players your community address and server name. They should use the matching game build and map revision in the launcher. Some historical maps require a Steam subscription before the game can locate them; see [the launcher guide](rust-launcher.md).

Full public matches and historical TTT round behavior are still being verified. If something fails, tell the community which build and map version you used and what happened, without sharing passwords or tokens.

For Linux command-line setup, the older [guided host tools](host-tools.md) currently target Update 28. Use the launcher's exported setup for the build you selected.
