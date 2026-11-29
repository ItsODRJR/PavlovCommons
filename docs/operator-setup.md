# Linux operator setup

You control your game host. The directory cannot launch it, change its maps, or administer it. First confirm your actual client/server builds using [compatibility](compatibility.md). You may enroll and publish a directory listing even while game compatibility is blocked.

## 1. Create the listing

Visit `/operator` on your community directory's HTTPS URL. Sign in with the operator account supplied by your community. If registration is enabled, create an account with a unique password of at least 12 characters; otherwise ask the community operator for access. Register a descriptive name and public address. This creates a private draft with a stable URL. Add three rotation lines, for example:

```text
1661803933 | Mirage (check availability) | SND
2252266456 | Laser Tag Small (check availability) | DM
1758245796 | Workshop sample (check availability) | GUN
```

Use IDs from original **Steam Workshop for app 555160**, not mod.io IDs. These are illustrative references, not a vetted playable rotation. Review each Steam page for existence, app, description and legacy compatibility. Save and preview, then publish. Saving later edits does not change the public snapshot until you publish again. The published rotation is informational; configure your actual game server separately using supported interfaces for your verified build. It is never inferred from the current map.

## 2. Install the agent

Prerequisites: Linux with Python 3.10+, an HTTPS directory URL, outbound DNS/HTTPS, and a readable copy of this repository. No Python packages needed. Have your Linux administrator create a dedicated service account and state directory:

```sh
sudo useradd --system --home /var/lib/pavlov-directory-agent --shell /usr/sbin/nologin pavlov-directory
sudo install -d -o pavlov-directory -g pavlov-directory -m 700 /var/lib/pavlov-directory-agent
```

Place the source in `/opt/pavlov-directory`, owned by the administrator and readable by the service account. Do not copy game files into it. At the operator desk choose **Issue / rotate enrollment**. This immediately invalidates any previous agent, even before the new one enrolls. Copy the one-time code and use the hidden/private terminal session on your host:

```sh
sudo -u pavlov-directory python3 /opt/pavlov-directory/agent/agent.py \
  --directory https://YOUR-DIRECTORY \
  --config /var/lib/pavlov-directory-agent/agent-config.json --enroll
```

Paste the code at the prompt within ten minutes. The resulting credential file is atomically written mode 0600. Never send it or your RCON password to a directory administrator. The code has only enrollment scope for this one server. For noninteractive enrollment, provide `ENROLLMENT_CODE` using your secret manager rather than command-line arguments or shell history.

Check reporting without claiming game health:

```sh
sudo -u pavlov-directory python3 /opt/pavlov-directory/agent/agent.py \
  --directory https://YOUR-DIRECTORY \
  --config /var/lib/pavlov-directory-agent/agent-config.json --once
```

This sends unknown game status, map and players. The page should show agent reporting and game unknown. For demo-only simulated data, explicitly add `--simulator`; the public page labels it as simulation. Never use simulator evidence to claim a playable server.

## 3. Enable local telemetry when supported

The optional adapter follows documented Pavlov RCON framing and sends only `ServerInfo`. It is protocol-tested against fixtures; it has **not** been tested against original Update 28 binaries. Verify RCON on your chosen real server before selecting `--rcon`.

Keep RCON inaccessible from the internet, using your host's firewall and game-supported bind settings. The agent connects only to `127.0.0.1:9100` (`--rcon-port` changes the port). Keep the existing game server's authentication and anti-cheat intact. For the game's RCON configuration, consult the [documented RCON interface](https://pavlovwiki.com/index.php/Rcon_Overview_and_Commands) and the version-matched game-server instructions. Do not give the platform any administration password.

Create `/etc/pavlov-directory-agent.env`, root-owned mode 0600, with:

```text
DIRECTORY_URL=https://YOUR-DIRECTORY
RCON_PASSWORD=your-local-rcon-password
```

Systemd reads the environment file before switching users. The password stays on your Linux host. Customize the supplied unit if your RCON port differs. If RCON is unavailable or authentication fails, the agent reports **unknown**, not offline or zero players. The game build remains unknown because `ServerInfo` does not establish a Steam BuildID. Do not equate an RCON reply with an externally joinable server.

```sh
sudo install -m 644 /opt/pavlov-directory/agent/pavlov-directory-agent.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now pavlov-directory-agent
sudo journalctl -u pavlov-directory-agent -n 30
```

The unit uses `--rcon`. Omit that flag for unknown-only reports. No inbound port is required for the agent. HTTPS certificate validation stays enabled. For an enterprise CA configure Python's standard trust environment (`SSL_CERT_FILE`) with your administrator; do not disable verification.

## 4. Verify loss and recovery

Open the public page in another browser session. Confirm source, report time, agent reporting, current-map report and **separate** join gate. Stop the agent service, wait over 90 seconds (default), and reload. Agent must show timed out; game status must show unknown. The last report and published rotation remain available.

Start the same service with the same config. Reporting must recover at the same URL without enrollment. Restart the directory using the same SQLite database, then verify the running agent recovers on its next retry. Restart the agent independently. Confirm there is one listing, the same ordered IDs, and the same enrollment file. Database loss is not a routine restart; restore from backup rather than enrolling duplicate listings.

Repeat enrollment on a **second independently operated Linux machine**, with its own account/listing/code/config. Do not copy the first host's credential. Record host identifiers, software versions and UTC report times in [the evidence record](evidence.md). WSL and two processes on one machine do not pass this host-pilot gate.

## 5. Rotate and revoke

Issue a new enrollment code; an old agent must receive HTTP 401 immediately, and the supplied agent exits on rejection. Stop its service, enroll with the new code into the same config path, then restart. The server URL and rotation must remain unchanged. Choose **Revoke agent** to reject all future reports for that credential. Unpublishing is different: it hides the listing while keeping agent enrollment intact.

An authentication rejection requires deliberate re-enrollment; network errors retry every 30 seconds. Logs print only failure categories/status codes, never credentials or raw RCON responses. Enrollment and reporting use HTTPS except for a loopback local demo. If nothing reports, check the directory URL, service environment, HTTPS trust, clock-independent receipt timeout, then the agent journal. A missing game telemetry interface should still leave the agent reporting with unknown fields.

The directory URL must be the final address: redirects are rejected so credentials cannot be forwarded elsewhere. Do not embed credentials, query parameters or fragments in it. `--once` exits nonzero when delivery fails or the directory does not acknowledge the report; continuous mode retries transient failures and exits on authentication rejection or a redirect. Check directory readiness separately with `curl --fail https://YOUR-DIRECTORY/api/health`; this is a database check, not a game or VR check.

The RCON adapter is now verified against original server build **8076883**, including native map/count reports. Empty startup map labels and unavailable counts remain null. A native map change was tested locally; no Workshop/player reconnect or internet reachability follows from this result. For a repeatable finite real-server test and this PC's home-host networking plan, use [home-host.md](home-host.md). It does not require a public RCON port or forwarding administration to the platform.
