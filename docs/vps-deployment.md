# Ubuntu VPS deployment

For optional native lobbies, [prepare the authenticated HTTPS gateway and isolated America workers](production-native-lobbies.md) after this directory setup. That optional hosting extension requires licensed original server content and a launcher with native-lobby support. Do not expose the developer pilot to enable it.

This deploys the HTTPS directory, operator desk, outbound-agent enrollment API, and read-only game discovery. Game servers remain on independently controlled hosts. The VPS does not need Steam, Pavlov, Workshop packages, a headset, RCON passwords, or game-server administration access.

## Requirements

Use a supported Ubuntu LTS, a maintained Node.js 24 LTS (22.13+ is the API minimum, not a recommendation to install an old patch), Python 3.10+, Git and a current Caddy supporting `request_body` (2.10+). Use official Node and Caddy installation instructions and validate downloaded runtime checksums. Do not deploy the old pinned development Node runtime from `scripts/prepare-linux-node.sh`.

Have a DNS name pointing at the VPS and ports 80/443 reachable. Keep your existing SSH port/session allowed before changing any firewall. Do not expose Node port 3000, diagnostic ports 3107–3112, SQLite, or RCON. No game UDP ports are required on a directory-only VPS. A provider firewall and host firewall are complementary.

## Install

Review the source before running it. As your normal sudo-capable deployment user:

```sh
git clone https://github.com/ItsODRJR/PavlovCommons.git
cd PavlovCommons
node --version
npm test
python3 -m unittest discover -s test -p 'test_*.py'
sudo useradd --system --home /var/lib/pavlov-directory --shell /usr/sbin/nologin pavlov-directory
sudo install -d -m 0755 /opt/pavlov-commons
sudo install -d -m 0750 -o root -g pavlov-directory /etc/pavlov-commons
sudo cp -a server.mjs package.json lib public config agent scripts /opt/pavlov-commons/
sudo chown -R root:root /opt/pavlov-commons
sudo cp deploy/directory.env.example /etc/pavlov-commons/directory.env
sudo chown root:pavlov-directory /etc/pavlov-commons/directory.env
sudo chmod 0640 /etc/pavlov-commons/directory.env
sudo cp deploy/pavlov-directory.service /etc/systemd/system/
```

If the service user or destination already exists, inspect it and reuse deliberately; never delete an existing deployment or database. There are no npm runtime dependencies to install. Edit `/etc/pavlov-commons/directory.env`: set the exact `PUBLIC_ORIGIN=https://YOUR_DOMAIN`, retain loopback binding, secure cookies, closed signup and trusted loopback proxy. The origin must have no trailing slash/path. Confirm the unit's `/usr/bin/node` is your maintained Node executable; adjust that path if needed.

Review `deploy/Caddyfile`, replace the example domain, and merge the site into your existing Caddy configuration. Do not overwrite other sites. Caddy sets `X-Commons-Client-IP` from the actual connecting peer; Node ignores this header unless a loopback reverse proxy is explicitly trusted. If another proxy/CDN precedes Caddy, configure that trust boundary separately instead of trusting arbitrary forwarded headers. Provider-level filtering may still be needed for large attacks.

```sh
sudo caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile
sudo systemctl daemon-reload
sudo systemctl enable --now pavlov-directory
sudo systemctl reload caddy
curl --fail http://127.0.0.1:3000/api/health
curl --fail https://YOUR_DOMAIN/api/health
```

systemd creates private persistent storage at `/var/lib/pavlov-directory`; the code is root-owned/read-only to the service. The service runs without root or capabilities, with a filesystem sandbox and bounded memory/tasks. Caddy obtains and renews the TLS certificate. Never bypass certificate verification in clients.

## First operator and additional hosts

Production signup is closed. After the first start initializes the schema, create an account offline. The password is prompted without echo and must not be placed in shell history, environment files, Codex messages or source:

```sh
sudo systemctl stop pavlov-directory
sudo -u pavlov-directory python3 /opt/pavlov-commons/scripts/create-operator.py --database /var/lib/pavlov-directory/directory.sqlite --email YOUR_EMAIL
sudo systemctl start pavlov-directory
```

Repeat for trusted operators. The tool refuses duplicate accounts; it does not reset an existing password. Sign in at `https://YOUR_DOMAIN/operator`, register a draft server, choose Update 22 or 28, enter its reachable **public IPv4:game-port**, add an ordered Workshop rotation, preview, and publish. The directory permits descriptive DNS addresses, but the legacy native game discovery adapter currently requires numeric public IPv4. IPv6-only and private/LAN addresses are not advertised in that adapter. A public address is not proof of reachability.

Enroll on each independent game host using [operator setup](operator-setup.md) and its own one-time code. The agent reports outbound over HTTPS. Keep its token/config readable only by that host's service user. RCON, if used for telemetry, stays localhost-only and its password never goes to the directory. Rotate enrollment and verify the previous credential is rejected; revoke the agent and confirm updates fail. Each host needs its own token and stable listing UUID.

## Players and game discovery

