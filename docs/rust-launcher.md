# Windows launcher guide

Pavlov Commons is a very new project. Expect bugs and changes while the community tests it.

## Get started

Download the Windows ZIP from [Releases](https://github.com/ItsODRJR/PavlovCommons/releases), extract the whole archive, and open **PavlovCommons.exe**. On first opening, choose **Install launcher**, select its location, and use the **Pavlov Commons** shortcut afterward. Or choose **Keep portable** and keep the included folders beside the app. Game builds and maps stay in their own library locations. The app is currently unsigned.

You need to own Pavlov on Steam. Playing requires SteamVR and a compatible headset. Complete any Steam sign-in or Steam Guard steps in the download tool's window; the launcher does not store your Steam password.

## Install and choose a build

Open **Manage builds** and choose **Update 28** (recommended) or **Update 22** (classic). Choose **Install**, select a library folder, and confirm. Each build gets its own folder, so both can stay installed on the same or different drives.

Already downloaded a supported build? Choose **Import…** and select its folder. The app checks it before showing it as installed. On **Play**, choose **Launch Update 28** or **Launch Update 22**. An uninstalled build shows **Install** instead. The top-right menu selects the build used by Maps and Servers.

## Find maps and older versions

Open **Maps** to browse Steam Workshop, search by name, or paste a Workshop link. Use Previous and Next to browse more results. Select a row to see the picture, description, dates and available versions.

Choose an upload date, download it, and select **Use this version**. The date filter helps find uploads from before your game build's release; it does not guarantee compatibility. Pictures and metadata describe the current Workshop upload and may differ from an older revision. Some old, private or removed uploads may be unavailable.

Map choices are saved separately for each game build. Press Play and Commons finds your saved download, backs up installed files, and prepares that exact revision automatically. If Steam has never installed the item, Commons asks your running Steam client to subscribe and download it automatically, shows progress, and continues after Steam confirms installation. Keep Steam open and signed into an owning account. Downloads use the original Steam SDK from the selected game installation; the launcher does not ship or replace game SDK files. Steam may update subscribed files later; Commons checks and reapplies your build’s selection on the next launcher-managed launch. Missing or damaged versions are never silently replaced with another upload.

Only maps selected for the chosen build are prepared when launching. Downloaded revisions and their prepared Steam copies reuse a local verification cache: unchanged files are not rehashed, copied or backed up again. The first launch after this update may verify older downloads once. Steam-updated, missing or changed files are checked again; switching to a different selected revision can require a local copy. Steam still needs to install/register an item once if it has never been installed through Steam on that PC.

## Find servers

Select a server and choose **Prepare & play**. Review the build and map requirements. Commons checks the listing again, installs or repairs the required game build through Steam, downloads the host's exact published map revisions, prepares those files, and launches the game. Then select the named server in Pavlov's **Community Servers** tab. An automatic direct-join command has not been verified and is not used. If the host hasn't published exact Workshop revisions, preparation stops with an explanation.

Your saved map selections for each build are preserved. Server preparation applies only that server's required map revisions for this launch. Favorited servers remain favorites when their address changes. The Play page keeps recent prepared servers; preparing files does not count as a verified join.

Open **Servers** and select a listing to see its game build, map, player count and connection details. Players and servers need matching game builds and map revisions.

**Unknown** means the host has not supplied that information; it does not mean zero players. **Unavailable** means there is no recent status update. Select a server to see when it last updated and expand Server details if you need its address or server version.

## Choose your community

The app defaults to **https://pavlov.itsodrjr.dev** for both supported builds. You do not need to enter separate game-connection addresses or ports. To use another community, enter its HTTPS address in **Settings** and choose **Save settings**. Ask in [Discord](https://discord.gg/MkKGgjwZpj) if you need help finding a test server.

## Temporary lobby or persistent server?

Launch a build from **Play**, then use **Create Lobby** inside Pavlov for a temporary match. Sign in with Steam in launcher **Settings** before launching if the community requires it. Choose the map and mode in-game and press Start. Worker capacity and supported maps still apply. Physical hosting location is shown independently of region preference.

Use **Host** for a persistent server that you manage on your own Linux/WSL host.

## Updates and recovery

**Settings → Check for updates** finds newer stable Windows packages from the official project release page. Managed installations can install the update and restart from the same shortcut. The previous launcher version remains available through **Restore previous version**. Games, maps and Steam sign-in stores are outside the app's version folders. Updates are verified internally; no checksum copying is needed.

Use **Cancel** to stop an active download or preparation task. Completed map downloads and partial Steam downloads are kept. Use **Retry** after an error or **Resume** on Play after restarting the app. Steam can still request fresh authorization when a session expires. **Manage builds → Repair** downloads missing or changed original files through Steam and verifies them. Configuration files keep one previous valid save and recover it if the working JSON is damaged. Preparing maps backs up the previously installed revision before replacement.

## Host a server

Open **Host** to create a server and choose its maps. Use **Public listing** to publish or unpublish it. **Server page** appears when published. **More** contains export and removal. Unpublishing keeps the listing identity and enrollment. Hosting on Windows requires an existing Linux installation through WSL with Python 3. Start with one map version; multi-map drafts remain saved while pinned rotation testing continues. You can also export the setup to a separate Linux host.

Follow [the game-server hosting guide](host-a-server.md). You do not need to run a central directory to host a game server.

## What has been tested?

One local player has joined and moved around September 2019 ttt_town on Update 22. One local player has joined and interacted with Cooking on Update 28. Complete TTT rounds, public two-player matches, and reconnecting after a map change are still being verified.

For problems or test feedback, tell the [Discord community](https://discord.gg/MkKGgjwZpj) which build and map version you used and what happened. Keep passwords and enrollment tokens private.

## Steam downloads

Public historical Workshop uploads download without sign-in when Steam permits it. Game and server downloads may need an owning account. Complete Steam sign-in once in the download window; the launcher remembers the account name and asks DepotDownloader to reuse its locally stored session. Your Steam password and session token are not stored in launcher settings or sent to the community directory. Steam may require sign-in again after a session expires. If account detection was unavailable, enter the Steam account name under **Settings → Steam downloads** and save.

If a download stops, **Settings → Download options → Open download log** opens the saved output. Transient connection failures get up to two automatic retries with fewer simultaneous connections; account, permission, missing-content and disk-space errors require attention. Cancel stops the owned download process and keeps partial files for Retry. Closing Commons also stops its download processes. The previous download log is retained locally as `download.previous.log`. The selected version stays selected; unavailable content is not replaced with another upload. For a local server, **Host → Console** shows live output and startup errors without enabling remote administration.

New servers default to **Automatic relay** with **Public listing off**. Use **Set up private relay**, sign in with Steam, approve the private host, then Start. Publishing is optional and separate; unpublishing keeps enrollment and the tunnel. New setup/renewal requires this development launcher revision. Existing Steam-approved hosts retain their credential and can migrate privately. Use **Host → Edit → Connection** for explicit Direct hosting with port forwarding. [Relay setup](relay-hosting.md).

On Play, use **Add build** to fetch the selected community's `/api/builds` catalog and choose an installation. The bundled catalog remains available offline. Client and server manifests must match a supported launcher adapter before installation is offered; additional catalog entries require a launcher update. Updates 22 and 28 remain the supported builds. The toolbar build selector appears only on Maps and Servers.

The map version picker always shows every known upload. Date labels include `(U22)` or `(U28)` as an estimate based on the nearest supported build release. All uploads after U28 stay labeled U28 to accommodate later legacy-map updates. These labels do not certify compatibility; previously loaded evidence is shown separately.

## Troubleshooting and beta testing

Use **Settings → Help and troubleshooting → Save support report** to save capability checks. No raw logs, local paths, IP addresses, Steam identifiers, passwords or tickets are included. The file stays on your PC until you choose to share it.

In-game temporary lobbies and launcher-managed dedicated servers are separate hosting flows; see [hosting](host-a-server.md). Relay hosting does not require making a public listing. A complete client ZIP includes Tools, WorkshopHistory and Licenses; do not copy helper folders from an older installation. [Beta test steps](beta-testing.md).

## Slow or apparently stuck downloads

The console percentage advances when whole files finish, so a small DLL shown at 1.8% can remain the last printed line while a large PAK is transferring. Commons shows the current phase, elapsed time and recent downloader process activity. Activity includes disk and network I/O; it is not a measured internet speed. Silence alone does not mean a failed transfer. On Windows, a transfer with no output and no measured disk/network activity for ten minutes is stopped and resumed within the same two-retry limit; verification and Steam approval are excluded from that watchdog.

Under **Settings → Download options**, start with 8 connections. Try 16 on a fast connection, or 4 if Steam repeatedly reports timeouts or ServiceUnavailable. Apply the setting to the next download attempt. Download to a local SSD with enough free space for the selected build; checking an existing build can be limited by disk speed.

If an older console window says **Select** in its title, press Esc to leave text-selection mode. Windows can block console output while selecting text. New download windows disable accidental Quick Edit selection.

Use **Cancel**, wait for the task to stop, then **Retry**. Keep the same destination and its `.DepotDownloader` files: Steam verifies saved chunks and resumes missing content. Do not delete a partial build to retry it or mark it installed before verification finishes. Automatic retries never switch the selected manifest or bypass Steam ownership.

For a manual build fallback, an owning account can use Steam's console with `download_depot 555160 555161 MANIFEST_ID`, using the exact client manifest in the [build catalog](../config/legacy-build.json). Wait for Steam to report completion, then use **Import** in Commons to select the clean downloaded depot folder. For automatic command submission, enable **Download through my Steam app (experimental)** in the install dialog. Current Workshop uploads use Steam's Workshop API when appropriate; historical selections keep their exact Steam manifest.

## Download game builds through the Steam desktop app (experimental)

In the build install dialog, enable **Download through my Steam app**, choose the final library folder, then press Install. Commons sends the supported build's `+download_depot` command to Steam automatically. Steam uses its currently signed-in account; this route does not require a separate DepotDownloader QR login. Steam can still request its normal desktop login or account approval if it is signed out.

Steam first downloads into its own `steamapps/content` cache, on Steam's drive. Commons then copies the exact pinned file inventory into the chosen library, verifies every file hash and the original executable fingerprints, and marks it installed. Allow enough free space on both drives. A previous destination is retained in a `.commons-steam-backup-…` folder beside it; these backups are not automatically deleted. The shared Steam cache is never moved or cleared. Only one Commons client-build request can use that shared depot at a time.

During the Steam transfer, **Stop waiting** stops Commons monitoring; it does not cancel Steam's independent download. Closing Commons also leaves Steam working. Choose Install or Retry for the same build to resume monitoring without submitting a duplicate command. If Steam itself was closed, Retry sends the request again. Steam's own transfer progress and errors are in its Console tab; Commons shows elapsed time and a real verification/copy percentage after the download completes.

If Steam does not acknowledge the command, open Steam, finish any startup/sign-in prompt, and retry monitoring. If Steam discarded the request, exit Steam normally and retry to send it again. If the cached content fails verification, use DepotDownloader as the alternative by disabling the checkbox. Both methods retain the exact selected manifest and require Steam ownership. This option currently covers U22/U28 Windows game builds; current Workshop subscriptions continue through the Steam Workshop API and historical map uploads use the download helper.

The command route is not a documented stable Steamworks API. Command dispatch and local fixtures were tested; full downloads through this new integration need beta testing on the affected PCs.

## Failed joins

Recognized failures now show a reason and next step rather than only “try again.” U22/U28 lobby preparation messages distinguish map content problems, expired lobbies, server crashes, Steam sign-in and capacity. U28's native error popup keeps the original message and adds help for recognized errors. If no specific reason is supplied, Commons says so; a timeout does not establish that a port is blocked or that someone was banned. Older U22 engine-level failures may still provide only a generic native message.

Commons retains a recent sanitized failed-join notice and any valid support request reference. Host → Console also explains ActorChannelFailure when it appears in recent server output. This means the client reported failure to initialize replicated game objects; the exact object and underlying cause require the joining PC's client log. It does not by itself prove a wrong map version.

For Workshop-only failures, have the joining player close Pavlov, select the same explicit map upload, and launch the correct build through Commons again. Under **Settings → Help and troubleshooting → Save support report**, Commons now reads the selected Windows map packages and installed Steam copies and includes their sizes, SHA-256 fingerprints and comparisons. It does not include paths, raw logs or account identifiers, and it uploads nothing. A game already running may have an older package mounted even if the current disk copy matches.

Original game executables and original PAKs are retained. The generated Commons UI overlay upgrades automatically on the next launcher-managed U28 launch; close Pavlov before applying it. The in-headset presentation of these new messages remains a beta check.
