// Display evidence we have; missing reports are not a port-forwarding diagnosis.
export function connectionStatus(server, now = Date.now()) {
  const ttl = Number.isFinite(server.heartbeatTtlMs) && server.heartbeatTtlMs > 0
    ? server.heartbeatTtlMs : 90000;
  const received = Number.isFinite(server.lastReport);
  const fresh = received && now >= server.lastReport && now - server.lastReport < ttl;
  let report;
  if (!received) report = {
    severity: "danger", title: "Server not reporting", label: "No server reports",
    message: "This listing is published, but the server has never checked in. It may be unavailable to players.",
  };
  else if (!fresh) report = {
    severity: "danger", title: "Server reports have stopped", label: "Reports stopped",
    message: "The last status report has expired. The directory cannot confirm that this server is still running.",
  };
  else if (server.gameStatus === "offline") report = {
    severity: "danger", title: "Server reported offline", label: "Reported offline",
    message: "The host is reporting, but says the game server is offline. Players may be unable to join.",
  };
  else if (server.gameStatus === "online") report = {
    severity: "success", title: "Server reports online", label: "Reports received",
    message: "The host reports that the game is online. This alone does not verify an outside connection.",
  };
  else report = {
    severity: "warning", title: "Game status unknown", label: "Reports received",
    message: "The host is reporting, but cannot confirm the game server's status.",
  };

  const check = server.reachability || {};
  const hasEvidence = Number.isFinite(check.checkedAt) && check.checkedAt <= now
    && now - check.checkedAt < 86400000 && typeof check.evidence === "string"
    && check.evidence.trim().length > 0;
  const connection = server.connectionMode === 'relay' && server.relayStatus !== 'active' ? {
    severity:'danger',title:'Relay not connected',
    message:'The host has not established its community relay connection. Check Host → Console in the launcher. Home router port forwarding is not required for relay mode.',
  } : hasEvidence && check.status === "failed" ? {
    severity: "danger", title: "Outside connection failed",
    message: "A recorded outside connection test failed. Check port forwarding, the host firewall and any WSL routing before inviting players.",
  } : hasEvidence && check.status === "verified" ? {
    severity: "success", title: "Outside connection checked",
    message: "A recent outside connection check is recorded. Use the matching game build and map version.",
  } : {
    severity: "warning", title: "Outside connection unverified",
    message: server.connectionMode==='relay' ? 'The relay transport is connected. A real outside-player join still needs to be verified.' : "Port forwarding has not been verified. Detecting a public IP does not mean players can reach the server.",
  };
  const match = /:(\d{1,5})$/.exec(server.address || "");
  const port = match ? Number(match[1]) : 0;
  return { report, connection, fresh, ports: port >= 1024 && port <= 65135 ? [port, port + 400] : [] };
}
