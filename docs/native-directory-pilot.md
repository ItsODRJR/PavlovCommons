# Local native community-directory pilot

This experiment changes only the hardcoded master URL in separately named client/server copies. It is separate from the unmodified original-build release gate. Original executables and the Steam API DLL stay intact. No game, Workshop content or EAC SDK binary is distributed. Authentication/session/join routes are not implemented; no Steam/EAC authentication success is fabricated.

Observed original protocol:

- Client: `POST /servers/v1/list`, JSON object; `/avatar/v1/get` and `/avatar/v1/save` are separate avatar routes.
- Server: `POST /servers/v1/heartbeat`, with a `details` object containing public game metadata.
- Successful receipt/list responses require `result: "Success"`. Returning a plain JSON object with HTTP 200 caused the native helper to report `Request failed to parse json response`.
- The list callback references the `servers` field. Browser rendering after the response-envelope correction is still awaiting player confirmation.

The Cooking server reports CUSTOM mode, `UGC2004059036`, 0 of 8 slots and `bSecured=true`. That security flag is reported data; it does not verify an EAC-protected client session. The legacy hash is initially empty; the community service assigns a stable listing identifier. Native cache records expire after ten seconds. The separate directory uses its own authenticated heartbeat expiry and continues to block joining.

The existing pilot listing/enrollment is reused at `/servers/45811c03-4769-4bec-847f-2c38e7c30ad3`. Directory database: `.local/pilot/directory.sqlite`; agent credential stays in `.local/pilot/agent.json`. `register-cooking-pilot.mjs` signs into the existing operator account, checks the saved draft, publishes Cooking and updates only the agent's directory address. It does not re-enroll or rotate credentials.

Development processes (from the project root):

```sh
# Inside the prepared unprivileged Ubuntu-22.04 host; use Node 22.13+.
DB_PATH=.local/pilot/directory.sqlite PORT=3000 node server.mjs
NATIVE_PROBE_PORT=3108 NATIVE_PROBE_SIDE=server NATIVE_AGENT_CONFIG=.local/pilot/agent.json node scripts/native-directory-probe.mjs
sh scripts/run-native-server-probe.sh
```

```powershell
# Windows: client-facing loopback adapter and the endpoint-modified test client.
node scripts/native-directory-probe.mjs
.\scripts\start-native-community-client.ps1
```

These require the separately prepared local copies/receipts from `prepare-native-directory-probe.py` and `prepare-native-server-probe.py`, the verified original content, and extracted Linux runtime dependencies. They are diagnostics, not a clean-host production installer. The server listener is Linux loopback 3108; the client-facing listener is Windows loopback 3107; the public directory is loopback 3000 through WSL's localhost forwarding. No router/firewall/DNS/certificate settings are changed and RCON is disabled. The configured WSL game address must be refreshed when WSL networking changes.

The new response uses live game-reported fields and requires the corresponding directory listing to remain published. Only loopback host reports enter this development bridge; its report to the directory uses the existing scoped agent credential. Native game heartbeat authentication itself is not verified, and this adapter must not be exposed as a production multi-host endpoint yet. Request observation persists schema/type metadata without header/body credential values. Avatar requests receive errors and are not stored.

Next live checks: native server row renders; select the row and capture the real join request; implement the observed session flow; verify Steam identity acceptance, cold-player Cooking download/load, two-machine match and map-change reconnect. Until then the native row and JSON response alone do not pass playable revival.
