# Native lobby hosting - isolated multi-build pilot

Update 28's real **Start** request was captured on November 29, 2026. It posts `map`, `mode`, `region` and match `settings` to `/sessions/v1/create`. The initial discovery adapter returned HTTP 501. The explicitly enabled developer pilot now completes the native create/status/join flow locally; the released player build still omits it. See the [redacted evidence](evidence/native-lobby-create-2026-11-29.json).

The new coordinator implements a real persistent queue, scoped provider assignments, reconnecting to an assignment after restart, progress, cancellation and expiry. It is a **separate loopback development service**, not part of the public directory. Its ready/join response remains gated by default. The unchanged original U28 server has now accepted a native assignment, loaded Datacenter, started play and reported `Fullfilled`. A real player used the native lobby Start flow, loaded Datacenter, and reached the original game server. The server logged no network close or fatal error for over 30 seconds. This is one local player, not the two-player revival gate.

## Reproduce the verified part

```sh
node --test test/native-session-pilot.test.mjs
node scripts/native-session-pilot.mjs --check
cargo test --locked --features developer-tools --manifest-path launcher/Cargo.toml
```

The HTTP check uses a simulated provider, issues real HTTP requests and verifies that unverified readiness is rejected. Simulator evidence does not prove Pavlov startup, player joining, Steam membership, native authentication, ownership transfer or a complete match.

Without `--check`, the coordinator listens on **127.0.0.1:3130** and writes private client/provider configuration and SQLite state under a fresh `.local/native-session-pilot-*` directory. It never launches game processes, exposes RCON, downloads content or opens router/firewall rules. Do not put it behind a public proxy. Its credentials and database must stay private.

## Explicit developer adapter opt-in

The developer build can read `Diagnostics/native-session-pilot.json` under the launcher's local data folder. An operator must deliberately copy the pilot's private `client.json` there to opt in. Its origin must be literal HTTP loopback; HTTPS/public hosts, credentials embedded in URLs, paths and redirects are rejected. Only the four native client session routes are forwarded. Browser-origin requests and non-JSON requests are refused. Native client traffic cannot reach provider dispatch/report operations through this adapter.

Normal player builds omit the pilot adapter and diagnostic recorder. Nothing enables this feature in the existing release. The diagnostic executable and helper were started manually by the player after automatic approval review blocked agent-controlled replacement/launch. Do not stop a running helper or repeat a launch that execution policy has rejected.

The recorder saves bounded field shapes and response statuses, without headers or JSON values, under `Diagnostics/native-session-shapes.jsonl`. Numeric/dynamic keys are redacted. It does not record raw Steam credentials or claim a Steam identity is verified.

## What still has to work

1. **Verified:** stock server flags `-SERVERKEY`, `-MSURL`, `-REGION` and `-MAXTRIES` enable its native dispatcher. Dispatch uses a `ServerKey` header and a JSON `port`/`region` body. The server and EOS SDK match the downloaded Steam depot. An absolute Linux `-userdir` avoids the observed invalid EOS cache-directory crash.
2. **Verified server assignment:** the original worker accepted `session` with map/mode/settings/id/key. Its first report contains only `id`; readiness adds `status: Fullfilled` and player counts; later reports omit status. The isolated native-worker adapter authenticates and merges these partial reports. The internal provider token and `dispatchKey` remain community extensions, separate from the original wire protocol.
3. **Basic local handoff verified:** the original lobby reads `connectUrl` and executes it through `APlayerController::ConsoleCommand`. Returning a bare endpoint silently failed; `open <IPv4>:<port>` produced a real network join and player-confirmed Datacenter load. The endpoint comes only from validated configuration. The default coordinator still refuses `Fullfilled`; `--native-trial --native-address=<local-worker-IPv4>` is an explicit isolated trial opt-in, not public Steam identity verification.
4. Native client create, status and join bodies have now been captured live, including the `id` field. Empty team arrays are verified; nonempty team identity formats remain rejected. A real cancel after an established match and ownership transfer still need testing.
5. Run two players, including an original Workshop download, owner departure, match completion and map-change/reconnect before calling this supported.

