# Pavlov Commons

> **Very new project — work in progress.** Pavlov Commons is in early development. Expect bugs, incomplete features, and changes as we build and test it together.

We're looking to grow a community of people interested in classic Pavlov: players, testers, server hosts, map creators, and developers are all welcome. Follow development, share ideas, help test, or just come hang out in our [Discord community](https://discord.gg/MkKGgjwZpj).

An independent, community-operated network for original **Pavlov PCVR Update 28** (recommended) and **Update 22** (classic). Players install separate Steam-owned builds, browse Workshop maps and historical uploads, and find independently hosted servers. Operators keep control of their own Linux game servers.

**Experimental community release.** One-player local joining/movement has been tested on Update 22 with September 2019 ttt_town, and joining/interaction on Update 28 with Cooking. Full TTT rounds, outside-network two-player matches, and rotation/reconnect are **not verified**. This project is not affiliated with Vankrupt Games or Valve. It does not include games, Workshop packages, a Steam emulator, anti-cheat bypass, rankings or matchmaking.

## Get the Windows app

Download the complete Windows ZIP from [Releases](https://github.com/ItsODRJR/PavlovCommons/releases), extract it, and open **PavlovCommons.exe**. Keep the Tools, WorkshopHistory and license/source folders beside it. This is a portable, unsigned Windows x64 application; no administrator installation is required. Game downloads require ownership and Steam sign-in through the separate original Steam download tool. Never download game/map packages from a third-party release claiming to be ours.

- Install Update 22 and 28 into separate folders on the same or different drives.
- Browse the full paginated Steam Workshop catalog; inspect current pictures/metadata and dated uploads. Dates suggest compatibility; they do not prove it.
- Select a historical map revision obtained from Steam. Subscribe once in Steam so the game knows the map location; the launcher backs up and applies your selected local revision.
- Browse/filter servers with separate game build, reported/configured server version, player counts and reporting state. Unknown values remain unknown.
- Create Linux game-server configurations and export setup for operators. The directory does not get remote administration access.

Read [the launcher guide](docs/rust-launcher.md). Public community HTTPS URLs are configured in Settings; the launcher uses a loopback-only discovery helper for legacy clients. Discovery forwarding is tested at protocol level, not a new public-match guarantee.

## Host the directory on Ubuntu

Follow [VPS deployment](docs/vps-deployment.md). It provides a Caddy HTTPS proxy, restricted systemd service, private persistent SQLite storage, closed production signup, offline operator creation and consistent backups. The VPS hosts the website/API and read-only discovery routes, not game binaries or Workshop content. Use [the ready-to-paste VPS Codex prompt](docs/VPS-CODEX-PROMPT.md) for guided deployment.

Game hosts enroll using [Linux operator setup](docs/operator-setup.md); the agent makes outbound HTTPS reports with one server-scoped credential. Local RCON credentials remain on the game host. Listings keep stable URLs and rotations through address changes and restarts. Public native discovery requires public IPv4 game addresses and fresh reports, and excludes simulator/private-network listings.

See [SECURITY.md](SECURITY.md): these controls reduce risk; this project has not undergone an external security audit. Keep operator onboarding restricted during the pilot.

## Local demo and tests

Node 22.13+ (maintained 24 LTS preferred), Python 3.10+, no npm runtime dependencies:

```sh
npm test
python3 -m unittest discover -s test -p 'test_*.py'
node scripts/demo.mjs --check
node scripts/clean-checkout.mjs
```

On Windows use `npm.cmd` and `py` if needed. `npm run demo` leaves a labelled simulator directory running with a temporary account/listing. Simulator evidence counts only for directory lifecycle behavior.

For a persistent **local development** directory run `npm start` and visit http://127.0.0.1:3000/operator. Development signup is available; production signup is closed by default. Never expose development mode or the loopback protocol probe scripts to the internet.

Build the native Rust desktop app on Windows with a current MSVC Rust toolchain:

```powershell
cargo test --locked --manifest-path launcher/Cargo.toml
cargo build --locked --release --manifest-path launcher/Cargo.toml
```

Packaging instructions and separate-tool licensing are in [the launcher guide](docs/rust-launcher.md). Original project source is [MIT licensed](LICENSE); independent tools retain their own licenses and corresponding-source requirements. Release bundles contain notices and the matching tool source, never game binaries, map packages, databases or credentials.

## Components and evidence

| Component | Role |
|---|---|
| `launcher/` | Rust desktop app, installations, Workshop library, local Linux hosting and HTTPS discovery helper |
| `server.mjs`, `lib/`, `public/` | Directory/operator UI, scoped enrollment, read-only discovery and SQLite persistence |
| `agent/`, `hosttools/` | Outbound reporting and independent Linux operator tooling |
| `deploy/` | Ubuntu service, HTTPS and environment templates |
| `scripts/`, `test/` | Reproducible demos, packaging, diagnostics and tests |
| `installer/windows/` | Historical C# playtest tooling; the current desktop app is Rust |

[Compatibility overview](docs/compatibility.md), [Update 22 map tests](docs/update22-ttt-server.md), and [dated evidence](docs/evidence/) preserve the scope and errors of each test. Older reports describe their original test state and may be superseded by later evidence. A reporting agent, running process, visible server row, map loading and a complete playable round are separate capabilities.
