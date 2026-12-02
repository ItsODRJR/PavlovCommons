# Native lobbies over HTTPS — development pilot

This branch adds a production client transport to the isolated native-lobby work. The existing released Windows launcher does **not** support this flow. Control-plane tests and local native joins do not establish an outside two-player match, Workshop compatibility, or lobby-owner transfer.

## Players

1. Install a development launcher built from this branch and the matching original Steam-owned Update 22 or Update 28 client. Keep Steam/SteamVR and the original authentication components intact.
2. Save the community HTTPS address in **Settings**. The launcher connects through the signed-in Steam desktop client before Play is available. Use the top-right account menu to change accounts or sign out. Windows-protected cached authorization is reused and renewed using Steam-verified session tickets; no browser login is needed.
3. Choose a map, mode and region preference in the matching game. Start testing with stock maps. Settings also offers a per-build region preference override. This deployment hosts in **America**; Europe and Asia-Pacific preferences fall back there and may have higher latency. The latest request's actual hosting region or failure appears in Settings.
4. Other signed-in players join through the game's normal lobby browser. No Commons invitation code or creator approval is required. Actual native discovery, Steam lobby leadership and two-player reconnect behavior still require live testing.

Compatible background helpers are reused. Outdated Commons helpers are verified and replaced automatically; helper protocol 15 is required. Unrelated listeners are left running. Build the Windows development launcher from this branch's latest commit; the unchanged version label alone does not identify these changes. Update 22's assigned match key is included automatically in the native connection URL. No pilot configuration or worker key belongs on a player's PC.

## Growing capacity

See [worker pools](worker-pools.md) to add slots/machines, tune waiting limits, and drain workers without restarting active matches. Players keep the same launcher and community address.

## Operator preparation

Read [VPS deployment](vps-deployment.md), [native compatibility](compatibility.md), and [security](../SECURITY.md). Back up SQLite using `scripts/backup-directory.py` before installing code. Preserve the existing environment, keys, directory accounts/listings, proxy, and SSH. Keep `PUBLIC_ORIGIN` exact, secure cookies, closed legacy signup, loopback Node binding, and overwritten real-client-IP handling.

Install the directory's `server.mjs`, `lib`, `public`, `config`, `agent`, and `scripts` as root-owned code in `/opt/pavlov-commons`. Run Node 24 LTS. Then prepare private identities without starting games:

```sh
sudo python3 scripts/provision-native-lobbies.py --public-ipv4 YOUR_PUBLIC_IPV4 --node /path/to/maintained/node
```

