# Real multiplayer playtest record

Template for the next two-machine playtest on Update 22 or Update 28. This is not the current compatibility summary; see [compatibility](compatibility.md). Do not replace blank observations with simulator output.

Record UTC time, tester aliases, two separate machine identifiers, headset/runtime versions, Steam app IDs, installed branch names, exact client/server Steam BuildIDs and depot manifests, server executable hash, Linux version and game startup version. Keep logs private and remove account tokens/passwords before attaching excerpts. Confirm both clients came through authorized Steam access and match the server. Record every exact error verbatim.

| Step | Build / machine | Result (live-tested, documented only, failed, blocked) | Evidence / exact error | Manual steps |
| --- | --- | --- | --- | --- |
| Open public stable server URL and note report/join gate | — | blocked | No real host/testers | — |
| Player A selects supported legacy branch, launches in VR | — | blocked | No client BuildID | — |
| Player B launches same build; has never installed first map | — | blocked | No second player/client | — |
| Operator starts version-matched Linux dedicated server | — | blocked | No server BuildID | — |
| Both players find server in supported browser | — | blocked | No running pair | — |
| Server obtains original Workshop item through supported mechanism | — | blocked | No observed acquisition | — |
| Cold player joins: record subscription needed, Steam download, restart or manual steps | — | blocked | No cold client | — |
| Both players enter same map/match and interact | — | blocked | No real connection | — |
| Operator changes to second original Workshop item locally | — | blocked | No initial match | — |
| Both reconnect and load second map | — | blocked | No rotation | — |

For each item record original item ID, Steam URL, access/visibility, server acquisition log, client acquisition path, successful in-game load evidence and matching build IDs. An item remains **listed only** until that evidence exists. Do not mark the whole rotation loaded after seeing one map. Keep removed/private items in the published order with a clear availability note, or deliberately edit and republish the rotation.

Only a completed real two-player match and Workshop map-change/reconnect passes playable revival. After review, a maintainer can implement exact, build-scoped player instructions in the directory's verification gate. Documentation, simulation, RCON player counts and screenshots of the directory cannot pass this gate.
