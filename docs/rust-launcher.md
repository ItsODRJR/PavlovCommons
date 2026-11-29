# Pavlov Commons 0.5.0 — Rust launcher

Extract the complete ZIP and open **PavlovCommons.exe**. Keep its Tools and WorkshopHistory folders beside it.

**Manage builds** contains the two community-supported choices: Update 28 (recommended default) and Update 22 (classic). This is community support, not publisher endorsement. Each installs into its own folder through Steam's content service. You must own Pavlov. A Steam download/sign-in window appears when needed; scan its QR code using Steam Mobile. Account authentication remains with the Steam download tool. The launcher does not store Steam passwords or emulate ownership.

Every **Install** action first shows an installation-location screen. Choose a library folder on any available drive; the launcher creates a separate `Builds/updateXX/manifest` folder inside it. Update 22 and Update 28 can remain installed together, including on different drives. Manage builds shows each location, and the build selector switches between them. Cancelling the location screen starts no download. The selected location is saved before downloading so an interrupted installation can resume there; it is only labelled installed after verification. Locations that overlap another managed build are rejected.

**Play** offers a compact build list and Launch game or Install from Steam. Manage builds includes an existing-installation picker. Verification runs in the background. Your current Pavlov installation is not used as a download staging folder. Update 28's previously mixed staging folder needs a fresh, separate download; the Rust launcher identifies it as unavailable rather than treating it as installed.

**Maps** opens the full Pavlov Steam Workshop catalog, with 30 maps per page, search, and older versions. My library holds cached and downloaded maps. The left table stays paginated and shows the latest update date. The right inspector shows the current Steam preview, description, tags, author link, publication dates, current upload size, and dated versions. Preview images and current upload metadata may differ from the selected historical revision. Select a map and a dated upload, download it, then choose Use this version. “Closest before release” is a date suggestion, not a compatibility guarantee. A “Locally tested on this build” label comes only from recorded test evidence. Some old uploads are no longer obtainable; the launcher keeps their history without substituting a newer version. Private, removed, or wrong-game items cannot be downloaded as available maps.

For an older selected map, subscribe to the item in Steam once so the game knows its install location. On Play, the launcher backs up the existing local map files and installs the selected downloaded revision into that Workshop location. Steam may later refresh subscribed files; the selected revision is checked and reapplied on the next launcher-managed launch. Original files are kept under the launcher's MapBackups folder. This local version switching is not a Workshop mirror or a redistribution service.

**Servers** offers search, build and reporting filters, sorting, selectable rows, and an inspector. Details appear beside the table in a wide window and below it in a smaller window. It shows each listing's required game version and its reported server build when supplied. A missing server build stays “Version not reported.” Counts use fresh host reports only; unknown counts are not zero. Configured capacity, host reporting, game status, and verified join instructions remain separate. This is the connected directory's reported population, not the total worldwide population of every Pavlov installation.

**Host** creates a named Linux server configuration for either supported build, using your selected downloaded maps. Install server obtains the pinned original server and Steam's Linux redistributable through Steam. Start on this PC uses an existing, unprivileged WSL Linux installation. Stop targets only the owned server process after checking its PID, executable, and process start time. Export Linux setup writes the build and ordered rotation for an independent Linux operator. Publish listing opens the existing community operator desk for draft, preview, publishing, and enrollment; the directory and its Linux agent remain independent services. RCON administration is disabled by default.

Outside players require a reachable host and appropriate game-port routing. The launcher does not change router, VPN, firewall, or anti-cheat settings. A local process starting is shown as a process observation, not a verified playable public server. Some archives contain multiple startup levels or unsupported indexes and require an operator to select the appropriate level using the original game tooling.

## Current verification

- Update 22 and the September 2019 ttt_town revision: one local player joined and moved for at least 30 seconds.
- Update 28 and Cooking: one local player joined and interacted in the map in the preceding launcher test.
- Workshop catalog: real pages 1 and 2 returned different 30-map result sets; Steam reported 3,245 items on 109 pages at the check time.
- Full two-machine matches, TTT rounds, historical-map rotation and reconnect, and public reachability remain unverified.
- The Rust launcher itself does not upgrade these earlier game tests into a new release-wide multiplayer pass.
- Rust hosting lifecycle: an isolated original Update 22 server reached StartPlay on the historical map, then the Rust supervisor stopped its owned native process. This did not involve a player join or an independent second host.

The default addresses retain local development services. For a VPS community, enter its HTTPS directory URL in Settings and choose **Use this community for both builds**. The built-in loopback discovery helper forwards only public listing requests over verified HTTPS. Update 22 uses the native quoted MasterServerUrl; Update 28 retains the existing exact-file-verified separate routing copy, leaving originals and Steam/anti-cheat libraries unchanged. A previous development bridge using port 3107 must be stopped before changing communities. Public joining is unverified until tested with real outside players. See [VPS deployment](vps-deployment.md).

## Build and dependencies

The desktop UI, installation management, verification, search, version selection, map activation, server setup, and local host supervisor are Rust. Steam content downloads use unmodified SteamRE DepotDownloader 3.4.0. Steam version history uses the separately bundled, source-included SteamKit2 helper; its replaceable library and licenses are included. The existing Node directory and outbound Linux agent are preserved rather than migrated or reset.

Build with a current Rust MSVC toolchain:

```powershell
cargo test --manifest-path launcher/Cargo.toml
cargo build --release --manifest-path launcher/Cargo.toml
py scripts/prepare-tool-sources.py
py scripts/package-rust-launcher.py --downloader-dir PATH_TO_VERIFIED_DEPOTDOWNLOADER --history-dir PATH_TO_BUILT_HISTORY_BUNDLE
```

All game binaries, game runtimes, Workshop packages, credentials, local server logs, and databases are excluded from release bundles. This Windows build is unsigned.
