import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  startDirectory,
  client,
  enroll,
  heartbeat,
  pause,
} from "../scripts/harness.mjs";
import { spawn } from "node:child_process";
import http from "node:http";
test("operator capacity/region snapshots and Workshop availability never promote match readiness", async () => {
  const dir = mkdtempSync(join(tmpdir(), "pavlov-workshop-"));
  const host = await startDirectory(join(dir, "db.sqlite"));
  const api = client(host.base),
    anonymous = client(host.base);
  try {
    await api("/signup", "POST", {
      email: "maps@example.test",
      password: "long enough password",
    });
    const listing = (
      await api("/servers", "POST", {
        name: "Maps",
        address: "host.example:7777",
        region: "US Central",
        capacity: 10,
      })
    ).body;
    const route = "/servers/" + listing.id;
    await api(route, "PATCH", {
      published: true,
      rotation: [
        {
          id: "123",
          title: "Private sample",
          mode: "DM",
          availability: "private",
          availabilityReason: "Steam denied access",
          loadedInMatch: "live-tested",
          installedOnHost: true,
        },
      ],
    });
    await api(route, "PATCH", { region: "Unpublished region", capacity: 2 });
    const v = (await anonymous(route)).body;
    assert.equal(v.region, "US Central");
    assert.equal(v.capacity, 10);
    assert.equal(v.rotation[0].availability, "private");
    assert.equal(v.rotation[0].loadedInMatch, "not-tested");
    assert.equal(v.rotation[0].installedOnHost, "unknown");
    assert.equal(v.join.status, "blocked");
    assert.equal(v.launch.status, "live-tested");
    assert.equal(v.launch.requiresSteam, true);
    assert.equal(v.launch.protectedSession, "unverified");
    assert.match(v.launch.scope, /Main-menu startup only/);
    assert.equal((await api(route, "PATCH", { capacity: 25 })).status, 400);
  } finally {
    await host.stop();
  }
});
test("complete directory lifecycle with actual Python agent and persisted identity", async () => {
  const dir = mkdtempSync(join(tmpdir(), "pavlov-test-"));
  let host = await startDirectory(join(dir, "db.sqlite"), 1000);
  let api = client(host.base);
  const outsider = client(host.base);
  let token, id;
  try {
    assert.equal(
      (
        await api("/signup", "POST", {
          email: "operator@example.test",
          password: "long enough password",
        })
      ).status,
      200,
    );
    const s = await api("/servers", "POST", {
      name: "Test community",
      address: "host.example:7777",
    });
    assert.equal(s.status, 201);
    id = s.body.id;
    assert.equal((await outsider("/servers/" + id)).status, 404);
    assert.equal((await api("/servers/" + id)).body.published, false);
    const rotation = [
      { id: "1661803933", title: "Mirage", mode: "SND" },
      { id: "2252266456", title: "Laser Tag", mode: "DM" },
      { id: "99999999999999999999", title: "Unavailable item", mode: "DM" },
    ];
    assert.equal(
      (await api("/servers/" + id, "PATCH", { rotation })).status,
      200,
    );
    assert.equal((await api("/servers")).body.length, 0);
    await api("/servers/" + id, "PATCH", { published: true });
    assert.equal((await outsider("/servers")).body.length, 1);
    await api("/servers/" + id, "PATCH", { name: "Private draft name" });
    assert.equal(
      (await outsider("/servers/" + id)).body.name,
      "Test community",
    );
    assert.equal((await api("/servers/" + id)).body.name, "Private draft name");
    await api("/servers/" + id, "PATCH", { published: true });
    assert.equal(
      (await outsider("/servers/" + id)).body.name,
      "Private draft name",
    );
    const code = (await api("/servers/" + id + "/enrollment", "POST", {})).body
        .code,
      config = join(dir, "agent.json");
    await enroll(host.base, code, config);
    assert.equal((await api("/enroll", "POST", { code })).status, 401);
    token = JSON.parse(readFileSync(config)).token;
    await heartbeat(host.base, config);
    let v = (await api("/servers/" + id)).body;
    assert.equal(v.agentStatus, "reporting");
    assert.equal(v.telemetry.source, "simulator");
    assert.equal(v.gameStatus, "online");
    assert.equal(v.join.instructions, null);
    assert.equal(v.rotation[2].verification, "listed only");
    assert.equal(v.rotation[2].id, rotation[2].id);
    await api("/servers/" + id, "PATCH", { address: "new.example:7777" });
    assert.equal((await api("/servers/" + id)).body.id, id);
    await api("/servers/" + id, "PATCH", { published: false });
    assert.equal((await outsider("/servers/" + id)).status, 404);
    await heartbeat(host.base, config);
    await api("/servers/" + id, "PATCH", { published: true });
    await pause(1150);
    v = (await api("/servers/" + id)).body;
    assert.equal(v.agentStatus, "timed out");
    assert.equal(v.gameStatus, "unknown");
    assert.equal(v.telemetry.gameStatus, "online");
    const oldBase = host.base,
      port = Number(new URL(oldBase).port);
    await host.stop();
    host = await startDirectory(join(dir, "db.sqlite"), 1000, port);
    api = client(host.base);
    assert.equal(
      (
        await api("/login", "POST", {
          email: "operator@example.test",
          password: "long enough password",
        })
      ).status,
      200,
    );
    await heartbeat(host.base, config);
    await heartbeat(host.base, config);
    v = (await api("/servers/" + id)).body;
    assert.equal(v.agentStatus, "reporting");
    assert.deepEqual(
      v.rotation.map((m) => m.id),
      rotation.map((m) => m.id),
    );
    assert.equal((await api("/servers")).body.length, 1);
    assert.equal(JSON.parse(readFileSync(config)).token, token);
    const c2 = (await api("/servers/" + id + "/enrollment", "POST", {})).body
      .code;
    const report = {
      source: "unknown",
      gameStatus: "unknown",
      currentMap: null,
      players: null,
    };
    assert.equal(
      (await api("/servers/" + id + "/heartbeat", "POST", report, token))
        .status,
      401,
    );
    const replacement = (await api("/enroll", "POST", { code: c2 })).body.token;
    assert.equal(
      (await api("/servers/" + id + "/heartbeat", "POST", report, replacement))
        .status,
      200,
    );
    v = (await api("/servers/" + id)).body;
    assert.equal(v.telemetry.players, null);
    assert.equal(v.telemetry.currentMap, null);
    assert.equal(
      (
        await api(
          "/servers/" + id + "/heartbeat",
          "POST",
          { ...report, players: -1 },
          replacement,
        )
      ).status,
      400,
    );
    await api("/servers/" + id + "/revoke", "POST", {});
    assert.equal(
      (await api("/servers/" + id + "/heartbeat", "POST", report, replacement))
        .status,
      401,
    );
    await outsider("/signup", "POST", {
      email: "other@example.test",
      password: "another long password",
    });
    assert.equal(
      (await outsider("/servers/" + id, "PATCH", { name: "stolen" })).status,
      403,
    );
    assert.equal(
      (await outsider("/servers/" + id + "/enrollment", "POST", {})).status,
      403,
    );
    const s2 = (
      await outsider("/servers", "POST", {
        name: "Second fixture host",
        address: "second.example:7777",
      })
    ).body;
    const e2 = (await outsider("/servers/" + s2.id + "/enrollment", "POST", {}))
      .body;
    await enroll(host.base, e2.code, join(dir, "second.json"));
    await heartbeat(host.base, join(dir, "second.json"));
    assert.notEqual(s2.id, id);
    assert.equal(
      (await outsider("/servers/" + s2.id)).body.agentStatus,
      "reporting",
    );
    const publicJson = JSON.stringify((await api("/servers")).body);
    assert.ok(!publicJson.includes(token));
    assert.ok(!publicJson.includes(replacement));
    const origin = await fetch(host.base + "/api/servers", {
      method: "POST",
      headers: {
        Origin: "https://evil.example",
        "Content-Type": "application/json",
      },
      body: "{}",
    });
    assert.equal(origin.status, 403);
  } finally {
    await host.stop();
  }
});
test("running agent retries directory outage and restarts with same enrollment", async () => {
  const dir = mkdtempSync(join(tmpdir(), "pavlov-retry-")),
    db = join(dir, "db.sqlite"),
    config = join(dir, "agent.json");
  let host = await startDirectory(db, 2000),
    agent;
  try {
    const api = client(host.base);
    await api("/signup", "POST", {
      email: "retry@example.test",
      password: "retry long password",
    });
    const s = (
      await api("/servers", "POST", {
        name: "Retry fixture",
        address: "example.invalid",
      })
    ).body;
    const code = (await api("/servers/" + s.id + "/enrollment", "POST", {}))
      .body.code;
    await enroll(host.base, code, config);
    const initial = readFileSync(config, "utf8");
    let log = "";
    function start() {
      const p = spawn(
        process.env.PYTHON || (process.platform === "win32" ? "py" : "python3"),
        [
          "agent/agent.py",
          "--directory",
          host.base,
          "--config",
          config,
          "--simulator",
          "--interval",
          "0.2",
        ],
        { stdio: ["ignore", "pipe", "pipe"] },
      );
      p.stdout.on("data", (c) => (log += c));
      p.stderr.on("data", (c) => (log += c));
      return p;
    }
    async function until(fn) {
      for (let i = 0; i < 100; i++) {
        if (fn()) return;
        await pause(50);
      }
      throw Error("Agent did not reach expected state: " + log);
    }
    agent = start();
    await until(() => log.includes("Heartbeat accepted"));
    const port = Number(new URL(host.base).port);
    await host.stop();
    await until(() => log.includes("Directory unavailable"));
    log = "";
    host = await startDirectory(db, 2000, port);
    await until(() => log.includes("Heartbeat accepted"));
    agent.kill();
    await new Promise((r) => agent.once("exit", r));
    log = "";
    agent = start();
    await until(() => log.includes("Heartbeat accepted"));
    assert.equal(readFileSync(config, "utf8"), initial);
    const signed = client(host.base);
    await signed("/login", "POST", {
      email: "retry@example.test",
      password: "retry long password",
    });
    const mine = (await signed("/mine")).body;
    assert.equal(mine.length, 1);
    assert.equal(mine[0].id, s.id);
  } finally {
    agent?.kill();
    await host.stop();
  }
});

