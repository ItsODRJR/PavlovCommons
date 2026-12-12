import http from "node:http";
import { promisify } from "node:util";
import { isIP } from "node:net";
import { createSteamPublishing, cleanName } from "./lib/steam-publishing.mjs";
import {hostRelayAuthorization} from './lib/host-authorization.mjs';
import { nativeListings, publicIPv4 } from "./lib/discovery.mjs";
import { createRelayServices } from "./lib/relay.mjs";
import { createNativeLobbyGateway, loadNativeLobbyConfig } from "./lib/native-lobby-gateway.mjs";
const derive = promisify(scrypt);
const production = process.env.NODE_ENV === "production";
const signupEnabled = process.env.SIGNUP_ENABLED === "1" || (!production && process.env.SIGNUP_ENABLED !== "0");
if (production && (!process.env.PUBLIC_ORIGIN?.startsWith("https://") || process.env.COOKIE_SECURE !== "1" || ![undefined,"127.0.0.1","::1"].includes(process.env.BIND))) throw Error("Production requires an HTTPS PUBLIC_ORIGIN, COOKIE_SECURE=1, and a loopback BIND.");
if (process.env.PUBLIC_ORIGIN && new URL(process.env.PUBLIC_ORIGIN).origin !== process.env.PUBLIC_ORIGIN) throw Error("PUBLIC_ORIGIN must be an origin without a path.");
let pendingAuth = 0;
import { DatabaseSync } from "node:sqlite";
import {
  randomBytes,
  randomUUID,
  createHash,
  scrypt,
  timingSafeEqual,
} from "node:crypto";
import { mkdirSync, readFileSync, chmodSync } from "node:fs";
import { dirname } from "node:path";
const buildConfig = JSON.parse(
  readFileSync(new URL("./config/legacy-build.json", import.meta.url), "utf8"),
);
const supportedBuilds = JSON.parse(readFileSync(new URL("./config/supported-builds.json", import.meta.url), "utf8"));
const requiredClient =
  "Target: original PCVR Update 28 Hotfix 2 / Steam client build " +
  buildConfig.client.buildId +
  " — joining unverified";
const dbPath = process.env.DB_PATH || "data/directory.sqlite";
mkdirSync(dirname(dbPath), { recursive: true, mode: 0o700 });
const db = new DatabaseSync(dbPath);
if (process.platform !== "win32") chmodSync(dbPath, 0o600);
db.exec(`PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;
CREATE TABLE IF NOT EXISTS users(id TEXT PRIMARY KEY,email TEXT UNIQUE,password TEXT,salt TEXT);
CREATE TABLE IF NOT EXISTS sessions(token TEXT PRIMARY KEY,user TEXT,expires INTEGER);
CREATE TABLE IF NOT EXISTS servers(id TEXT PRIMARY KEY,owner TEXT,data TEXT);
CREATE TABLE IF NOT EXISTS agents(server TEXT PRIMARY KEY,token TEXT,code TEXT,expires INTEGER,revoked INTEGER DEFAULT 0);`);
const ttl = Number(process.env.HEARTBEAT_TTL_MS || 90000),
  hash = (s) => createHash("sha256").update(s).digest("hex"),
  secret = () => randomBytes(32).toString("hex");
if (!Number.isSafeInteger(ttl) || ttl <= 0)
  throw new Error("HEARTBEAT_TTL_MS must be a positive integer");
const fail = (status, message) => {
  throw Object.assign(new Error(message), { status });
};
const str = (v, n = 200) =>
  typeof v === "string" && v.length > 0 && v.length <= n;
const get = (id) => {
  const r = db.prepare("SELECT * FROM servers WHERE id=?").get(id);
  if (!r) fail(404, "Server not found");
  return { ...r, data: JSON.parse(r.data) };
};
const save = (r) =>
  db
    .prepare("UPDATE servers SET data=? WHERE id=?")
    .run(JSON.stringify(r.data), r.id);
