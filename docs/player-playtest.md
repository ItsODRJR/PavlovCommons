# Update 28 player playtest package

This package reproduces a real original-client main-menu launch. Multiplayer is the next verification step. It includes no game files, Steam emulator, EAC SDK binaries or Workshop assets.

1. Each tester owns Pavlov and signs into the official Steam client on their own PC. Keep Steam running under the same Windows account and privilege level as the player tool. Start SteamVR and enter the headset's PCVR mode.
2. Open Steam's console (`steam://open/console`) and obtain the original Windows content through Steam:

   ```text
   download_depot 555160 555161 2934106283677526882
   ```

   Wait for **Depot download complete**, including the exact manifest ID. The tested folder is `C:\Program Files (x86)\Steam\steamapps\content\app_555160\depot_555161`. Choose sufficient space on the actual staging volume; do not substitute the current Steam release or copied partial files. This is target client build 8076838 / visible game version 0.95.30. Install the original signed UE4/EAC prerequisites as recorded in the compatibility report.
3. Run the unsigned `PavlovCommonsSetup.exe`, choose **Launch test**, select the completed `depot_555161` folder and read the test notice. The tool checks the original shipping executable and Steam API DLL fingerprints, sets the Pavlov app context only in the child process, and starts the original game. The same diagnostic is available as `Start-Legacy.ps1 -ClientDirectory '<your depot folder>'`. Original Steam authentication remains in use. This path does not start the EAC bootstrapper; protected multiplayer is unverified.
4. Expected first result: original v0.95.30 main menu appears in the headset. This passed on the development PC. Do not interpret an open process, displayed menu or Steam "in game" status as proof of server authentication.
5. In the player tool, enter the operator's actual directory HTTPS URL and choose **Find servers**. Local `http://127.0.0.1:3000` is for a directory running on the same PC; it will not reach the host's PC from a friend's machine. Read the listing's required build, report age and join gate. The directory is a web listing and status service; it is not connected to Pavlov's native browser or a game relay.
6. Select **Play Online** using the VR controllers. Record whether the native browser opens, stays loading, or displays an EAC/authentication error. The first target is **Pavlov Commons - Cooking**, Workshop **2004059036**. There is currently no verified direct-connect URI or replacement discovery backend. Do not invent one or assume the directory page joins the game.
7. Only after a native supported join works, record the exact server selection/join steps and Steam identity acceptance. A player who has never subscribed must obtain Cooking through the actual Steam/game workflow. Record whether subscription, restart or any manual step was needed. Do not copy map files between players.
8. Both players must enter the same Cooking match on separate machines and interact. Then change to another original Workshop item and record continued connection/reconnection. Server-only Cooking/Laser Tag/Dust II loads do not pass these player assertions. Gameplay interactions in Cooking are also untested.

Current blockers: native browser behavior and first join have not been observed; protected EAC bootstrapper fails on the original launcher, and the official newer launcher requires an unverified legacy deployment ID. External home-host routing and discovery registration are also unverified. Leave directory joining and installer production readiness gated until these tests pass. Keep exact errors in the build-scoped evidence, and repeat on a second owner-controlled PC before distributing as multiplayer-ready.
