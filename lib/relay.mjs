import http from 'node:http';
import {createHash,createHmac,timingSafeEqual,randomBytes} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {publicIPv4} from './discovery.mjs';
import {hostRelayAuthorization,requireRunningRelayHost,migrateVerifiedSteamHost} from './host-authorization.mjs';

const digest=value=>createHash('sha256').update(value).digest('hex');
const fail=(status,message)=>{throw Object.assign(Error(message),{status});};
const equal=(a,b)=>typeof a==='string'&&typeof b==='string'&&a.length===b.length&&timingSafeEqual(Buffer.from(a),Buffer.from(b));
const uuid=/^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/;
const secret=/^[a-f0-9]{64}$/;

export function createRelayServices({db,get,save,env=process.env,listen=true}) {
 db.exec(`CREATE TABLE IF NOT EXISTS relay_ports(server TEXT PRIMARY KEY,game INTEGER UNIQUE,status INTEGER UNIQUE);
 CREATE TABLE IF NOT EXISTS relay_sessions(server TEXT PRIMARY KEY,run TEXT,ping INTEGER,proxies INTEGER,credential TEXT);`);
 const enabled=env.RELAY_ENABLED==='1',base=Number(env.RELAY_PORT_START||20000),capacity=Number(env.RELAY_CAPACITY||32);
 let certificate=null;
 const key=env.RELAY_SIGNING_KEY_FILE?readFileSync(env.RELAY_SIGNING_KEY_FILE,'utf8').trim():env.RELAY_SIGNING_KEY;
 if(enabled) {
  if(!secret.test(key||''))throw Error('Relay needs a private 32-byte signing key');
  if(!Number.isInteger(base)||base<1024||!Number.isInteger(capacity)||capacity<1||capacity>200||base+400+capacity>65536)throw Error('Invalid relay port allocation');
  if(!publicIPv4(env.RELAY_PUBLIC_IPV4)&&!(env.NODE_ENV!=='production'&&env.RELAY_PUBLIC_IPV4==='127.0.0.1'))throw Error('Relay needs a public IPv4');
  if(!/^[a-zA-Z0-9.-]{1,253}$/.test(env.RELAY_HOST||'')||!Number.isInteger(Number(env.RELAY_QUIC_PORT))||+env.RELAY_QUIC_PORT<1024||+env.RELAY_QUIC_PORT>65535)throw Error('Invalid relay endpoint');
  if(!/^[a-zA-Z0-9.-]{1,253}$/.test(env.RELAY_TLS_NAME||''))throw Error('Invalid relay TLS name');
  certificate=readFileSync(env.RELAY_CA_FILE,'utf8');
  if(certificate.length>16384||!certificate.includes('-----BEGIN CERTIFICATE-----')||certificate.includes('PRIVATE KEY'))throw Error('Invalid public relay certificate');
 }
 function authorized(id,token) {
  if(!uuid.test(id||'')||!secret.test(token||''))fail(401,'Server relay credential rejected');
  const agent=db.prepare('SELECT token,revoked FROM agents WHERE server=?').get(id);
  if(!agent||agent.revoked||!equal(digest(token),agent.token))fail(401,'Server relay credential rejected');
  const r=get(id);if(migrateVerifiedSteamHost(r,agent))save(r);hostRelayAuthorization(r,agent,{blockedIds:env.STEAM_BLOCKED_IDS||''});
  return r;
 }
 function ports(id) {
  let row=db.prepare('SELECT game,status FROM relay_ports WHERE server=?').get(id);if(row)return row;
  db.exec('BEGIN IMMEDIATE');try {
   row=db.prepare('SELECT game,status FROM relay_ports WHERE server=?').get(id);
   if(!row) {
    const used=new Set(db.prepare('SELECT game FROM relay_ports').all().map(r=>r.game));
    let game;for(let n=base;n<base+capacity;n++)if(!used.has(n)){game=n;break;}
    if(game===undefined)fail(503,'Community relay is full. Try direct hosting or ask the operator.');
    row={game,status:game+400};db.prepare('INSERT INTO relay_ports VALUES(?,?,?)').run(id,row.game,row.status);
   }
   db.exec('COMMIT');return row;
  }catch(error){db.exec('ROLLBACK');throw error;}
 }
 function active(id) {
  const row=db.prepare('SELECT ping,proxies,credential FROM relay_sessions WHERE server=?').get(id);
  const agent=db.prepare('SELECT token,revoked FROM agents WHERE server=?').get(id);
  try{requireRunningRelayHost(get(id),agent,{blockedIds:env.STEAM_BLOCKED_IDS||''});}catch{return false;}
  return enabled&&agent&&!agent.revoked&&secret.test(agent.token||'')&&row?.credential===agent.token&&row.proxies===3&&Date.now()>=row.ping&&Date.now()-row.ping<15000;
 }
 function decorate(id,data) {
  if(data.connectionMode!=='relay')return {};
  const allocation=db.prepare('SELECT game,status FROM relay_ports WHERE server=?').get(id);
  return {connectionMode:'relay',address:enabled&&allocation?env.RELAY_PUBLIC_IPV4+':'+allocation.game:'Relay pending',relayStatus:active(id)&&data.telemetry?.relayState==='active'?'active':'unavailable'};
 }
 async function route({path,method,b,req,ip,send}) {
  if(method==='GET'&&path==='/api/relay/config'){send(200,{enabled,privateEnrollment:true,transport:'quic',reason:enabled?null:'This community has not enabled relay hosting yet.'});return true;}
  const match=/^\/api\/servers\/([^/]+)\/(connection|relay|relay-status)$/.exec(path);
  if(method!=='POST'||!match)return false;
  const id=match[1],r=authorized(id,req.headers.authorization?.replace(/^Bearer /,''));
  if(match[2]==='relay-status') {
   if(r.data.connectionMode!=='relay'||!['active','unavailable'].includes(b.state))fail(400,'Invalid relay status');
   r.data.telemetry={...r.data.telemetry,relayState:b.state};save(r);send(200,{accepted:true});return true;
  }
  if(match[2]==='connection') {
   if(!['relay','direct'].includes(b.mode))fail(400,'Choose automatic relay or direct connection');
   if(b.mode==='direct') {
    const address=ip?.replace(/^::ffff:/,'');
    if(!publicIPv4(address)&&!(env.NODE_ENV!=='production'&&address==='127.0.0.1'))fail(400,'Direct hosting needs a public IPv4');
    if(!Number.isInteger(b.port)||b.port<1024||b.port>65135)fail(400,'Invalid direct game port');
    r.data.address=address+':'+b.port;
   }else r.data.address='Relay pending';
   r.data.connectionMode=b.mode;r.data.telemetry={...r.data.telemetry,relayState:'unavailable'};
   if(r.data.publication){r.data.publication.address=r.data.address;r.data.publication.connectionMode=b.mode;}
   r.data.reachability={status:'unverified',reason:b.mode==='relay'?'Relay transport selected. An outside-player join is still required.':'Direct UDP reachability needs an outside-player test.'};
   db.prepare('DELETE FROM relay_sessions WHERE server=?').run(id);save(r);
   send(200,{mode:b.mode,enabled});return true;
  }
  if(r.data.connectionMode!=='relay')fail(409,'Choose Automatic relay before starting its tunnel');
  if(!enabled)fail(503,'This community has not enabled relay hosting yet. Use Direct connection for port-forwarded hosting.');
  requireRunningRelayHost(r,db.prepare('SELECT token,revoked FROM agents WHERE server=?').get(id),{blockedIds:env.STEAM_BLOCKED_IDS||''});
  const allocation=ports(id);
  const claims={serverId:id,gamePort:allocation.game,statusPort:allocation.status,credentialHash:db.prepare('SELECT token FROM agents WHERE server=?').get(id).token,expiresAt:Date.now()+120000,nonce:randomBytes(16).toString('hex'),protocol:1};
  const payload=Buffer.from(JSON.stringify(claims)).toString('base64url');
  const ticket=payload+'.'+createHmac('sha256',Buffer.from(key,'hex')).update(payload).digest('hex');
  send(200,{host:env.RELAY_HOST,quicPort:+env.RELAY_QUIC_PORT,tlsName:env.RELAY_TLS_NAME,caCertificate:certificate,gamePort:allocation.game,statusPort:allocation.status,publicAddress:env.RELAY_PUBLIC_IPV4+':'+allocation.game,transport:'quic',protocol:1,ticket,expiresAt:claims.expiresAt});return true;
 }
 function authorize(request) {
  const [payload,signature,...rest]=(request?.ticket||'').split('.');
  if(!enabled||rest.length||!payload||payload.length>4096||!secret.test(signature||'')||!equal(createHmac('sha256',Buffer.from(key,'hex')).update(payload).digest('hex'),signature))fail(401,'Relay ticket rejected');
  const c=JSON.parse(Buffer.from(payload,'base64url').toString('utf8'));
  if(c.protocol!==1||!uuid.test(c.serverId)||!uuid.test(request.runId||'')||!Number.isSafeInteger(c.expiresAt)||c.expiresAt<=Date.now()||c.expiresAt>Date.now()+125000)fail(401,'Relay ticket expired');
  const agent=db.prepare('SELECT token,revoked FROM agents WHERE server=?').get(c.serverId),r=get(c.serverId);
  if(!agent||agent.revoked||!equal(agent.token,c.credentialHash)||r.data.connectionMode!=='relay')fail(401,'Relay credential revoked');
  if(migrateVerifiedSteamHost(r,agent))save(r);
  requireRunningRelayHost(r,agent,{blockedIds:env.STEAM_BLOCKED_IDS||''});
  const allocation=db.prepare('SELECT game,status FROM relay_ports WHERE server=?').get(c.serverId);
  if(!allocation||allocation.game!==c.gamePort||allocation.status!==c.statusPort)fail(401,'Relay allocation changed');
  const session=db.prepare('SELECT * FROM relay_sessions WHERE server=?').get(c.serverId);
  switch(request.action) {
   case 'authorize':break;
   case 'ready':
    db.prepare('INSERT INTO relay_sessions VALUES(?,?,?,3,?) ON CONFLICT(server) DO UPDATE SET run=excluded.run,ping=excluded.ping,proxies=3,credential=excluded.credential').run(c.serverId,request.runId,Date.now(),c.credentialHash);break;
   case 'ping':
    if(!session||session.run!==request.runId)fail(401,'Relay session replaced');
    db.prepare('UPDATE relay_sessions SET ping=?,credential=? WHERE server=?').run(Date.now(),c.credentialHash,c.serverId);break;
   case 'close':db.prepare('DELETE FROM relay_sessions WHERE server=? AND run=?').run(c.serverId,request.runId);break;
   default:fail(400,'Invalid relay action');
  }
  return {serverId:c.serverId,gamePort:c.gamePort,statusPort:c.statusPort,expiresAt:c.expiresAt};
 }
 let service;
 if(enabled&&listen) {
  service=http.createServer(async(req,res)=>{
   let status=200,answer;
   try {
    let bytes=0;const chunks=[];
    if(req.method!=='POST'||req.url!=='/authorize')throw Error();
    for await(const chunk of req){bytes+=chunk.length;if(bytes>8192)throw Error();chunks.push(chunk);}
    answer=authorize(JSON.parse(Buffer.concat(chunks).toString('utf8')));
   }catch{status=401;answer={error:'Relay authorization rejected'};}
   res.writeHead(status,{'Content-Type':'application/json'});res.end(JSON.stringify(answer));
  });
  service.requestTimeout=5000;service.headersTimeout=5000;service.maxConnections=32;service.maxHeadersCount=20;
  service.listen(Number(env.RELAY_AUTH_PORT||3901),'127.0.0.1');
 }
 return {route,authorize,decorate,active,close:()=>new Promise(resolve=>service?service.close(resolve):resolve()),enabled};
}
