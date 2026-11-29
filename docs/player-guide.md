# Player guide - 0.2.1 playtest tools

The original v0.95.30 client reached its main menu on the development PC using real Steam and its original API DLL. This is a launch result only. Joining a server, protected EAC sessions and Workshop player loading have not passed.

1. Own Pavlov and sign into the official Steam client. Obtain app 555160 / depot 555161 / manifest 2934106283677526882 through Steam and wait for its completion message. Steam Guard and credentials stay in Steam. Follow PLAYER-PLAYTEST.md for the exact command and checks.
2. Start SteamVR and enter the headset's PCVR mode. The original signed UE4/EAC prerequisite installers returned 0 on the test PC; dependency status on another PC must be checked separately.
3. Open the unsigned PavlovCommonsSetup.exe. Install Legacy and Repair Legacy manage our tool metadata and run checks; they do not overwrite or mark a game ready. Inspect local copy reports observations. Remove Legacy removes only our known management files and offers to retain settings.
4. Choose Launch test, select the completed depot_555161 directory and read the notice. This verifies the original executable/API DLL fingerprints and sets Steam app context in the child process. It does not use the EAC bootstrapper or an emulator. No game files or global environment variables are changed. An already-running client or altered file is rejected. Start-Legacy.ps1 is the equivalent standalone diagnostic.
5. Enter the operator's final HTTPS directory URL and choose Find servers. Localhost is only for a directory on the same PC. Required build, source, report age, current map and ordered Workshop references remain separate from tested joining. Simulator results are labeled. The directory is not an in-game browser or relay.
6. Use VR controllers to select Play Online and record the actual browser/error result. Only use a join method once it has passed a real test. The current target is Pavlov Commons - Cooking, Workshop item 2004059036. Multiplayer and external reachability remain blocked pending observation.
7. Export diagnostics for installer and launch observations; exports redact paths and credentials. Review before sharing. A launch attempt or inspection never marks a complete playable installation ready.

Keep current Pavlov and its settings intact. The single-app coexistence test remains unverified. Read PLAYER-PLAYTEST.md (docs/player-playtest.md in the source package) for the cold-player, two-machine and map-change test before distributing these tools as multiplayer-ready.