[Steam documents automatic lobby-owner transfer](https://partner.steamgames.com/doc/api/ISteamMatchmaking). That is separate from transferring a running game process or its state. The coordinator's cancellation test preserves a simulated established match when a waiting/lobby request is cancelled; it is not evidence that Pavlov host migration works. A dedicated match's lifetime should be independent of which player owns the lobby.

The launcher-side Quick Session draft was saved privately and excluded from this change because it does not satisfy native in-game hosting. The existing community-server hosting flow remains available.

## Native media type regression

The unchanged U28 worker sends `Content-Type: text/json` with native `version: 0.95.30`. An application/json-only check incorrectly returned HTTP 415 until the worker exhausted its retries; the client helper had the same restrictive check and did not record early HTTP 403 rejections. Both pilot HTTP boundaries now accept the exact JSON media types `text/json` and `application/json`. Browser-Origin requests and simple browser form/plain content types remain rejected. The developer pilot console now shows startup text and native response codes. The corrected client handoff subsequently reached the server and loaded Datacenter in a local player test.

## Native join command regression

A real lobby completed create, status polling and join with HTTP 200; the original worker loaded Datacenter and reported `Fullfilled`. No real network player arrived, and the session ended while empty. Read-only inspection of the original join callback and exported player-controller vtable identified `APlayerController::ConsoleCommand`, rather than `ClientTravel`, as the consumer of `connectUrl`. The response now supplies `open <IPv4>:<port>` using only the validated configured worker endpoint. Arbitrary addresses containing command text are rejected. Epic documents the [open connection command](https://dev.epicgames.com/documentation/en-us/unreal-engine/testing-and-debugging-networked-games-in-unreal-engine). HTTP success is evidence of URL delivery only; the corrected response subsequently produced a real server-side network join and player-confirmed Datacenter load. No network close or fatal error appeared over the next 30 seconds. Two-player, remote-network, Workshop, Steam identity and lobby-owner transfer tests remain outstanding.

## Repeated matches and mode selection

The default development provider now opts into all valid native map and mode identifiers; profiles may retain explicit capability lists. Content availability and build compatibility still determine whether a selection loads. SND has a local player join record; the additional modes are configured capabilities and still require individual live tests. A selection without a matching configured provider now returns HTTP 409 before queuing. Previously the SND-only provider accepted TDM requests into an unserviceable queue. Tests cover an Ended report releasing the provider for a fresh TDM assignment and resetting its readiness.

To restart this private coordinator without replacing its credentials or SQLite session history, pass `--resume=<existing .local/native-session-pilot-UUID directory>` from the same checkout. Outside directories and symlinks are rejected. A live resume retained client/provider/worker configuration and both existing session records. The local test supervisor separately restarts its own original worker after a native match ends; it leaves the backend running. This does not prove host migration or a two-player match.

## Reusable instance profiles and Update 22

[Native instance hosting](native-instance-hosting.md) describes profiles with multiple stable worker IDs, configurable addresses, game/status ports, maps, modes and regions. Queues are build-pinned, workers authenticate independently, and an existing database cannot be relabeled as another build. Native worker callbacks restore their existing assignment after a coordinator restart rather than claiming a second session. A real HTTP test covers two simulated Update 22 workers, distinct endpoints and credentials, restart, and resumed reports. This is protocol evidence, not two-player evidence.

Update 22 uses `POST /v2/server/find/<map>/<mode>/<region>`, legacy status/join routes, and worker query/ready/report URLs. Its unchanged original Linux server accepted a flat `result: OK` assignment, loaded Datacenter, and sent readiness and player-count reports. Its native client adapter and separate helper are built; the live client test is waiting for the helper to be opened manually. No Update 28 worker may accept its sessions.
