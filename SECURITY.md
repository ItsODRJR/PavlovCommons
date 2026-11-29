# Security

Use a supported, patched Node LTS and Ubuntu release. Follow [the VPS guide](docs/vps-deployment.md). Public signup is disabled in production; create operators offline. Run the directory without root, behind HTTPS, with Node bound to loopback. Keep game RCON local to each host. Neither the directory nor launcher should receive RCON credentials from other operators.

Report vulnerabilities using this repository's private GitHub security advisory channel when enabled. Do not post tokens, passwords, database copies or exploit payloads containing private data in public issues. If private reporting is unavailable, open an issue requesting a private contact without including vulnerability details.

This is an experimental community release, not a completed security audit or guarantee against compromise. Rate limits are per-process, SQLite is single-writer, and a reverse proxy/provider is still needed for volumetric attacks. No MFA or password recovery is implemented. Operator account creation and reset require controlled service-side administration. One compromised operator should not be able to alter another operator's listings; a host token can update only its enrolled listing. Hosts can misreport their own telemetry, which never proves safe or reachable gameplay.

A directory compromise affects discovery, listing addresses and stored account hashes. A game server or Workshop map is a separate trust boundary. The platform does not inspect or sandbox third-party map/game behavior. The public discovery adapter intentionally has no game authentication, anti-cheat, admin commands or upload endpoint. Existing loopback protocol probes under scripts are diagnostic tools, not production services.
