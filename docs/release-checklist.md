# Release checks

Run `scripts/release-check.ps1 -RunAutomated` on Windows to check the current Rust launcher, directory, host tools and source audit. Build the Workshop helper separately as described in [development](development.md). Automated checks and simulators do not pass the real multiplayer gates.

## Real playtest

Use two players on separate machines and include one player who has never installed the selected Workshop item. Keep current Pavlov installations intact.

1. Install or import the required original Update 22 or 28 build through Steam. Verify launch with SteamVR and a headset. Use the exact builds in [the catalog](game-builds.md).
2. Enroll a real Linux host, choose its game build and exact map revisions, and publish a listing. Confirm current map, published rotation, reporting, game status and tested join compatibility remain separate.
3. From the launcher, review the server requirements and choose Prepare & play. Record every manual Steam/sign-in/subscription step. Select the server in Pavlov and verify that both players enter the same match.
4. Confirm that the cold player obtains the same original Workshop revision through Steam and can interact. A successful download or server-only load is not a player match.
5. Change to a second Workshop map, verify both players load it, then leave and reconnect. Keep unverified automatic rotation behind its gate.
6. For temporary lobbies, test a second map/mode and owner departure separately. Verify empty-server cleanup; do not infer native engine host migration from coordinator bookkeeping.

## Host and launcher checks

- Repeat enrollment on two independently controlled Linux hosts; restart the directory and agent independently without changing listing identity or losing rotations.
- Rotate and revoke agent credentials; the old/revoked credentials must fail.
- Test private relay and direct hosting separately with an outside player. A public IP, recent heartbeat or simulated encrypted relay test does not prove internet joining.
- On a clean Windows machine, verify the chosen launcher location, shortcut, independent game locations, update/rollback and settings recovery. Interrupt and resume a real download when a tester can authorize it in Steam.

For each capability record **live-tested**, **documented only**, **failed** or **blocked**, its exact build/map IDs, test scope and exact error. Redact credentials and private identifiers. Link the dated result from [the evidence index](evidence.md); [compatibility](compatibility.md) summarizes the known limits. Do not promote a local one-player result to a two-player or outside-network pass.

## Current 1.0 gate record

[Machine-readable release gates](evidence/release-1.0-gates.json) distinguish passed, pending, failed and blocked results. `python scripts/check-release-readiness.py --report-only` lists what remains. `scripts/release-check.ps1 -RunAutomated -RequireStableGates` fails while any required stable gate lacks evidence. Tag-triggered `v1.*` CI applies the same gate. Do not substitute simulated transport for actual multiplayer results.

Use [the beta playtest](beta-testing.md) on two PCs and [platform operations](platform-operations.md) for private monitoring and backup verification. No administrator SSH prompt belongs in the public player guide.
