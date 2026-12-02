# Growing the game worker pool

Players keep the same community address and launcher. The directory coordinates lobbies; each enabled game slot runs one original Pavlov server process and hosts one match at a time. More slots provide more simultaneous matches. Adding a machine or increasing its explicitly provisioned slots needs no client update.

This does not buy VPSs or create CPU/RAM. Slots are operator-managed capacity, with a warm process per enabled slot. Start small, measure CPU, memory, disk and bandwidth, and add slots after adding resources. Each generated systemd unit defaults to a 2 GiB memory ceiling and one core of CPU quota. These are per-process ceilings, not admission guarantees; reserve enough host resources before enabling a slot. The implementation accepts up to 256 declared slots per build, with bounded queues and separate credentials. It does not automatically spin up unlimited processes on the current VPS.

## Inspect and tune

Run these commands as the VPS administrator from `/opt/pavlov-commons`, using the maintained Node binary installed there:

```sh
NODE=/opt/node-v24.22.3-linux-x64/bin/node
sudo "$NODE" scripts/native-worker-pool.mjs list --config /etc/pavlov-native/update28/service.json
sudo "$NODE" scripts/native-worker-pool.mjs limits --config /etc/pavlov-native/update28/service.json --max-queued 4 --queue-timeout-seconds 120
sudo systemctl reload pavlov-native@update28
sudo journalctl -u pavlov-native@update28 -n 10 --no-pager
```

`pool.maxQueued` defaults to enabled slot count; `queueTimeoutSeconds` defaults to 90 and accepts 30–900. The total allocation ceiling is enabled slots plus the configured waiting allowance. Pending client downloads also consume the allowance; it is not an unbounded background download queue. Actual assignment still requires the correct build/capabilities and the worker's original authenticated SDK. An offline or disabled slot cannot provide fake readiness. All production game workers currently host in America; other in-game region preferences retain the existing America fallback.

The CLI lists only IDs, endpoints, availability and limits. It never prints credentials. It saves private backups, checks root ownership on Linux, serializes edits with a lock and replaces configurations atomically. A lock left after a killed CLI needs administrator inspection before removal. Invalid edits do not replace the working configuration.

## Add a machine or isolated slot

Create an enrollment bundle privately on the coordinator. Use the new machine's actual public game IPv4 and an unused game port (its status port is game port plus 400):

```sh
sudo "$NODE" scripts/native-worker-pool.mjs add --config /etc/pavlov-native/update28/service.json --id america-u28-two --address NEW_PUBLIC_IPV4 --port 19328 --runtime-template /etc/pavlov-native-workers/update28/runtime.json --output /root/america-u28-two
sudo systemctl reload pavlov-native@update28
```

This creates a **disabled** slot and private `worker.json`, `runtime.json` and systemd service files. A declaration alone does not advertise usable capacity. Worker and provider credentials are generated separately; only the worker credential is exported. Never commit or publish bundles, live profiles, keys or backups.

On the worker machine:

1. Install the project runtime and matching licensed original server build. Use the existing provisioning/import instructions for the restricted `pavlov-worker-update28` account and build files; do not activate a duplicate default slot. Keep the original executable hash checks and Steam authentication. Adapt paths in the private runtime bundle to that machine, including its library and private content-key file.
2. Securely copy the bundle's JSON files into `/etc/pavlov-native-slots/america-u28-two/`, root-owned, group `pavlov-worker-update28`, directory mode 0750 and file mode 0640. Copy the generated unit into `/etc/systemd/system/`. Its state directory is unique to this slot.
3. Keep the coordinator and content broker private. For a separate machine, establish an authenticated persistent SSH tunnel from that worker to the master, forwarding local `127.0.0.1:4131` to the master's `127.0.0.1:4131` (U28; U22 uses 4141). Either run a separate local content broker or forward local `127.0.0.1:6701` to the master's content broker, supplying only that build's content credential at the private path referenced by `contentKeyFile`. Use a dedicated restricted SSH key, pinned host key, `ExitOnForwardFailure`, keepalives and `PermitOpen` limited to these destinations. Do not reuse the master administrator's SSH credentials or expose these TCP listeners publicly. The native worker continues using its authenticated loopback protocol through the tunnel. UDP gameplay goes directly to the declared worker's public address.
4. Open only this slot's game/status UDP pair on the worker and its provider firewall. Leave SSH, unrelated services, RCON, databases and private TCP ingress unchanged. Validate the runtime using `native_instance_runtime.py --config=/etc/pavlov-native-slots/america-u28-two/runtime.json --check`, then install the unit with `systemctl daemon-reload`. Keep the tunnel supervised separately, with worker startup ordered after it.
5. On the coordinator, run `resume` below and reload, then start the worker with `systemctl enable --now pavlov-slot-america-u28-two` on its machine and inspect its journal. Once the slot's original SDK reports in, existing clients can use it. Verify a real outside-player join, the intended map/version and player count before relying on the new slot.

```sh
sudo "$NODE" scripts/native-worker-pool.mjs resume --config /etc/pavlov-native/update28/service.json --id america-u28-two
sudo systemctl reload pavlov-native@update28
```

For U22 use `update22`, its runtime template, worker account and private ingress port 4141. Different machines may reuse the same game port; slots on the same public address must have nonoverlapping game/status pairs.

**U28 isolation:** the original game's Workshop cache endpoint is fixed at `127.0.0.1:6700`. Run each U28 slot in its own machine or properly configured network namespace/container with its own loopback network and per-slot UDP forwarding. `PrivateTmp` isolates files, not TCP ports. Do not run two exported U28 units in the same ordinary host network namespace; they will collide at that cache port. U22's private temporary content paths are isolated by its systemd unit. The operator tool does not create network namespaces or change NAT rules automatically.

## Drain and remove without kicking players

```sh
sudo "$NODE" scripts/native-worker-pool.mjs drain --config /etc/pavlov-native/update28/service.json --id america-u28-two
sudo systemctl reload pavlov-native@update28
```

Draining stops new assignments to that slot, preserves its current server, join credential and reports, and allows the match to end normally. Do not stop its service while players remain. After its match ends, remove its declaration and reload; then stop that slot's unit and remove only its own UDP firewall rules/tunnel when no other slot uses them.

```sh
sudo "$NODE" scripts/native-worker-pool.mjs remove --config /etc/pavlov-native/update28/service.json --id america-u28-two
sudo systemctl reload pavlov-native@update28
```

If a worker still owns a match, removal or credential/endpoint changes are rejected. Keep it declared and draining until the match ends, then retry reload. Invalid reloads leave the previous pool running; inspect the coordinator journal for confirmation. `resume` cancels draining. Existing worker adapters remain in memory during successful reloads, so live join URLs do not require a new handshake. Only instances and pool policy can change live; transport identities, database/build, auth keys and content policies need their ordinary reviewed deployment procedure.

This coordinates dedicated processes, not player-to-player game-state migration. More capacity does not make an incompatible Workshop revision work on another game build.
