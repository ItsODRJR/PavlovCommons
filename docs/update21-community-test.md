# Update 21 community discovery test — November 28, 2026

This test supersedes the earlier “not implemented” discovery result in `update21-ttt-server.md`. The dedicated test server is intentionally left running, despite its recorded TTT script warnings.

Client: app 555160, depot 555161, manifest **2742163726686533655**. Server: app 622970, depot 622971, manifest **457406272852580371**. Both executables remain original. Steam authentication and anti-cheat are not emulated by the directory adapter.

## Discovery: live-tested

The original client's configuration accepts this setting in `%LOCALAPPDATA%\Pavlov\Saved\Config\WindowsNoEditor\Game.ini`:

```ini
[/Script/Pavlov.PavlovGameInstance]
MasterServerUrl="http://127.0.0.1:3109"
```

The earlier command-line override was unsuccessful on this client; its saved value became `http:`. Launching without that override and using the quoted saved value produced real client requests for `/v1/motd/counter`, `/v1/server/get/full/America`, and `/v1/servers`. The community route is **GET `/v1/servers`**, returning a JSON object containing a `servers` array. Other unknown routes, including authentication/session routes, return 501 rather than fabricated success.

At 04:39:29 UTC on November 29, the adapter observed the client's first community-list request. The tester confirmed that **Pavlov Commons - ttt_town 2019 (U21 test)** appeared with Community Servers enabled. This is evidence for local discovery only. The loopback adapter is not a public master server for outside machines.

The Linux monitor checks the exact dedicated-process executable and a matching-process StartPlay log. It retains game status and player count as unknown, and removes stale observations from discovery after 15 seconds. It does not establish authenticated players or responsive gameplay. The live server has not submitted a native heartbeat to this adapter.

The corrected launcher writes the quoted setting for Update 21 and retains the previous setting in `%LOCALAPPDATA%\PavlovCommons\GameBuilds\update21-directory-backup.json`. Launching another supported build restores the prior value if the current value still belongs to this local test. Other configuration keys are preserved.

## First join: failed to remain connected

The tester selected the listing and reported entering briefly, followed by “lost connection to the host.” At 04:39:38 UTC the server recorded `Join succeeded`, followed by repeated `ActorChannelFailure` and connection cleanup. This establishes a real client connection to the test server; it does not establish a playable match or successful Steam authentication.

The client's existing Workshop Windows package was **950,183,591 bytes**, while the selected September 4, 2019 package is **739,659,415 bytes**. The different package revision is a candidate explanation for the actor errors, not a proven diagnosis.

For the next test, the original local Workshop files were backed up under `.local/workshop-1773275497-before-2019-test`. All three original files from the Steam-downloaded content manifest **5120556982375226963** were copied into the existing local Workshop install directory and SHA256-verified. The original game files, Steam Workshop cache metadata, and game binaries were not changed by this map replacement. Steam may later refresh subscribed content; this manual test does not pin Steam subscriptions or deploy maps automatically.

Windows map SHA256: `0866727073544e1b0a0b8b94bf683ed88ab76d3dd41dc6babc45621d7c7278fe`. Linux map SHA256: `06384e77d7757096fc3147bca0713e5fd61112a9c9ae69762906dba65891435b`.

The client was relaunched through the corrected launcher at 04:43 UTC. At 04:43:33 the server recorded another `Join succeeded`; the tester then confirmed staying connected and moving for at least 30 seconds. This live-tests one local player's connection and loading of the matching historical map. The package replacement resolved the observed immediate-disconnect symptom in this test. Remaining gates: full TTT rounds and interaction, two independent players, rotation, and reconnect. The TTT `SelectedSpecialRoundWeapon` empty-array warning and server Steam initialization failure remain recorded unresolved issues.

## Bot request

Read-only inspection of this exact server build found that `APavlovCustomGameMode::SpawnBots()` clears the bot-enable flag and returns, while the base game mode's implementation checks that flag before creating AI. The strings `bEnableBots`, `AddBot`, and `SetBotsEnabled` are absent from this build. Adding the modern configuration option would not demonstrate bots in this historical custom game mode. No server restart or binary modification was performed for the bot request; the working test remains running. Bots for this map require a supported map-level implementation and compatible source/mod tools, which have not been supplied or verified.

Local evidence: `.local/legacy21-requests.jsonl`, `.local/update21-client-map-install.json`, `.local/update21-server/Pavlov/Saved/Logs/Pavlov.log`. These private local artifacts are excluded from release bundles.
