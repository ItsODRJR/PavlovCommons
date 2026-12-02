// Experimental coordinator. Loopback pilot only; this is not a public Steam identity service.
import {nativeModePattern,acceptsNativeCapability,nativeRegion} from './native-instance-profiles.mjs';
import {createHash, randomBytes, randomUUID, timingSafeEqual} from 'node:crypto';

const hash=value=>createHash('sha256').update(value).digest('hex');
const tokenPattern=/^[a-f0-9]{64}$/;
const reject=(status,message)=>{throw Object.assign(Error(message),{status});};
const equal=(a,b)=>typeof a==='string'&&typeof b==='string'&&Buffer.byteLength(a)===Buffer.byteLength(b)&&timingSafeEqual(Buffer.from(a),Buffer.from(b));
const states=new Set(['Dispatching','InProgress','Fullfilled','Ended']);

export function nativeDraft(body) {
  if(!body||typeof body!=='object'||Array.isArray(body))reject(400,'Invalid session request');
  if(Object.keys(body).some(k=>!['map','mode','region','settings'].includes(k)))reject(400,'Unverified session field');
  const requestedMap=typeof body.map==='string'?body.map:'';
  const map=/^UGC[0-9]{1,20}$/i.test(requestedMap)?'UGC'+requestedMap.slice(3):requestedMap.toLowerCase();
  if(!/^(?:[a-z][a-z0-9_]{0,63}|UGC[0-9]{1,20})$/i.test(map)||typeof body.mode!=='string'||!nativeModePattern.test(body.mode))reject(400,'Unsupported map or mode');
  if(map.startsWith('UGC')&&(!/^UGC[1-9][0-9]{0,19}$/.test(map)||BigInt(map.slice(3))>18446744073709551615n))reject(400,'Invalid original Workshop ID');
  const region=nativeRegion(body.region);if(!region)reject(400,'Invalid region preference');
  const s=body.settings;
  if(!s||typeof s!=='object'||Array.isArray(s)||Object.keys(s).some(k=>!['bCompetitive','bHardcore','matchLength','matchType','team0','team1','weaponFilter'].includes(k)))reject(400,'Unverified match settings');
  if(typeof s.bCompetitive!=='boolean'||typeof s.bHardcore!=='boolean'||!Number.isInteger(s.matchLength)||s.matchLength<0||s.matchLength>7200)reject(400,'Invalid match settings');
  if(![s.matchType,s.weaponFilter].every(v=>typeof v==='string'&&/^[a-zA-Z0-9_]{1,40}$/.test(v)))reject(400,'Invalid match options');
  // Names measured in both original binaries' reflected enums. Never allow
  // the engine's JSON converter to fail and quietly retain default settings.
  if(!['Normal','NormalWithBots','Coop'].includes(s.matchType)||!['None','HandGunsOnly','RiflesOnly','GrenadesOnly','KnivesOnly'].includes(s.weaponFilter))reject(400,'Unsupported original match type or weapon filter');
  // Only empty team arrays have been measured. Do not guess player identity encodings.
  if(![s.team0,s.team1].every(v=>Array.isArray(v)&&v.length===0))reject(409,'Native team identity format needs verification');
  return {map,mode:body.mode,region,settings:structuredClone(s)};
}

