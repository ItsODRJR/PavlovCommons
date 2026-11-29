import { mkdtempSync, cpSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { spawnSync } from "node:child_process";
const root = mkdtempSync(join(tmpdir(), "pavlov-clean-")),
  source = join(root, "source"),
  checkout = join(root, "checkout");
for (const name of [
  "package.json",
  "server.mjs",
  "public",
  "lib",
  "deploy",
  "LICENSE",
  "SECURITY.md",
  "agent",
  "config",
  "hosttools",
  "installer",
  "scripts",
  "test",
  "docs",
  "README.md",
  "CHANGELOG.md",
  ".gitignore",
  ".gitattributes",
])
  cpSync(resolve(name), join(source, name), {
    recursive: true,
    filter: (p) => !p.includes("__pycache__"),
  });
function run(cmd, args, cwd) {
  const r = spawnSync(cmd, args, { cwd, stdio: "inherit", env: process.env });
  if (r.status !== 0) throw Error(`${cmd} failed: ${r.status}`);
}
run("git", ["init", "--quiet"], source);
run("git", ["add", "."], source);
run(
  "git",
  [
    "-c",
    "user.name=Demo Snapshot",
    "-c",
    "user.email=demo@example.test",
    "commit",
    "--quiet",
    "-m",
    "Disposable clean checkout verification snapshot",
  ],
  source,
);
run("git", ["clone", "--quiet", source, checkout], root);
run(process.execPath, ["--test", "test/*.test.mjs"], checkout);
run(
  process.platform === "win32" ? "py" : "python3",
  ["-m", "unittest", "discover", "-s", "test", "-p", "test_*.py"],
  checkout,
);
run(process.execPath, ["scripts/demo.mjs", "--check"], checkout);
console.log(
  "PASS: tests and simulator demo from fresh Git clone, without dependency install. Checkout: " +
    checkout,
);
