# Game builds

Select **Update 21**, **Update 22** or **Update 28** in the launcher. The selection and each build's folder are saved independently. Choosing a folder checks the selected build's executable fingerprint; the app does not identify builds merely by filenames.

## Update 22

The catalog pins app 555160, depot 555161, manifest **5248439082244650066**, the public entry seen November 5, 2019 at 01:45:02 UTC (November 4 Central). The user's Steam console completed an authenticated download. Steam's cached decrypted manifest supplies the inventory in `config/update22-client-manifest.json`: 117 files plus 54 directories, totaling 20,646,586,722 installed bytes. The console's 9,127 MB figure describes compressed downloading.

**Verify files** checks every listed size and SHA1, plus the expected executable and original Steam DLL SHA256. Extra game packs in Pavlov/Content/Paks are refused. An altered or mixed folder cannot pass this check. After verification, **Launch test** runs the original client executable in its Win64 directory with the real Steam app context and starts SteamVR. It does not modify the Update 22 executable, replace Steam libraries, or route Update 22 to the community master. Community discovery, joining, anti-cheat protected sessions and 2019 map compatibility remain unverified. A launched process alone is not a successful playtest.

A verification receipt is required for the launch button. Each subsequent launch rechecks the executable, Steam DLL, inventory sizes and extra packs. Use Verify files again to rehash the entire installation.

## Update 28

Update 28 retains its existing local community connection and separate preparation checks. The launcher now checks its executable fingerprint before showing Ready. A stale community executable left in an Update 22 folder cannot make that folder ready for Update 28. Install with no suitable folder opens the build manager, whose downloads use isolated folders.

## Downloads

Open **Settings & help > Manage game builds**. Select an original [SteamRE DepotDownloader](https://github.com/SteamRE/DepotDownloader/releases) when requested. Sign-in happens in its own QR window. Downloads pin the selected manifest, use a separate login ID and request validation. The launcher does not collect credentials.

Downloads use `%LOCALAPPDATA%/PavlovCommons/GameBuilds/<build>/<manifest>/<unique-attempt>`. Partial attempts remain separate and are not marked installed. **Choose game folder** can register an existing download for the selected build. SteamDB history is a manual reference link; the launcher does not scrape it. The package contains metadata and tools, not game or Workshop binaries.

## Steam console caution

Steam console downloads reuse `steamapps/content/app_555160/depot_555161` across manifests. The user's first Update 22 download overlaid an existing Update 28 folder. Thirteen files had wrong sizes for Update 22, and additional Update 28 packs remained. That mixed folder was preserved as `depot_555161-mixed-backup-20261128` under the same Steam content parent. A fresh signed-in Steam download repaired the source; no files in the mixed backup were deleted. The old Update 28 install needs a separate clean download before it can be used again.

## Update 21

Update 21 is pinned to client manifest 2742163726686533655 (August 21, 2019) and has its own installed folder and verification receipt. The owner-authenticated Steam download has 118 files, totaling 12,165,073,380 installed bytes. Every size and SHA1 matched the cached Steam manifest. The launcher uses this build's own executable/Steam DLL fingerprints and embedded inventory; it cannot fall through to the Update 28 launch route. The selection persists by build key rather than assuming there are two dropdown entries.

Update 21 is an original-client launch test, with community integration and joins unverified. The September 2019 TTT script emitted the same empty-weapon-array error on its matching server. See docs/update21-ttt-server.md in the source checkout. This does not establish that every map is incompatible or prove the whole game is permanently stalled.
