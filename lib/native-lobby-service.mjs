// Private per-build service. Public authorization terminates at the directory gateway.
import {timingSafeEqual} from 'node:crypto';
import {createNativeSessionPilot} from './native-session-pilot.mjs';
import {createNativeWorkerPilot} from './native-worker-pilot.mjs';
import {createUpdate22Adapter, legacyWorkerKey} from './native-update22-adapter.mjs';
import {nativePoolLimits} from './native-instance-profiles.mjs';
import {publicIPv4} from './discovery.mjs';
import {nativeClientRequest, lobbyId, steamIdentity, lobbySecret, lobbyError as fail} from './native-lobby-protocol.mjs';
const failures={client_content_timeout:'Steam took too long to prepare the map on the host PC. Check its download queue and create a new lobby.',empty_lobby:'The temporary lobby closed because no players remained.',content_unavailable:'The selected map could not be loaded or its Steam content is missing/incompatible or does not match the requested Steam revision. No replacement revision was selected. Try another explicit upload or the matching game build.',worker_crash:'The selected map could not keep its server running: the original game worker crashed. Try another explicit map version or a compatible mode.',startup_failed:'The original server ended startup for this map/mode. Verify Steam content and compatibility with this build.',startup_timeout:'Map or mode startup timed out. Check that the selected content and mode are compatible with this original build.',worker_timeout:'The game worker stopped reporting.',queue_timeout:'No worker collected this request before the deadline.',allocation_expired:'The allocation reached its time limit.',cancelled:'The lobby request was cancelled.'};
export const equalLobbySecret = (a,b) => typeof a==='string' && typeof b==='string' && Buffer.byteLength(a)===Buffer.byteLength(b) && timingSafeEqual(Buffer.from(a),Buffer.from(b));
export function createNativeLobbyService({db, profile, pilotKey, now=Date.now}) {
  if (!lobbySecret.test(pilotKey)) throw Error('Invalid private coordinator key');
  function validatePool(candidate){
    if(!Array.isArray(candidate.instances)||!candidate.instances.length||candidate.instances.length>256||candidate.instances.some(i=>!publicIPv4(i.address)||i.regions.length!==1||i.regions[0]!=='America'||typeof (i.draining??false)!=='boolean'||(!candidate.allowBroadCapabilities&&(i.maps.includes('*')||i.modes.includes('*')))))throw Error('Production requires public IPv4, America capabilities and at most 256 declared workers; broad capabilities need explicit operator opt-in');
    const ids=new Set(),endpoints=new Set(),credentials=[pilotKey];
    for(const i of candidate.instances){
      if(!/^[a-zA-Z0-9_-]{1,64}$/.test(i.id)||ids.has(i.id)||!Number.isInteger(i.port)||i.port<1024||i.port>65135)throw Error('Invalid or duplicate worker');
      ids.add(i.id);
      for(const port of [i.port,i.port+400]){const endpoint=i.address+':'+port;if(endpoints.has(endpoint))throw Error('Overlapping game instance ports');endpoints.add(endpoint);}
      if(!lobbySecret.test(i.providerToken)||!lobbySecret.test(i.workerKey))throw Error('Invalid private worker credentials');
      credentials.push(i.providerToken,i.workerKey);
    }
    if(new Set(credentials).size!==credentials.length)throw Error('Client, provider and worker credentials must be distinct');
    return nativePoolLimits(candidate.pool,candidate.instances.filter(i=>i.enabled===true).length);
  }
  let pool=validatePool(profile);
  let enabled=profile.instances.filter(i=>i.enabled===true);
  const providerProfiles=instances=>instances.map(i=>({...i,token:i.providerToken}));
  const coordinator = createNativeSessionPilot({db, build:profile.build, pilotToken:pilotKey, now, allowUnverifiedNativeTrial:true, startupTimeoutMs:120000, reportTimeoutMs:90000, fallbackRegion:'America',queueLimit:Math.max(1,enabled.length+pool.maxQueued),queueTimeoutMs:pool.queueTimeoutSeconds*1000,providers:providerProfiles(enabled)});
  const makeWorker=i=>({...i,key:i.workerKey,adapter:createNativeWorkerPilot({coordinator,providerId:i.id,providerToken:i.providerToken,workerKey:i.workerKey,address:i.address,port:i.port,regions:i.regions})});
  const workers=enabled.map(makeWorker);
  const legacy = profile.build==='update22' ? createUpdate22Adapter({coordinator,workers}) : null;
  db.exec(`CREATE TABLE IF NOT EXISTS lobby_members(session TEXT NOT NULL REFERENCES native_pilot_sessions(id) ON DELETE CASCADE,steam TEXT NOT NULL,role TEXT NOT NULL,PRIMARY KEY(session,steam));
    CREATE TABLE IF NOT EXISTS lobby_population(session TEXT PRIMARY KEY REFERENCES native_pilot_sessions(id) ON DELETE CASCADE,players INTEGER,ever_joined INTEGER NOT NULL DEFAULT 0,ready_at INTEGER NOT NULL,reported INTEGER,empty_since INTEGER);
    CREATE TABLE IF NOT EXISTS lobby_worker_seen(id TEXT PRIMARY KEY,seen INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS lobby_worker_runtime(id TEXT PRIMARY KEY,assignment TEXT);
    CREATE TABLE IF NOT EXISTS lobby_content(session TEXT PRIMARY KEY REFERENCES native_pilot_sessions(id) ON DELETE CASCADE,manifest TEXT NOT NULL,sha256 TEXT,verified INTEGER NOT NULL DEFAULT 0);
    CREATE TABLE IF NOT EXISTS lobby_steam_ready(worker TEXT PRIMARY KEY,connected INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS lobby_startup(session TEXT PRIMARY KEY REFERENCES native_pilot_sessions(id) ON DELETE CASCADE,stage TEXT NOT NULL,started INTEGER NOT NULL,changed INTEGER NOT NULL,updated INTEGER NOT NULL,heartbeat INTEGER NOT NULL);`);
  db.exec('CREATE TABLE IF NOT EXISTS lobby_staged(session TEXT PRIMARY KEY REFERENCES native_pilot_sessions(id) ON DELETE CASCADE,worker TEXT NOT NULL,sha256 TEXT NOT NULL)');
  const startupStages=new Set(['restarting','checking','downloading','staging','verifying','starting','initializing','steam','dispatching','loading']);
  function observeStartup(id,stage){
    db.prepare(`INSERT INTO lobby_startup VALUES(?,?,?,?,?,?) ON CONFLICT(session) DO UPDATE SET changed=CASE WHEN stage=excluded.stage THEN changed ELSE excluded.changed END,stage=excluded.stage,updated=excluded.updated,heartbeat=excluded.heartbeat`).run(id,stage,now(),now(),now(),now());
  }
  const contentColumns=new Set(db.prepare('PRAGMA table_info(lobby_content)').all().map(v=>v.name));
  for(const [name,type] of [['stage','TEXT'],['downloaded','INTEGER'],['total','INTEGER']])if(!contentColumns.has(name))db.exec('ALTER TABLE lobby_content ADD COLUMN '+name+' '+type);
  const clientHeaders = {authorization:'Bearer '+pilotKey};
  function expire() {
    coordinator.expire();
    db.prepare("UPDATE native_pilot_sessions SET status='Ended',join_key=NULL,failure_code='startup_timeout' WHERE status NOT IN ('Ended','Fullfilled') AND id IN (SELECT session FROM lobby_startup WHERE started<=?)").run(now()-600000);
    // Never infer zero from a missing count. Allow initial connections and brief
    // reconnect/map-travel gaps before releasing a genuinely empty allocation.
    db.prepare("UPDATE native_pilot_sessions SET status='Ended',join_key=NULL,failure_code='empty_lobby' WHERE status='Fullfilled' AND id IN (SELECT session FROM lobby_population WHERE players=0 AND reported>=? AND ((ever_joined=1 AND empty_since<=?) OR (ever_joined=0 AND ready_at<=?)))").run(now()-90000,now()-15000,now()-120000);
    db.prepare("DELETE FROM native_pilot_sessions WHERE status='Ended' AND expires<?").run(now()-86400000);
  }
  function releaseOwnedEmpty(steam,id=null) {
    // A new Start or explicit owner Cancel withdraws that owner's old join.
    // Only trust a fresh worker zero, and never evict another joined member.
    // Unknown/stale counts and occupied matches remain untouched.
    db.prepare("UPDATE native_pilot_sessions SET status='Ended',join_key=NULL,failure_code='empty_lobby' WHERE status='Fullfilled' AND (? IS NULL OR id=?) AND id IN (SELECT p.session FROM lobby_population p JOIN lobby_members m ON m.session=p.session WHERE m.steam=? AND m.role IN ('owner','left') AND p.players=0 AND p.reported BETWEEN ? AND ? AND NOT EXISTS (SELECT 1 FROM lobby_members others WHERE others.session=p.session AND others.steam!=? AND others.role!='left'))").run(id,id,steam,now()-30000,now(),steam);
  }
  function leave(id,steam,state) {
    const current=db.prepare('SELECT role FROM lobby_members WHERE session=? AND steam=?').get(id,steam);
    if(current?.role==='left')return; // Repeated native leave/cancel is harmless.
    if(!current||(state.status!=='Fullfilled'&&current.role!=='owner'))fail(403,'Only the lobby owner can cancel a waiting allocation');
    if(state.status==='Fullfilled'){
      db.exec('BEGIN IMMEDIATE');try{
        db.prepare("UPDATE lobby_members SET role='left' WHERE session=? AND steam=?").run(id,steam);
        if(current.role==='owner'){
          const next=db.prepare("SELECT steam FROM lobby_members WHERE session=? AND role='member' ORDER BY rowid LIMIT 1").get(id);
          if(next)db.prepare("UPDATE lobby_members SET role='owner' WHERE session=? AND steam=?").run(id,next.steam);
        }
        if(current.role==='owner')releaseOwnedEmpty(steam,id);
        db.exec('COMMIT');
      }catch(e){db.exec('ROLLBACK');throw e;}
    }
  }
  function health() {
    expire();
    const available=enabled.filter(i=>{if(i.draining)return false;const t=db.prepare('SELECT seen FROM lobby_worker_seen WHERE id=?').get(i.id)?.seen;return Number.isSafeInteger(t)&&now()>=t&&now()-t<15000;}).length;
    return {build:profile.build,region:'America',capacity:enabled.length,preparedCapacity:profile.instances.length,acceptingCapacity:enabled.filter(i=>!i.draining).length,drainingWorkers:enabled.filter(i=>i.draining).length,maxQueued:pool.maxQueued,queueTimeoutSeconds:pool.queueTimeoutSeconds,queued:db.prepare("SELECT COUNT(*) AS n FROM native_pilot_sessions WHERE provider IS NULL AND status!='Ended'").get().n,availableWorkers:available,maps:[...new Set(enabled.flatMap(i=>i.maps))],modes:[...new Set(enabled.flatMap(i=>i.modes))],stockMaps:profile.stockMaps||[],workshopMaps:[...new Set([...Object.keys(profile.workshopContent||{}),...Object.keys(profile.workshopRevisions||{})])],onDemandWorkshop:profile.onDemandWorkshop===true,active:db.prepare("SELECT COUNT(*) AS n FROM native_pilot_sessions WHERE status!='Ended'").get().n};
  }
  function request({steamId,method,path,body={},workshopManifestId,clientContentReady}) {
    if (!steamIdentity.test(steamId||'')) fail(403,'Lobby identity rejected');
    expire();
    const parsed=nativeClientRequest(profile.build,method,path,body,steamId);
    if(clientContentReady!==undefined&&typeof clientContentReady!=='boolean')fail(400,'Invalid client map readiness');
    if(clientContentReady!==undefined&&!['create','status'].includes(parsed.action))fail(400,'Client map readiness is only valid while preparing a lobby');
    let manifest;
    if(workshopManifestId!==undefined&&(!/^[1-9][0-9]{0,19}$/.test(workshopManifestId)||typeof workshopManifestId!=='string'||BigInt(workshopManifestId)>18446744073709551615n||parsed.action!=='create'||!parsed.draft.map.startsWith('UGC')))fail(400,'Invalid exact Workshop revision');
    if (parsed.action==='create') {
      manifest=workshopManifestId||profile.workshopRevisions?.[parsed.draft.map]||profile.workshopContent?.[parsed.draft.map]?.manifestId;
      if(workshopManifestId&&!profile.onDemandWorkshop&&profile.workshopContent?.[parsed.draft.map]?.manifestId!==workshopManifestId)fail(422,'That exact Steam revision is not installed for this build');
      // Wildcards describe selection syntax, never installed Workshop content.
      // Missing pinned content fails before consuming a worker; no latest-revision fallback.
      if(parsed.draft.map.startsWith('UGC')&&!(profile.onDemandWorkshop&&manifest)&&!profile.workshopContent?.[parsed.draft.map])fail(422,'Original Workshop '+parsed.draft.map+' is unavailable for '+profile.build+'. Choose its exact Steam revision in an updated launcher; no replacement revision was selected. Install and verify its matching Steam revision if automatic fetching is disabled.');
      if(profile.allowBroadCapabilities&&!parsed.draft.map.startsWith('UGC')&&!profile.stockMaps?.includes(parsed.draft.map))fail(422,'The game sent map '+parsed.draft.map+', which is not installed as a stock map and has no Workshop item ID. Select the Workshop item in-game; no substitute map was selected.');
      releaseOwnedEmpty(steamId);
      const h=health();
      if (!h.availableWorkers) fail(503,'No verified game worker is available for this build');
      // One waiting/startup request per account and one waiting place per
      // physical worker. A real, cancellable allocation survives worker recycle
      // instead of turning transient cleanup into a five-minute local error.
      if(h.active>=h.capacity&&db.prepare("SELECT 1 FROM native_pilot_sessions s JOIN lobby_members m ON m.session=s.id WHERE m.steam=? AND m.role='owner' AND s.status NOT IN ('Ended','Fullfilled')").get(steamId))fail(429,'Your previous lobby is still preparing. Cancel it before starting another.');
      if (h.active>=h.capacity+pool.maxQueued) fail(429,'All game servers and waiting places are occupied. Try again shortly.');
    } else {
      const s=coordinator.describe(parsed.id,clientHeaders);
      if(parsed.action==='cancel')leave(parsed.id,steamId,s);
      if(s.status==='Ended'&&parsed.action!=='cancel')fail(410,failures[s.failureCode]||'The lobby has ended. Create a new lobby.');
      if(parsed.action==='status'&&clientContentReady===true&&db.prepare("SELECT 1 FROM lobby_members WHERE session=? AND steam=? AND role='owner'").get(parsed.id,steamId))db.prepare("UPDATE native_pilot_sessions SET client_pending_until=NULL,created=? WHERE id=? AND client_pending_until IS NOT NULL AND provider IS NULL").run(now(),parsed.id);
      if(parsed.action==='join'&&db.prepare('SELECT 1 FROM lobby_content WHERE session=? AND verified=0').get(parsed.id))fail(409,'The selected Steam map is still preparing');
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
      if (parsed.action==='create') { db.prepare("INSERT INTO lobby_members VALUES(?,?,'owner')").run(id,steamId);if(profile.onDemandWorkshop&&parsed.draft.map.startsWith('UGC'))db.prepare('INSERT INTO lobby_content(session,manifest) VALUES(?,?)').run(id,manifest);if(clientContentReady===false){if(!parsed.draft.map.startsWith('UGC'))fail(400,'Client preparation requires a Workshop map');db.prepare('UPDATE native_pilot_sessions SET client_pending_until=? WHERE id=?').run(now()+15*60*1000,id);}db.exec('COMMIT'); }
      if(parsed.action==='join'){
        const role=db.prepare("SELECT 1 FROM lobby_members WHERE session=? AND role='owner'").get(id)?'member':'owner';
        db.prepare("INSERT INTO lobby_members VALUES(?,?,?) ON CONFLICT(session,steam) DO UPDATE SET role=CASE WHEN lobby_members.role='owner' THEN 'owner' ELSE excluded.role END").run(id,steamId,role);
      }
      const state=coordinator.describe(id,clientHeaders),fallback=state.requestedRegion!==state.hostingRegion;
      const content=db.prepare('SELECT * FROM lobby_content WHERE session=?').get(id);
      if(content&&!content.verified&&state.status==='Fullfilled'&&parsed.action==='status'){
        if(legacy)answer={status:'FULFILLING'};else answer={result:'Success',session:{id,status:'InProgress',progress:.9}};
      }
      const contentState=content?.verified?'ready':db.prepare('SELECT 1 FROM lobby_worker_runtime WHERE assignment=?').get(id)?'loading':content?.stage||'queued';
      const preparation=content?{state:contentState,message:contentState==='ready'?'Selected Steam map loaded and verified.':contentState==='loading'?'Loading and verifying the selected map.':'Preparing the selected Steam map on the community server.',...(['downloading','staging'].includes(contentState)&&Number.isSafeInteger(content.downloaded)&&Number.isSafeInteger(content.total)&&content.total>0&&content.downloaded>=0&&content.downloaded<=content.total?{downloaded:content.downloaded,total:content.total}:{})}:null;
      const startup=db.prepare('SELECT * FROM lobby_startup WHERE session=?').get(id);
      const stage=state.status==='Fullfilled'&&(!content||content.verified)?'ready':startup?.stage||(state.status==='Pending'?'waiting':content?'checking':'starting');
      const seconds=time=>Math.max(0,Math.min(86400,Math.floor((now()-time)/1000)));
      const serverPreparation={stage,...(stage==='waiting'?{elapsedSeconds:seconds(db.prepare('SELECT created FROM native_pilot_sessions WHERE id=?').get(id).created)}:{}),...(startup?{elapsedSeconds:seconds(startup.started),stageSeconds:seconds(startup.changed),updateAgeSeconds:seconds(startup.updated),heartbeatAgeSeconds:seconds(startup.heartbeat)}:{})};
      return {serverPreparation,...(preparation?{contentPreparation:preparation}:{}),native:answer,lobbyId:id,routing:{requestedRegion:state.requestedRegion,hostingRegion:state.hostingRegion,fallback,notice:fallback?'Hosted in '+state.hostingRegion+' instead of '+state.requestedRegion+'; higher latency is possible.':'Hosted in '+state.hostingRegion+'.'},selection:{map:state.draft.map,mode:state.draft.mode,workshopManifestId:content?.manifest||profile.workshopContent?.[state.draft.map]?.manifestId||null},selectionVerified:false};
    }catch(e){if(parsed.action==='create')db.exec('ROLLBACK');throw e;}
  }
  const steamWaiters=new Set();
  async function waitSteam(request,id){
    if(steamWaiters.has(id))fail(503,'No queued session');
    steamWaiters.add(id);
    try{
      for(let n=0;n<200;n++){
        await new Promise(r=>setTimeout(r,50));
        if(db.prepare('SELECT connected FROM lobby_steam_ready WHERE worker=?').get(id)?.connected===1)return worker(request);
      }
      fail(503,'No queued session');
    }finally{steamWaiters.delete(id);}
  }
  function worker(request) {
    let selected;
    const runtime=/^\/_commons\/runtime\/(start|stop|check|fail|content-ready|content-staged|content-progress|startup-progress|steam-ready)$/.exec(request.path);
    if(runtime){
      selected=workers.find(w=>equalLobbySecret(w.key,request.headers.serverkey));
      if(!selected)fail(401,'Worker authorization rejected');
      if(request.method!=='POST')fail(405,'Runtime control requires POST');
      expire();
      let assigned=db.prepare("SELECT id FROM native_pilot_sessions WHERE provider=? AND status!='Ended'").get(selected.id);
      if(runtime[1]==='content-staged'){
        const b=request.body,previous=db.prepare('SELECT assignment FROM lobby_worker_runtime WHERE id=?').get(selected.id)?.assignment;
        if(!profile.onDemandWorkshop||!assigned||b?.id!==assigned.id||!lobbySecret.test(b.sha256||'')||coordinator.describe(assigned.id,clientHeaders).draft.map!==b.map||db.prepare('SELECT manifest FROM lobby_content WHERE session=?').get(assigned.id)?.manifest!==b.manifestId)fail(409,'Staged content does not match owned allocation');
        if((previous&&previous!==assigned.id)||db.prepare('SELECT connected FROM lobby_steam_ready WHERE worker=?').get(selected.id)?.connected!==1)fail(409,'Original worker is not idle and Steam-connected');
        if(previous===assigned.id&&!db.prepare('SELECT 1 FROM lobby_staged WHERE session=? AND worker=? AND sha256=?').get(assigned.id,selected.id,b.sha256))fail(409,'Worker already owns an active match');
        db.prepare('INSERT INTO lobby_staged VALUES(?,?,?) ON CONFLICT(session) DO NOTHING').run(assigned.id,selected.id,b.sha256);
        db.prepare('INSERT INTO lobby_worker_runtime VALUES(?,?) ON CONFLICT(id) DO UPDATE SET assignment=excluded.assignment').run(selected.id,assigned.id);
        observeStartup(assigned.id,'dispatching');return {accepted:true};
      }
      if(runtime[1]==='startup-progress'){
        const b=request.body;
        if(!assigned||b?.id!==assigned.id)fail(409,'Progress does not match owned allocation');
        if(!startupStages.has(b.stage))fail(400,'Invalid server preparation stage');
        observeStartup(assigned.id,b.stage);return {accepted:true};
      }
      if(runtime[1]==='content-progress'){
        const b=request.body;
        if(!assigned||b?.id!==assigned.id||db.prepare('SELECT manifest FROM lobby_content WHERE session=?').get(assigned.id)?.manifest!==b.manifestId||coordinator.describe(assigned.id,clientHeaders).draft.map!==b.map)fail(409,'Progress does not match owned allocation');
        const unknown=b.stage==='downloading'&&b.downloaded===null&&b.total===null;
        if(!['downloading','staging','verifying'].includes(b.stage)||(!unknown&&(!Number.isSafeInteger(b.downloaded)||!Number.isSafeInteger(b.total)||b.total<=0||b.total>1073741824||b.downloaded<0||b.downloaded>b.total)))fail(400,'Invalid content byte progress');
        db.prepare('UPDATE lobby_content SET stage=?,downloaded=?,total=? WHERE session=? AND verified=0').run(b.stage,b.downloaded,b.total,assigned.id);
        observeStartup(assigned.id,b.stage);return {accepted:true};
      }
      if(runtime[1]==='steam-ready'){
        if(typeof request.body?.connected!=='boolean')fail(400,'Invalid native Steam observation');
        db.prepare('INSERT INTO lobby_steam_ready VALUES(?,?) ON CONFLICT(worker) DO UPDATE SET connected=excluded.connected').run(selected.id,request.body.connected?1:0);return {accepted:true};
      }
      if(runtime[1]==='content-ready'){
        const b=request.body;
        if(!assigned||b?.id!==assigned.id||!lobbySecret.test(b.sha256||'')||db.prepare('SELECT manifest FROM lobby_content WHERE session=?').get(assigned.id)?.manifest!==b.manifestId)fail(409,'Content proof does not match owned allocation');
        const staged=db.prepare('SELECT sha256 FROM lobby_staged WHERE session=?').get(assigned.id);
        if(staged&&staged.sha256!==b.sha256)fail(409,'Mounted content differs from the staged revision');
        db.prepare('UPDATE lobby_content SET verified=1,sha256=? WHERE session=?').run(b.sha256,assigned.id);return {accepted:true};
      }
      if(runtime[1]==='fail'){
        const code=request.body?.code;
        if(request.body?.id!==undefined&&request.body.id!==assigned?.id)return {accepted:false};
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
        const content=assigned&&db.prepare('SELECT manifest FROM lobby_content WHERE session=?').get(assigned.id);
        const selection=content?{id:assigned.id,map:coordinator.describe(assigned.id,clientHeaders).draft.map,manifestId:content.manifest}:null;
        if(assigned)db.prepare('UPDATE lobby_startup SET heartbeat=? WHERE session=?').run(now(),assigned.id);
        const allocation=assigned?{id:assigned.id,map:coordinator.describe(assigned.id,clientHeaders).draft.map}:null;
        const warm=request.body?.warmPreparation===true&&profile.onDemandWorkshop&&!previous&&selection&&db.prepare('SELECT connected FROM lobby_steam_ready WHERE worker=?').get(selected.id)?.connected===1;
        const waitStock=request.body?.warmPreparation===true&&!previous&&assigned&&!content&&db.prepare('SELECT connected FROM lobby_steam_ready WHERE worker=?').get(selected.id)?.connected===1&&db.prepare('SELECT startup_started FROM native_pilot_sessions WHERE id=?').get(assigned.id)?.startup_started>now()-10000;
        return {restart:Boolean(ended||(!previous&&assigned&&!warm&&!waitStock)),selection,allocation,...(warm?{prepareInPlace:selection}:{})};
      }
      db.prepare('DELETE FROM lobby_steam_ready WHERE worker=?').run(selected.id);
      db.prepare('DELETE FROM lobby_staged WHERE worker=?').run(selected.id);
      if(assigned){db.prepare('DELETE FROM lobby_population WHERE session=?').run(assigned.id);db.prepare('UPDATE lobby_content SET verified=0 WHERE session=?').run(assigned.id);}
      // An owned process stop/start invalidates readiness, not allocation identity.
      if(assigned)db.prepare("UPDATE native_pilot_sessions SET status='Dispatching',progress=0,join_key=NULL,reported=?,startup_started=? WHERE id=?").run(now(),now(),assigned.id);
      if(assigned&&runtime[1]==='start')observeStartup(assigned.id,'starting');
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
      if(idle&&profile.onDemandWorkshop){
        // Reserve privately, but do not let an idle SDK race its supervisor's
        // exact-revision preparation. start is sent only after preparation.
        const reserved=coordinator.route({path:'/sessions/v1/server/dispatch',method:'POST',headers:{'x-commons-provider':selected.id,authorization:'Bearer '+selected.providerToken},body:{},remoteAddress:'127.0.0.1'}).session;
        if(reserved&&db.prepare('SELECT 1 FROM lobby_content WHERE session=?').get(reserved.id)){
          if(previous!==reserved.id)fail(503,'No queued session');
          // U22's DownloadItem can fail before the real anonymous Steam
          // connection callback. Hold this private SDK request, not the public
          // API, until the supervisor observes that callback.
          if(profile.build==='update22'&&db.prepare('SELECT connected FROM lobby_steam_ready WHERE worker=?').get(selected.id)?.connected!==1)return waitSteam(request,selected.id);
        }
      }
      const answer=legacy?legacy.worker(request):selected.adapter.route(request);
      const pieces=legacy?request.path.split('/').filter(Boolean):[];
      const reportId=legacy?pieces[3]:request.body?.id;
      const ready=legacy?pieces[2]==='ready':request.body?.status==='Fullfilled';
      if(lobbyId.test(reportId||'') && (legacy?['ready','report'].includes(pieces[2]):request.path==='/sessions/v1/server/report')){
        if(ready)db.prepare('INSERT OR IGNORE INTO lobby_population(session,ready_at) VALUES(?,?)').run(reportId,now());
        const count=legacy?(pieces[2]==='report'&&pieces.length===10?Number(pieces[9]):undefined):request.body?.playerCount;
        if(Number.isInteger(count)&&count>=0&&count<=128){
          db.prepare('INSERT OR IGNORE INTO lobby_population(session,ready_at) VALUES(?,?)').run(reportId,now());
          db.prepare('UPDATE lobby_population SET players=?,ever_joined=CASE WHEN ?>0 THEN 1 ELSE ever_joined END,reported=?,empty_since=CASE WHEN ?>0 THEN NULL ELSE COALESCE(empty_since,?) END WHERE session=?').run(count,count,now(),count,now(),reportId);
          if(count>0)db.prepare("UPDATE native_pilot_sessions SET expires=MAX(expires,?) WHERE id=? AND status='Fullfilled'").run(now()+7200000,reportId);
        }
      }
      const assignment=legacy?answer.id:answer.session?.id;
      if(idle&&lobbyId.test(assignment||''))db.prepare('INSERT INTO lobby_worker_runtime VALUES(?,?) ON CONFLICT(id) DO UPDATE SET assignment=excluded.assignment').run(selected.id,assignment);
      db.prepare('INSERT INTO lobby_worker_seen VALUES(?,?) ON CONFLICT(id) DO UPDATE SET seen=excluded.seen').run(selected.id,now());
      return answer;
    } catch(e) {
      if(idle&&e.status===503)db.prepare('INSERT INTO lobby_worker_seen VALUES(?,?) ON CONFLICT(id) DO UPDATE SET seen=excluded.seen').run(selected.id,now());
      throw e;
    }
  }
  function reconfigure(next){
    const limits=validatePool(next);
    // Live reload is deliberately limited to the worker pool. Database, game
    // build, content policy and gateway identity cannot change underneath players.
    const rest=p=>JSON.stringify(Object.fromEntries(Object.entries(p).filter(([k])=>!['instances','pool'].includes(k)).sort(([a],[b])=>a.localeCompare(b))));
    if(rest(profile)!==rest(next))throw Error('Only worker instances and pool limits can be reloaded live');
    const nextEnabled=next.instances.filter(i=>i.enabled===true);
    const identity=i=>JSON.stringify([i.id,i.build,i.address,i.port,i.workerKey,i.providerToken,i.maps,i.modes,i.regions]);
    for(const old of workers){
      const active=db.prepare("SELECT 1 FROM native_pilot_sessions WHERE provider=? AND status!='Ended'").get(old.id);
      const replacement=nextEnabled.find(i=>i.id===old.id);
      if(active&&(!replacement||identity(old)!==identity(replacement)))throw Error('Drain active workers before removing or changing their identity');
    }
    const nextWorkers=nextEnabled.map(i=>{
      const old=workers.find(w=>w.id===i.id&&identity(w)===identity(i));
      return old?{...old,...i}:makeWorker(i);
    });
    coordinator.configureProviders(providerProfiles(nextEnabled),{queueLimit:Math.max(1,nextEnabled.length+limits.maxQueued),queueTimeoutMs:limits.queueTimeoutSeconds*1000});
    for(const old of workers)if(!nextWorkers.some(w=>w.adapter===old.adapter)){
      db.prepare('DELETE FROM lobby_worker_seen WHERE id=?').run(old.id);
      db.prepare('DELETE FROM lobby_worker_runtime WHERE id=?').run(old.id);
      db.prepare('DELETE FROM lobby_steam_ready WHERE worker=?').run(old.id);
    }
    workers.splice(0,workers.length,...nextWorkers);enabled=nextEnabled;pool=limits;profile=next;
    return health();
  }
  return {health,request,worker,expire,reconfigure};
}
