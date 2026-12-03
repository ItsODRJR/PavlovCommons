# Host with Pavlov Commons

There are two ways to host. Use the same signed-in Steam account for both; there is no separate Commons account.

## Quick temporary match: create it in-game

Launch Update 22 or Update 28 through Commons. In Pavlov, create a lobby, choose the map and game mode, and press Start. An available community worker hosts the match. No game-server installation or router forwarding is needed on your PC. Both builds currently host physically in America, including when another region preference is selected.

The game shows server preparation and map progress. Downloading a new map can take longer than reusing a cached map. Cancel stops your pending request; interrupted cancellation is retried for that exact request. Played, empty lobbies close after a short grace period. A full worker pool gives a bounded waiting period rather than starting unlimited processes.

When the creator leaves, coordinator control passes to another admitted participant while the dedicated worker stays running. Native Steam lobby leadership, reconnect and complete multiplayer behavior remain part of the beta playtest. This is not player-PC game-state migration.

## Your dedicated server: manage it in Host

Choose **Host → Create server**. Pick the build and server name, then add a map and its exact upload from Maps. Choose the appropriate mode for that map. Install the matching Linux server build, then Start it. Windows hosting uses WSL; Steam decides which downloads require an owning account and Steam Guard.

Use **Console** to see this server's log. Stop the server before editing its build or map. Existing build installations and downloaded map versions are kept. Export Linux setup to move the game host to a Linux machine; private host authorization is configured separately.

Multi-map rotation drafts can be saved and reordered, but automatic travel through pinned historical revisions remains gated until verified. Use one map for beta hosting; changing a saved selection is not proof that the original game supports every map/mode combination.

### Automatic relay

The dedicated game still runs on your PC or Linux host. Only game/status UDP traffic goes through the community relay using an outbound authenticated tunnel. It is not a general-purpose VPN. No home-router port forwarding is needed. Complete private host setup through your signed-in Steam account; **Public listing can stay off**.

A connected relay means the tunnel is available; it does not establish that the game finished loading or an outside player joined. The Host card distinguishes a connected relay, connecting state and a failure. Relay failure never silently switches to your home public address.

### Direct connection

The game runs on your own host and players connect to its public IPv4. Forward UDP for the chosen game port and the port **400 higher** to the machine running it. For example, 7777 and 8177. Allow them in the relevant host/provider firewall. Do not forward RCON or private administration ports.

If your internet provider uses carrier-grade NAT, ordinary router forwarding may not make you reachable; use Automatic relay or a suitable public Linux host. Test with a player on another network.

## Public listing and privacy

The **Public listing** checkbox controls directory visibility, separately from whether your dedicated server or relay runs. Turn it on when you want the server listed, and use **Server page** after publication. Turn it off to hide the listing while keeping its enrollment and relay.

Direct listings expose the game host's public address. Relay listings use the relay endpoint. Private relay records are excluded from public lists, but someone who knows the relay address can still try to reach it; game authentication remains necessary.

**More → Revoke host authorization** stops that enrollment's relay authorization and hides its listing. **Remove** removes the saved local profile after confirmation, while downloaded game/map files remain. Unpublish first if you do not want the directory record visible.

## If something fails

For a temporary lobby, use the in-game error/progress message and Cancel before retrying. For a dedicated server, open Console and check whether the game actually loaded the intended map. In **Settings → Help and troubleshooting**, save a support report for build, Steam and community checks. It excludes raw logs, local paths, addresses and account credentials and uploads nothing.

Report the build, map upload and what happened in [Discord](https://discord.gg/MkKGgjwZpj). A Workshop upload must match the original engine and its supported mode. Automatic downloading cannot make an incompatible map work.

[Linux enrollment](operator-setup.md) · [Relay administration](relay-hosting.md) · [Growing community workers](worker-pools.md)
