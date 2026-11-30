# Automatic relay hosting

New servers use **Automatic relay** with **Public listing off** by default. Enrollment and public visibility are separate. **Direct connection** remains available for a public-IP server with working UDP forwarding. Existing saved servers keep their previous direct connection until the operator changes it.

The host still runs Pavlov and its maps. The launcher makes an outbound QUIC connection to a community relay; players connect to the relay's allocated UDP address. A private host uses browser-verified Steam enrollment, explicit approval and a server-scoped credential. The relay sees the host's connection address; players receive the relay address. There is no automatic fallback that publishes the home IP when the relay fails.

Choose **Host → Edit → Automatic relay**, leave **Public listing off**, then **Set up private relay**. Sign in with Steam and approve **Authorize private host** in the browser. Press **Start**; first start also offers setup if credentials are missing or expired. The card and **Console** show connection status. Share the relay address privately for an outside test. Direct mode requires the host's own game UDP forwarding. Automatic mode binds local Windows forwarding sockets to localhost and does not require a home-router inbound rule. Neither mode changes firewall, VPN, router or WSL settings.

This needs a Windows development launcher built from the private-relay-enrollment revision; older clients tell users to publish and omit running-host reports. No Windows release is published automatically. Publishing remains a separate explicit checkbox/browser approval. Turning it off hides directory/native entries while retaining enrollment, ports, rotation and a live tunnel. **More → Revoke host authorization** hides the listing and invalidates its credential; later Steam-approved setup uses a fresh key with the same server identity.

Steam host grants expire after 30 days and need explicit renewal. Blocked accounts, revoked/changed credentials, expired grants and stopped/stale hosts cannot renew relay leases. Tickets last two minutes; relay authorization is rechecked every five seconds. Running-host reports expire after 90 seconds; an explicit stop report takes effect at the next authorization check. Unknown observations are not proof of a running game. Historical Steam-approved hosts with matching saved publication ownership retain their same credential and private access when unpublished; their old heartbeat format remains compatible for the initial migrated 30-day grant. An unapproved draft cannot obtain that migration. New private enrollments require the updated explicit running report and Steam setup flow.

Private records are omitted from public listing/detail and native discovery responses. A relay UDP address remains reachable if someone knows or guesses it: directory visibility is not game authentication. Keep Steam ownership, authentication and anti-cheat intact. A connected tunnel or echo is not a playable-match result.

