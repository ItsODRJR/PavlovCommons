# Beta playtest

Use the same complete client ZIP on both PCs. Extract it into a new folder, keep Tools/WorkshopHistory/Licenses, and run PavlovCommons.exe. Install or import a Steam-owned original build. Sign in through the running Steam desktop app; the launcher can open Steam for you. No browser account or invitation code is required. Preserve existing libraries and Steam credentials.

Record the launcher version, U22/U28, map name/Workshop item, exact upload, selected mode, route and result. Do not publish IPs, Steam IDs, account names, tickets, host credentials or raw unsanitized logs. Settings can export a minimal support report.

## Temporary in-game lobbies

1. On Update 28, create Datacenter / Team Deathmatch. The second PC joins. Confirm both players move, see each other and can interact; stay in the same match for a few minutes.
2. Have the creator leave. Confirm the other player remains and can continue; test a third join if a third player is available. Then everyone leaves. Verify a new match can start without waiting minutes.
3. Create a compatible Workshop map. One player should not already have it installed. Confirm download progress, matching revision, correct map and interaction. Cancel one preparation, then retry it.
4. End that match, choose a different compatible map/mode, then test reconnecting. Record an incompatible revision separately; a clear failure followed by a successful fresh lobby is an important recovery check.
5. Repeat on Update 22 with an explicitly selected compatible historical map. Start with Datacenter before a Workshop map.

## Dedicated hosting

1. In Host, create a one-map dedicated server. Start with Automatic relay and Public listing off. Confirm it is absent from public lists and its relay connects.
2. Publish explicitly, then have the outside player join. Confirm the real map/mode and interaction. Unpublish and confirm public visibility disappears while the running private relay remains. Revoke host authorization and verify old access cannot reconnect.
3. In a separate run, test Direct connection with the selected game/status UDP pair forwarded. Use an outside network; the host joining itself is insufficient.
4. Stop, edit the map/build, restart and reconnect. Multi-map pinned travel remains a separate gate.

## Installation and recovery

On the second/fresh PC, choose a custom launcher location and a separate game-library location. Test Steam initially closed, both build launches, cancellation/resume of a download, and reopening Commons. On a disposable managed installation, test updating and rollback without losing settings, maps or game builds. Do not delete a working installation to simulate a fresh PC.

A reproducible failure should include the step, expected/actual behavior and sanitized support report. Report it in [Discord](https://discord.gg/MkKGgjwZpj).

Maintainers record actual outcomes in `docs/evidence/release-1.0-gates.json`. Automated fixtures, a server-only map load or a one-player success do not pass a two-player/outside-network gate. A beta can be useful while stable 1.0 remains blocked on those results.
