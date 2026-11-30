# Windows launcher guide

Pavlov Commons is a very new project. Expect bugs and changes while the community tests it.

## Get started

Download the Windows ZIP from [Releases](https://github.com/ItsODRJR/PavlovCommons/releases), extract the whole archive, and open **PavlovCommons.exe**. Keep the included folders beside the app. The app is currently unsigned.

You need to own Pavlov on Steam. Playing requires SteamVR and a compatible headset. Complete any Steam sign-in or Steam Guard steps in the download tool's window; the launcher does not store your Steam password.

## Install and choose a build

Open **Manage builds** and choose **Update 28** (recommended) or **Update 22** (classic). Choose **Install**, select a library folder, and confirm. Each build gets its own folder, so both can stay installed on the same or different drives.

Already downloaded a supported build? Choose **Import…** and select its folder. The app checks it before showing it as installed. Select your build from the top-right menu, then choose **Launch game** on the Play page.

## Find maps and older versions

Open **Maps** to browse Steam Workshop, search by name, or paste a Workshop link. Use Previous and Next to browse more results. Select a row to see the picture, description, dates and available versions.

Choose an upload date, download it, and select **Use this version**. The date filter helps find uploads from before your game build's release; it does not guarantee compatibility. Pictures and metadata describe the current Workshop upload and may differ from an older revision. Some old, private or removed uploads may be unavailable.

Map choices are saved separately for each game build. Press Play and Commons finds your saved download, backs up installed files, and prepares that exact revision automatically. If Steam has never installed the item, its page opens: click Subscribe once and let Steam finish downloading. Commons waits up to three minutes and continues launching automatically. Steam may update subscribed files later; Commons checks and reapplies your build’s selection on the next launcher-managed launch. Missing or damaged versions are never silently replaced with another upload.

## Find servers

Open **Servers** and select a listing to see its game build, map, player count and connection details. Players and servers need matching game builds and map revisions.

**Unknown** means the host has not supplied that information; it does not mean zero players. **Unavailable** means there is no recent status update. Select a server to see when it last updated and expand Server details if you need its address or server version.

## Choose your community

The app defaults to **https://pavlov.itsodrjr.dev** for both supported builds. You do not need to enter separate game-connection addresses or ports. To use another community, enter its HTTPS address in **Settings** and choose **Save settings**. Ask in [Discord](https://discord.gg/MkKGgjwZpj) if you need help finding a test server.

## Host a server

Open **Host** to create a server and choose its maps. Use **Public listing** to publish or unpublish it. **Server page** appears when published. **More** contains export and removal. Unpublishing keeps the listing identity and enrollment. Hosting on Windows requires an existing Linux installation through WSL with Python 3. Start with one map version; multi-map drafts remain saved while pinned rotation testing continues. You can also export the setup to a separate Linux host.

Follow [the game-server hosting guide](host-a-server.md). You do not need to run a central directory to host a game server.

## What has been tested?

One local player has joined and moved around September 2019 ttt_town on Update 22. One local player has joined and interacted with Cooking on Update 28. Complete TTT rounds, public two-player matches, and reconnecting after a map change are still being verified.

For problems or test feedback, tell the [Discord community](https://discord.gg/MkKGgjwZpj) which build and map version you used and what happened. Keep passwords and enrollment tokens private.

## Steam downloads

Public historical Workshop uploads download without sign-in when Steam permits it. Game and server downloads may need an owning account. Complete Steam sign-in once in the download window; the launcher remembers the account name and asks DepotDownloader to reuse its locally stored session. Your Steam password and session token are not stored in launcher settings or sent to the community directory. Steam may require sign-in again after a session expires. If account detection was unavailable, enter the Steam account name under **Settings → Steam downloads** and save.

If a download stops, the window stays open briefly and **Settings → Download log** opens the saved output. The selected version stays selected; unavailable content is not replaced with another upload. For a local server, **Host → Console** shows live output and startup errors without enabling remote administration.

New servers default to **Automatic relay** with **Public listing off**. Use **Set up private relay**, sign in with Steam, approve the private host, then Start. Publishing is optional and separate; unpublishing keeps enrollment and the tunnel. New setup/renewal requires this development launcher revision. Existing Steam-approved hosts retain their credential and can migrate privately. Use **Host → Edit → Connection** for explicit Direct hosting with port forwarding. [Relay setup](relay-hosting.md).
