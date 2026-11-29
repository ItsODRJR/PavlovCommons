# Automatic relay hosting

New servers use **Automatic relay** by default. **Direct connection** remains available for a public-IP server with working UDP forwarding. Existing saved servers keep their previous direct connection until the operator changes it.

The host still runs Pavlov and its maps. The launcher makes an outbound QUIC connection to a community relay; players connect to the relay's allocated UDP address. Hosts need their existing Steam-published listing or scoped Linux enrollment, with no separate tunnel account. The relay sees the host's connection address; players receive the relay address. There is no automatic fallback that publishes the home IP when the relay fails.

Choose **Host → Edit → Connection**, save, and restart a stopped server. Publish a new listing if needed. The card and **Console** show whether the relay is connected. Direct mode requires the host's own game UDP forwarding. Automatic mode binds the local Windows forwarding sockets to localhost and does not require a home-router inbound rule. Neither mode changes firewall, VPN, router or WSL settings.

The community operator must enable the relay first. A community without `/api/relay/config` or with `enabled: false` cannot provide Automatic relay yet; the app explains that instead of advertising a working tunnel. Changing a draft alone does not update an already-published listing on an older directory. Restart/publish after the community upgrade, or explicitly choose Direct.

## Ubuntu community operator

These steps extend the [existing directory deployment](vps-deployment.md). They do not install game binaries or Workshop content. Keep the directory database, environment file, service account and existing agent credentials.

1. Pull the matching source revision and build the native relay with a current stable Rust toolchain:

   ```sh
   cargo build --locked --release --manifest-path relay-core/Cargo.toml
   ```

2. Create a dedicated unprivileged system account `pavlov-relay` (if absent), and `/etc/pavlov-relay` owned by root with group `pavlov-relay` and mode 0750. Install the built binary as root-owned executable `/usr/local/libexec/pavlov-commons-relay` (0755). The relay account must not have access to the directory database, Steam API key, signing key or agent credentials.

3. Generate a TLS identity **only when the files do not already exist**:

   ```sh
   sudo openssl req -x509 -newkey rsa:3072 -nodes -days 365 \
     -subj /CN=commons-relay -addext subjectAltName=DNS:commons-relay \
     -keyout /etc/pavlov-relay/relay-key.pem \
     -out /etc/pavlov-relay/relay-cert.pem
   sudo chown root:pavlov-relay /etc/pavlov-relay/relay-{key,cert}.pem
   sudo chmod 640 /etc/pavlov-relay/relay-{key,cert}.pem
   sudo install -m 0644 /etc/pavlov-relay/relay-cert.pem /etc/pavlov-commons/relay-cert.pem
   ```

   Create `/etc/pavlov-commons/relay-signing.key` once using `openssl rand -hex 32`, mode 0600 and owner `pavlov-directory`. Keep that key readable only by the directory, never by the relay account. Do not print secrets or overwrite existing keys. Renew the certificate before expiry and deploy its public copy with the same TLS identity.

   Install `deploy/relay.json.example` as `/etc/pavlov-relay/relay.json`, root-owned with group `pavlov-relay`, mode 0640. The sample uses UDP 7000 for QUIC, 32 assigned game UDP ports 20000–20031, and their status ports 20400–20431. The directory environment's port start/capacity must match this file. These are relay-side ports, independent of each host's local game port.
4. Add the relay settings from `deploy/directory.env.example` to the existing environment. Set `RELAY_PUBLIC_IPV4` and `RELAY_HOST` to the relay VPS's public IPv4 and enable `RELAY_ENABLED=1`. Keep `RELAY_AUTH_PORT=3901` loopback-only. The public certificate is delivered to launchers through the community's HTTPS API; the private key and signing key stay on the VPS.
5. Install `deploy/pavlov-relay.service`. Restart the directory to expose the new API and private authorizer, then start the relay service. Preserve any local systemd overrides and existing web/SSH services.
6. Allow only UDP 7000, 20000–20031 and 20400–20431 for this sample allocation in the VPS/provider firewall. Do not expose TCP 3901, game RCON, the database, or either private key. Do not proxy the game UDP address through an ordinary Cloudflare HTTP proxy. Existing Caddy HTTPS routing stays in place for directory APIs.
7. Verify `/api/relay/config` returns `enabled: true`, then enroll/publish a host, start it in Automatic mode, and test from another internet connection. A connected tunnel or successful echo is not proof of a Pavlov match.

Use multiple geographically close relay nodes only after the single-node pilot is verified. Relayed traffic consumes VPS bandwidth and can add latency. The service bounds sessions, packet reassembly, clients and per-session bandwidth, but this project has not received an external security audit.

## Separate Linux game host

Keep the normal [Linux agent](operator-setup.md) reporting game observations with its existing enrollment. Build the same `commons-relay` executable on that host, then run:

```sh
commons-relay host /path/to/agent-config.json 7777
```

The config must contain the existing `directory`, `serverId` and `token`; it is read locally and must remain private. The command selects relay mode for that published listing, tunnels only local game UDP 7777 and status UDP 8177, renews authorization, and reconnects with the same identity. It does not start Pavlov or expose game administration. Keep the agent running separately; its heartbeat supplies game status and unknown values remain unknown. Stop the tunnel and select Direct in the directory/launcher when returning to direct hosting.

For a Windows-exported game setup, enroll the Linux agent first and use this command with the selected local port. The exported `server.json` contains no reporting credential.

## Verification and limits

From a clean checkout with Node and Rust installed:

```sh
cargo test --locked --manifest-path relay-core/Cargo.toml
node scripts/relay-demo.mjs --check
```

The demo uses a **simulated game with real encrypted UDP transport**. It checks two independent clients, both UDP channels, directory/host/relay restarts, stable listing/ports/rotation/enrollment and revocation. It writes private runtime files and evidence under `.local/relay-demo-*`, and stops only its own test processes. It does not download games, modify the live community, or claim a VR playtest.

Native transport tests also cover packet boundaries up to 65,507 bytes, out-of-order fragments, bounded reassembly, certificate rejection, authorization renewal on the same connection, and revocation. Real Update 22 and Update 28 matches through a publicly deployed relay remain separate release gates until recorded.
