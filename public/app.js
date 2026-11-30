import { connectionStatus } from "/connection-status.js";

const app = document.querySelector("#app");
const el = (tag, text, cls) => {
  const n = document.createElement(tag);
  if (text !== undefined) n.textContent = text;
  if (cls) n.className = cls;
  return n;
};
const link = (text, url) => {
  const a = el("a", text);
  a.href = url;
  return a;
};
async function api(path, method = "GET", body) {
  const r = await fetch("/api" + path, {
    method,
    headers: { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const v = await r.json();
  if (!r.ok) throw Error(v.error);
  return v;
}
const when = (t) => (t ? new Date(t).toLocaleString() : "Never");
function message(e) {
  document.querySelector("#message").textContent = e.message || e;
}
function button(text, fn, cls) {
  const b = el("button", text, cls);
  b.type = "button";
  b.onclick = async () => {
    b.disabled = true;
    try {
      await fn();
    } catch (e) {
      message(e);
    } finally {
      b.disabled = false;
    }
  };
  return b;
}
function heading(title, sub) {
  app.replaceChildren(
    el("div", "COMMUNITY NETWORK / CLASSIC PCVR", "eyebrow"),
    el("h1", title),
    el("p", sub),
    el("div", "", "muted"),
  );
  const m = el("p");
  m.id = "message";
  m.role = "status";
  app.append(m);
}
const expandedConnectionHelp = new Set();
function statusTags(s) {
  const state = connectionStatus(s);
  const row = el("div", undefined, "statuses");
  row.append(el("span",state.report.label,"tag tag--"+state.report.severity));
  row.append(el("span",state.fresh && s.gameStatus === "online" ? "Game reported online" : state.fresh && s.gameStatus === "offline" ? "Game reported offline" : "Game status unknown", "tag tag--"+(state.fresh && s.gameStatus === "online" ? "success" : state.fresh && s.gameStatus === "offline" ? "danger" : "warning")));
  row.append(el("span",state.connection.title,"tag tag--"+state.connection.severity));
  return row;
}
function connectionNotice(s, compact = false) {
  const state = connectionStatus(s);
  const primary = state.connection.severity === "danger" ? state.connection
    : state.report.severity === "danger" ? state.report
    : state.connection.severity !== "success" ? state.connection : state.report;
  const box = el("section",undefined,"connection-alert connection-alert--"+primary.severity+(compact ? " connection-alert--compact" : ""));
  box.setAttribute("aria-label","Server connection status");
  box.append(el("h3",(primary.severity === "danger" ? "! " : primary.severity === "warning" ? "⚠ " : "")+primary.title));
  box.append(el("p",primary.message));
  if(primary !== state.connection && state.connection.severity !== "success") {
    const extra=el("div",undefined,"connection-substatus");
    extra.append(el("strong",state.connection.title));
    if(!compact)extra.append(el("p",state.connection.message));
    box.append(extra);
  }
  if(!compact && (state.report.severity !== "success" || state.connection.severity !== "success")) {
    const help=el("details",undefined,"connection-help");
    help.open=expandedConnectionHelp.has(s.id);
    help.addEventListener("toggle",()=>help.open ? expandedConnectionHelp.add(s.id) : expandedConnectionHelp.delete(s.id));
    help.append(el("summary","I'm the host — what should I check?"));
    const steps=el("ol",undefined,"host-checklist");
    if(state.report.severity !== "success")steps.append(el("li","Start or restart this server with the latest launcher. Open Host → Console and check for startup or directory-reporting errors."));
    if(s.connectionMode==='relay') {
      steps.append(el("li","Choose Automatic relay in the launcher and keep the server running. Console shows whether its tunnel is connected. Home router port forwarding is not required for this mode."));
    }else {
      steps.append(el("li",state.ports.length ? `For outside players, forward UDP ${state.ports[0]} and ${state.ports[1]} to the game host, and allow those ports through its firewall.` : "For outside players, forward the configured game UDP port and the port 400 higher to the game host, and allow them through its firewall."));
      steps.append(el("li","If hosting through WSL, check inbound UDP routing to Linux too. A router forward alone may not reach the Linux server."));
    }
    steps.append(el("li","Ask someone on a different internet connection to join. Missing status reports alone do not tell us whether a port is blocked."));
    help.append(steps);box.append(help);
  }
  return box;
}
function details(s) {
  const box = el("section", undefined, "card");
  box.append(
    el(
      "div",
      s.telemetry.source === "simulator"
        ? "SIMULATED TELEMETRY · NO GAME TEST"
        : "COMMUNITY SERVER",
      "eyebrow",
    ),
    el("h2", s.name),
    ...(s.ownerSteam ? [Object.assign(link("Hosted by "+s.ownerSteam.displayName,s.ownerSteam.profileUrl),{className:"hosted-by"})] : []),
  );
  box.append(statusTags(s), connectionNotice(s));
  const dl = el("dl");
  for (const [k, v] of Object.entries({
    "Required build": s.requiredBuild,
    "Client launch evidence": s.launch ? s.launch.status + " - " + s.launch.scope : "Unknown",
    Address: s.address,
    "Operator region": s.region || "Unknown",
    "Configured capacity": s.capacity ?? "Unknown",
    "Last report": when(s.lastReport),
    "Last reported map": s.telemetry.currentMap || "Unknown",
    "Last player count": s.telemetry.players ?? "Unknown",
    "Reported build": s.telemetry.build || "Unknown",
  })) {
    dl.append(el("dt", k), el("dd", String(v)));
  }
  if (s.isOwnerPreview)
    box.append(
      el(
        "p",
        "Private saved-draft preview. Publish to update what players see.",
        "muted",
      ),
    );
  box.append(
    dl,
    ...(s.join?.status === "live-tested" && s.join.instructions ? [el("p",s.join.instructions,"notice")] : []),
    el(
      "h3",
      s.isOwnerPreview ? "Saved draft rotation" : "Published Workshop rotation",
    ),
  );
  const list = el("ol");
  for (const m of s.rotation) {
    const li = el("li");
    li.append(
      link(m.title, m.url),
      el(
        "div",
        `Workshop ${m.id} · ${m.mode} · ${m.verification} · availability ${m.availability} (${m.availabilitySource || "unknown"})`,
        "muted",
      ),
    );
    if (m.availabilityReason) li.append(el("p", m.availabilityReason, "muted"));
    li.append(
      el(
        "div",
        `Host installation: ${m.installedOnHost || "unknown"} · Player installation: ${m.installedOnPlayer || "unknown"} · Match load: ${m.loadedInMatch || "not-tested"}`,
        "muted",
      ),
    );
    list.append(li);
  }
  box.append(list);
  if (!s.rotation.length) box.append(el("p", "No rotation published."));
  box.append(
    el(
      "p",
      "Steam items may be private or removed. Listed items have not been live-loaded. Obtain content through Steam; this directory does not deploy maps.",
      "muted",
    ),
  );
  return box;
}
async function directory() {
  heading(
    "Find your next server.",
    "Community-hosted servers for original Pavlov Updates 22 and 28.",
  );
  app.append(
    el(
      "div",
      "Client launch and server joining are checked separately. Read each listing's compatibility status; an online report does not prove players can join.",
      "notice",
    ),
  );
  const grid = el("div", undefined, "grid");
  app.append(grid);
  async function refresh() {
    const servers = await api("/servers");
    grid.replaceChildren();
    for (const s of servers) {
      const c = el("article", undefined, "card");
      c.append(
        el(
          "span",
          s.telemetry.source === "simulator" ? "SIMULATOR" : "COMMUNITY HOST",
          "eyebrow",
        ),
        el("h2", s.name),
    ...(s.ownerSteam ? [Object.assign(link("Hosted by "+s.ownerSteam.displayName,s.ownerSteam.profileUrl),{className:"hosted-by"})] : []),
        statusTags(s),
        connectionNotice(s,true),
        el("p", s.rotation.length + " Workshop maps"),
        link("View server & rotation →", "/servers/" + s.id),
      );
      grid.append(c);
    }
    if (!servers.length)
      grid.append(
        el("p", "No published servers yet. Register one at the operator desk."),
      );
  }
  await refresh();
  setInterval(() => refresh().catch(message), 5000);
}
function input(form, label, value = "", type = "text") {
  const l = el("label", label),
    i = el(type === "textarea" ? "textarea" : "input");
  if (type !== "textarea") i.type = type;
  i.value = value;
  l.append(i);
  form.append(l);
  return i;
}
async function operator() {
  heading(
    "Operator desk.",
    "Register a stable listing, preview your Workshop rotation, and enroll your own host.",
  );
  const auth = el("form", undefined, "card");
  const email = input(auth, "Email", "", "email"),
    pass = input(auth, "Password (at least 12 characters)", "", "password");
  auth.append(
    button("Sign in", () => login("/login")),
    button("Create account", () => login("/signup"), "secondary"),
  );
  auth.onsubmit = (e) => e.preventDefault();
  app.append(auth);
  async function login(path) {
    await api(path, "POST", { email: email.value, password: pass.value });
    await load();
  }
  const workspace = el("div");
  app.append(workspace);
  async function load() {
    const servers = await api("/mine");
    auth.hidden = true;
    workspace.replaceChildren(
      button(
        "Sign out",
        async () => {
          await api("/logout", "POST", {});
          location.reload();
        },
        "secondary",
      ),
    );
    const form = el("form", undefined, "card"),
      name = input(form, "Server name"),
      address = input(form, "Public address (display only)");
    const versionLabel=el("label","Game build"),version=el("select");
    for(const [value,title] of [["update28","Update 28 — Recommended"],["update22","Update 22 — Classic"]]){const option=el("option",title);option.value=value;version.append(option);}
    versionLabel.append(version);form.append(versionLabel);
    form.onsubmit = (e) => e.preventDefault();
    form.append(
      button("Register draft", async () => {
        await api("/servers", "POST", {
          name: name.value,
          address: address.value,
          gameBuild: version.value,
        });
        await load();
      }),
    );
    workspace.append(form);
    for (const s of servers) {
      const card = details(s),
        form = el("form");
      form.onsubmit = (e) => e.preventDefault();
      const n = input(form, "Listing name", s.name),
        a = input(form, "Public address", s.address),
        rotation = input(
          form,
          "Rotation — one Workshop ID | title | mode per line",
          s.rotation.map((m) => `${m.id} | ${m.title} | ${m.mode}`).join("\n"),
          "textarea",
        );
      const preview = el("div");
      form.append(
        button("Save draft & preview", async () => {
          const maps = rotation.value.trim()
            ? rotation.value
                .trim()
                .split("\n")
                .map((line) => {
                  const [id, title, mode] = line
                    .split("|")
                    .map((v) => v.trim());
                  return { id, title, mode };
                })
            : [];
          const updated = await api("/servers/" + s.id, "PATCH", {
            name: n.value,
            address: a.value,
            rotation: maps,
          });
          preview.replaceChildren(details(updated));
        }),
        button(
          "Publish saved draft",
          async () => {
            await api("/servers/" + s.id, "PATCH", { published: true });
            await load();
          },
          "secondary",
        ),
        button(
          "Unpublish listing",
          async () => {
            await api("/servers/" + s.id, "PATCH", { published: false });
            await load();
          },
          "secondary",
        ),
        button(
          "Issue / rotate enrollment",
          async () => {
            const v = await api("/servers/" + s.id + "/enrollment", "POST", {});
            preview.replaceChildren(
              el(
                "p",
                "Previous agent credential invalidated immediately. Enroll within ten minutes. Keep this one-time code private.",
              ),
              el("pre", v.code),
              el(
                "p",
                "On Linux: python3 agent/agent.py --directory https://YOUR-DIRECTORY --config agent-config.json --enroll",
              ),
            );
          },
          "secondary",
        ),
        button(
          "Revoke agent",
          async () => {
            await api("/servers/" + s.id + "/revoke", "POST", {});
            preview.replaceChildren(
              el("p", "Agent revoked. Future reports are rejected."),
            );
          },
          "secondary",
        ),
        link("Shareable page / private preview", "/servers/" + s.id),
        el(
          "p",
          s.published ? "Published" : "Draft — visible only to you",
          "muted",
        ),
        preview,
      );
      card.append(form);
      workspace.append(card);
    }
  }
  try {
    await load();
  } catch (e) {
    if (e.message !== "Sign in required") message(e);
  }
}
async function page(id) {
  heading(
    "Server details",
    "Connection status, server information and Workshop maps.",
  );
  const box = el("div");
  app.append(box);
  async function refresh() {
    box.replaceChildren(details(await api("/servers/" + id)));
  }
  await refresh();
  setInterval(() => refresh().catch(message), 5000);
}
async function publishSteam() {
  const flow=new URL(location.href).searchParams.get("flow");
  const data=await api("/steam/preview?flow="+encodeURIComponent(flow));
  const privateHost=data.purpose==='enroll';
  heading(privateHost?"Authorize private host":"Publish your server",privateHost?"Approve this server's relay enrollment. Public listing stays off.":"No Commons account needed. Review the public details before publishing.");
  app.append(el("h2",data.name));
  if(data.ownerSteam)app.append(link("Hosted by "+data.ownerSteam.displayName,data.ownerSteam.profileUrl));
  app.append(el("p",data.gameBuild+" · "+data.address));
  app.append(el("p",privateHost?"This authorizes this host for 30 days without adding it to public directory or discovery responses. The relay operator sees its connection. Outside joining still needs testing.":data.connectionMode==='relay'?"Players will use the community relay address. Your home IP is not included in this listing. The relay operator sees the host connection; outside joining still needs testing.":"Publishing makes this IP address public. Port forwarding and outside joining are not yet verified.","notice"));
  const maps=el("ol");for(const map of data.rotation)maps.append(el("li",map.title));app.append(maps);
  if(['published','enrolled'].includes(data.state))app.append(el("p","Approved. You can return to the app."));
  else app.append(button(privateHost?"Authorize private host":"Publish",async()=>{
    const result=await api(privateHost?"/steam/enroll":"/steam/publish","POST",{id:flow});
    app.replaceChildren(el("h1",privateHost?"Private host authorized":"Server published"),el("p","Return to the app. Keep the server running to send status reports."),...(result.url?[link("Open server page",result.url)]:[]));
  }));
}
async function authorizeNativeLobbies() {
  heading("Connect your launcher", "Sign in to play with your community.");
  const flow=new URL(location.href).searchParams.get("flow");
  const data=await api("/lobbies/auth/preview?flow="+encodeURIComponent(flow));
  app.append(el("p","Steam profile "+data.steamId));
  app.append(el("p","This connects your launcher to this community for supported classic Pavlov builds. Steam still handles game ownership and downloads.","notice"));
  if(data.state==="verified")app.append(button("Authorize launcher",async()=>{
    await api("/lobbies/auth/approve","POST",{id:flow});
    app.replaceChildren(el("h1","Launcher authorized"),el("p","Return to the launcher."));
  }));
  else app.append(el("p","Return to the launcher, or start sign-in again if it expired."));
}
(location.pathname === "/lobby-sign-in"
  ? authorizeNativeLobbies()
  : location.pathname === "/publish"
  ? publishSteam()
  : location.pathname === "/operator"
    ? operator()
    : location.pathname.startsWith("/servers/")
      ? page(location.pathname.split("/")[2])
      : directory()
).catch(message);
