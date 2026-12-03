# Platform operations

The community directory and native coordinators remain private behind the existing HTTPS boundary. Temporary in-game lobbies allocate game-worker slots. Launcher-managed dedicated hosts use Direct or an authenticated outbound relay; private relay visibility stays separate from enrollment.

## Five-minute health checks

Install `scripts/platform-health.py` with root-owned code in `/opt/pavlov-commons`, and the `deploy/pavlov-platform-health.service` / `.timer` units under `/etc/systemd/system/`. Review the configured service names and backup paths for your deployment before enabling the timer:

```sh
sudo systemctl daemon-reload
sudo systemctl start pavlov-platform-health.service
sudo systemctl enable --now pavlov-platform-health.timer
sudo journalctl -u pavlov-platform-health.service -n 100 --no-pager
```

The oneshot checks directory/native/worker/content/relay units, private native capacity, directory API health, disk and memory headroom, and recent restorable SQLite backups. It emits only booleans and bounded counts: no player identifiers, authentication tickets, credentials or log excerpts. It reads private configuration locally to authenticate health requests; no monitoring endpoint is exposed to the internet.

A failed check exits nonzero so systemd records a failed service. The timer retries at the next interval. Check `systemctl --failed` and integrate this service with your existing monitoring if you need remote alerts; this change does not send third-party notifications. Resource checks detect low headroom, not a guarantee that an additional game slot will fit. [Worker pool administration](worker-pools.md).

The restricted oneshot uses root with read-search capability to inspect service-owned private backups and configuration, a read-only filesystem and no writable service directories. It cannot repair or restart game workers. Worker authentication and publicly reachable UDP joins remain separate tests.

## Restore verification and recovery

The current backup locations are `/var/backups/pavlov-directory`, `/var/backups/pavlov-native-update22` and `/var/backups/pavlov-native-update28`. Existing backup timers remain unchanged. The monitor selects the latest `.sqlite` backup in each directory, rejects missing/older-than-36-hour copies, restores each into an isolated in-memory SQLite database and runs integrity checks. It never writes over a live database or prints stored records.

You can check a chosen private backup with `python3 scripts/platform-health.py --restore-check /PRIVATE/PATH/backup.sqlite`. Keep backup contents, private enrollment bundles and keys out of Git and public support reports. The VPS currently has local backup timers; encrypted storage on another machine still needs an operator-selected destination and retention policy. A backup on the same VPS does not protect against losing the VPS.

Before a rollback or full restore, drain game slots, record the current source version, back up live state through `scripts/backup-directory.py`, and test the selected backup separately. Restore only with the affected service stopped and the original ownership/permissions. Do not rotate existing identities/credentials as a side effect. No automatic destructive recovery is configured.

## Release candidate checks

CI builds a complete Windows ZIP: launcher, the checksum-pinned separate download tool, self-contained Workshop history helper and required notices. `scripts/verify-client-package.py` rejects missing helpers, unexpected executables, path traversal and private/game content. Players need no development SDK, source checkout or files from an older launcher.

Run the release checklist and record the two-PC playtest outcomes before 1.0. The checked-in gate record intentionally keeps unverified outside joins, cold installs, pinned map travel and native leadership behavior open.
