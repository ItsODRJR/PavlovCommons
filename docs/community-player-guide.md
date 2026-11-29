# Pavlov Commons

Extract the complete Windows ZIP, then open **PavlovCommonsSetup.exe**. Keep its **WorkshopHistory** folder beside it.

## Play

Choose **Update 28** for the existing community Cooking playtest. Updates 21 and 22 offer original-client launch tests; community discovery and player joining are unverified for those builds. Each build has its own folder and file verification.

**Install** finds your downloaded Update 28 copy and prepares the community connection. If it is missing, the app opens Steam's console with the correct download command copied for you to paste. You need to own Pavlov on Steam.

**Launch** checks the local community directory, opens SteamVR and starts the prepared community copy. Steam must already be running. This release uses the local test master; internet play and protected sessions have not been verified.

## Maps

Open **Maps**. Search the public Pavlov Workshop, select a map, and choose a **Version**. Older versions are fetched from Steam automatically. **Refresh versions** checks again; recent successful results are cached for six hours.

**Save map** keeps the map and its version choices in **Saved maps**. A version is not marked compatible simply because it appears in the list. Steam might no longer serve a particular historical version.

**Download version** uses your selected SteamRE DepotDownloader executable and puts each attempt in a separate local folder. Sign-in, when requested, happens in its own window. No game or map files are included with this launcher. Downloading a version does not install it on a running server.

If older versions cannot be refreshed, your existing saved choices remain available. If the fetcher is missing, extract the complete ZIP again instead of moving just the launcher EXE.

## Multiple game builds

Use the build picker and **Settings & help > Manage game builds** to download separate builds. Update 28 has a pinned manifest. Update 22 now has its pinned manifest and an original-client Launch test after full file verification; community multiplayer compatibility remains unverified. See GAME-BUILDS.md in the player ZIP, or docs/game-builds.md in the source checkout.
