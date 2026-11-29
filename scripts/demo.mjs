import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { randomBytes } from "node:crypto";
import {
  startDirectory,
  client,
  enroll,
  heartbeat,
  pause,
} from "./harness.mjs";
const dir = mkdtempSync(join(tmpdir(), "pavlov-demo-")),
  host = await startDirectory(
    join(dir, "demo.sqlite"),
    6000,
    Number(process.env.PORT || (process.argv.includes("--check") ? 0 : 3000)),
  ),
  api = client(host.base),
  password = randomBytes(12).toString("hex");
for (const sig of ["SIGINT", "SIGTERM"])
  process.on(sig, async () => {
    await host.stop();
    process.exit(0);
  });
try {
  await api("/signup", "POST", { email: "demo@example.test", password });
  const { body: s } = await api("/servers", "POST", {
    name: "The Workshop Room · DEMO",
    address: "example.invalid:7777",
  });
  const rotation = [
    {
      id: "1661803933",
      title: "Mirage (availability unverified)",
      mode: "SND",
    },
    {
      id: "2252266456",
      title: "Laser Tag Small (availability unverified)",
      mode: "DM",
    },
    {
      id: "1758245796",
      title: "Workshop sample (availability unverified)",
      mode: "GUN",
    },
  ];
  await api("/servers/" + s.id, "PATCH", { rotation, published: true });
  const { body: e } = await api("/servers/" + s.id + "/enrollment", "POST", {});
  await enroll(host.base, e.code, join(dir, "agent.json"));
  await heartbeat(host.base, join(dir, "agent.json"));
  console.log(
    "PASS: enrolled Python simulator; three-map public rotation; agent reporting.",
  );
  if ((await api("/servers/" + s.id)).body.agentStatus !== "reporting")
    throw Error("Expected reporting");
  console.log("Agent disconnected. Waiting for the six-second demo timeout…");
  await pause(6500);
  if ((await api("/servers/" + s.id)).body.agentStatus !== "timed out")
    throw Error("Expected timeout");
  console.log("PASS: directory reflects timeout; game state is unknown.");
  console.log(
    `\nLocal demo: ${host.base}/servers/${s.id}\nOperator desk: ${host.base}/operator\nEmail: demo@example.test\nPassword: ${password}\nSIMULATOR ONLY. No game launch, join, map load, or rotation was tested.\nTemporary demo data: ${dir}\n${process.argv.includes("--check") ? "Finite verification: directory will stop." : "Directory stays running; Ctrl+C stops it."}`,
  );
  if (process.argv.includes("--check")) await host.stop();
} catch (e) {
  await host.stop();
  throw e;
}
