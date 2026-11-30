// Private per-build service. Public authorization terminates at the directory gateway.
import {createHash, randomBytes, timingSafeEqual} from 'node:crypto';
import {createNativeSessionPilot} from './native-session-pilot.mjs';
import {createNativeWorkerPilot} from './native-worker-pilot.mjs';
import {createUpdate22Adapter, legacyWorkerKey} from './native-update22-adapter.mjs';
import {publicIPv4} from './discovery.mjs';
import {nativeClientRequest, lobbyId, steamIdentity, lobbySecret, lobbyError as fail} from './native-lobby-protocol.mjs';
const hash = value => createHash('sha256').update(value).digest('hex');
const failures={content_unavailable:'The selected map could not be loaded or its Steam content is missing/incompatible. No replacement revision was selected.',worker_crash:'The original game worker exited. Please create a new lobby.',startup_failed:'The original server ended startup for this map/mode. Verify Steam content and compatibility with this build.',startup_timeout:'Map or mode startup timed out. Check that the selected content and mode are compatible with this original build.',worker_timeout:'The game worker stopped reporting.',queue_timeout:'No worker collected this request before the deadline.',allocation_expired:'The allocation reached its time limit.',cancelled:'The lobby request was cancelled.'};
export const equalLobbySecret = (a,b) => typeof a==='string' && typeof b==='string' && Buffer.byteLength(a)===Buffer.byteLength(b) && timingSafeEqual(Buffer.from(a),Buffer.from(b));
export function createNativeLobbyService({db, profile, pilotKey, now=Date.now}) {
  if (!lobbySecret.test(pilotKey)) throw Error('Invalid private coordinator key');
  if (profile.instances.length > 2 || profile.instances.some(i => !publicIPv4(i.address) || i.regions.length !== 1 || i.regions[0] !== 'America' || (!profile.allowBroadCapabilities && (i.maps.includes('*') || i.modes.includes('*'))))) throw Error('Production pilot requires public IPv4, America capabilities and at most two workers; broad capabilities need explicit operator opt-in');
  const enabled = profile.instances.filter(i => i.enabled === true);
  for (const i of profile.instances) if (!lobbySecret.test(i.providerToken) || !lobbySecret.test(i.workerKey)) throw Error('Invalid private worker credentials');
  const credentials=[pilotKey,...profile.instances.flatMap(i=>[i.providerToken,i.workerKey])];
  if(new Set(credentials).size!==credentials.length)throw Error('Client, provider and worker credentials must be distinct');
  const coordinator = createNativeSessionPilot({db, build:profile.build, pilotToken:pilotKey, now, allowUnverifiedNativeTrial:true, startupTimeoutMs:120000, fallbackRegion:'America', providers:enabled.map(i=>({...i,token:i.providerToken}))});
  const workers = enabled.map(i=>({...i,key:i.workerKey,adapter:createNativeWorkerPilot({coordinator,providerId:i.id,providerToken:i.providerToken,workerKey:i.workerKey,address:i.address,port:i.port,regions:i.regions})}));
  const legacy = profile.build==='update22' ? createUpdate22Adapter({coordinator,workers}) : null;
  db.exec(`CREATE TABLE IF NOT EXISTS lobby_members(session TEXT NOT NULL REFERENCES native_pilot_sessions(id) ON DELETE CASCADE,steam TEXT NOT NULL,role TEXT NOT NULL,PRIMARY KEY(session,steam));
    CREATE TABLE IF NOT EXISTS lobby_invites(token TEXT PRIMARY KEY,session TEXT NOT NULL REFERENCES native_pilot_sessions(id) ON DELETE CASCADE,expires INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS lobby_worker_seen(id TEXT PRIMARY KEY,seen INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS lobby_worker_runtime(id TEXT PRIMARY KEY,assignment TEXT);`);
  const clientHeaders = {authorization:'Bearer '+pilotKey};
  function expire() {
    coordinator.expire();
    db.prepare('DELETE FROM lobby_invites WHERE expires<=?').run(now());
    db.prepare("DELETE FROM native_pilot_sessions WHERE status='Ended' AND expires<?").run(now()-86400000);
  }
  function member(id,steam,owner=false) {
    if (!lobbyId.test(id||'')) fail(400,'Invalid lobby identifier');
    const m=db.prepare('SELECT role FROM lobby_members WHERE session=? AND steam=?').get(id,steam);
    if (!m || (owner && m.role!=='owner')) fail(403,'This Steam profile is not authorized for this lobby');
    return coordinator.describe(id,clientHeaders);
  }
  function health() {
    expire();
    const available=enabled.filter(i=>{const t=db.prepare('SELECT seen FROM lobby_worker_seen WHERE id=?').get(i.id)?.seen;return Number.isSafeInteger(t)&&now()>=t&&now()-t<15000;}).length;
    return {build:profile.build,region:'America',capacity:enabled.length,preparedCapacity:profile.instances.length,availableWorkers:available,maps:[...new Set(enabled.flatMap(i=>i.maps))],modes:[...new Set(enabled.flatMap(i=>i.modes))],workshopMaps:Object.keys(profile.workshopContent||{}),active:db.prepare("SELECT COUNT(*) AS n FROM native_pilot_sessions WHERE status!='Ended'").get().n};
  }
  function request({steamId,method,path,body={}}) {
    if (!steamIdentity.test(steamId||'')) fail(403,'Lobby identity rejected');
    expire();
    const parsed=nativeClientRequest(profile.build,method,path,body,steamId);
    if (parsed.action==='create') {
      if (db.prepare("SELECT 1 FROM lobby_members m JOIN native_pilot_sessions s ON s.id=m.session WHERE m.steam=? AND m.role='owner' AND s.status!='Ended'").get(steamId)) fail(409,'You already have an active lobby for this build');
      const h=health();
      if (!h.availableWorkers) fail(503,'No verified game worker is available for this build');
      if (h.active>=h.capacity) fail(429,'All workers for this build are occupied');
      // Wildcards describe selection syntax, never installed Workshop content.
      // Missing pinned content fails before consuming a worker; no latest-revision fallback.
      if(parsed.draft.map.startsWith('UGC')&&!profile.workshopContent?.[parsed.draft.map])fail(422,'Original Workshop '+parsed.draft.map+' is unavailable for '+profile.build+'. Install and verify its matching Steam revision; no replacement revision was selected.');
      if(profile.allowBroadCapabilities&&!parsed.draft.map.startsWith('UGC')&&!profile.stockMaps?.includes(parsed.draft.map))fail(422,'The selected stock map is not installed in this original build. No substitute map was selected.');
    } else {
      const s=member(parsed.id,steamId,parsed.action==='cancel');
      if(s.status==='Ended'&&parsed.action!=='cancel')fail(410,failures[s.failureCode]||'The lobby has ended. Create a new lobby.');
      if (parsed.action==='join' && s.status!=='Fullfilled') fail(409,'Original game worker is not ready for this lobby');
    }
    const r={path,method,body,headers:clientHeaders,remoteAddress:'127.0.0.1'};
    let answer;
    if(parsed.action==='create')db.exec('BEGIN IMMEDIATE');
    try {
      if (legacy) answer=legacy.client(r);
      else {
        answer=coordinator.route(r);
        if (parsed.action==='join') {
          const worker=workers.find(w=>w.adapter.owns(parsed.id));
          if (!worker) fail(409,'Waiting for the original worker to resume its report');
          answer={result:'Success',connectUrl:worker.adapter.connectUrl(parsed.id)};
        }
      }
      const id=parsed.action==='create'?(legacy?answer.id:answer.session.id):parsed.id;
      if (parsed.action==='create') { db.prepare("INSERT INTO lobby_members VALUES(?,?,'owner')").run(id,steamId);db.exec('COMMIT'); }
      const state=coordinator.describe(id,clientHeaders),fallback=state.requestedRegion!==state.hostingRegion;
      return {native:answer,lobbyId:id,routing:{requestedRegion:state.requestedRegion,hostingRegion:state.hostingRegion,fallback,notice:fallback?'Hosted in '+state.hostingRegion+' instead of '+state.requestedRegion+'; higher latency is possible.':'Hosted in '+state.hostingRegion+'.'},selection:{map:state.draft.map,mode:state.draft.mode,workshopManifestId:profile.workshopContent?.[state.draft.map]?.manifestId||null},selectionVerified:false};
    }catch(e){if(parsed.action==='create')db.exec('ROLLBACK');throw e;}
  }
  function invite({steamId,sessionId}) {
    expire(); const s=member(sessionId,steamId,true);
    if (s.status==='Ended') fail(409,'Lobby has ended');
    if (db.prepare('SELECT COUNT(*) AS n FROM lobby_invites WHERE session=?').get(sessionId).n>=7 || db.prepare('SELECT COUNT(*) AS n FROM lobby_members WHERE session=?').get(sessionId).n>=8) fail(429,'Lobby invitation limit reached');
    const token=randomBytes(32).toString('hex');db.prepare('INSERT INTO lobby_invites VALUES(?,?,?)').run(hash(token),sessionId,now()+600000);
    return {invite:token,expiresInSeconds:600};
  }
  function redeem({steamId,invite}) {
    expire();if(!steamIdentity.test(steamId||'')||!lobbySecret.test(invite||''))fail(400,'Invalid lobby invitation');
    const r=db.prepare('SELECT * FROM lobby_invites WHERE token=? AND expires>?').get(hash(invite),now());
    if(!r)fail(401,'Lobby invitation expired or consumed');
    const s=coordinator.describe(r.session,clientHeaders);
    if(s.status==='Ended')fail(409,'Lobby has ended');
    if(db.prepare('SELECT COUNT(*) AS n FROM lobby_members WHERE session=?').get(r.session).n>=8)fail(429,'Lobby member limit reached');
    db.exec('BEGIN IMMEDIATE');try {
      db.prepare("INSERT OR IGNORE INTO lobby_members VALUES(?,?,'member')").run(r.session,steamId);
      db.prepare('DELETE FROM lobby_invites WHERE token=?').run(hash(invite));db.exec('COMMIT');
    }catch(e){db.exec('ROLLBACK');throw e;}
    return {lobbyId:r.session,build:profile.build};
  }
  function worker(request) {
    let selected;
    const runtime=/^\/_commons\/runtime\/(start|stop|check|fail)$/.exec(request.path);
    if(runtime){
      selected=workers.find(w=>equalLobbySecret(w.key,request.headers.serverkey));
      if(!selected)fail(401,'Worker authorization rejected');
      if(request.method!=='POST')fail(405,'Runtime control requires POST');
      expire();
      let assigned=db.prepare("SELECT id FROM native_pilot_sessions WHERE provider=? AND status!='Ended'").get(selected.id);
      if(runtime[1]==='fail'){
        const code=request.body?.code;
        if(!['worker_crash','content_unavailable'].includes(code))fail(400,'Invalid owned-worker failure');
        if(assigned)db.prepare("UPDATE native_pilot_sessions SET status='Ended',join_key=NULL,failure_code=? WHERE id=?").run(code,assigned.id);
        db.prepare('DELETE FROM lobby_worker_seen WHERE id=?').run(selected.id);
        return {accepted:true};
      }
      if(runtime[1]==='check'){
        const previous=db.prepare('SELECT assignment FROM lobby_worker_runtime WHERE id=?').get(selected.id)?.assignment;
        const ended=previous&&db.prepare('SELECT status FROM native_pilot_sessions WHERE id=?').get(previous)?.status==='Ended';
        // Only an SDK-observed process can remain eligible while its trusted
        // supervisor confirms it is alive. This never grants match readiness.
        const observed=db.prepare('UPDATE lobby_worker_seen SET seen=? WHERE id=?').run(now(),selected.id).changes;
        if(observed&&!previous&&!assigned){
          const reservation=coordinator.route({path:'/sessions/v1/server/dispatch',method:'POST',headers:{'x-commons-provider':selected.id,authorization:'Bearer '+selected.providerToken},body:{},remoteAddress:'127.0.0.1'});
          if(reservation.session)assigned={id:reservation.session.id};
        }
        // Some original builds do not repeat idle dispatch queries. Recycle
        // only this owned idle process once an allocation is waiting for it.
        return {restart:Boolean(ended||(!previous&&assigned))};
      }
      // An owned process stop/start invalidates readiness, not allocation identity.
      if(assigned)db.prepare("UPDATE native_pilot_sessions SET status='Dispatching',progress=0,join_key=NULL,reported=?,startup_started=? WHERE id=?").run(now(),now(),assigned.id);
      db.prepare('DELETE FROM lobby_worker_seen WHERE id=?').run(selected.id);
      db.prepare('INSERT INTO lobby_worker_runtime VALUES(?,?) ON CONFLICT(id) DO UPDATE SET assignment=excluded.assignment').run(selected.id,runtime[1]==='start'?(assigned?.id||null):null);
      return {accepted:true};
    }
    if(legacy) selected=workers.find(w=>equalLobbySecret(w.key,legacyWorkerKey(request.path)));
    else selected=workers.find(w=>equalLobbySecret(w.key,request.headers.serverkey));
    if(!selected)fail(401,'Worker authorization rejected');
    expire();
    // A valid idle query is evidence of worker presence even if no match is queued.
    const idle=legacy?request.method==='GET'&&request.path===`/v1/server/query/America/${selected.port}/${selected.key}`:request.method==='POST'&&request.path==='/sessions/v1/server/dispatch'&&request.body?.port===selected.port&&request.body?.region==='America';
    const previous=db.prepare('SELECT assignment FROM lobby_worker_runtime WHERE id=?').get(selected.id)?.assignment;
    if(idle&&previous&&db.prepare('SELECT status FROM native_pilot_sessions WHERE id=?').get(previous)?.status==='Ended')fail(409,'Expired allocation requires its owned worker process to restart');
    try {
      const answer=legacy?legacy.worker(request):selected.adapter.route(request);
      const assignment=legacy?answer.id:answer.session?.id;
      if(idle&&lobbyId.test(assignment||''))db.prepare('INSERT INTO lobby_worker_runtime VALUES(?,?) ON CONFLICT(id) DO UPDATE SET assignment=excluded.assignment').run(selected.id,assignment);
      db.prepare('INSERT INTO lobby_worker_seen VALUES(?,?) ON CONFLICT(id) DO UPDATE SET seen=excluded.seen').run(selected.id,now());
      return answer;
    } catch(e) {
      if(idle&&e.status===503)db.prepare('INSERT INTO lobby_worker_seen VALUES(?,?) ON CONFLICT(id) DO UPDATE SET seen=excluded.seen').run(selected.id,now());
      throw e;
    }
  }
  return {health,request,invite,redeem,worker,expire};
}
