# Supported game builds

The current launcher supports original PCVR **Update 28** and **Update 22**. Both can be installed in independent folders. The top-right build selector chooses which game and saved map selection to use; use Manage builds to install, import or repair it.

| Build | Client app / depot | Client manifest | Dedicated app / depot | Server manifest |
|---|---|---|---|---|
| Update 28 Hotfix 2 | 555160 / 555161 | 2934106283677526882 | 622970 / 622971 | 6227886927471103421 |
| Update 22 | 555160 / 555161 | 5248439082244650066 | 622970 / 622971 | 7227586504867893056 |

The catalog is [supported-builds.json](../config/supported-builds.json). Client file inventories and original executable/Steam-library fingerprints verify the selected build; filenames or a map's upload date alone do not establish compatibility. Current game binaries, Workshop packages and Steam sessions are never committed to this repository.

Players need to own Pavlov on Steam, keep Steam open and use SteamVR with a compatible headset. Server hosts need the matching original dedicated build. Steam can refuse or require authorization for historical content; the app must not substitute a different manifest silently.

See [the launcher guide](rust-launcher.md) for installation and map selection, and [compatibility](compatibility.md) for the scope of the live results. Earlier Update 21 experiments and retired installer source remain in Git history; they are outside the current supported catalog.
