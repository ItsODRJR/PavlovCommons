<p><img src="public/brand/artwork.png" width="180" alt="Pavlov Commons" /></p>

# Pavlov Commons

A community launcher for classic **Pavlov PCVR Update 28** and **Update 22**. Install different builds, browse Workshop maps and older versions, and find community-hosted servers.

> **Very new project — work in progress.** Expect bugs, incomplete features, and changes. Public multiplayer, complete TTT rounds, and reconnecting after map changes are still being tested.

## Play

[**Download the Windows app**](https://github.com/ItsODRJR/PavlovCommons/releases)

1. Extract the entire ZIP and open **PavlovCommons.exe**. Choose **Install launcher** for a permanent shortcut, or keep it portable.
2. Choose Update 28 (recommended) or Update 22 (classic), then install or select your existing build.
3. Keep Steam open, connect your Steam account, and launch the build. In-game **Create Lobby → Start** creates a temporary community-hosted match. Or use **Servers → Prepare & play** to join a listed server.

You need to own Pavlov on Steam and have SteamVR and a compatible headset. The Windows app is currently unsigned. Games and maps download through Steam.

[Launcher guide](docs/rust-launcher.md)

## Host a game server

Use **Host** in the launcher to choose a build, configure your server, and add maps. You can run it on your own computer with Linux/WSL or export the setup to a Linux host. The launcher connects through your signed-in Steam app and remembers your account. The same account is used to publish a local server, with no separate Commons account. The community directory must support Steam publishing.

Temporary in-game lobbies use community game workers. Dedicated servers in **Host** run on your own PC/Linux machine and can use **Automatic relay** through the community VPS, or **Direct connection** with your own public IP and port forwarding. Public listing is optional for relay hosting. [Relay setup](docs/relay-hosting.md).

[**Game-server hosting guide**](docs/host-a-server.md)

## Join the community

We're looking to grow a community of players, testers, server hosts, map creators, and developers interested in classic Pavlov. Share ideas, help test, or just come hang out.

[**Join our Discord**](https://discord.gg/MkKGgjwZpj)

---

Independent community project, not affiliated with Vankrupt Games or Valve. [MIT license](LICENSE) · [Contributing and development](docs/development.md)
