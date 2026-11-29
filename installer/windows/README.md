# Windows community launcher — 0.3.0-community-test

The current entry point is the minimal Install/Launch app with a Maps browser. Selecting a map fetches its public Steam metadata and historical manifest IDs automatically. The build includes a self-contained Windows x64 history helper and its replaceable SteamKit2 library; extract the complete Windows ZIP. No .NET SDK or API key is required on a player's PC.

Build using `installer/windows/build.ps1 -OutputDirectory dist/player-autofetch`, then package with `py scripts/package-release.py --player-dir dist/player-autofetch`. Building requires the installed .NET Framework compiler, a .NET 8 SDK and NuGet access. The helper's SteamKit2 and runtime versions are pinned in its project. Public dependency licenses and corresponding source references are included. The packaging script verifies the helper bundle's file hashes and allows only its specifically named SteamKit2 DLL; game/Workshop/EAC binaries remain excluded.

`--self-test` covers prior setup fixtures plus history merging, identity/completeness checks, and preservation on failed cache replacement. `--workshop-fetch ITEM_ID --history-cache DIRECTORY --output FILE` exercises the same live fetcher as the GUI. The app remains unsigned. Original Update 28 protected-launch and multiplayer release gates are distinct from this endpoint-modified local community experiment.

See `docs/community-player-guide.md` and `docs/workshop-browser.md` for current behavior. The notes below describe the historical 0.2.0 verification wizard, whose UI is no longer the default entry point.

## Historical 0.2.0 preview notes

`PavlovCommonsSetup.exe` is a portable Windows x64 setup/management wizard, compiled with .NET Framework tools. Target Windows 10 22H2 or Windows 11 with the included .NET Framework 4.x runtime. It runs as the current user, not administrator. No Steam/game binaries, runtime installers, Workshop files, Steam login UI or credentials are bundled.

**This is a verification preview, not a playable legacy installer release.** The project has not completed an authenticated legacy client download or established a supported Steam side-by-side launch. The three entry points exist, but Install/Repair prepare and recheck only our management metadata; they do not acquire/copy/replace the game, install unverified prerequisite packages or enable Launch. Import is explicitly inspection-only. That block is intentional and cannot be cleared by file presence or by editing saved readiness state.

## Build and test

From the source checkout in PowerShell:

```powershell
.\installer\windows\build.ps1
.\scripts\release-check.ps1 -RunAutomated
py scripts\package-release.py
```

The build uses `%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe` and system framework assemblies only. No NuGet/npm packages or game files are needed to build the wizard. The exact build verification record is embedded from `config/legacy-build.json`.

The executable is emitted under `dist/player`. `--self-test` runs isolated temporary-folder cancellation, repair, ownership/retention/removal and preservation fixtures; it does not install the game. `--scan --output <new-json-path>` exports a redacted system inspection without opening a window. The GUI also provides Export diagnostics. Inspect exports before sharing, especially if an operator has put private information into a public listing title.

Our mutable state is confined to `%LOCALAPPDATA%\PavlovCommons\PlayerTools`, with an ownership marker. Install writes small staged metadata files and commits a blocked game state. Repair rechecks the machine and restores missing tool metadata. Remove deletes known tool-owned files only; retained settings keep the ownership marker for future repair. Unknown files and every Steam/game installation remain outside removal. The downloaded portable wizard itself remains wherever the user saved it; it was not copied into an installed game directory.

Steam library manifests and the actual depot-staging volume are detected read-only. Junctions are resolved for disk-space inspection but never rewritten. A 65 GB staging budget is conservative headroom, not a measured prerequisite or a claim that this much is strictly required. VC++ registry presence does not establish the complete UE4 bundle, and neither EAC installation nor an operating VR runtime is inferred from file presence.

## Authentication, prerequisites and signing

Steam sign-in, entitlement and Steam Guard stay entirely in official Steam. The wizard can open Steam's own SteamVR installation interface after user consent. The original installscript identifies UE4PrereqSetup_x64.exe and EasyAntiCheat_EOS_Setup.exe; those packages are **not offered for execution** until authenticated source validation and the Steam launch route pass. No alternate installer URL, patched client or EAC/Steam bypass is provided.

The local build is **unsigned** and identifies itself as a preview. Before public distribution, use an organization-controlled Authenticode certificate, SHA-256 signing and a trusted RFC 3161 timestamp service through Windows SDK SignTool. Sign the final EXE first, verify its signature on a clean Windows machine, then regenerate package checksums. Protect signing keys outside the repository/CI logs. Do not publish a claimed verified publisher identity, suppress Windows trust warnings or mark the game playable while the release checklist is blocked. Signing the tools does not verify game compatibility.

See `docs/player-guide.md`, `docs/installer-compatibility.md` and `docs/release-checklist.md` in the source package. The player package contains a copy of this guide and its verification record, not the framework/game installers themselves.

## Multiple game builds

Use the build picker and **Settings & help > Manage game builds** to download separate builds. Update 28 has a pinned manifest. Update 22 now has its pinned manifest and an original-client Launch test after full file verification; community multiplayer compatibility remains unverified. See GAME-BUILDS.md in the player ZIP, or docs/game-builds.md in the source checkout.
