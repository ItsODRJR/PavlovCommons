# Maintained scripts

Players use the Windows app. Game hosts use the [hosting guide](../docs/host-a-server.md); directory operators use the [VPS guide](../docs/vps-deployment.md). These scripts support contributors and operators.

| Purpose | Scripts |
| --- | --- |
| Windows ZIP | `prepare-windows-tools.py`, `prepare-tool-sources.py`, `workshop-history/build.ps1`, `package-rust-launcher.py`, `verify-client-package.py` |
| Release checks | `audit-source.py`, `release-check.ps1`, `check-release-readiness.py` |
| VPS and workers | `create-operator.py`, `install-native-worker.py`, `provision-native-lobbies.py`, `stage-steam-depot.py`, `backup-directory.py`, `platform-health.py`, `native-worker-pool.mjs` |
| Production services | `native-lobby-service.mjs`, `native-lobby-request-gateway.mjs` (started by templates in `deploy/`) |
| Server download progress | `prepare-progress-downloader.py` (builds the source-included downloader variant used by the VPS) |
| Branding | `create-brand-icons.ps1` (regenerates the current Commons mark) |
| Regression support | `harness.mjs`, `demo.mjs`, `clean-checkout.mjs`, `relay-demo.mjs`, `legacy21-directory.mjs`, `native-directory-probe.mjs`, `native-protocol.mjs`, `native-session-pilot.mjs` |

The regression helpers are exercised by tests or imported by the native protocol adapter. Their presence does not add testing screens to the player app. See [development](../docs/development.md) for build and test commands, and [worker pools](../docs/worker-pools.md) for capacity management.

Save one-off experiments and machine-specific setup under ignored `.local/`, diagnostic output under `reports/`, and packages under `dist/`. Retired tools and historical reports remain in Git history and earlier tags. Commit only scripts with a maintained build, operational, or regression purpose.
