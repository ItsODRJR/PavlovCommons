# Native lobby instances

For the new authenticated HTTPS client integration, see [production transport and operator setup](production-native-lobbies.md). The localhost pilot below remains private and must not be reverse-proxied or distributed to players. Existing released launchers do not gain remote lobby support by updating the directory alone.

This is an isolated developer pilot. It is not enabled in the published player release or the public directory. Update 28 has local player connections through native lobby Start in SND and TDM. Update 22 has also completed a local Datacenter player join through native lobby Start, with the tester confirming it works.

Each instance has a stable ID, its own credential and game port, and operator-declared maps, modes and regions. One instance handles one match at a time. Finished matches release their instance for the next lobby. Unsupported selections fail before entering the queue. A capability declaration is not evidence that a Workshop revision is compatible.

## Local Linux setup

Use Node 22.13+ and Python 3.10+. Run as a normal user. Obtain the original Linux game server through Steam using an account with the required access. This repository includes no game binaries or Workshop packages.

1. Copy [the instance profile](../examples/native-lobbies-update22.json) and replace the example address with the game server's address reachable by the test client. Give every instance distinct game and status ports. Declare only content you control and can test. Each profile belongs to one build; run separate profiles and service ports for Update 22 and Update 28.
2. Start the private coordinator from the checkout:

   ```sh
   node scripts/native-session-pilot.mjs --native-trial --profile=/path/to/profile.json
   ```

   It prints a private state directory and writes one `workers/<instance-id>.json` per instance. Keep this directory private. Listeners are bound to loopback; do not expose or reverse-proxy this pilot publicly. Worker administration remains on the game host.

3. Copy [the runtime configuration](../examples/native-worker-runtime.json). Set the original game directory and the generated worker file. An optional `libraryPath` points to local Linux runtime libraries if your server needs them. Validate and start one supervisor for each instance:

   ```sh
   python3 agent/native_instance_runtime.py --config=/path/to/runtime.json --check
   python3 agent/native_instance_runtime.py --config=/path/to/runtime.json
   ```

   The supervisor checks the original executable against the selected build, checks the worker's build and endpoint, runs it with its native `MSURL`/`SERVERKEY` options, and restarts its own worker after a match ends. It never stops unrelated processes, opens RCON or changes firewall rules. The optional production on-demand path fetches exact Steam revisions through a separate private content service; it is disabled unless explicitly configured. Its private log masks worker and assignment keys. Ctrl+C stops only the worker it created. The coordinator remains running independently.

For Update 28, use `build: update28`, appropriate instance game ports, and separate client/worker service ports (the local default is 3130/3131). Update 22 uses its older URL protocol; Update 28 uses the JSON session protocol. Their queues and credentials are separate. A database cannot be resumed under another game build.

## Developer client opt-in

Copy the printed private `client.json` into the launcher's local Diagnostics folder. Use `native-session-pilot.json` for Update 28 and `native-session-pilot-update22.json` for Update 22. The developer helper forwards only the selected build's client routes; it does not forward worker dispatch/report or authentication routes. Update 22's legacy GET routes require the native version header and reject browser-origin requests. Legacy route parameters are redacted from diagnostics.

To resume a coordinator, supply both its profile and `--resume=<existing .local/native-session-pilot-UUID directory>` from the same checkout. Credentials and session IDs persist. A continuing worker can restore an allocation within the report freshness window; expired or cancelled allocations stay ended. Changing an instance's address or capabilities does not change its ID or credential; removing an instance from a profile removes its authorization. Pilot credential rotation and public native publishing are not claimed by this setup.

Map loading, remote reachability, player movement, Steam identity/protected sessions, Workshop map changes, two simultaneous clients and lobby-owner transfer need their own evidence. A server's readiness report or HTTP 200 does not prove those tests passed.

## Map and mode selection

The sample profile uses `maps: ["*"]` and `modes: ["*"]` to opt an instance into any valid native map and mode identifier. This routes the lobby selection to the original game server; it does not certify every combination. Explicit lists still restrict an instance, and region/build matching stays enforced. Modes are bounded uppercase identifiers, rather than a four-mode hardcoded list. Map IDs cannot contain paths or console commands; Workshop IDs retain their original digits.

For a host with a limited content library, use explicit map IDs instead of `*`. Obtain matching Workshop revisions through Steam before offering them. Wildcard routing does not install maps, convert old content, or add modes missing from a build. Client/server content must match. Report a selection as live-tested only after a player actually loads it; readiness and routing tests alone do not count.