In launcher **Settings**, enter `https://YOUR_DOMAIN` and choose **Save settings**. The launcher uses a small local, loopback-only helper for legacy game HTTP discovery while fetching public listings from your VPS over verified HTTPS. Public discovery uses Update 22 `GET /v1/servers` and Update 28 `POST /servers/v1/list`. If native lobbies are enabled and the player completes Steam verification, the helper separately forwards the selected build’s supported session routes to the authenticated HTTPS gateway with build-scoped authorization. It does not forward browser cookies or expose worker administration or RCON. Unsupported routes fail. The helper is a separate background process; the game does not need the UI window to stay open.

The legacy development probe also uses port 3107. If it is already running on a test PC, stop that specific older probe before switching to a VPS community. The launcher refuses to kill or replace an unrelated listener. A helper already connected to a different community must be closed before changing communities. Never expose port 3107 outside localhost.

Only published, fresh, build-matching reports with public IPv4 addresses appear in game discovery; simulator reports are excluded. Unknown player counts stay unknown in the directory and are omitted from native responses (old clients may display their own zero default). Neither discovery nor the configured version proves successful gameplay. No Steam identity or authentication success is fabricated. Update 28 retains the existing separately verified local routing-copy behavior; original files/libraries are preserved. It requires a legitimate Steam-owned build. Public two-machine joins, Steam/session behavior, map-version parity, complete TTT rounds and reconnect after rotation remain release gates. VPS discovery must not be described as a completed playable revival until tested.

## Backups, updates and acceptance

```sh
sudo -u pavlov-directory python3 /opt/pavlov-commons/scripts/backup-directory.py --database /var/lib/pavlov-directory/directory.sqlite --output /var/lib/pavlov-directory/backup-YYYYMMDD.sqlite
```

This uses SQLite's backup API and integrity check, including committed WAL content. The backup contains account hashes and agent/session credentials; keep it private and encrypt off-site copies. Do not commit or upload it to GitHub. Restore only while stopped, preserve ownership/mode, and handle the database/WAL/SHM as one stopped-service recovery operation. Test restoration on a separate temporary instance first. Keep the prior source release and a pre-upgrade backup; never roll code back across an incompatible schema without its matching database backup.

Before calling the VPS ready, check: HTTPS certificate, closed signup, unauthorized writes rejected, Node bound only to loopback, public discovery excludes internal addresses, and service restarts retain listing UUIDs/rotations/enrollment. From a second host, enroll, report, disconnect and confirm expiry. Rotate/revoke tokens. Reboot once with a safe SSH recovery path and confirm service recovery. Audit logs without printing credentials. Run actual Update 22 and Update 28 clients from outside the VPS network and record outcomes separately.

Security measures reduce risk; they do not make this unhackable. There is no MFA, email verification/recovery, external audit or distributed rate limiter. Use restricted operator onboarding for the pilot. See [security policy](../SECURITY.md).

References: [systemd sandboxing](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html), [Caddy reverse proxy](https://caddyserver.com/docs/caddyfile/directives/reverse_proxy), [Caddy body limits](https://caddyserver.com/docs/caddyfile/directives/request_body), [Node HTTP limits](https://nodejs.org/api/http.html).

## Steam publishing (0.7.0)

Deploy the updated `server.mjs`, `lib/`, and `public/` together and restart the directory service after taking the usual database backup. The SQLite migration adds flow/nonce tables and keeps existing users, listings and enrollments. `SIGNUP_ENABLED=0` should stay set: Steam publishing is a separate identity flow and does not create email/password accounts.

Check `https://YOUR-DOMAIN/api/steam/config` returns `steamPublishing: true`. The current launcher detects an older server and gives an update-required message. Keep `PUBLIC_ORIGIN`, HTTPS, `COOKIE_SECURE=1`, `TRUST_PROXY=loopback`, and Caddy's overwritten `X-Commons-Client-IP` configuration. The detected listing address is the launcher's HTTPS peer IPv4, not an arbitrary submitted address. This does not probe or verify the game UDP ports.

For public Steam profile names, set `STEAM_WEB_API_KEY` privately in the service environment. Only the VPS uses that key for Valve's documented [GetPlayerSummaries](https://partner.steamgames.com/doc/webapi/ISteamUser#GetPlayerSummaries) endpoint. Identity is checked with [Steam OpenID](https://partner.steamgames.com/doc/features/auth). OpenID needs no key. Without the key or during profile lookup failure, the listing uses the verified SteamID/profile URL and a generic Steam-player label. Never put the key in Git, the Windows app or a public support message.

`BLOCKED_SERVER_WORDS` adds comma-separated moderation terms; `STEAM_BLOCKED_IDS` blocks listed SteamIDs from future publishing. The built-in filter normalizes basic spaced/leet evasions but is not comprehensive moderation. Publishing is limited to five servers per SteamID, bounded flows, request rates, and four concurrent provider checks. A blocked SteamID does not automatically remove existing published listings; operators can unpublish the affected rows as part of moderation. Existing scoped credentials can be revoked using the operator tools or service-side administration.

Verify with a real Steam browser sign-in, preview and explicit Publish, then check that re-publishing keeps the same listing ID. Restart older game-host supervisors after updating the app to enable background publication reports. Test with an outside player before treating the address as joinable. No game login, ownership or anti-cheat authorization is inferred from Steam OpenID.

If another reverse proxy sits in front of Caddy, verify the real client-IP handling before enabling automatic publication. A CDN edge address is not the host PC address. Do not trust arbitrary forwarded headers from internet clients.