The community operator must enable the relay first. `/api/relay/config` must report `enabled: true` and `privateEnrollment: true`; `/api/steam/config` advertises `privateHostEnrollment: true`. An unavailable relay does not cause automatic publication or Direct fallback.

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
     -addext basicConstraints=critical,CA:FALSE \
     -addext keyUsage=critical,digitalSignature,keyEncipherment \
     -addext extendedKeyUsage=serverAuth \
     -keyout /etc/pavlov-relay/relay-key.pem \
     -out /etc/pavlov-relay/relay-cert.pem
   sudo chown root:pavlov-relay /etc/pavlov-relay/relay-{key,cert}.pem
   sudo chmod 640 /etc/pavlov-relay/relay-{key,cert}.pem
   sudo install -m 0644 /etc/pavlov-relay/relay-cert.pem /etc/pavlov-commons/relay-cert.pem
   ```

   Create `/etc/pavlov-commons/relay-signing.key` once using `openssl rand -hex 32`, mode 0600 and owner `pavlov-directory`. Keep that key readable only by the directory, never by the relay account. Do not print secrets or overwrite existing keys. Renew the certificate before expiry and deploy its public copy with the same TLS identity.

   The relay certificate is a TLS **server leaf**, not a CA certificate. OpenSSL distribution defaults can otherwise produce `CA:TRUE`, which rustls rejects with `CaUsedAsEndEntity`. Keep certificate verification enabled. For an existing CA-marked certificate, back up both copies, reissue using the existing private key (`openssl req -new -x509 -key /etc/pavlov-relay/relay-key.pem` plus the same subject/SAN/extensions above), and replace only the certificate and its public copy. Restart the directory to load the public certificate and restart the relay to serve it. Clients obtain the new pin from their next HTTPS lease. Do not rotate host credentials or the signing key, and do not regenerate the TLS private key for this repair. Never roll back to the rejected CA-marked certificate.

   Install `deploy/relay.json.example` as `/etc/pavlov-relay/relay.json`, root-owned with group `pavlov-relay`, mode 0640. The sample starts with two hosts: QUIC UDP 7000, game UDP 20000–20001, status UDP 20400–20401. The directory's port start/capacity must match this file. These ports are independent of each host's local port. Preserve existing allocations when updating a configured relay.
4. Add the relay settings from `deploy/directory.env.example` to the existing environment. Set `RELAY_PUBLIC_IPV4` and `RELAY_HOST` to the relay VPS's public IPv4 and enable `RELAY_ENABLED=1`. Keep `RELAY_AUTH_PORT=3901` loopback-only. The public certificate is delivered to launchers through the community's HTTPS API; the private key and signing key stay on the VPS.
5. Install `deploy/pavlov-relay.service`. Restart the directory to expose the new API and private authorizer, then start the relay service. Preserve any local systemd overrides and existing web/SSH services.
6. Allow only UDP 7000, 20000–20001 and 20400–20401 for this sample in the VPS/provider firewall. Do not expose TCP 3901, RCON, databases or private keys. Do not proxy game UDP through an ordinary Cloudflare HTTP proxy. Preserve existing HTTPS routing.
7. Verify the capability endpoints, approve a private host through Steam, start Automatic mode, and test from another internet connection. Confirm public directory/native responses omit it and unpublishing retains its tunnel. A tunnel or echo is not proof of a Pavlov match.

Use multiple geographically close relay nodes only after the single-node pilot is verified. Relayed traffic consumes VPS bandwidth and can add latency. The service bounds sessions, packet reassembly, clients and per-session bandwidth, but this project has not received an external security audit.

## Separate Linux game host

Keep the normal [Linux agent](operator-setup.md) reporting game observations with its existing enrollment. New private hosts need the same explicit Steam-approved setup; do not authorize a draft by editing its visibility. The updated agent needs successful local RCON observation to report `hostRunning: true`; unknown/simulator observations do not grant private access. RCON credentials stay on the host. Build the same `commons-relay` executable on that host, then run:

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
node scripts/relay-demo.mjs --check --private
```

The demos use a **simulated game with real encrypted UDP transport**. Private mode simulates Steam approval only in its disposable database; production verification is never bypassed. It additionally checks private allocation/renewal, unpublishing without disconnect, public/native exclusion, stopped/expired/revoked access and same-identity recovery. Both modes check two clients, both UDP channels and directory/host/relay restarts. Evidence is stored privately under `.local/relay-demo-*`; only owned test processes stop. No games are downloaded, no live community is modified, and no VR playtest is claimed.

Native transport tests also cover packet boundaries up to 65,507 bytes, out-of-order fragments, bounded reassembly, certificate rejection, authorization renewal on the same connection, and revocation. Real Update 22 and Update 28 matches through a publicly deployed relay remain separate release gates until recorded.

## Backup and rollback

Back up SQLite consistently and keep private copies of the environment, relay TLS identity and signing key outside Git. Preserve those files during updates; encrypt off-VPS copies with a separately held key. For a transport rollback, set only `RELAY_ENABLED=0`, restart the directory, and stop the relay unit. Keep current authorization/privacy code and all database records. Remove only newly added relay UDP rules if the service is being withdrawn; preserve SSH, game ports and unrelated rules.

A full rollback to older directory code needs review: older public views do not strip `hostAuthorization`/`hostRuntime`. Preserve an untouched current backup and prepare a compatible offline copy or retain the new view filtering. Never expose those fields or restore an old database snapshot that discards newer identities, rotations or credentials. Unpublished records must remain unpublished.