function view(r, owner = false) {
  const { publication, hostAuthorization, hostRuntime, ...stored } = r.data;
  const s = owner
      ? stored
      : {
          ...stored,
          ...publication,
          region: publication
            ? (publication.region ?? "unknown")
            : (stored.region ?? "unknown"),
          capacity: publication
            ? (publication.capacity ?? null)
            : (stored.capacity ?? null),
        },
    fresh = s.lastReport !== null && Date.now() - s.lastReport >= 0 && Date.now() - s.lastReport < ttl;
  return {
    id: r.id,
    ...s,
    ...relay.decorate(r.id,s),
    gameBuild: s.gameBuild || "update28",
    configuredVersion: supportedBuilds.builds[s.gameBuild || "update28"] || null,
    requiredBuild:
      s.requiredBuild ===
      "Original PCVR Update 28 — exact Steam BuildID unverified" ||
      s.requiredBuild ===
      "Target: original PCVR Update 28 Hotfix 2 / Steam client build " + buildConfig.client.buildId + " — launch and joining unverified"
        ? requiredClient
        : s.requiredBuild,
    isOwnerPreview: owner,
    agentStatus:
      s.lastReport === null
        ? "never reported"
        : fresh
          ? "reporting"
          : "timed out",
    gameStatus: fresh ? s.telemetry.gameStatus : "unknown",
    heartbeatTtlMs: ttl,
    launch: {
      status: buildConfig.capabilities.clientLaunch.status,
      scope: "Main-menu startup only; protected sessions and multiplayer unverified",
      method: "Real Steam app context; original game and Steam API DLL",
      requiresSteam: true,
      protectedSession: "unverified",
    },
    join: {
      status: "blocked",
      instructions: null,
      reason:
        `Outside joining has not been verified for this ${s.gameBuild === "update23" ? "Update 23" : s.gameBuild === "update22" ? "Update 22" : "Update 28"} server. Reporting does not prove joinability.`,
    },
  };
}
const relay = createRelayServices({db,get,save});
const steamPublishing = createSteamPublishing({db,view,get,save,relayEnabled:()=>relay.enabled});
const nativeLobbies = createNativeLobbyGateway({db,configs:loadNativeLobbyConfig(process.env.NATIVE_LOBBY_CONFIG_FILE)});
const attempts = new Map();
function rate(key, limit) {
  const now = Date.now();
  if (attempts.size > 10000) {
    for (const [k,v] of attempts) if (now-v.time > 60000) attempts.delete(k);
    if (attempts.size > 10000) fail(429, "Service busy; try again shortly");
  }
  let item = attempts.get(key);
  if (!item || now-item.time > 60000) { item={n:0,time:now}; attempts.set(key,item); }
  if (++item.n > limit) fail(429, "Try again in one minute");
}
const server = http.createServer(async (req, res) => {
  res.setHeader("Cache-Control", "no-store");
  res.setHeader("X-Content-Type-Options", "nosniff");
  res.setHeader("Referrer-Policy", "no-referrer");
  res.setHeader(
    "Content-Security-Policy",
    "default-src 'self'; style-src 'self'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'",
  );
  const send = (status, obj) => {
    res.writeHead(status, { "Content-Type": "application/json" });
    res.end(JSON.stringify(obj));
  };
  try {
    const path = new URL(req.url, "http://localhost").pathname,
      method = req.method;
    const peer = req.socket.remoteAddress;
    const forwarded = req.headers["x-commons-client-ip"];
    const ip = process.env.TRUST_PROXY === "loopback" && ["127.0.0.1","::1","::ffff:127.0.0.1"].includes(peer) && typeof forwarded === "string" && isIP(forwarded) ? forwarded : peer;
    rate(ip + ":all", 600);
    if (["POST","PATCH"].includes(method)) rate(ip + ":writes", 180);
    if (["/api/signup","/api/login","/api/enroll"].includes(path)) rate(ip + ":auth", 20);
    if (method === "GET" && !path.startsWith("/api/") && !["/v1/servers","/v1/builds/update23/servers"].includes(path)) {
      // Explicit asset routes: never turn a request path into an arbitrary filesystem path.
      const branded = new Map([
        ["/favicon.ico", ["brand/favicon.ico", "image/x-icon"]],
        ["/site.webmanifest", ["site.webmanifest", "application/manifest+json"]],
        ...["artwork", ...[16,32,48,64,128,180,256,512].map(size=>`icon-${size}`)]
          .map(name=>[`/brand/${name}.png`, [`brand/${name}.png`, "image/png"]]),
      ]);
      const asset=branded.get(path);
      if(path.startsWith("/brand/")&&!asset){send(404,{error:"Asset not found"});return;}
      const file=asset?.[0] || (["/app.js","/connection-status.js","/style.css"].includes(path)?path.slice(1):"index.html");
      res.writeHead(200, {"Content-Type":asset?.[1] || (file.endsWith(".js")?"text/javascript":file.endsWith(".css")?"text/css":"text/html")});
      res.end(readFileSync(new URL("./public/" + file, import.meta.url)));
      return;
    }
    let b = {};
    if (["POST", "PATCH"].includes(method)) {
      if (
        req.headers.origin &&
        req.headers.origin !==
          `${process.env.PUBLIC_ORIGIN || "http://" + req.headers.host}`
      )
        fail(403, "Origin rejected");
      if (!/^application\/json(?:;|$)/i.test(req.headers["content-type"] || "")) fail(415, "Content-Type application/json required");
      const chunks = [];
      let bytes = 0;
      for await (const chunk of req) {
        bytes += chunk.length;
        if (bytes > 32768) fail(413, "Body too large");
        chunks.push(chunk);
      }
      try {
        b = JSON.parse(Buffer.concat(chunks).toString("utf8") || "{}");
      } catch {
        fail(400, "Invalid JSON");
      }
      if (!b || typeof b !== "object" || Array.isArray(b))
        fail(400, "JSON object required");
    }
    if (await steamPublishing({path,method,b,req,res,ip,send,rate})) return;
    if (await nativeLobbies({path,method,b,req,res,ip,send,rate})) return;
    if (await relay.route({path,method,b,req,ip,send})) return;
    if ((method === "GET" && ["/v1/servers","/v1/builds/update23/servers"].includes(path)) || (method === "POST" && path === "/servers/v1/list")) {
      const build = path === "/v1/builds/update23/servers" ? "update23" : path === "/v1/servers" ? "update22" : "update28";
      const listings = db.prepare("SELECT * FROM servers").all().map(r=>({...r,data:JSON.parse(r.data)})).filter(r=>r.data.published).map(r=>view(r));
      send(200, { servers: nativeListings(listings, build), ...(build === "update28" ? {result:"Success"} : {}) });
      return;
    }
    if (method === "GET" && path === "/api/health") {
      db.prepare("SELECT 1").get();
      send(200, { status: "ok" });
      return;
    }
    if (method === "GET" && path === "/api/builds") {send(200, supportedBuilds);return;}
    if (method === "POST" && ["/api/signup", "/api/login"].includes(path)) {
      if (path === "/api/signup" && !signupEnabled) fail(403, "Public registration is closed. Ask the community operator for an account.");
      if (pendingAuth >= 4) fail(429, "Sign-in is busy; try again shortly");
      pendingAuth++;
      try {
      if (!str(b.email, 254) || !str(b.password, 256) || b.password.length < 12)
        fail(400, "Email and password (12–256 characters) required");
      const email = b.email.trim().toLowerCase();
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email))
        fail(400, "Valid email required");
      let u = db.prepare("SELECT * FROM users WHERE email=?").get(email);
      if (path === "/api/signup") {
        if (u) fail(409, "Account already exists");
        const salt = secret();
        u = {
          id: randomUUID(),
          email,
          salt,
          password: (await derive(b.password, salt, 64)).toString("hex"),
        };
        db.prepare("INSERT INTO users VALUES(?,?,?,?)").run(
          u.id,
          u.email,
          u.password,
          u.salt,
        );
      }
      const passwordCheck = await derive(b.password, u?.salt || "unregistered-account", 64);
      if (!u || !timingSafeEqual(Buffer.from(u.password, "hex"), passwordCheck))
        fail(401, "Invalid credentials");
      const token = secret();
      db.prepare("DELETE FROM sessions WHERE expires<=?").run(Date.now());
      db.prepare("INSERT INTO sessions VALUES(?,?,?)").run(
        hash(token),
        u.id,
        Date.now() + 86400000,
      );
      res.setHeader(
        "Set-Cookie",
        `session=${token}; HttpOnly; SameSite=Strict; Path=/; Max-Age=86400${process.env.COOKIE_SECURE === "1" ? "; Secure" : ""}`,
      );
      send(200, { email });
      return;
      } finally { pendingAuth--; }
    }
    if (method === "GET" && path === "/api/servers") {
      send(
        200,
        db
          .prepare("SELECT * FROM servers")
          .all()
          .map((r) => ({ ...r, data: JSON.parse(r.data) }))
          .filter((r) => r.data.published)
          .map((r) => view(r)),
      );
      return;
    }
    if (method === "POST" && path === "/api/enroll") {
      if (!str(b.code)) fail(400, "Enrollment code required");
      const a = db
        .prepare("SELECT * FROM agents WHERE code=?")
        .get(hash(b.code));
      if (!a || a.expires < Date.now() || a.revoked)
        fail(401, "Enrollment code expired or consumed");
      const token = secret();
      db.prepare("UPDATE agents SET token=?,code=NULL WHERE server=?").run(
        hash(token),
        a.server,
      );
      send(200, { serverId: a.server, token });
      return;
    }
    const serverRoute = path.match(
      /^\/api\/servers\/([^/]+)(?:\/(heartbeat|enrollment|revoke))?$/,
    );
    const id = serverRoute?.[1],
      action = serverRoute?.[2];
    if (
      !serverRoute &&
      !["/api/mine", "/api/logout", "/api/servers"].includes(path)
    )
      fail(404, "Route not found");
    if (method === "POST" && action === "heartbeat") {
      const r = get(id),
        a = db.prepare("SELECT * FROM agents WHERE server=?").get(id),
        bearer = req.headers.authorization?.replace(/^Bearer /, "");
      if (!a || a.revoked || !bearer || hash(bearer) !== a.token)
        fail(401, "Agent credential rejected");
      if(r.data.hostAuthorization){
        hostRelayAuthorization(r,a,{blockedIds:process.env.STEAM_BLOCKED_IDS||''});
        if(!r.data.hostAuthorization.legacyPublicEnrollment&&typeof b.hostRunning!=='boolean')fail(400,'Use the updated launcher to report whether this enrolled host is running.');
      }
      if(b.hostRunning!==undefined&&typeof b.hostRunning!=='boolean')fail(400,'hostRunning must be a boolean');
      if (
        !["simulator", "rcon", "native-heartbeat", "unknown"].includes(b.source) ||
        !["online", "offline", "unknown"].includes(b.gameStatus) ||
        !(b.currentMap === null || str(b.currentMap, 128)) ||
        !(
          b.players === null ||
          (Number.isInteger(b.players) && b.players >= 0 && b.players <= 1000)
        )
      )
        fail(400, "Invalid telemetry; unknown values must be null");
      if (r.data.ownerSteam && r.data.connectionMode !== 'relay') {
        const address = ip?.replace(/^::ffff:/, '');
        const port = Number.isInteger(b.port) && b.port >= 1024 && b.port <= 65135 ? b.port : /:(\d+)$/.exec(r.data.address)?.[1];
        if (publicIPv4(address) && port) {
          r.data.address = address + ':' + port;
          if (r.data.publication) r.data.publication.address = r.data.address;
        }
      }
      r.data.lastReport = Date.now();
      if(typeof b.hostRunning==='boolean')r.data.hostRuntime={running:b.hostRunning,reported:r.data.lastReport};
      r.data.telemetry = {
        source: b.source,
        gameStatus: b.gameStatus,
        currentMap: b.currentMap,
        players: b.players,
        build: typeof b.build === "string" ? b.build.slice(0, 128) : null,
        ...(r.data.connectionMode === 'relay' ? {relayState:b.relayState==='active'?'active':b.relayState==='unavailable'?'unavailable':r.data.telemetry?.relayState||'unavailable'} : {}),
      };
      if(b.hostRunning===false||b.gameStatus==='offline'){
        db.prepare('DELETE FROM relay_sessions WHERE server=?').run(id);
        if(r.data.connectionMode==='relay')r.data.telemetry.relayState='unavailable';
      }
      save(r);
      send(200, { accepted: true });
      return;
    }
    const cookie = req.headers.cookie?.match(
      /(?:^|; )session=([a-f0-9]{64})(?:;|$)/,
    )?.[1];
    const session = cookie
      ? db
          .prepare("SELECT * FROM sessions WHERE token=? AND expires>?")
          .get(hash(cookie), Date.now())
      : null;
    if (method === "POST" && path === "/api/logout") {
      if (cookie)
        db.prepare("DELETE FROM sessions WHERE token=?").run(hash(cookie));
      res.setHeader(
        "Set-Cookie",
        "session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0",
      );
      send(200, {});
      return;
    }
    if (method === "GET" && serverRoute && !action) {
      const r = get(id);
      if (!r.data.published && session?.user !== r.owner)
        fail(404, "Server not found");
      send(200, view(r, session?.user === r.owner));
      return;
    }
    if (!session) fail(401, "Sign in required");
    if (method === "GET" && path === "/api/mine") {
      send(
        200,
        db
          .prepare("SELECT * FROM servers WHERE owner=?")
          .all(session.user)
          .map((r) => view({ ...r, data: JSON.parse(r.data) }, true)),
      );
      return;
    }
    if (method === "POST" && path === "/api/servers") {
      if (!str(b.name, 100) || !str(b.address, 200))
        fail(400, "Name and address required");
      if (b.gameBuild !== undefined && !Object.hasOwn(supportedBuilds.builds, b.gameBuild)) fail(400, "Unsupported game build");
      const id = randomUUID(),
        data = {
          name: cleanName(b.name),
          address: b.address,
          gameBuild: b.gameBuild || "update28",
          requiredBuild: b.gameBuild === "update23" ? "Original PCVR Update 23 - experimental; public joining unverified" : b.gameBuild === "update22" ? "Original PCVR Update 22 — local joining tested; public compatibility unverified" : requiredClient,
          published: false,
          region:
            typeof b.region === "string" && b.region.length <= 100
              ? b.region
              : "unknown",
          capacity:
            Number.isInteger(b.capacity) && b.capacity >= 1 && b.capacity <= 24
              ? b.capacity
              : null,
          rotation: [],
          lastReport: null,
          telemetry: {
            source: "unknown",
            gameStatus: "unknown",
            currentMap: null,
            players: null,
            build: null,
          },
        };
      db.prepare("INSERT INTO servers VALUES(?,?,?)").run(
        id,
        session.user,
        JSON.stringify(data),
      );
      send(201, view(get(id), true));
      return;
    }
    if (serverRoute) {
      const r = get(id);
      if (r.owner !== session.user) fail(403, "Not your server");
      if (method === "PATCH" && !action) {
        if ("gameBuild" in b) {
          if (!Object.hasOwn(supportedBuilds.builds, b.gameBuild)) fail(400, "Unsupported game build");
          r.data.gameBuild = b.gameBuild;
          r.data.requiredBuild = b.gameBuild === "update23" ? "Original PCVR Update 23 - experimental; public joining unverified" : b.gameBuild === "update22" ? "Original PCVR Update 22 — local joining tested; public compatibility unverified" : requiredClient;
        }
        if ("region" in b) {
          if (!str(b.region, 100)) fail(400, "Invalid region");
          r.data.region = b.region;
        }
        if ("capacity" in b) {
          if (
            !(
              b.capacity === null ||
              (Number.isInteger(b.capacity) &&
                b.capacity >= 1 &&
                b.capacity <= 24)
            )
          )
            fail(400, "Capacity must be null or 1–24");
          r.data.capacity = b.capacity;
        }
        for (const k of ["name", "address"])
          if (k in b) {
            if (!str(b[k], k === "name" ? 100 : 200)) fail(400, "Invalid " + k);
            r.data[k] = k === "name" ? cleanName(b[k]) : b[k];
          }
        if ("published" in b) {
          if (typeof b.published !== "boolean")
            fail(400, "published must be boolean");
          r.data.published = b.published;
        }
        if ("rotation" in b) {
          if (
            !Array.isArray(b.rotation) ||
            b.rotation.length > 50 ||
            !b.rotation.every(
              (m) =>
                m !== null &&
                typeof m === "object" &&
                /^\d{1,20}$/.test(m.id) &&
                typeof m.id === "string" &&
                str(m.title, 120) &&
                str(m.mode, 20) &&
                (m.availability === undefined ||
                  [
                    "unknown",
                    "available",
                    "missing",
                    "private",
                    "removed",
                    "unavailable",
                    "incompatible",
                  ].includes(m.availability)),
            )
          )
            fail(
              400,
              "Rotation requires string Workshop IDs, titles and modes",
            );
          r.data.rotation = b.rotation.map((m) => ({
            id: m.id,
            title: m.title,
            mode: m.mode,
            availability: m.availability || "unknown",
            availabilitySource:
              m.availability && m.availability !== "unknown"
                ? "operator-reported Steam check; not independently verified by directory"
                : "unknown",
            availabilityReason:
              typeof m.availabilityReason === "string"
                ? m.availabilityReason.slice(0, 400)
                : "",
            installedOnHost: "unknown",
            installedOnPlayer: "unknown",
            loadedInMatch: "not-tested",
            verification: "listed only",
            url:
              "https://steamcommunity.com/sharedfiles/filedetails/?id=" + m.id,
          }));
        }
        if (b.published === true)
          r.data.publication = {
            gameBuild: r.data.gameBuild || "update28",
            requiredBuild: r.data.requiredBuild,
            name: r.data.name,
            address: r.data.address,
            rotation: r.data.rotation,
            region: r.data.region ?? "unknown",
            capacity: r.data.capacity ?? null,
          };
        save(r);
        send(200, view(r, true));
        return;
      }
      if (method === "POST" && action === "enrollment") {
        const code = secret();
        db.prepare(
          "INSERT INTO agents(server,token,code,expires,revoked) VALUES(?,NULL,?,?,0) ON CONFLICT(server) DO UPDATE SET code=excluded.code,expires=excluded.expires,token=NULL,revoked=0",
        ).run(id, hash(code), Date.now() + 600000);
        send(200, { code, expiresInSeconds: 600 });
        return;
      }
      if (method === "POST" && action === "revoke") {
        db.prepare(
          "UPDATE agents SET revoked=1,token=NULL,code=NULL WHERE server=?",
        ).run(id);
        send(200, { revoked: true });
        return;
      }
    }
    fail(404, "Route not found");
  } catch (e) {
    if (!res.headersSent)
      send(e.status || 500, {
        error: e.status ? e.message : "Internal server error",
      });
    else res.end();
  }
});
server.requestTimeout = 15000;
server.headersTimeout = 10000;
server.keepAliveTimeout = 5000;
server.maxHeadersCount = 40;
server.maxConnections = 256;
server.listen(
  Number(process.env.PORT || 3000),
  process.env.BIND || "127.0.0.1",
  () =>
    console.log(
      `Directory listening on ${server.address().address}:${server.address().port}`,
    ),
);
for (const sig of ["SIGTERM", "SIGINT"])
  process.on(sig, () =>
    server.close(async () => {
      await relay.close();
      db.close();
      process.exit(0);
    }),
  );
