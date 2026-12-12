# Supported game builds

The current launcher supports original PCVR **Update 28**, **Update 22**, and experimental **Update 23**. These can be installed in independent folders. The top-right build selector chooses which game and saved map selection to use; use Manage builds to install, import or repair it.

| Build | Client app / depot | Client manifest | Dedicated app / depot | Server manifest |
|---|---|---|---|---|
| Update 28 Hotfix 2 | 555160 / 555161 | 2934106283677526882 | 622970 / 622971 | 6227886927471103421 |
| Update 23 (beta) | 555160 / 555161 | 5118327684760906906 | 622970 / 622971 | 3173613880794155288 |
| Update 22 | 555160 / 555161 | 5248439082244650066 | 622970 / 622971 | 7227586504867893056 |

The catalog is [supported-builds.json](../config/supported-builds.json). Client file inventories and original executable/Steam-library fingerprints verify the selected build; filenames or a map's upload date alone do not establish compatibility. Current game binaries, Workshop packages and Steam sessions are never committed to this repository.

Players need to own Pavlov on Steam, keep Steam open and use SteamVR with a compatible headset. Server hosts need the matching original dedicated build. Steam can refuse or require authorization for historical content; the app must not substitute a different manifest silently.

See [the launcher guide](rust-launcher.md) for installation and map selection, and [compatibility](compatibility.md) for the scope of the live results. Earlier Update 21 experiments and retired installer source remain in Git history; they are outside the current supported catalog.

## Update 23 beta

The pinned U23 client is the June 18, 2020 public upload. Both client and server were acquired through an owner-authenticated Steam desktop session; the full client inventory was checked against Steam's manifest. U23 has its own install folder, map selections, executable fingerprints and discovery listener on loopback port 3118. Existing U22/U28 installs remain separate. The original U23 Steam SDK matches U22's SDK; Workshop and desktop sign-in use that original interface.

The launcher can install/import U23 and launch its original executable. The U23 library card is marked beta. It shares the existing classic cover art, with a distinct 23 badge. Map upload dates gain a U23 suggestion; a date is not compatibility proof.

**Not yet verified:** headset startup, custom-map gameplay and outside joins. U22/U28 executable and in-game progress patches are not applied to U23. Temporary lobby creation is deliberately unavailable until a matching U23 worker and its content-loading adapter are verified; it never allocates U22/U28 servers. A new directory endpoint, `GET /v1/builds/update23/servers`, isolates U23 dedicated listings. The directory must be updated before U23 publishing/discovery works remotely. These source changes do not deploy a worker or update a running VPS.

Client manifest evidence: [historical depot record](https://steamdb.info/depot/555161/history/?changeid=M:5118327684760906906). Server manifest evidence: [historical depot record](https://steamdb.info/depot/622971/history/?changeid=M:3173613880794155288).
