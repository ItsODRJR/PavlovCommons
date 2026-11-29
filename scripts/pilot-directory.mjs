// A real-server reporting check. Start the legacy server separately on this host.
import assert from "node:assert/strict";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve, join } from "node:path";
import { randomBytes } from "node:crypto";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { startDirectory, client, enroll, python, pause } from "./harness.mjs";

if (process.platform !== "linux")
  throw Error(
    "Run this pilot inside the Linux host/WSL where RCON is listening.",
  );
const state = resolve(".local/pilot");
mkdirSync(state, { recursive: true, mode: 0o700 });
const accountPath = join(state, "operator.json");
const account = existsSync(accountPath)
  ? JSON.parse(readFileSync(accountPath, "utf8"))
  : {
      email: "local-pilot@example.test",
      password: randomBytes(24).toString("hex"),
    };
writeFileSync(accountPath, JSON.stringify(account), { mode: 0o600 });
let host, game;
async function cleanup() {
  if (host) {
    await host.stop();
    host = null;
  }
  if (game && game.exitCode === null && game.signalCode === null) {
    const stopped = once(game, "exit");
    try {
      process.kill(-game.pid, "SIGTERM");
    } catch {}
    const force = setTimeout(() => {
      try {
        process.kill(-game.pid, "SIGKILL");
      } catch {}
    }, 5000);
    await stopped;
    // The shell can exit before the game's HTTP shutdown completes. Keep the
    // group cleanup alive until all descendants have gone or the grace expires.
    const deadline = Date.now() + 5100;
    while (Date.now() < deadline) {
      try {
        process.kill(-game.pid, 0);
      } catch {
        clearTimeout(force);
        break;
      }
      await pause(100);
    }
  }
}
for (const signal of ["SIGINT", "SIGTERM"])
  process.once(signal, () => cleanup().finally(() => process.exit(130)));
try {
  if (process.argv.includes("--start-server")) {
    game = spawn("sh", ["scripts/probe-legacy-server.sh", "180"], {
      detached: true,
      stdio: ["ignore", "ignore", "ignore"],
    });
    game.on("error", (error) => {
      console.error("Server probe could not start: " + error.message);
    });
  }
  await python([
    resolve("scripts/probe-rcon.py"),
    "--wait",
    "90",
    "--require-map",
  ]);
  host = await startDirectory(
    join(state, "directory.sqlite"),
    8000,
    Number(process.env.PILOT_PORT || 3011),
  );
  const api = client(host.base);
  const publicApi = client(host.base);
  let auth = await api("/login", "POST", account);
  if (auth.status === 401) auth = await api("/signup", "POST", account);
  assert.equal(auth.status, 200, auth.body.error);
  let mine = (await api("/mine")).body;
  let listing = mine[0];
  if (!listing) {
    listing = (
      await api("/servers", "POST", {
        name: "Update 28 real-server pilot",
        address: "Local WSL pilot — external connection unverified",
      })
    ).body;
    await api("/servers/" + listing.id, "PATCH", {
      rotation: [
        { id: "1661803933", title: "Mirage — listed only", mode: "SND" },
        {
          id: "2252266456",
          title: "Laser Tag Small — listed only",
          mode: "DM",
        },
        {
          id: "1758245796",
          title: "Workshop reference — listed only",
          mode: "GUN",
        },
      ],
      published: true,
    });
  }
  const config = join(state, "agent.json");
  if (!existsSync(config)) {
    const e = await api("/servers/" + listing.id + "/enrollment", "POST", {});
    assert.equal(e.status, 200, e.body.error);
    await enroll(host.base, e.body.code, config);
  }
  const before = readFileSync(config, "utf8");
  await python(
    [
      resolve("agent/agent.py"),
      "--directory",
      host.base,
      "--config",
      config,
      "--once",
      "--rcon",
      "--rcon-port",
      "19100",
    ],
    {
      RCON_PASSWORD: readFileSync(
        resolve(".local/rcon-password.txt"),
        "utf8",
      ).trim(),
    },
  );
  let live = (await publicApi("/servers/" + listing.id)).body;
  assert.equal(
    live.telemetry.source,
    "rcon",
    "Real local RCON must respond; simulation does not pass this pilot",
  );
  assert.equal(live.gameStatus, "online");
  assert.equal(live.agentStatus, "reporting");
  assert.equal(live.join.status, "blocked");
  console.log(
    "PASS: actual legacy ServerInfo reached the directory via the Python agent.",
  );
  console.log(
    "Reported native map: " +
      live.telemetry.currentMap +
      "; players: " +
      live.telemetry.players,
  );
  let nativeRotation = null;
  if (process.argv.includes("--rotate-native")) {
    assert.ok(
      process.argv.includes("--start-server"),
      "Native rotation requires this pilot to own the server process",
    );
    assert.ok(
      ["datacenter", "sand"].includes(live.telemetry.currentMap),
      "Only the two configured native test maps can be rotated",
    );
    const beforeMap = live.telemetry.currentMap;
    const afterMap = beforeMap === "datacenter" ? "sand" : "datacenter";
    await python([resolve("scripts/probe-rcon.py"), "--rotate"]);
    await python([
      resolve("scripts/probe-rcon.py"),
      "--expect-map",
      afterMap,
      "--wait",
      "30",
    ]);
    await python(
      [
        resolve("agent/agent.py"),
        "--directory",
        host.base,
        "--config",
        config,
        "--once",
        "--rcon",
        "--rcon-port",
        "19100",
      ],
      {
        RCON_PASSWORD: readFileSync(
          resolve(".local/rcon-password.txt"),
          "utf8",
        ).trim(),
      },
    );
    live = (await publicApi("/servers/" + listing.id)).body;
    assert.equal(live.telemetry.currentMap, afterMap);
    assert.equal(live.telemetry.source, "rcon");
    nativeRotation = {
      before: beforeMap,
      after: afterMap,
      status: "live-tested server side; no player reconnect tested",
    };
    console.log(
      "PASS: native map change reached the anonymous public page via real RCON telemetry.",
    );
  }
  await pause(8500);
  const expired = (await publicApi("/servers/" + listing.id)).body;
  assert.equal(expired.agentStatus, "timed out");
  assert.equal(expired.gameStatus, "unknown");
  assert.equal(readFileSync(config, "utf8"), before);
  assert.equal((await api("/mine")).body.length, 1);
  const evidence = {
    kind: "real server -> localhost RCON -> agent -> directory",
    listingId: listing.id,
    live,
    expired,
    nativeRotation,
    limitations: [
      "One local WSL host",
      "No player connection",
      "Published Workshop items are listed only",
      "No public join method verified",
    ],
  };
  writeFileSync(join(state, "latest.json"), JSON.stringify(evidence, null, 2));
  console.log(
    "PASS: real report expired to unknown without changing enrollment or creating another listing.",
  );
  console.log(
    "Pilot state preserved under .local/pilot; rerunning reuses identity and credentials.",
  );
} finally {
  await cleanup();
}
