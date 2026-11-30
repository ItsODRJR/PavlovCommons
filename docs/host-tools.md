# Guided Linux hosting tools

The directory, operator accounts and agent API are unchanged. `hosttools/hostctl.py` configures one original Linux server and reuses that existing platform. It never operates a player's Steam login or launches a Windows client. First install Python 3.10+, official SteamCMD and the original server's runtime requirements under an unprivileged hosting account. Source and state must be owned/readable by that account. WSL users should use `run`/the finite pilot in an active WSL invocation; do not rely on a detached diagnostic to keep WSL running.

## Configure and validate

```sh
python3 hosttools/hostctl.py configure --server-dir /absolute/pavlov-legacy --interactive
python3 hosttools/hostctl.py download --steamcmd /absolute/path/to/steamcmd.sh
python3 hosttools/hostctl.py apply-config
python3 hosttools/hostctl.py run
```

The wizard asks for server name, capacity (1–24), region, game port, directory visibility and ordered Workshop URLs/IDs. With no Workshop items it uses the live-tested native Datacenter baseline. The default state is `.local/host-setup`; select another dedicated state directory with the global `--state` argument, before the subcommand. State must be outside the game installation. Generated config is staged until `apply-config`, which backs up existing local Game.ini/RconSettings.txt. `restore-config` after stopping restores that backup. No server executable is changed by configuration.

`download`/`validate` use official anonymous SteamCMD for app 622970, branch `legacy`, then require build 8076883 / depot 622971 / manifest 6227886927471103421 and a Linux ELF binary. A successful official validation is recorded with its binary fingerprint; a missing/changed receipt blocks startup. Existing files or a copied appmanifest alone are not treated as a successful validation. In this WSL development checkout, the Windows Valve SteamCMD EXE is also supported through WSL's Windows-path conversion; ordinary Linux operators should use native SteamCMD.

The original server can still require its own game-server registration key. Its Update 28 provisioning/public registration has not been verified. Keep that key host-local and use only the game's documented configuration. A directory enrollment credential is not a substitute. Exact build and client/session evidence are in `config/legacy-build.json` and [the compatibility report](compatibility.md).

## Lifecycle and service

```sh
python3 hosttools/hostctl.py start
python3 hosttools/hostctl.py status
python3 hosttools/hostctl.py logs
python3 hosttools/hostctl.py restart
python3 hosttools/hostctl.py stop
python3 hosttools/hostctl.py service
```

`run` stays in the foreground; `run --duration 75` is a finite diagnostic. `start` detaches for a persistent native Linux host. Status distinguishes the current process/startup observation, validated build, directory visibility and unknown external reachability. PID start-time matching avoids signaling a reused PID. Stop uses a bounded graceful shutdown and then kills only its owned process group if necessary. Rotation values are compared semantically because Unreal removes quotes and changes whitespace on save; a different map/order still blocks startup until applied deliberately.

`service` generates a systemd game unit for the **actual unprivileged account** and, after directory enrollment, an outbound agent unit. Review these private local files, then have the administrator install them using distinct service names and `systemctl daemon-reload`/`enable --now`. This tool does not silently install a system service, open firewall ports, change VPN routing or promise that WSL services keep the VM alive. Actual service installation/reboot recovery is not live-tested in this run. Use ordinary `systemctl status` and `journalctl -u <unit>` after installation; raw host logs may contain private identifiers and should stay local.

## Directory enrollment

```sh
python3 hosttools/hostctl.py enroll --directory https://YOUR-DIRECTORY
python3 hosttools/hostctl.py report
python3 hosttools/hostctl.py service
```

Sign in with an existing **directory operator** account, not a Steam account. The password is prompted securely and is not stored. The tool registers one stable server, saves its identity before enrollment, and uses the existing one-time enrollment/heartbeat routes. Repeated runs reuse the listing/agent file, including after directory restarts. For a secret-manager integration, `enroll --credentials-stdin` accepts a JSON object containing `email`, `password`, and `address` over a private pipe; never put credentials in process arguments or logs. This input is for directory credentials only.

Preview the draft at `/operator` and publish it there. The requested directory visibility is a presentation preference; an unlisted/private directory record does not restrict game access, and the tools do not call it invite-only. Address changes retain the listing ID and rotation. Credential rotation/revocation remains controlled through the existing operator UI; rejected reports do not silently create another listing or re-enroll.

Default telemetry reports agent activity with unknown game/map/player values. Exact server build validation is shown in host `status`; the agent does not invent a Steam BuildID from ServerInfo. Optional real RCON supplies actual map/count fields, including nulls during startup. A heartbeat never verifies an outside join.

## Local-only administration

RCON is **disabled by default**. The native build was observed binding sockets to all interfaces and ignoring MULTIHOME, so a guessed bind flag is not accepted as protection. `secure-rcon` prints a dedicated nftables rule which drops non-loopback TCP traffic to the selected admin port:

```sh
python3 hosttools/hostctl.py secure-rcon --port 19100
# Administrator, only after reviewing the displayed rule:
sudo python3 hosttools/hostctl.py secure-rcon --port 19100 --apply
```

This creates a separate named table; it does not flush other firewall policy. Enabling RCON during configuration with `--enable-rcon` requires reading back the exact owned drop rule. A non-root host account may need an administrator-granted **read-only** sudoers command for `nft -j list table inet pavlov_commons_19100`; use `visudo` and the host's absolute nft executable path. Grant no nft mutation permission to the game account. Without readable verified protection the tool refuses RCON configure/start/report instead of exposing administration. This guard's parser/rejection cases are fixture-tested; root firewall application is not claimed as live-tested here.

The game/status ports observed in this exact build are **UDP game port and UDP game port + 400** (default 7777 and 8177). Never forward RCON 19100, the private operator directory, or arbitrary ranges. Additional outbound Steam/EOS access and a valid public return path are separate requirements. Local startup does not prove LAN/WAN reachability. This PC's NAT/VPN blockers are recorded in `home-host.md`.

## Workshop and friends

`workshop <URLs-or-IDs...>` calls Steam's official GetPublishedFileDetails API. It preserves order and original decimal strings, distinguishes missing/access-denied/wrong-game responses and keeps dependencies unknown unless supplied by the API. Public metadata is not proof of Update 28 compatibility, entitlement, installed content, or a live match. Configuration checks metadata and blocks applying clearly unavailable/private/wrong-game items. The directory labels availability as operator-reported; no operator input can promote a map to live-loaded.

The original server's own Steam integration was live-tested downloading and loading 2252266456 (Laser Tag Small), then 1664873782 (Dust II), through local `SwitchMap UGC<ID> DM`. Both reached StartPlay/LoadComplete with zero players. Configure ordered Workshop IDs, apply configuration, then let the game obtain content itself. The tested runtime placed its cache under `/tmp/workshop/<game-port>/content/555160/`; plan for reacquisition after temporary storage cleanup. Dependencies beyond the metadata API response remain unknown. See `docs/evidence/workshop-server-2026-11-28.json` for exact builds and reproduction.

No custom downloader or deployment service is included. Client acquisition and a two-player Workshop load/reconnect test remain blocked. The `friends` command returns the precise disabled capability: neither native listen/lobby support nor same-PC dedicated joining has passed a cross-network test. A local dedicated server is not offered as a verified friends session merely because it starts.
