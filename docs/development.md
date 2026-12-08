# Development and maintenance

This guide is for contributors and people maintaining the directory service. Players can use the [Windows release](https://github.com/ItsODRJR/PavlovCommons/releases); game hosts should start with [host a game server](host-a-server.md).

For the central directory, use [Ubuntu VPS deployment](vps-deployment.md) and review [the security policy](../SECURITY.md). Game hosts connecting to an existing community do not need to deploy the directory themselves.

## Source branches

`main` contains the integrated launcher, directory, native lobby and relay work. Start new feature branches from `main`; release tags keep their original commits.

For an existing development or VPS checkout, review any local changes, then use `git fetch origin`, `git switch main` and `git pull --ff-only`. Existing game installations, private configuration and databases must stay outside tracked source. Changing the checkout does not deploy files or restart running services; follow the deployment guide for that step.

## Run the demo and tests

Node 22.13+ (maintained 24 LTS preferred), Python 3.10+, no npm runtime dependencies:

```sh
npm test
python3 -m unittest discover -s test -p 'test_*.py'
node scripts/demo.mjs --check
node scripts/clean-checkout.mjs
```

On Windows use `npm.cmd` and `py` if needed. `npm run demo` leaves a labelled simulator directory running with a temporary account/listing. Simulator evidence counts only for directory lifecycle behavior.

For a persistent **local development** directory run `npm start` and visit http://127.0.0.1:3000/operator. Development signup is available; production signup is closed by default. Never expose development mode or the loopback protocol probe scripts to the internet.

## Build and package the desktop app

The desktop UI, installation management, verification, search, version selection, map activation, server setup, and local host supervisor are Rust. Steam content downloads use unmodified SteamRE DepotDownloader 3.4.0. Steam version history uses the separately bundled, source-included SteamKit2 helper; its replaceable library and licenses are included. The existing Node directory and outbound Linux agent are preserved rather than migrated or reset.

Build with a current Rust MSVC toolchain:

```powershell
cargo test --manifest-path launcher/Cargo.toml
cargo build --release --manifest-path launcher/Cargo.toml
powershell -NoProfile -File scripts/workshop-history/build.ps1
py scripts/prepare-tool-sources.py
py scripts/package-rust-launcher.py --downloader-dir PATH_TO_VERIFIED_DEPOTDOWNLOADER
```

All game binaries, game runtimes, Workshop packages, credentials, local server logs, and databases are excluded from release bundles. This Windows build is unsigned.

## Components and evidence

| Component | Role |
|---|---|
| `launcher/` | Rust desktop app, installations, Workshop library, local Linux hosting and HTTPS discovery helper |
| `server.mjs`, `lib/`, `public/` | Directory/operator UI, scoped enrollment, read-only discovery and SQLite persistence |
| `agent/`, `hosttools/` | Outbound reporting and independent Linux operator tooling |
| `relay-core/` | TLS-authenticated QUIC transport and standalone Ubuntu relay/host command |
| `deploy/` | Ubuntu service, HTTPS and environment templates |
| `scripts/`, `test/` | Maintained packaging, deployment utilities and regression checks; see the [script guide](../scripts/README.md) |
| `scripts/workshop-history/` | Small Steam metadata helper and its required license notices |

[Compatibility overview](compatibility.md), [Update 22 map tests](update22-ttt-server.md), and [dated evidence](evidence/) preserve the scope and errors of each test. Older reports describe their original test state and may be superseded by later evidence. A reporting agent, running process, visible server row, map loading and a complete playable round are separate capabilities.

## Diagnostic developer build

The distributed player EXE omits diagnostic commands and host-pilot code. To run the developer checks explicitly, build with `--features developer-tools`, for example:

```powershell
cargo run --manifest-path launcher/Cargo.toml --features developer-tools -- --check-live report.json
```

Ordinary downloads use the default features and do not include these commands. Rust unit tests are compiled separately with `cargo test`. Integrity checks for installed game files and HTTPS community discovery remain part of the regular app.

For the isolated simulated-game transport demo, run `cargo test --locked --manifest-path relay-core/Cargo.toml` and `node scripts/relay-demo.mjs --check`. See [relay hosting](relay-hosting.md) and its [dated evidence](evidence/automatic-relay-2026-11-29.json).

Upload only the Windows app ZIP as a release asset. GitHub already supplies source downloads for the release tag; do not upload a duplicate source ZIP or a separate checksum file. Bundled third-party sources and license notices stay inside the Windows ZIP.

The Windows ZIP root contains `PavlovCommons.exe`, `Tools/`, `WorkshopHistory/` and `Licenses/`. Documentation stays on GitHub; license notices and corresponding tool sources are grouped under `Licenses/`. The package does not include a file-inventory JSON.

Native in-game lobby hosting uses the [authenticated gateway and worker setup](production-native-lobbies.md). The [isolated developer pilot](native-lobby-pilot.md) remains available for protocol testing with `node scripts/native-session-pilot.mjs --check`. Local tool checks do not establish outside-player gameplay compatibility.

## Repository contents

Keep buildable source, tests, deployment templates, required tool licenses, supported-build manifests and reviewed compatibility evidence in Git. Build products, downloads, game content, databases, local host settings, caches and diagnostic dumps belong in the ignored `dist/`, `.local/`, `data/` or `reports/` folders. Do not ignore whole source or test directories to make the repository look smaller.

The retired C# desktop installer, local pilot setup, executable inspection tools, incomplete development ZIP packager and unused historical reports are available in Git history and earlier release tags. The current app is `launcher/`; the separate Workshop metadata helper remains under `scripts/workshop-history/`.