test("malformed requests and extra route segments cannot mutate listings or credentials", async () => {
  const dir = mkdtempSync(join(tmpdir(), "pavlov-validation-"));
  const host = await startDirectory(join(dir, "db.sqlite"));
  const api = client(host.base);
  try {
    assert.deepEqual((await api("/health")).body, { status: "ok" });
    assert.equal(
      (
        await api("/signup", "POST", {
          email: "   ",
          password: "long enough password",
        })
      ).status,
      400,
    );
    await api("/signup", "POST", {
      email: "validation@example.test",
      password: "long enough password",
    });
    const s = (
      await api("/servers", "POST", {
        name: "Original",
        address: "example.invalid",
      })
    ).body;
    assert.equal(s.isOwnerPreview, true);
    const path = "/servers/" + s.id;
    const rotation = [{ id: "123", title: "Original map", mode: "SND" }];
    await api(path, "PATCH", { rotation, published: true });
    for (const invalid of [
      [null],
      ["text"],
      [{}],
      [{ id: 123, title: "Bad numeric ID", mode: "DM" }],
    ]) {
      assert.equal(
        (
          await api(path, "PATCH", {
            name: "Should not save",
            rotation: invalid,
          })
        ).status,
        400,
      );
      const saved = (await api(path)).body;
      assert.equal(saved.name, "Original");
      assert.deepEqual(
        saved.rotation.map((m) => m.id),
        ["123"],
      );
    }
    const code = (await api(path + "/enrollment", "POST", {})).body.code;
    assert.equal((await api(path + "/revoke/extra", "POST", {})).status, 404);
    assert.equal(
      (await api(path + "/enrollment/extra", "POST", {})).status,
      404,
    );
    const credential = (await api("/enroll", "POST", { code })).body.token;
    const report = {
      source: "unknown",
      gameStatus: "unknown",
      currentMap: null,
      players: null,
    };
    assert.equal(
      (await api(path + "/heartbeat/extra", "POST", report, credential)).status,
      404,
    );
    assert.equal(
      (await api(path + "/heartbeat", "POST", report, credential)).status,
      200,
    );
    assert.equal((await api(path + "/unexpected")).status, 404);
    const oversized = await fetch(host.base + "/api/enroll", {
      method: "POST",
      headers: {"Content-Type":"application/json"},
      body: JSON.stringify({ code: "🌍".repeat(9000) }),
    });
    assert.equal(oversized.status, 413);
    const malformed = await fetch(host.base + "/api/enroll", {
      method: "POST",
      headers: {"Content-Type":"application/json"},
      body: '{"broken":',
    });
    assert.equal(malformed.status, 400);
    assert.equal((await api("/health")).status, 200);
  } finally {
    await host.stop();
  }
});

test("UTF-8 split across request chunks is preserved", async () => {
  const dir = mkdtempSync(join(tmpdir(), "pavlov-unicode-"));
  const host = await startDirectory(join(dir, "db.sqlite"));
  try {
    const password = "a-long-🌍-password";
    const body = Buffer.from(
      JSON.stringify({ email: "unicode@example.test", password }),
    );
    const split = body.indexOf(Buffer.from("🌍")) + 1;
    const status = await new Promise((resolve, reject) => {
      const req = http.request(
        host.base + "/api/signup",
        { method: "POST", headers: { "Content-Type": "application/json" } },
        (res) => {
          res.resume();
          res.on("end", () => resolve(res.statusCode));
        },
      );
      req.on("error", reject);
      req.write(body.subarray(0, split));
      setTimeout(() => req.end(body.subarray(split)), 20);
    });
    assert.equal(status, 200);
    assert.equal(
      (
        await client(host.base)("/login", "POST", {
          email: "unicode@example.test",
          password,
        })
      ).status,
      200,
    );
  } finally {
    await host.stop();
  }
});