The provisioner creates one disabled slot per build and separate nologin coordinator/worker users. Existing configuration and credentials are preserved; conflicting layouts fail rather than being replaced. It does not download content, change the firewall, or start a game. Install the four `deploy/pavlov-native*` systemd templates. The provisioner writes the coordinator's Node runtime override. Install `deploy/native-directory.conf` as a new directory service drop-in, preserving existing overrides.

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now pavlov-native@update22 pavlov-native@update28
sudo systemctl enable --now pavlov-native-backup@update22.timer pavlov-native-backup@update28.timer
sudo systemctl restart pavlov-directory
```

`GET /api/lobbies/config` must report protocol 1, America, and honest worker availability. Prepared slots are not available until original workers are enabled and make authenticated native requests. Explicit host setup reuses the same verified Steam account; older browser clients remain supported. Neither the pilot client nor worker listeners should appear in Caddy/Nginx configuration.

Eligibility first requires an authenticated original SDK query; the private supervisor then confirms that its owned process remains alive. Eligibility does not mean a map or match is ready. For original builds that do not repeat idle queries, the supervisor reserves a compatible waiting allocation and restarts only its own idle process to collect it. Clients must still wait for the actual SDK readiness report. The original `MAXTRIES` string parser requires a numeric suffix without `=`; the runtime uses this syntax without modifying the executable.

Any verified, non-blocked Steam account may create or join a lobby, within the available worker capacity and request limits. Legacy creator allowlist and invitation settings no longer gate access. This verifies Steam identity, not Pavlov ownership; game ownership/authentication remains with Steam and the original client.

### Original game content and activation

Obtain original dedicated-server depot **622971** for app **622970** through licensed Steam access. Update 22 uses manifest `7227586504867893056`; Update 28 uses `6227886927471103421`. Anonymous access may be denied. Keep password/Guard entry in Steam's own interactive terminal; never put passwords in command arguments, environment variables, Git, or chat.

SteamCMD uses the same depot output directory for both manifests. Preserve/import the first build before downloading the second. After each complete Steam download, run:

```sh
sudo python3 scripts/install-native-worker.py update22 --source /private/Steam/download
# Repeat with update28 and its own exact manifest.
```

When a completed second download shares the first build's folder, Steam can leave stale files and trailing bytes. Do not disable fingerprint checks. `scripts/stage-steam-depot.py --source /private/Steam/download --manifest /private/Steam/depotcache/EXACT_MANIFEST.manifest --output /private/new-staging-directory` copies only files and lengths listed in that cached Steam manifest and verifies every content SHA-1, leaving the download untouched. Import the staged directory normally; the separate original executable SHA-256 check still applies. This tool does not independently authenticate the cached manifest. Original Update 28 also requires the distribution's `libc++1` and `libc++abi1` runtime packages on Ubuntu 22.04. Install from authenticated distribution repositories; check `ldd` before startup.

The original Steam SDK additionally needs Valve's Linux64 `steamclient.so`, `libtier0_s.so` and `libvstdlib_s.so` from the official installed SteamCMD runtime. Install byte-verified copies in each worker's separate `/var/lib/pavlov-worker-BUILD/.steam/sdk64` directory, root-owned and readable only by its worker group. Do not copy the Steam login cache or account credentials. A Steam initialization failure or fallback subsystem must be investigated before claiming real player authentication works.

The importer verifies the original executable hash and stock PAK presence, rejects unsafe symlinks, refuses to overwrite existing content, and installs a read-only, build-private tree. It does not modify Steam/authentication/anti-cheat binaries. Do not distribute those trees or Workshop packages. Templates expect `/srv/pavlov-native/update22` and `/srv/pavlov-native/update28`.

Once the deployment/tests are ready, activate each verified worker deliberately:

```sh
sudo python3 scripts/install-native-worker.py update22 --activate
sudo python3 scripts/install-native-worker.py update28 --activate
```

Activation backs up existing coordinator state, preserves credentials, checks port availability, and adds only that worker's game/status UDP pair before starting its own service. It requires a working firewalld policy; it never flushes rules or stops unrelated processes. Provider firewall rules must also allow the pair. A missing/mismatched executable or absent stock PAK fails closed; the importer does not certify every content revision. The unit's condition prevents a missing game executable from being started. A verified binary and an idle worker are still not a verified match.

Default capacity is **one Update 22 worker and one Update 28 worker**, not 50 matches. Each game has a 2 GiB memory cap and 75% of one CPU; each coordinator has 256 MiB and 25% CPU. Measure real game startup and match performance before expanding. No bots, Workshop content, or broad capabilities are enabled by default. Explicit map/mode lists can be reviewed and changed privately; wildcard routing additionally requires `allowBroadCapabilities: true`. A declaration does not install or certify content.

### Broad selections, content and regions

For enabled production workers, opt in with `allowBroadCapabilities: true` and instance `maps: ["*"]`, `modes: ["*"]`. Broad production profiles also require `stockMaps`, populated from the verified original build's installed map definitions. Unknown stock names fail before allocation: the original engine can otherwise silently fall back and report readiness for a nonexistent map. This installed catalog replaces the former Datacenter-only policy; it does not certify every mode combination. Keep instance `regions: ["America"]`; never add fictional European or Asia-Pacific workers. Map/mode identifiers still reject paths, console text, malformed IDs and oversized settings. Modes are bounded uppercase native identifiers; accepting one does not establish that the original build implements it. Original Workshop digits are never changed, and the Update 22 mode-first route also recognizes `CUSTOM/UGC...` correctly.

The public API accepts America, Europe and Asia-Pacific preferences (including original `Asia`/`AsiaPacific` spellings). A durable `requested_region` records the preference; only the assigned America region enters either original worker protocol. The HTTPS envelope reports `routing.requestedRegion`, `routing.hostingRegion`, `routing.fallback`, a latency notice, and `selectionVerified: false`. The original client response shape remains under `native`; the launcher forwards that shape unchanged and displays the routing notice separately. `/api/lobbies/config` advertises only actual America hosting capacity.

### On-demand Workshop fetching

Production can fetch missing maps automatically through Steam. Set `onDemandWorkshop: true` in the private coordinator profile **and** the matching worker runtime configuration. This does not require a preinstalled PAK or a per-map root-owned receipt. Keep the existing original-server hash/build activation gates intact.

Install `deploy/pavlov-workshop-download.service` as a separate unprivileged `pavlov-workshop` user, with private StateDirectory storage. Install the root-owned, checksum-verified SteamRE DepotDownloader and a maintained official .NET runtime. Configure `/etc/pavlov-workshop/service.json` from `deploy/workshop-download.example.json`; the file list must contain only `LinuxServer.pak`. The service uses Steam's exact UGC manifest download and does not accept arbitrary URLs, uploads, commands, interactive logins, or game/directory credentials. Steam decides whether anonymous access is allowed. If access is denied, report it; never copy a Steam login cache into this service.

Generate separate random 64-hex content-service credentials for each build outside Git. Each worker gets only its own `contentKeyFile`; give the downloader read access to both content keys without giving it worker/provider/gateway keys. Use root-owned configuration and narrow groups or read-only ACLs. The worker's existing service identity and game tree remain separate from the downloader. Install `deploy/native-worker-content.conf` as an optional worker instance/template drop-in so boot ordering starts the downloader first. Worker connection retries remain bounded by the content deadline. The downloader listens on **127.0.0.1:6701** and must never be exposed or reverse-proxied. Preserve the worker's `PrivateTmp=true` and sandbox.

The updated helper resolves an in-game Workshop choice from actual installed Windows PAK receipts or Steam’s installed-manifest metadata, without requiring a separate launcher selection. It preserves an identified installed/historical upload. If no local content or explicit prepared upload exists, it explicitly tries Steam’s current upload. It includes `workshopManifestId` in the authenticated HTTPS envelope. Upload dates are hints, not eligibility gates. It never adds that field to the original game's native settings/protocol. The unchanged version label is insufficient: use a development client from this change and close older loopback helpers (protocol 6 is required). For older launchers, operators may declare explicit private defaults such as `workshopRevisions: {"UGC123456789":"1234567890123456789"}`. Without a selected revision or explicit operator default, the API fails clearly rather than guessing the latest upload.

The coordinator reserves a bounded worker slot and holds SDK dispatch until its supervisor has prepared the exact map. The downloader fetches and caches build/item/revision separately, validates the PAK index and original map mount, and records its SHA-256. It permits two concurrent downloads, a maximum 1 GiB package, an 8 GiB shared cache, and an 85-second download deadline; low disk space fails rather than evicting existing content. The worker preparation/transfer also has a bounded deadline. Failed/unavailable content releases the allocation. Cached bytes are checked before reuse; a restart preserves the selected revision and credentials.

Update 28 serves only prepared bytes through a bounded **127.0.0.1:6700** cache and the original `-WORKSHOP_CACHE=1` option. Unknown map IDs return 404. Update 22 additionally uses its original native Steam Workshop path; its per-port writable Workshop directory is created inside private temporary storage before original Steam initialization. Its private dispatch also waits for the real original Steam-connected callback; an early DownloadItem call can fail before that callback. If native Steam supplies a different revision, the worker rejects it and ends the allocation. No latest-upload substitution is accepted. Both builds require an actual original `Bringing World ... up for play` observation and a matching mounted-package SHA-256 before public status advertises readiness or joining is allowed. This is engine/content evidence, not proof that a player connected or that every mode works.

Back up `/etc/pavlov-workshop` privately with the existing coordinator/worker configurations; it contains separate content credentials. The downloadable PAK cache is reconstructible through Steam, while SQLite identities and selected-revision metadata must remain private and persistent. For rollback, drain matches, restore the previous root-owned code and private configurations, remove the optional worker content dependency drop-in, then stop/disable the downloader. Preserve the existing databases, identities, old credentials and all proxy/firewall settings; additive content tables do not need to be dropped.

The old root-managed `workshopContent` PAK receipt remains available for deployments that disable on-demand fetching. Such static entries still require root ownership, SHA-256, build binding and `nativeRevisionVerified`; they do not enable automatic downloads by themselves.

Unavailable content fails immediately; reported load failures and unexpected worker exits end their owned allocation. Startup has an absolute 120-second deadline after assignment, unaffected by repeated progress reports. Timeout/failure status and join requests return HTTP 410 with a clear reason, rather than endless searching. Cancellation releases waiting allocations. A ready match retains the original cancel/owner-departure behavior. The supervisor restarts only its own failed/expired process before reuse; it never kills another host or an unrelated service.

## Ports and trust boundaries

| Endpoint | Binding / purpose |
| --- | --- |
| TCP 443, 80 | Existing HTTPS API and HTTP redirect/certificate validation |
| UDP 19320 / 19720 | Update 22 game / status, opened on activation |
| UDP 19328 / 19728 | Update 28 game / status, opened on activation |
| TCP 4140 / 4130 | Private Update 22 / Update 28 gateway RPC, literal loopback only |
| TCP 4141 / 4131 | Private Update 22 / Update 28 native-worker ingress, loopback only |
| TCP 3000 | Existing directory Node process, loopback only |
| TCP 3001 | Optional narrow authenticated native-request upgrade gateway, loopback only |
| TCP 6700 | Optional Update 28 pinned Workshop cache, loopback only; never proxy it |
| TCP 6701 | Private Steam download service, per-build content credentials; never proxy it |

Preserve existing SSH ports and other services. Never open RCON, databases, private RPC/ingress, developer pilot ports, or diagnostics. Ordinary web proxies do not carry game UDP. Only the public HTTPS API accepts launcher requests; private listeners reject forwarded headers, browser origins, wrong Host headers, missing credentials, and oversized requests.

Steam OpenID provides a verified SteamID, **not proof of Pavlov ownership or a successful protected game session**. It requires a browser-bound, short-lived device flow and explicit browser approval. The device proof can be consumed once. Server-side tokens are hashed, expire after 24 hours, and are scoped to one game build. Logout revokes a token; blocked SteamIDs are checked on each request. Windows stores launcher tokens with current-user DPAPI; Unix uses private directories/files. Download-tool logins and QR tokens are not identity proof.

Any signed-in Steam profile can read an active lobby and request to join it. Only its owner can cancel a waiting allocation. Once running, cancellation means that participant leaves; recorded coordinator control passes to the earliest remaining admitted participant. This is control-plane bookkeeping, not proof that native Steam leadership transferred, and it does not move the dedicated game process between player PCs. Update 22's player ID must still match the verified launcher sign-in. Worker APIs, credentials, quotas, input validation and body limits stay protected.

Worker/provider/gateway keys are separate, private, and build-specific. Coordinator databases and backups are not readable by workers. Workers do not inherit the directory environment or Steam Web API key. The original native SDK necessarily uses its own worker key in its process arguments; privileged host administrators remain trusted. Logs mask worker and assignment keys and rotate at approximately 8 MiB per file, three files per worker. This does not make an already-compromised VPS trustworthy.

## Recovery and acceptance

Private state is in `/var/lib/pavlov-native-update22` and `...update28`; each supervisor has its own `pavlov-worker-*` state. Backups are in `/var/backups/pavlov-native-*`. Back up `/etc/pavlov-native*`, `/etc/pavlov-commons`, the directory SQLite database and both coordinator SQLite databases privately; they contain credentials or match secrets. Daily SQLite timers use the supplied consistent-backup tool. Encrypt off-VPS copies to keys held separately and test restoration before relying on them.

Restart coordinators with their existing database/profile/key files. A live worker report can restore the same allocation and match key within its freshness window. Process stop/start clears readiness before another client can join, while preserving allocation identity for recovery. Startup has a bounded 120-second grace; ready reports expire after 90 seconds (the original Update 22 SDK reports every 30 seconds, so one reporting interval cannot safely be the expiry deadline); waiting requests expire after 90 seconds and matches have two-hour leases renewed by fresh positive SDK player counts. The supervisor stops only its own expired-match process before reuse. An ended allocation must never be revived. A short coordinator outage does not itself kill a running game. Tokens and profile identities must not be regenerated during routine restarts.

For rollback, stop only native worker/coordinator units and remove the new directory drop-in; restore the prior root-owned directory release, and a matching SQLite backup if needed for schema compatibility. Preserve the failed state/database/WAL/SHM privately first. Do not overwrite current listings with an older snapshot casually. Remove only UDP rules added for these workers, after stopping them. Keep SSH, HTTPS and unrelated rules. Never restore all PM2/firewall state indiscriminately.

Rolling back only the broad-selection revision to its preceding native-lobby revision keeps the directory drop-in and existing ports. Restore the preceding code and private coordinator profiles. The new coordinator columns are `requested_region`, `failure_code` and `startup_started`; preceding code used positional inserts and cannot create allocations against the expanded table. Stop/drain native workers first, preserve current SQLite/WAL/SHM privately, and prepare an offline consistent copy dropping only these three columns for the older code. Verify integrity, foreign keys and unchanged session/dispatch identities before switching that copy into place. Keep the untouched current backup for forward recovery. The main directory database and approved Steam identities need no rollback for this change. Never replace current listings with an old snapshot to undo this coordinator schema change.

Before an outside playtest, record these separately for **both** builds:

- Original executable validation, stock map StartPlay, native dispatch/readiness and assigned endpoint/key.
- Real Steam browser authorization with the development Windows launcher.
- Unauthorized cross-user/build requests, queue exhaustion, expiry/reuse, and directory/coordinator/owned-worker restarts.
- Two licensed clients on different external networks joining the same stock-map match. Test that nonmembers and stale allocations cannot access control-plane secrets; separately assess original game UDP/authentication behavior.
- Complete PvP play, then compatible Workshop changes/reconnects and lobby-owner transfer as separate gates.

Automated provider/worker fixtures verify control-plane behavior only. They do not prove UDP delivery, Steam ownership/authentication compatibility, raw game-port isolation, Workshop availability, a full TTT round, or an outside two-player match. Update 22 requires the assigned match key; do not invent a keyless join. Update 28's measured original connection behavior remains unchanged and needs its own protected-session and outside-player tests.

## Single client sign-in

The client now shows one Steam account control. Deploy this branch's `lib/native-lobby-gateway.mjs` and `public/app.js` together with the directory update before testing a switch between builds. `/api/lobbies/config` advertises `accountAuthorization: true`. One valid player token can request a separate token for another configured build through `/api/lobbies/<source-build>/authorize-build`; identity is taken only from the validated token, its expiry is inherited, blocking and quotas still apply, and ordinary lobby routes continue to reject tokens for another build. Disabled workers remain disabled. No worker credentials or Steam download sessions are shared by this exchange.

Existing single-build sign-ins continue working with an older gateway, but switching builds requires the new endpoint. The Windows client must be rebuilt too. Steam may still require its own Steam Guard verification for game downloads; OpenID sign-in cannot replace download ownership authentication.

## Temporary match lifecycle

The original server config requests 10 player slots. Native game enforcement and the visible slot count need a live check. Steam lobby membership and leader handoff stay native; the platform does not emulate Steam identities or host migration. A missed leave callback cannot terminate a match while the original worker reports players present.

Authenticated worker population reports drive cleanup. After a match has reported players, a continuous reported zero closes its allocation after 15 seconds, allowing a brief reconnect/travel gap. A newly ready match that keeps reporting zero has a two-minute initial join window. Missing counts remain unknown and never trigger zero-player cleanup. Fresh positive worker counts renew the allocation lease, so an occupied match does not hit the original fixed two-hour allocation timeout. The owned supervisor recycles an ended worker for the next match. This policy applies only to temporary native allocations; independently published persistent community servers retain their existing lifecycle.

Current live-test blocker: two separate Steam accounts/machines must verify normal public game lobby discovery, joining without a Commons code, creator departure, native leadership handoff and final-player departure. Settings and simulated worker reports do not establish 1:1 original-game behavior. The remote gateway update must be deployed before the new client can exercise public membership and cross-build account reuse. In-game SteamID strings alone are not accepted as identity proof; current Windows launchers verify Steam session tickets; older clients retain browser sign-in.

When investigating a selection failure, check `/api/lobbies/config`: `stockMaps` identifies the configured installed stock catalog, `maps`/`modes` describe routing capabilities, and `workshopMaps` lists configured defaults/static receipts; the on-demand cache can contain additional exact revisions, verified for each allocation. A wildcard is not an installation receipt. Update 22 accepts map-first and mode-first requests, including uppercase stock map names. The shared parser recognizes standard mode tokens before using capitalization as a fallback. A rejection saying an account already owns an active lobby is separate from content selection; investigate that allocation and player reports before ending it.

## Updating while relay hosts are connected

A directory restart also restarts its integrated private relay authorizer. For a native-only upgrade with active relay hosts, install `deploy/pavlov-native-request-gateway.service` using the maintained Node path for this machine. It opens the existing directory database read-only and uses the same Steam token validation, blocked-account checks, per-identity quotas and private build-scoped coordinator keys. It accepts only `GET /api/lobbies/config` and `POST /api/lobbies/update22/request` or `/api/lobbies/update28/request`; browser approval, logout and token issuance stay on the primary directory. It cannot write identities or mint tokens.

Merge proxy locations for only those public HTTPS routes to `127.0.0.1:3001`, preserving the existing 32 KiB body limit, overwritten `X-Commons-Client-IP`, Host and HTTPS forwarding headers. Validate before reloading the existing proxy. This is not a proxy to the developer pilot or worker ingress. Keep all other sites and relay processes running. The gateway rejects cross-site requests and bounds bodies, connections, request time and rate-limit storage.

Check native allocations before any worker restart. Restart only idle workers; a brief coordinator restart preserves its SQLite allocations and credentials and does not kill its games. Preserve the primary directory process and its currently served web assets while relay hosts are connected. Stage the complete new source separately, and finish the primary directory/web-asset switch in a quiet window; do not label the old running process as updated. Retain separate records for the native-code commit and primary directory commit until that switch.

For rollback, take a fresh backup first and stop new lobby creation. Wait for native matches to drain; restore the previous root-owned native code and private profiles/runtime configuration, then restart the idle native services. Restore the previous proxy site only after validation. Keep the new narrow gateway running until its proxy routes have been removed, then disable it. Leave existing databases and credentials in place for a compatible code rollback; do not restore an old database over new account/listing changes. Database recovery requires a separate stopped-service plan, consistent SQLite/WAL handling and a tested private backup. Preserve relay certificates, signing keys, firewall rules and SSH throughout.

## In-game Start returns immediately

Check the JSON `native-client-request` events in the private journal for `pavlov-native-request-gateway` and `pavlov-native@update28`. The generated request ID correlates both hops; the trace allowlists map/mode/region/options and HTTP status, omitting headers, Steam identities, native join URLs and credentials. Never enable raw legacy worker URL logging: those URLs contain worker keys.

An HTTP 422 with a missing manifest means the selected Workshop revision did not reach the community; a PC download alone does not install the server PAK. Use the protocol-7 development helper: it reads Steam's actual installed revision, recognizes verified historical PAKs, and no longer requires each in-game map to be preselected in the launcher. With no installed or explicitly prepared upload, it reports and tries Steam's current version. A known revision is never replaced after a load failure. The launcher keeps preflight failures, HTTP status/request IDs, preparation progress and revision source visible on Play and Settings; map failures link back to upload selection. The original game's stock lobby UI may not display an HTTP error itself.

Dates do not block preparation attempts. Newer PAK index versions require an independent Steam item/revision binding before reaching the sandboxed original worker; map-path and mounted-byte verification still gate joining. A format the original engine cannot load fails clearly; it is not converted or replaced with Datacenter. To try a workaround, explicitly choose another upload or another legitimately installed game build. Keep package/cache/time/capacity limits and Steam authorization intact.

A 429 while leaving a previous match means the one configured worker is occupied. Observe actual SDK player counts and the existing empty-lobby grace; never clear an occupied allocation merely to make another request succeed. Missing counts are not zero. Recorded API acceptance, an engine map load and a real player join are separate evidence.

### Update 28 selections with internal map names

Launcher 0.9.7 / bridge protocol 9 adds `mapLabel` to the existing U28 community request copy. The original map value and game options are preserved. For a non-stock name without a UGC ID, the launcher searches Steam for a unique exact title, verifies the item metadata and app binding, converts the request to the canonical UGC ID, resolves its exact revision, and removes the local-only label before forwarding. Existing UGC requests keep their original ID path; stock IDs use the community's installed stock catalog. Ambiguous names and unavailable metadata fail explicitly. The U22 client path is unchanged. This is title-based identification, not a guarantee that every upload loads on every game build.

The additional request setter has its own stack-unwind entry. The original executable stays intact; the generated community copy is bound to the exact tested image and final digest. Only locally owned game files are used; packages contain no game binary. Validate a real in-game Start and worker load before declaring a new map compatible.

## Matching client content before lobby allocation (launcher 0.9.8)

The launcher prepares missing client Workshop packages through the signed-in Steam client before releasing the host's worker allocation. Current uploads use Steam's SubscribeItem/DownloadItem path; historical uploads use the existing exact manifest download and verified activation path. Installed matching packages are reused. The in-game HTTP request returns promptly, with progress shown in the launcher while native status polling continues. Join credentials are withheld locally until this player's client package is ready.

Deploy the gateway, coordinator and session pilot together before the new launcher. The optional `clientContentReady` envelope field defaults to ready for older launchers. A false create value holds a Workshop allocation without dispatching the worker; only its authenticated owner can release the hold through a true status value. The hold has an absolute 15-minute limit, survives coordinator restarts, and cannot be renewed indefinitely by polling. Steam failures cancel the owned reservation; this does not prove map compatibility or a successful player join.

## Update 28 in-game progress prototype (launcher 0.9.9)

The locally generated, version-pinned Update 28 community copy reuses the original lobby modal message/progress event. The helper adds a bounded `session.progressMessage` to status responses. It distinguishes client preparation, server download, server startup, map loading and connection. Steam client download percentages use measured download progress; server startup milestones and downloads without measured byte counts keep the original spinner. The connection state and join key remain unchanged.

Only three checked Update 28 code locations change beyond the existing routing/selection copy: the waiting-text construction, the zero-progress guard, and the progress-event call. Added code uses the engine's existing nested JSON string getter and UI broadcast, with matching Windows stack unwind data. Original executable and UI assets are preserved. Helper protocol 11 is required; close older background helpers before testing. Update 22 keeps its original loading UI.

Validation covers stage selection, bounded percentages, exact owned-image generation, unchanged original sections outside the hooks, preserved unwind entries, and isolated execution of the generated x64 text/bar stubs against mock engine callbacks. Actual headset rendering and multiplayer behavior remain a live-test requirement; this is not a verified VR release.

## Single cancellation control and retry feedback (launcher 0.9.10)

Update 28 generates a small local UI overlay from the user's own verified `PlayOnline.html` PAK entry. During matchmaking it hides the separate native download-cancel button, retaining the original owner `stopMatch` control (or the member's Leave control). Ordinary downloads outside matchmaking retain their native download cancellation. The source PAK is unchanged and no game HTML is shipped in the launcher.

Failed U28 Start requests remain visible in VR with a bounded, cancellable local notice. A recent successful Cancel changes the message to a server-shutdown/retry hint; ordinary capacity and readiness failures get distinct messages. These local notice IDs never allocate a remote worker, publish a server or issue join credentials. Repeated cancellation is idempotent and a new attempt uses a fresh ID. Status-request failures keep a visible error while the real allocation can still be cancelled. Client preparation is serialized behind an already cancelled job's shutdown so immediate retries cannot overwrite its files or fail after reserving a worker. Steam may retain downloaded bytes for reuse.

Unit and local owned-asset checks validate the UI overlay, PAK integrity, scoped/idempotent notice cancellation and measured progress. A headset check of single-button rendering and Cancel followed by Start is still required. The existing VPS allocation cancellation route is unchanged.

## Measured server progress and native map preparation (launcher 0.9.11)

The private content service can use an optional `progressDownloader` DLL built with `scripts/prepare-progress-downloader.py` from the pinned official DepotDownloader 3.4.0 source ZIP. This separate GPL-2.0 tool emits opt-in completed-chunk byte counters; upstream Steam authentication, download selection and integrity checks are unchanged. Its upstream LICENSE, modification notice and corresponding modified source ZIP are retained beside the server tool. The modified tool and game content are not included in the Windows launcher ZIP. The build requires .NET 9 SDK or newer.

Deploy the content service, `workshop_fetch.py`, native supervisor and coordinator together while workers are idle. Validated byte counters flow through the authenticated, allocation/map/revision-scoped `content-progress` observation into `contentPreparation.downloaded` and `total`. The launcher derives the VR percentage from these counts. Queued work, cached-package verification and map loading have distinct indeterminate stages; neither startup milestones nor file preallocation are presented as download percentages. Progress reports cannot grant join readiness; native SDK and mounted-package proof remain required.

For U28 native lobbies, the locally generated game copy receives the canonical verified Workshop ID before entering the original Playing/join state. UGC maps take the game's original Workshop preparation and mount-completion callback even when a map definition is already cached. Stock-map lookup and original Steam checks are preserved. This addresses newly installed packages whose metadata existed while the running game had not mounted their files.

Build validation now recognizes only a byte-verified Commons UI overlay regenerated from that installation's original UI PAK; it still rejects unrelated extra packages. The overlay migrates its earlier verified version, keeps one cancellation control in each busy phase, and adds an escape control for failed travel returning to a busy lobby. After a prolonged Connecting display it offers an explicit retry hint. Two rotating private client log files are requested under `Launcher/ClientLogs`; no debugging controls are added to the product UI.

Verification includes a real Steam transfer in a disposable VPS cache with observed byte counts through 47,057,475 bytes, client/server Linux-package identity, cross-build progress authorization/readiness tests, UI-overlay recognition/tampering tests, exact owned-executable generation and isolated execution of both native mounting hooks. The user confirmed the map loads offline and reported an online join after doing so. A fresh headset join using the new native preparation copy, without opening the map offline first, remains necessary before marking that adapter live-verified.

## Expired account feedback (launcher 0.9.12)

The production loopback bridge sends allowed native operations through the authenticated adapter even if no local authorization is currently valid. Authentication remains mandatory before remote operations; an expired/missing account can only create a local, unjoinable U28 error notice. Its status and Cancel are handled locally before account authorization, so the user can dismiss the sign-in message and retry after signing in. Authentication failures take precedence over recent-cancellation and capacity hints. The developer pilot fallback remains separate.

A socket-level regression test exercises Create, Status, denied Join and Cancel with a unique community origin and no credentials, verifying visible Steam sign-in feedback and no join key. This change does not extend token lifetimes or grant access based on unverified in-game identity.

## Steam desktop account and helper lifecycle (launcher 0.9.13)

Steam is opened when absent. A separate short-lived process loads only a hash-verified original game Steam SDK, checks the active Steam identity and either reuses a matching DPAPI-protected session or waits for the genuine GetAuthSessionTicketResponse callback. The ticket is sent only to the configured HTTPS community, verified with Steam on the server, then cancelled in the SDK. Tickets are never stored in job files or logs. New sessions last 24 hours; automatic ticket renewal removes repeated browser prompts. Account switching discards/revokes differently identified build credentials. Sign out disables automatic reconnect until Continue is selected. First-time installations can install game files from the sign-in screen before SDK-based connection. No Steam SDK/game binaries are added to the launcher distribution.

The new auth endpoint has bounded tickets/responses, per-IP and concurrent-verification limits, hashed one-use replay records, account blocking and build-scoped revocation. Existing cached tokens can be reused only for the Steam-verified identity. Explicit host setup/publication also requires the same valid build token plus a private, single-flow proof; visibility choices and host quotas are preserved.

Matching listeners are reused. An incompatible listener is replaced only after native Windows TCP ownership inspection, a retained process handle, same-user SID check, exact helper arguments and trusted executable verification. A normal GUI instance or another app is never terminated. Port ownership is rechecked before termination; helper startup checks are bounded and serialized within the launcher.

Validation: a real running-Steam ticket was confirmed by the SDK and independently verified on the VPS by Steam; unit/socket tests cover listener ownership and image tampering, denied account forgery/replay, cached token reuse, build isolation, logout, browser compatibility and private host approval. Actual match creation remains a separate live headset check.

## Detailed preparation status (launcher 0.9.14)

The worker's private control allowlist now accepts content-progress; previously the supervisor discarded its own progress callbacks before they could reach the coordinator. Real downloader byte ratios can therefore reach the existing VR progress bar. Server lifecycle stages distinguish restarting, checking cache, downloading, copying, verifying, process launch, engine initialization, Steam connection, allocation dispatch and map loading. Elapsed/stage/update/heartbeat times are bounded observations, not fabricated percentages. Lack of a heartbeat or stalled Steam byte data gets an explicit waiting message. Native readiness plus exact-map proof still controls joining.

Stage observations are authenticated and allocation-scoped and cannot claim ready. A ten-minute cumulative preparation ceiling prevents endless startup-recycle loops while preserving separate client download deadlines. Intentional worker recycling no longer accumulates crash backoff. The server's progress state survives coordinator restart; the supervisor's capture thread retains its own allocation snapshot.

Python tests exercise both private progress routes and boot-log classification; coordinator tests cover stage timing, allocation isolation and readiness denial; launcher tests cover real byte ratios, elapsed time and stale observations. The full server suite and launcher tests pass. Update the client helper with the launcher before checking the new VR text; protocol 16 is required.

## Warm idle-worker handoff

With `warmPreparation: true` in the private supervisor configuration, an idle Steam-connected process can prepare a new allocation without restarting first. U28 publishes the exact revision through its existing local cache; U22 keeps its native Steam download/install path. Both builds retain the original mounted-file hash and native readiness checks. A staged-content observation is authenticated, allocation/map/manifest/hash scoped, and never grants join readiness. Stock maps get a bounded ten-second native polling opportunity before falling back to the existing recycle path.

The supervisor captures the selected map/proof context before releasing dispatch and continues watching its owned process. A failed warm load before verification falls back once to the normal cold path; active verified matches are not repurposed. Completed matches still receive a clean process for the next idle slot. Warm-enabled supervision polls once per second, intentional recycling waits at most two seconds for shutdown, and the default worker CPU quota is one core rather than three-quarters. RAM limits, player authentication and public port exposure are unchanged.

The current VPS has three available CPU cores. Its two existing worker services have been set to one core each, with warm preparation enabled; no extra instance or paid upgrade was added. Control-plane tests cover both builds, exact-revision staging, denied premature joining, altered digest rejection and bounded fallback. An isolated Python test confirms that exact cache bytes and capture context are present before native dispatch is released. The live U28 ttt_town test reached native readiness in 19.93 seconds versus 58.82 seconds for its earlier cold start (about 66% less time). The server PID stayed unchanged, exact-map proof passed, and the user confirmed movement in-game. U22 has control-plane coverage but still needs a corresponding live gameplay/timing check.


### Update 22 exact revision loading and feedback (0.9.15)

U22's original Workshop downloader can replace a selected historical revision with the newest Steam upload. The supervisor now prepares a separate hash-pinned server executable beside the owned original. Only the native Workshop acquisition path changes: after the authenticated content service stages the exact Linux package at an atomic, private temporary path, the native parser/mount event reads that package. Original session authentication, map parsing, game rules and networking remain intact. Stock maps use their original paths. Dispatch is held until staging completes, and readiness remains gated by the native world-load observation and matching mounted-package digest. The original Steam executable is never overwritten. Re-run `scripts/install-native-worker.py update22` as the operator to prepare the copy before enabling on-demand Workshop on an existing install.

Launcher 0.9.15 prepares a separate hash-checked U22 client executable from the user's original. Its native status callback forwards the helper's bounded progress message to the game's existing lobby-status event. This supports actual stages, elapsed time, byte percentages and cancellable failures inside VR. U22's message event does not have U28's graphical progress-bar payload; the percentage is shown as text. Listener protocol 17 is required, so relaunch Commons and the game for this update. Automated checks and generated executable integrity checks pass; an in-headset U22 test is still required before claiming a live join.


U22 Workshop staging also requires the original `metadata.json` sidecar from the same selected Steam manifest. The private downloader requests both files for U22, records and checks each digest, and exposes only a bounded authenticated sidecar transfer. Old package-only cache receipts are incomplete for U22 and trigger an exact-revision repair. The metadata is an opaque publisher file (some historical revisions are not JSON); no synthetic replacement is generated. Both files are installed before native dispatch. A native “has no metadata, skipping” warning is a startup failure, preventing a silent default-map fallback from appearing to succeed. U28's existing package/cache path is unchanged.