export function createNativeSessionPilot({db,pilotToken,providers=[],now=Date.now,wireVerified=false,allowUnverifiedNativeTrial=false,build='update28',startupTimeoutMs=30000,reportTimeoutMs=30000,fallbackRegion=null,queueLimit=null,queueTimeoutMs=90000}) {
  if(!Number.isInteger(startupTimeoutMs)||startupTimeoutMs<30000||startupTimeoutMs>120000)throw Error('Invalid native startup timeout');
  if(!Number.isInteger(reportTimeoutMs)||reportTimeoutMs<30000||reportTimeoutMs>90000)throw Error('Invalid native report timeout');
  if(!['update22','update28'].includes(build))throw Error('Unsupported native game build');
  if(!tokenPattern.test(pilotToken||''))throw Error('Private pilot token required');
  if(!Number.isInteger(queueTimeoutMs)||queueTimeoutMs<30000||queueTimeoutMs>900000)throw Error('Invalid queue timeout');
  let waitingTimeout=queueTimeoutMs,limit=queueLimit??Math.max(4,Math.min(64,providers.length*2));
  const configured=new Map();
  function providerMap(providers){
  const result=new Map();
  for(const p of providers) {
    if(p.build&&p.build!==build)throw Error('Provider game build does not match coordinator');
    if(!/^[a-zA-Z0-9_-]{1,64}$/.test(p.id)||!tokenPattern.test(p.token||'')||!Array.isArray(p.maps)||!Array.isArray(p.modes)||!Array.isArray(p.regions))throw Error('Invalid pilot provider');
    if(result.has(p.id)||typeof (p.draining??false)!=='boolean')throw Error('Invalid or duplicate provider');
    result.set(p.id,{...p,token:hash(p.token)});
  }
  return result;
  }
  for(const [id,p] of providerMap(providers))configured.set(id,p);
  if(!Number.isInteger(limit)||limit<1||limit>1280)throw Error('Invalid native queue limit');
  db.exec(`CREATE TABLE IF NOT EXISTS native_pilot_sessions(
    id TEXT PRIMARY KEY,draft TEXT NOT NULL,created INTEGER NOT NULL,expires INTEGER NOT NULL,
    status TEXT NOT NULL,progress REAL NOT NULL,provider TEXT,reported INTEGER,dispatch_key TEXT NOT NULL,join_key TEXT,source TEXT);
    CREATE UNIQUE INDEX IF NOT EXISTS native_pilot_provider_active ON native_pilot_sessions(provider) WHERE status!='Ended';`);
  db.exec('CREATE TABLE IF NOT EXISTS native_pilot_metadata(key TEXT PRIMARY KEY,value TEXT NOT NULL)');
  const columns=new Set(db.prepare('PRAGMA table_info(native_pilot_sessions)').all().map(x=>x.name));
  for(const column of ['requested_region','failure_code','startup_started'])if(!columns.has(column))db.exec('ALTER TABLE native_pilot_sessions ADD COLUMN '+column+(column==='startup_started'?' INTEGER':' TEXT'));
  if(!columns.has('client_pending_until'))db.exec('ALTER TABLE native_pilot_sessions ADD COLUMN client_pending_until INTEGER');
  let storedBuild=db.prepare("SELECT value FROM native_pilot_metadata WHERE key='build'").get()?.value;
  if(!storedBuild){storedBuild=db.prepare('SELECT COUNT(*) AS n FROM native_pilot_sessions').get().n?'update28':build;db.prepare("INSERT INTO native_pilot_metadata VALUES('build',?)").run(storedBuild);}
  if(storedBuild!==build)throw Error('Session database belongs to another game build');
  function expire() {
    const time=now();
    db.prepare(`UPDATE native_pilot_sessions SET failure_code=CASE WHEN expires<=? THEN 'allocation_expired' WHEN client_pending_until IS NOT NULL THEN 'client_content_timeout' WHEN provider IS NULL THEN 'queue_timeout' WHEN status='Fullfilled' THEN 'worker_timeout' ELSE 'startup_timeout' END,status='Ended',join_key=NULL
      WHERE status!='Ended' AND (expires<=? OR client_pending_until<=? OR (client_pending_until IS NULL AND ((provider IS NULL AND created<=?) OR (provider IS NOT NULL AND status='Fullfilled' AND reported<=?) OR (provider IS NOT NULL AND status!='Fullfilled' AND COALESCE(startup_started,created)<=?))))`)
      .run(time,time,time,time-waitingTimeout,time-reportTimeoutMs,time-startupTimeoutMs);
  }
  function get(id) {
    if(typeof id!=='string'||!/^[a-f0-9-]{36}$/.test(id))reject(400,'Invalid session identifier');
    expire();const row=db.prepare('SELECT * FROM native_pilot_sessions WHERE id=?').get(id);
    if(!row)reject(404,'Session unavailable');return row;
  }
  function publicState(row) {
    return {result:'Success',session:{id:row.id,status:row.status,progress:row.progress,...(row.status==='Fullfilled'?{key:row.join_key}:{})}};
  }
  function client(headers) {
    if(!equal(headers.authorization,'Bearer '+pilotToken))reject(401,'Pilot authorization rejected');
  }
  function provider(headers) {
    const p=configured.get(headers['x-commons-provider']);
    const token=headers.authorization?.replace(/^Bearer /,'');
    if(!p||!tokenPattern.test(token||'')||!equal(p.token,hash(token)))reject(401,'Provider authorization rejected');return p;
  }
  function route({path,method,body={},headers={},remoteAddress}) {
    if(!['127.0.0.1','::1','::ffff:127.0.0.1'].includes(remoteAddress))reject(403,'Native session pilot is loopback only');
    if(method!=='POST')reject(405,'Native pilot requires POST');
    if(!body||typeof body!=='object'||Array.isArray(body))reject(400,'JSON object required');
    expire();
    if(path==='/sessions/v1/server/dispatch') {
      const p=provider(headers);
      // Reconnect to the same assignment after a provider/coordinator restart.
      let row=db.prepare("SELECT * FROM native_pilot_sessions WHERE provider=? AND status!='Ended'").get(p.id);
      if(!row) {
        if(p.draining)return {result:'NoSession',session:null};
        const waiting=db.prepare("SELECT * FROM native_pilot_sessions WHERE status='Pending' AND provider IS NULL AND client_pending_until IS NULL ORDER BY created,rowid").all();
        row=waiting.find(r=>{const d=JSON.parse(r.draft);return acceptsNativeCapability(p.maps,d.map)&&acceptsNativeCapability(p.modes,d.mode)&&p.regions.includes(d.region);});
        if(!row)return {result:'NoSession',session:null};
        db.prepare("UPDATE native_pilot_sessions SET provider=?,status='Dispatching',reported=?,startup_started=? WHERE id=? AND provider IS NULL").run(p.id,now(),now(),row.id);
        row=get(row.id);
      }
      db.prepare('UPDATE native_pilot_sessions SET reported=? WHERE id=?').run(now(),row.id);
      return {result:'Success',session:{id:row.id,key:row.dispatch_key,...JSON.parse(row.draft)}};
    }
    if(path==='/sessions/v1/server/report') {
      const p=provider(headers),row=get(body.id);
      if(row.provider!==p.id)reject(403,'Session belongs to another provider');
      if(row.status==='Ended')reject(409,'Session ended');
      if(!states.has(body.status)||typeof body.progress!=='number'||!Number.isFinite(body.progress)||body.progress<0||body.progress>1)reject(400,'Invalid session observation');
      if(!equal(body.dispatchKey,row.dispatch_key))reject(401,'Assignment credential rejected');
      const trial=allowUnverifiedNativeTrial&&body.source==='original-native-worker';
      if(body.status==='Fullfilled'&&(!(wireVerified||trial)||typeof body.joinKey!=='string'||body.joinKey.length<1||body.joinKey.length>4096))reject(409,'Native join-key and server handshake remain unverified');
      if(row.status==='Fullfilled'&&!['Fullfilled','Ended'].includes(body.status))reject(409,'Ready session cannot return to startup');
      db.prepare('UPDATE native_pilot_sessions SET status=?,progress=?,reported=?,join_key=?,source=?,failure_code=? WHERE id=?').run(body.status,body.progress,now(),body.status==='Fullfilled'?body.joinKey:null,body.source==='simulator'?'simulator':'provider-observation',body.status==='Ended'&&row.status!=='Fullfilled'?'startup_failed':row.failure_code,row.id);
      // Never return private assignment credentials in the client/status response.
      return {result:'Success'};
    }
    client(headers);
    if(path==='/sessions/v1/create') {
      const draft=nativeDraft(body);
      const requestedRegion=draft.region;
      const capable=[...configured.values()].filter(p=>!p.draining&&acceptsNativeCapability(p.maps,draft.map)&&acceptsNativeCapability(p.modes,draft.mode));
      if(!capable.some(p=>p.regions.includes(draft.region))&&fallbackRegion&&capable.some(p=>p.regions.includes(fallbackRegion)))draft.region=fallbackRegion;
      if(!capable.some(p=>p.regions.includes(draft.region)))reject(409,'No pilot worker supports this map, mode and hosting region');
      if(db.prepare("SELECT COUNT(*) AS n FROM native_pilot_sessions WHERE status!='Ended'").get().n>=limit)reject(429,'Native pilot queue is full');
      const id=randomUUID();db.prepare('INSERT INTO native_pilot_sessions(id,draft,created,expires,status,progress,provider,reported,dispatch_key,join_key,source,requested_region) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)').run(id,JSON.stringify(draft),now(),now()+2*60*60*1000,'Pending',0,null,null,randomBytes(32).toString('hex'),null,null,requestedRegion);
      return publicState(get(id));
    }
    if(!['/sessions/v1/status','/sessions/v1/join','/sessions/v1/cancel'].includes(path))reject(404,'Unknown native session route');
    const row=get(body.id);
    if(path==='/sessions/v1/cancel') {
      // Cancelling a waiting request may not terminate an established match when a lobby leader leaves.
      if(row.status!=='Fullfilled')db.prepare("UPDATE native_pilot_sessions SET status='Ended',join_key=NULL,failure_code='cancelled' WHERE id=?").run(row.id);
      return publicState(get(row.id));
    }
    return publicState(row);
  }
  function configureProviders(providers,{queueLimit:nextLimit=limit,queueTimeoutMs:nextTimeout=waitingTimeout}={}) {
    const next=providerMap(providers);
    if(!Number.isInteger(nextLimit)||nextLimit<1||nextLimit>1280||!Number.isInteger(nextTimeout)||nextTimeout<30000||nextTimeout>900000)throw Error('Invalid native queue limits');
    for(const row of db.prepare("SELECT DISTINCT provider FROM native_pilot_sessions WHERE provider IS NOT NULL AND status!='Ended'").all()){
      const old=configured.get(row.provider),replacement=next.get(row.provider);
      const definition=p=>p&&JSON.stringify([p.id,p.token,p.maps,p.modes,p.regions,p.address,p.port,p.build]);
      if(!replacement||definition(old)!==definition(replacement))throw Error('Drain active workers before removing or changing their identity');
    }
    configured.clear();for(const [id,p] of next)configured.set(id,p);
    limit=nextLimit;waitingTimeout=nextTimeout;
  }
  return {route,expire,configureProviders,
    assigned(headers){const p=provider(headers);const row=db.prepare("SELECT * FROM native_pilot_sessions WHERE provider=? AND status!='Ended'").get(p.id);return row?{id:row.id,key:row.dispatch_key,state:row.status,progress:row.progress,...JSON.parse(row.draft)}:null;},
    describe(id,headers){client(headers);const row=get(id),draft=JSON.parse(row.draft);return {id:row.id,status:row.status,build,draft,requestedRegion:row.requested_region||draft.region,hostingRegion:draft.region,failureCode:row.failure_code};}
  };
}
