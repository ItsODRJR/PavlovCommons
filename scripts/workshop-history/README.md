# Workshop content history

Read-only metadata helper using SteamKit2 3.5.0, pinned through NuGet. Building requires the .NET 8 SDK. The launcher bundles a self-contained Windows x64 build with runtime 8.0.34; players need no separate SDK/runtime install. It logs on anonymously and asks `PublishedFile.GetChangeHistory` over the Steam client connection. It does not read a signed-in user's credentials, use browser cookies, or modify the game. Steam access decisions still apply.

Build the redistributable helper and its required notices independently of the desktop app:

```powershell
powershell -NoProfile -File scripts/workshop-history/build.ps1
```

The output is ignored under `dist/workshop-history/`; the Rust packaging script uses it by default. Keep the `licenses/` directory and `HISTORY-NOTICES.txt` in source.

For a direct metadata lookup from the repository root:

```powershell
dotnet run --project scripts/workshop-history -- 1773275497 .local/ttt-town-history.json
```

The JSON contains only whitelisted public metadata. IDs are strings. A returned historical `manifestId` can be meaningful even when `savedSnapshot` is false. Skip zero, missing and `18446744073709551615` (Steam's invalid sentinel). The helper paginates in batches of 100 and marks results complete only when the reported total is reached. It enforces a 2,000-entry limit and 65-second overall deadline; incomplete results have a nonzero exit code. The launcher validates before atomically updating its cache, and retains saved choices and receipts on failure.

The exact ttt_town September 2019 manifest is `5120556982375226963`, also used by the author's May 2020 revert. Live anonymous history returned all 34 entries on November 28, 2026. Steam also authorized and served that historical manifest via the unmodified SteamRE DepotDownloader 3.4.0:

```powershell
.\DepotDownloader.exe -app 555160 -ugc 5120556982375226963 -dir "C:\PavlovMaps\ttt_town-2019"
```

This map's anonymous download permission is an observed result, not a claim that all Workshop items permit anonymous downloads. No arbitrary Web API `GetChangeHistory/v1` URL is required; that URL returned HTTP 404 in the local test. The historical manifest lists LinuxServer.pak, WindowsNoEditor.pak and metadata.json. A successful download does not prove compatibility or server/player loading. Do not overwrite live Steam Workshop content automatically.

Dependencies are restored from NuGet rather than vendored here. SteamKit2 is LGPL-2.1-only and remains unmodified. See the [upstream project and license](https://github.com/SteamRE/SteamKit).
