import { spawn } from "node:child_process";
import { once } from "node:events";
import { resolve } from "node:path";
export const pause = (ms) => new Promise((r) => setTimeout(r, ms));
export async function startDirectory(dbPath, ttl = 90000, port = 0, extraEnv = {}) {
  const proc = spawn(process.execPath, ["server.mjs"], {
    env: {
      ...process.env,
      ...extraEnv,
      DB_PATH: dbPath,
      HEARTBEAT_TTL_MS: String(ttl),
      PORT: String(port),
    },
    stdio: ["ignore", "pipe", "pipe"],
  });
  let output = "";
  proc.stderr.on("data", (c) => (output += c));
  let base;
  await new Promise((ok, no) => {
    proc.stdout.on("data", (c) => {
      output += c;
      const m = output.match(/Directory listening on [^\r\n]+:(\d+)/);
      if (m) {
        base = "http://127.0.0.1:" + m[1];
        ok();
      }
    });
    proc.on("exit", () => no(Error(output)));
    proc.on("error", no);
  });
  return {
    base,
    proc,
    async stop() {
      const done = once(proc, "exit");
      proc.kill();
      await done;
    },
  };
}
export function client(base) {
  let cookie = "";
  return async (path, method = "GET", body, token) => {
    const headers = { "Content-Type": "application/json" };
    if (cookie) headers.Cookie = cookie;
    if (token) headers.Authorization = "Bearer " + token;
    const r = await fetch(base + "/api" + path, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    if (r.headers.get("set-cookie"))
      cookie = r.headers.get("set-cookie").split(";")[0];
    return { status: r.status, body: await r.json() };
  };
}
export async function python(args, env = {}) {
  const command =
    process.env.PYTHON || (process.platform === "win32" ? "py" : "python3");
  const proc = spawn(command, args, {
    env: { ...process.env, ...env },
    stdio: ["ignore", "pipe", "pipe"],
  });
  let output = "";
  proc.stdout.on("data", (c) => (output += c));
  proc.stderr.on("data", (c) => (output += c));
  const code = await new Promise((r, j) => {
    proc.on("exit", r);
    proc.on("error", j);
  });
  if (code !== 0) throw Error(`Python exited ${code}: ${output}`);
  return output;
}
export async function enroll(base, code, config) {
  return python(
    [
      resolve("agent/agent.py"),
      "--directory",
      base,
      "--config",
      config,
      "--enroll",
    ],
    { ENROLLMENT_CODE: code },
  );
}
export async function heartbeat(base, config, extra = ["--simulator"]) {
  return python([
    resolve("agent/agent.py"),
    "--directory",
    base,
    "--config",
    config,
    "--once",
    ...extra,
  ]);
}
