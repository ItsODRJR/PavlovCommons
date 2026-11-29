import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { tmpdir } from "node:os";
import { spawn } from "node:child_process";
import { startDirectory, client, python } from "../scripts/harness.mjs";

test(
  "Linux setup reuses directory accounts, stable registration and enrollment",
  { skip: process.platform !== "linux" },
  async () => {
    const state = mkdtempSync(join(tmpdir(), "pavlov-host-directory-"));
    const host = await startDirectory(join(state, "directory.sqlite"));
    const api = client(host.base);
    async function enroll() {
      const child = spawn(
        process.env.PYTHON || "python3",
        [
          "hosttools/hostctl.py",
          "--state",
          state,
          "enroll",
          "--directory",
          host.base,
          "--credentials-stdin",
        ],
        { stdio: ["pipe", "pipe", "pipe"] },
      );
      let output = "";
      child.stdout.on("data", (c) => (output += c));
      child.stderr.on("data", (c) => (output += c));
      child.stdin.end(
        JSON.stringify({
          email: "host@example.test",
          password: "fixture-account-password",
          address: "127.0.0.1:7777",
        }),
      );
      const status = await new Promise((r, j) => {
        child.on("exit", r);
        child.on("error", j);
      });
      assert.equal(status, 0, output);
      assert.ok(!output.includes("fixture-account-password"));
    }
    try {
      await api("/signup", "POST", {
        email: "host@example.test",
        password: "fixture-account-password",
      });
      await python([
        resolve("hosttools/hostctl.py"),
        "--state",
        state,
        "configure",
        "--server-dir",
        join(state, "planned-game"),
        "--name",
        "Host tool fixture",
        "--region",
        "Test Region",
        "--capacity",
        "2",
      ]);
      await enroll();
      const first = readFileSync(join(state, "agent.json"), "utf8");
      await enroll();
      assert.equal(readFileSync(join(state, "agent.json"), "utf8"), first);
      const mine = (await api("/mine")).body;
      assert.equal(mine.length, 1);
      assert.equal(mine[0].region, "Test Region");
      assert.equal(mine[0].capacity, 2);
      assert.equal(mine[0].published, false);
      await python([
        resolve("hosttools/hostctl.py"),
        "--state",
        state,
        "report",
      ]);
      const v = (await api("/servers/" + mine[0].id)).body;
      assert.equal(v.agentStatus, "reporting");
      assert.equal(v.gameStatus, "unknown");
      assert.equal(v.telemetry.players, null);
      assert.equal(v.join.status, "blocked");
    } finally {
      await host.stop();
    }
  },
);
