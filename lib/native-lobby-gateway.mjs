// Public HTTPS entry point: Steam-verified, build-scoped device authorization.
// No player ever receives a coordinator, pilot, provider, or worker credential.
import {createHash,randomBytes} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {verifySteamAssertion,steamProfile} from './steam-publishing.mjs';
import {verifySteamClientTicket} from './steam-client-auth.mjs';
import {lobbyBuilds,lobbySecret,steamIdentity,nativeClientRequest,lobbyError as fail} from './native-lobby-protocol.mjs';
import {equalLobbySecret} from './native-lobby-service.mjs';
import {nativeRegionPreferences} from './native-instance-profiles.mjs';
const hash=v=>createHash('sha256').update(v).digest('hex');
const secret=()=>randomBytes(32).toString('hex');
export function privateLobbyOrigin(value){
  const u=new URL(value);
  if(u.protocol!=='http:'||u.hostname!=='127.0.0.1'||!u.port||+u.port<1024||u.username||u.password||u.pathname!=='/'||u.search||u.hash)throw Error('Native coordinator must use a literal loopback origin');
  return u.origin;
}
export function loadNativeLobbyConfig(file){
  if(!file)return {};
  const raw=readFileSync(file,'utf8');if(raw.length>16384)throw Error('Native gateway configuration too large');
  const config=JSON.parse(raw);const result={};
  // Legacy creator/invitation settings no longer gate verified Steam accounts.
  for(const build of lobbyBuilds){
    const c=config[build];if(!c)continue;
    const key=readFileSync(c.keyFile,'utf8').trim();if(!lobbySecret.test(key))throw Error('Invalid native gateway key');
    result[build]={origin:privateLobbyOrigin(c.origin),key};
  }
  return result;
}
export function createNativeLobbyGateway({db,configs={},verify=verifySteamAssertion,verifyTicket=verifySteamClientTicket,loadProfile=steamProfile,fetcher=fetch,now=Date.now,blocked=()=>new Set((process.env.STEAM_BLOCKED_IDS||'').split(',').map(v=>v.trim()))}){
  db.exec(`CREATE TABLE IF NOT EXISTS native_device_flows(id TEXT PRIMARY KEY,proof TEXT NOT NULL,build TEXT NOT NULL,expires INTEGER NOT NULL,browser TEXT,steam TEXT,state TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS native_access_tokens(token TEXT PRIMARY KEY,steam TEXT NOT NULL,build TEXT NOT NULL,expires INTEGER NOT NULL,created INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS native_openid_nonces(nonce TEXT PRIMARY KEY,expires INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS native_steam_tickets(ticket TEXT PRIMARY KEY,expires INTEGER NOT NULL);`);
  let checks=0,pendingCalls=0;
  function flow(id){if(!lobbySecret.test(id||''))fail(400,'Invalid sign-in request');const f=db.prepare('SELECT * FROM native_device_flows WHERE id=? AND expires>?').get(id,now());if(!f)fail(404,'Sign-in request expired');return f;}
  const cookie=req=>req.headers.cookie?.match(/(?:^|; )commons_lobby_flow=([a-f0-9]{64})(?:;|$)/)?.[1];
  function browser(f,req){const c=cookie(req);if(!c||!equalLobbySecret(hash(c),f.browser))fail(401,'Use the same browser as Steam sign-in');}
  function identity(req,build){
    const t=req.headers.authorization?.replace(/^Bearer /,'');if(!lobbySecret.test(t||''))fail(401,'Sign in with Steam in the updated launcher');
    const row=db.prepare('SELECT * FROM native_access_tokens WHERE token=? AND build=? AND expires>?').get(hash(t),build,now());
    if(!row||blocked().has(row.steam))fail(401,'Native lobby authorization expired or revoked');return row;
  }
  async function call(build,path,payload,traceId){
    const c=configs[build];if(!c)fail(503,'Native lobbies are not configured for this build');
    if(pendingCalls>=8)fail(429,'Native lobby service is busy');
    pendingCalls++;
    try {
    let r,text;
    try{
      r=await fetcher(c.origin+path,{method:payload===undefined?'GET':'POST',headers:{Authorization:'Bearer '+c.key,'Content-Type':'application/json',...(traceId?{'X-Commons-Request-Id':traceId}:{})},...(payload===undefined?{}:{body:JSON.stringify(payload)}),redirect:'error',signal:AbortSignal.timeout(3000)});
      if(r.headers.get('content-length')&&Number(r.headers.get('content-length'))>32768)throw Error();
      const reader=r.body.getReader();const chunks=[];let bytes=0;
      try{for(;;){const {done,value}=await reader.read();if(done)break;bytes+=value.length;if(bytes>32768)throw Error();chunks.push(Buffer.from(value));}}finally{await reader.cancel();}
      text=JSON.parse(Buffer.concat(chunks).toString('utf8'));
    }catch{fail(503,'Native lobby service unavailable');}
    if(!r.ok)fail([400,401,403,404,409,410,413,422,429,503].includes(r.status)?r.status:503,'Lobby request rejected: '+(typeof text.error==='string'?text.error.slice(0,220):'service unavailable'));
    return text;
    } finally { pendingCalls--; }
  }
  return async function route({path,method,b,req,res,ip,send,rate}){
    if(!path.startsWith('/api/lobbies/'))return false;
    const origin=process.env.PUBLIC_ORIGIN||'http://'+req.headers.host;
    const query=new URL(req.url,origin).searchParams;
    const redirect=url=>{res.writeHead(303,{Location:url});res.end();};
    if(method==='POST'&&path==='/api/lobbies/auth/steam-client'){
      rate(ip+':native-steam-client',10);
      if(!configs[b.build])fail(503,'Native lobbies are not configured for this build');
      if(Object.keys(b).some(k=>!['build','ticket','existingToken'].includes(k)))fail(400,'Invalid Steam sign-in fields');
      if(typeof b.ticket!=='string'||b.ticket.length<80||b.ticket.length>8192||b.ticket.length%2||!/^[a-fA-F0-9]+$/.test(b.ticket))fail(400,'Invalid Steam session ticket');
      if(b.existingToken!==undefined&&!lobbySecret.test(b.existingToken))fail(400,'Invalid cached account');
      db.prepare('DELETE FROM native_steam_tickets WHERE expires<=?').run(now());
      if(db.prepare('SELECT COUNT(*) AS n FROM native_steam_tickets').get().n>=10000)fail(429,'Steam sign-in is busy');
      const digest=hash(b.ticket.toLowerCase());
      if(db.prepare('SELECT 1 FROM native_steam_tickets WHERE ticket=?').get(digest))fail(401,'Steam session ticket was already used');
      if(checks>=2)fail(429,'Steam verification is busy');
      checks++;try{
        const id=await verifyTicket(b.ticket);
        if(!steamIdentity.test(id.steamId||'')||blocked().has(id.steamId))fail(403,'Native lobbies are unavailable for this Steam profile');
        const profile=await loadProfile(id.steamId);
        db.exec('BEGIN IMMEDIATE');let token,expiresAt;
        try{
          if(!db.prepare('INSERT OR IGNORE INTO native_steam_tickets VALUES(?,?)').run(digest,now()+86400000).changes)fail(401,'Steam session ticket was already used');
          const cached=b.existingToken&&db.prepare('SELECT * FROM native_access_tokens WHERE token=? AND build=? AND steam=? AND expires>?').get(hash(b.existingToken),b.build,id.steamId,now()+3600000);
          if(cached){token=b.existingToken;expiresAt=cached.expires;}
          else{
            db.prepare('DELETE FROM native_access_tokens WHERE expires<=?').run(now());
            if(db.prepare('SELECT COUNT(*) AS n FROM native_access_tokens WHERE steam=? AND build=?').get(id.steamId,b.build).n>=4)fail(429,'Sign out an older launcher before authorizing another');
            token=secret();expiresAt=now()+86400000;
            db.prepare('INSERT INTO native_access_tokens VALUES(?,?,?,?,?)').run(hash(token),id.steamId,b.build,expiresAt,now());
          }
          db.exec('COMMIT');
        }catch(e){db.exec('ROLLBACK');throw e;}
        send(200,{state:'authorized',token,build:b.build,expiresAt,account:{...profile,steamId:id.steamId}});return true;
      }finally{checks--;}
    }
    if(method==='GET'&&path==='/api/lobbies/config'){
      const builds={};
      for(const build of lobbyBuilds){
        if(!configs[build]){builds[build]={configured:false,availableWorkers:0};continue;}
        try{const h=await call(build,'/health');builds[build]={configured:true,capacity:h.capacity,preparedCapacity:h.preparedCapacity,availableWorkers:h.availableWorkers,maps:h.maps,modes:h.modes,stockMaps:h.stockMaps||[],workshopMaps:h.workshopMaps||[],workshopPolicy:h.onDemandWorkshop?'steam-exact-revision-on-demand':'pinned-preinstalled-steam-revision'};}
        catch{builds[build]={configured:true,availableWorkers:0,unavailable:true};}
      }
      send(200,{protocol:1,accountAuthorization:true,region:'America',hostingRegions:['America'],regionPreferences:nativeRegionPreferences,fallbackRegion:'America',selectionVerified:false,authentication:'steam-client-ticket',steamClientAuthentication:Boolean(process.env.STEAM_WEB_API_KEY),creation:'steam-authenticated',builds,playerMatchVerified:false});return true;
    }
    if(method==='POST'&&path==='/api/lobbies/auth/device'){
      rate(ip+':native-auth-create',5);
      if(!configs[b.build])fail(503,'Native lobbies are not configured for this build');
      db.prepare('DELETE FROM native_device_flows WHERE expires<=?').run(now());db.prepare('DELETE FROM native_openid_nonces WHERE expires<=?').run(now());db.prepare('DELETE FROM native_access_tokens WHERE expires<=?').run(now());
      if(db.prepare('SELECT COUNT(*) AS n FROM native_device_flows').get().n>=100)fail(429,'Steam sign-in is busy');
      const id=secret(),proof=secret();db.prepare("INSERT INTO native_device_flows VALUES(?,?,?,?,NULL,NULL,'pending')").run(id,hash(proof),b.build,now()+600000);
      send(201,{id,proof,authorizationUrl:origin+'/api/lobbies/auth/start?flow='+id,expiresInSeconds:600});return true;
    }
    if(method==='GET'&&path==='/api/lobbies/auth/start'){
      rate(ip+':native-auth-browser',20);const f=flow(query.get('flow'));if(f.state!=='pending')fail(409,'Sign-in request already started');
      const c=secret();db.prepare("UPDATE native_device_flows SET browser=?,state='signing-in' WHERE id=?").run(hash(c),f.id);
      res.setHeader('Set-Cookie',`commons_lobby_flow=${c}; HttpOnly; SameSite=Lax; Path=/api/lobbies/auth; Max-Age=600${process.env.COOKIE_SECURE==='1'?'; Secure':''}`);
      const target=new URL('https://steamcommunity.com/openid/login');
      for(const [key,value] of Object.entries({ns:'http://specs.openid.net/auth/2.0',mode:'checkid_setup',return_to:origin+'/api/lobbies/auth/callback?flow='+f.id,realm:origin+'/',identity:'http://specs.openid.net/auth/2.0/identifier_select',claimed_id:'http://specs.openid.net/auth/2.0/identifier_select'}))target.searchParams.set('openid.'+key,value);
      redirect(target.toString());return true;
    }
    if(method==='GET'&&path==='/api/lobbies/auth/callback'){
      rate(ip+':native-auth-verify',10);const f=flow(query.get('flow'));browser(f,req);if(f.state!=='signing-in')fail(409,'Sign-in request already used');
      if(checks>=2)fail(429,'Steam verification is busy');
      checks++;try{
        const id=await verify(query,origin+'/api/lobbies/auth/callback?flow='+f.id);
        if(!steamIdentity.test(id.steamId)||blocked().has(id.steamId))fail(403,'Native lobbies are unavailable for this Steam profile');
        if(!db.prepare('INSERT OR IGNORE INTO native_openid_nonces VALUES(?,?)').run(id.nonce,now()+600000).changes)fail(401,'Steam response was already used');
        db.prepare("UPDATE native_device_flows SET steam=?,state='verified' WHERE id=? AND state='signing-in'").run(id.steamId,f.id);
        redirect('/lobby-sign-in?flow='+f.id);return true;
      }finally{checks--;}
    }
    if(method==='GET'&&path==='/api/lobbies/auth/preview'){
      const f=flow(query.get('flow'));browser(f,req);send(200,{state:f.state,build:f.build,steamId:f.steam});return true;
    }
    if(method==='POST'&&path==='/api/lobbies/auth/approve'){
      const f=flow(b.id);browser(f,req);if(f.state!=='verified')fail(409,'Finish Steam sign-in first');
      db.prepare("UPDATE native_device_flows SET state='approved' WHERE id=?").run(f.id);send(200,{approved:true});return true;
    }
    if(method==='POST'&&path==='/api/lobbies/auth/poll'){
      rate(ip+':native-auth-poll',60);const f=flow(b.id);
      if(!lobbySecret.test(b.proof||'')||!equalLobbySecret(hash(b.proof),f.proof))fail(401,'Sign-in request credential rejected');
      if(f.state!=='approved'){send(200,{state:f.state});return true;}
      if(blocked().has(f.steam))fail(403,'Native lobbies are unavailable for this Steam profile');
      if(db.prepare('SELECT COUNT(*) AS n FROM native_access_tokens WHERE steam=? AND build=? AND expires>?').get(f.steam,f.build,now()).n>=4)fail(429,'Sign out an older launcher before authorizing another');
      const t=secret(),expiresAt=now()+86400000;
      db.exec('BEGIN IMMEDIATE');try{
        db.prepare('INSERT INTO native_access_tokens VALUES(?,?,?,?,?)').run(hash(t),f.steam,f.build,expiresAt,now());
        db.prepare("UPDATE native_device_flows SET state='consumed' WHERE id=?").run(f.id);db.exec('COMMIT');
      }catch(e){db.exec('ROLLBACK');throw e;}
      send(200,{state:'authorized',token:t,build:f.build,expiresAt});return true;
    }
    const m=/^\/api\/lobbies\/(update22|update28)\/(request|logout|authorize-build)$/.exec(path);
    if(method!=='POST'||!m)fail(404,'Unsupported lobby API route');
    const [,build,action]=m,id=identity(req,build);rate(ip+':native-requests',120);rate(id.steam+':'+build+':native-requests',120);
    if(action==='authorize-build'){
      rate(id.steam+':native-authorize-build',5);
      if(Object.keys(b).length!==1||!lobbyBuilds.includes(b.build)||b.build===build)fail(400,'Choose another supported game build');
      if(!configs[b.build])fail(503,'Native lobbies are not configured for this build');
      if(db.prepare('SELECT COUNT(*) AS n FROM native_access_tokens WHERE steam=? AND build=? AND expires>?').get(id.steam,b.build,now()).n>=4)fail(429,'Sign out an older launcher before authorizing another');
      const token=secret();
      // Reuse only the already verified identity, never a supplied SteamID. The
      // new build token inherits expiry and remains independently build-scoped.
      db.prepare('INSERT INTO native_access_tokens VALUES(?,?,?,?,?)').run(hash(token),id.steam,b.build,id.expires,now());
      send(200,{token,build:b.build,expiresAt:id.expires});return true;
    }
    if(action==='logout'){db.prepare('DELETE FROM native_access_tokens WHERE token=?').run(id.token);send(200,{signedOut:true});return true;}
    if(action==='request'){
      const parsed=nativeClientRequest(build,b.method,b.path,b.body,id.steam);
      if(Buffer.byteLength(JSON.stringify(b.body))>24576)fail(413,'Native request too large');
      if(parsed.action==='create'){
        rate(id.steam+':native-create',6);
      }
      const answer=await call(build,'/request',{steamId:id.steam,method:b.method,path:b.path,body:b.body,...(b.workshopManifestId===undefined?{}:{workshopManifestId:b.workshopManifestId}),...(b.clientContentReady===undefined?{}:{clientContentReady:b.clientContentReady})},req.commonsTraceId);send(200,answer);return true;
    }
    fail(404,'Unsupported lobby API route');
  };
}
