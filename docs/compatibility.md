# Compatibility and local lobby evidence

## On-demand content engine checks — 2026-11-30

Both original Linux engines loaded Workshop `1411741987` / exact manifest `7518334559939523142` (`NewMap`, CUSTOM) through the production on-demand flow. Steam-fetched and actually mounted PAK SHA-256 matched before joining was allowed. Update 28 uses its pinned loopback cache; Update 22 uses the original Steam downloader and rejects any differing native revision. This is engine/content verification without player joins. The requested build, region preference and match options remain separate and unchanged; physical hosting is America. See [on-demand evidence](evidence/native-on-demand-2026-11-30.json).

Unavailable revision testing returned `content_unavailable`/HTTP 410 and recovered capacity. This does not establish outside-player joining, client Workshop parity, TTT gameplay, rotation or reconnect. Earlier native Workshop player gates below remain open.

## Current native lobby result - 2026-11-29

This section supersedes the dated baseline below. Native lobby hosting remains an isolated developer pilot, separate from the published directory release. Update 28 client manifest 2934106283677526882 and server manifest 6227886927471103421 have real local player joins through native lobby Start in Datacenter/SND and Datacenter/TDM. Update 22 client manifest 5248439082244650066 is installed and fingerprinted; its matching server manifest 7227586504867893056 accepted a native assignment and reported readiness. The original Update 22 client subsequently joined Datacenter at 21:27:12.252 UTC using the native match key, and the tester confirmed it works.

| Native capability | Update 28 | Update 22 |
| --- | --- | --- |
| Client launch | live-tested | live-tested |
| Dedicated startup | live-tested | live-tested |
| Lobby-to-worker assignment | live-tested | live-tested |
| Player connection | live-tested locally, one player, SND and TDM | live-tested locally, one player, Datacenter |
| Original Workshop loading through native lobby | blocked pending test | blocked pending test |
| Workshop map change and reconnect | blocked pending test | blocked pending test |
| Two players / outside network | blocked pending tester and route test | blocked pending tester and route test |
| Steam identity / protected-session compatibility | unverified | unverified |

Update 28 fixes addressed native text/json rejection, an expired temporary backend, a missing open prefix in the original ConsoleCommand handoff, and a mode-filtered worker queue. Update 22's original worker uses a different legacy URL protocol; its server assignment, ready and report requests were captured without credentials. See [Update 28 evidence](evidence/native-lobby-create-2026-11-29.json), [Update 22 evidence](evidence/native-update22-2026-11-29.json), and [repeatable instance setup](native-instance-hosting.md). Simulator evidence does not pass the playable-revival release gate.

## Workshop and release scope

Separately from the native lobby tests above, one local player loaded and interacted with Cooking on Update 28, and one local player sustained movement in September 2019 ttt_town on Update 22. The latter used Workshop item 1773275497 / historical content 5120556982375226963 on both sides. See [Cooking](evidence/cooking-server-2026-11-28.json) and the [ttt_town retest](evidence/update22-community-2026-11-28.json). Those reports do not establish a complete TTT round or an outside-player match.

Earlier failures included `SteamGameServer_Init() failed`, a null Workshop interface, missing/ignored map packages, and TTT script array warnings. Their exact observations remain in the [dated evidence](evidence/) and [Update 22 case study](update22-ttt-server.md); they must not be silently treated as passing results.

The directory demo and automated enrollment, expiry, recovery and relay checks are verified at their stated scope. The host-pilot gate still needs two independently controlled real hosts. The playable-revival gate still needs two real players, a cold Workshop install, map change and reconnect. Public reporting or simulated transport never substitutes for those tests.

Use [the maintained release checklist](release-checklist.md) for the next real playtest. Earlier installer and per-machine setup instructions remain in Git history, rather than competing with the current player guides.
