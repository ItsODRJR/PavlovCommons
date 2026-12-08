# Verification evidence

[Compatibility](compatibility.md) summarizes actual client/server results. [Release checks](release-checklist.md) defines the remaining real tests. Dated reports under [evidence/](evidence/) are historical snapshots, including failures and superseded blockers; they are not all statements of current readiness.

## Game and content results

- [Update 28 native lobby](evidence/native-lobby-create-2026-11-29.json) and [Update 22 native lobby](evidence/native-update22-2026-11-29.json): local one-player results.
- [Update 22 historical ttt_town retest](evidence/update22-community-2026-11-28.json): matching historical content, connected and moving; complete TTT rounds remain unverified.
- [Automatic Steam Workshop setup](evidence/steam-workshop-install-2026-11-29.json): original-SDK item installation observation.
- [Workshop history](evidence/workshop-history-2026-11-28.json) and [server map loading](evidence/workshop-server-2026-11-28.json): metadata, acquisition and server-only observations have distinct scopes.

## Release readiness

- [1.0 gate record](evidence/release-1.0-gates.json): current explicit pass/pending results, including backup restores and complete beta packaging.
- [Beta playtest](beta-testing.md): both in-game temporary lobbies and launcher Direct/relay dedicated hosting.

## Platform results

- [Launcher installation and recovery](evidence/launcher-platform-polish-2026-11-29.json).
- [Private relay enrollment](evidence/private-relay-enrollment-2026-11-30.json): simulated game/Steam approval with real encrypted transport, restart, expiry and revocation checks.
- [Integrated source checks](evidence/branch-consolidation-2026-11-29.json): automated tests, clean-checkout demo and transport verification.

Retained reports support the compatibility guides and build catalog. Unreferenced historical reports, machine-specific setup scripts and the retired desktop installer can be recovered from Git history and earlier release tags. Save new local diagnostic output under the ignored `reports/` folder; only commit reviewed evidence needed by maintained documentation or release gates. Neither a simulator nor these historical tool records establishes a complete two-player match, cold-player map load, or map-change/reconnect result.
