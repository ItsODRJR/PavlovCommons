# Native lobby pilot — not playable yet

Update 28's real **Start** request was captured on November 29, 2026. It posts `map`, `mode`, `region` and match `settings` to `/sessions/v1/create`. The existing discovery adapter returns HTTP 501. That is a confirmed missing feature, rather than a headset setting. See the [redacted evidence](evidence/native-lobby-create-2026-11-29.json).

The new coordinator implements a real persistent queue, scoped provider assignments, reconnecting to an assignment after restart, progress, cancellation and expiry. It is a **separate loopback development service**, not part of the public directory. Its ready/join response remains gated by default. The game server's native dispatch connection and join-key format have not been verified; no native match has started through it.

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

1. Configure an original dedicated server's native dispatcher to talk to the coordinator using a documented or live-tested interface. Static client code exposes dispatch/report routes, but that is not proof of a supported server URL override.
2. Measure the server's native dispatch/report authentication and settings contract. The pilot's provider token and `dispatchKey` are **community extensions**, not an inferred official authentication format.
3. Verify the native join-key encoding and original client/server handshake. The default coordinator refuses `Fullfilled` until this is established. A successful-looking JSON response must not substitute for a real server.
4. Observe the remaining client status/join/cancel request fields. The `id` shape used in the coordinator follows static callback inspection and fixtures; only create has been captured live. Empty team arrays are verified; nonempty team identity formats remain rejected.
5. Run two players, including an original Workshop download, owner departure, match completion and map-change/reconnect before calling this supported.

[Steam documents automatic lobby-owner transfer](https://partner.steamgames.com/doc/api/ISteamMatchmaking). That is separate from transferring a running game process or its state. The coordinator's cancellation test preserves a simulated established match when a waiting/lobby request is cancelled; it is not evidence that Pavlov host migration works. A dedicated match's lifetime should be independent of which player owns the lobby.

The launcher-side Quick Session draft was saved privately and excluded from this change because it does not satisfy native in-game hosting. The existing community-server hosting flow remains available.
