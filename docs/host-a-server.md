# Host a game server

You run your own game server and connect it to a community directory. Ask the community for its address and an operator account; public account registration may be closed. You do not need to host the central directory yourself.

## Set up your server

1. In the launcher, choose **Update 28** or **Update 22**. Players need the same game build as your server.
2. In **Maps**, download and select the map versions you want to use. Historical uploads may need testing on your chosen build. Use the same revisions on the server and players' installations.
3. Open **Host**, choose **Create server**, and enter a name, player limit, and game port. Selected downloaded maps become the rotation. With no selected maps, the setup uses Datacenter.
4. Choose **Install server** and complete Steam sign-in if requested.
5. On Windows, **Start on this PC** requires an existing Linux installation through WSL. For a separate Linux machine, choose **Export Linux setup** and follow the exported instructions.

The app does not install WSL or configure your router automatically. Internet players need a reachable public game address and the ports required by the selected original server. If your connection uses carrier-grade NAT, a router port-forward alone may not provide that reachability; ask your provider or use a suitable Linux host.

## Let players find it

Choose **Publish listing** to open your community's operator desk. Sign in, register the server with the correct build and public address, add your map rotation, preview, and publish it.

Enroll the host's status helper using [the Linux enrollment instructions](operator-setup.md). This lets the listing show recent status reports. Keep the enrollment token private. Published map rotations describe what you intend to run; configure the real server to use those same maps.

Public in-game listings currently require a public IPv4 address. A running process or a visible listing does not prove outside players can join. Test with someone on another internet connection before inviting a larger group.

## Invite players

Give players your community address and server name. They should use the matching game build and map revision in the launcher. Some historical maps require a Steam subscription before the game can locate them; see [the launcher guide](rust-launcher.md).

Full public matches and historical TTT round behavior are still being verified. If something fails, tell the community which build and map version you used and what happened, without sharing passwords or tokens.

For Linux command-line setup, the older [guided host tools](host-tools.md) currently target Update 28. Use the launcher's exported setup for the build you selected.
