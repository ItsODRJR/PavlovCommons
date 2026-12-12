import {createHash,randomBytes,randomUUID,timingSafeEqual} from 'node:crypto';
import {publicIPv4} from './discovery.mjs';
import {hostEnrollmentTtlMs,migrateVerifiedSteamHost} from './host-authorization.mjs';

const hash=s=>createHash('sha256').update(s).digest('hex');
const secret=()=>randomBytes(32).toString('hex');
const validSecret=s=>typeof s==='string'&&/^[a-f0-9]{64}$/.test(s);
const reject=(status,message)=>{throw Object.assign(Error(message),{status});};
const equal=(a,b)=>typeof a==='string'&&typeof b==='string'&&a.length===b.length&&timingSafeEqual(Buffer.from(a),Buffer.from(b));
// A small configurable moderation baseline, not a guarantee against all abusive names.
const blocked=['fuck','shit','cunt','nigger','nigga','faggot','heilhitler','killalljews',...(process.env.BLOCKED_SERVER_WORDS||'').split(',').filter(Boolean)];
export function cleanName(value) {
 if(typeof value!=='string')reject(400,'Enter a server name.');
 const name=value.normalize('NFKC').trim().replace(/ +/g,' ');
 if(name.length<3||name.length>80||/[\p{Cc}\p{Cf}\p{Cs}<>\\]/u.test(name))reject(400,'Use a server name of 3–80 characters without control characters or markup.');
 const folded=name.toLowerCase().replace(/[013457@$!]/g,c=>({'0':'o','1':'i','3':'e','4':'a','5':'s','7':'t','@':'a','$':'s','!':'i'}[c])).replace(/[^a-z]/g,'');
 if(blocked.some(word=>{const normalized=word.toLowerCase().replace(/[^a-z]/g,'');return normalized&&folded.includes(normalized);}))reject(400,'Choose another server name.');
 return name;
}
export async function verifySteamAssertion(params,returnTo,{fetcher=fetch,now=Date.now()}={}) {
 const values=new URLSearchParams(params);
 for(const key of values.keys())if(values.getAll(key).length!==1)reject(400,'Duplicate Steam sign-in fields.');
 const required=['op_endpoint','claimed_id','identity','return_to','response_nonce','assoc_handle'];
 const signed=new Set((values.get('openid.signed')||'').split(','));
 if(values.get('openid.ns')!=='http://specs.openid.net/auth/2.0'||values.get('openid.mode')!=='id_res'||values.get('openid.op_endpoint')!=='https://steamcommunity.com/openid/login'||values.get('openid.return_to')!==returnTo||required.some(k=>!signed.has(k)))reject(401,'Steam sign-in response was rejected.');
 const identity=values.get('openid.claimed_id'),match=/^https:\/\/steamcommunity\.com\/openid\/id\/(7656119\d{10})$/.exec(identity||'');
 if(!match||identity!==values.get('openid.identity'))reject(401,'Steam identity was rejected.');
 const nonce=values.get('openid.response_nonce')||'',stamp=Date.parse(nonce.slice(0,20));
 if(!Number.isFinite(stamp)||Math.abs(now-stamp)>300000||nonce.length>200)reject(401,'Steam sign-in expired. Start again.');
 const body=new URLSearchParams([...values].filter(([k])=>k.startsWith('openid.')));body.set('openid.mode','check_authentication');
 const response=await fetcher('https://steamcommunity.com/openid/login',{method:'POST',headers:{'Content-Type':'application/x-www-form-urlencoded'},body,redirect:'error',signal:AbortSignal.timeout(8000)});
 const text=await response.text();
 if(!response.ok||text.length>4096||!/^is_valid:true\r?$/m.test(text))reject(401,'Steam could not verify this sign-in.');
 return {steamId:match[1],nonce};
}
export async function steamProfile(steamId) {
 if(!process.env.STEAM_WEB_API_KEY)return {steamId,displayName:'Steam player '+steamId.slice(-6),profileUrl:'https://steamcommunity.com/profiles/'+steamId};
 const url=new URL('https://api.steampowered.com/ISteamUser/GetPlayerSummaries/v2/');url.searchParams.set('key',process.env.STEAM_WEB_API_KEY);url.searchParams.set('steamids',steamId);
 try {
  const r=await fetch(url,{redirect:'error',signal:AbortSignal.timeout(5000)});if(!r.ok)throw Error('Steam profile unavailable');
  const player=(await r.json()).response?.players?.find(p=>p.steamid===steamId);
  if(!player||typeof player.personaname!=='string')throw Error('No profile');
  let displayName;try {displayName=cleanName(player.personaname);}catch {displayName='Steam player '+steamId.slice(-6);}
  const avatar=typeof player.avatarfull==='string'&&/^https:\/\/avatars\.(?:akamai\.|cloudflare\.)?steamstatic\.com\/[a-f0-9]+_full\.jpg$/.test(player.avatarfull)?player.avatarfull:null;
  return {steamId,displayName,profileUrl:'https://steamcommunity.com/profiles/'+steamId,...(avatar?{avatarUrl:avatar}:{})};
 }catch {return {steamId,displayName:'Steam player '+steamId.slice(-6),profileUrl:'https://steamcommunity.com/profiles/'+steamId};}
}
export function createSteamPublishing({db,view,get,save,verify=verifySteamAssertion,loadProfile=steamProfile,relayEnabled=()=>false}) {
 db.exec(`CREATE TABLE IF NOT EXISTS steam_publish_flows(id TEXT PRIMARY KEY,proof TEXT,expires INTEGER,data TEXT);
 CREATE TABLE IF NOT EXISTS steam_openid_nonces(nonce TEXT PRIMARY KEY,expires INTEGER);`);
 let pendingChecks=0;
 const read=id=>{const row=db.prepare('SELECT * FROM steam_publish_flows WHERE id=? AND expires>?').get(id,Date.now());if(!row)reject(404,'Publish request expired. Start again in the app.');return {...row,data:JSON.parse(row.data)};};
 const store=f=>db.prepare('UPDATE steam_publish_flows SET data=? WHERE id=?').run(JSON.stringify(f.data),f.id);
 return async ({path,method,b,req,res,ip,send,rate})=>{
  if(!path.startsWith('/api/steam/'))return false;
  rate(ip+':steam',30);
  const origin=process.env.PUBLIC_ORIGIN||'http://'+req.headers.host;
  const query=new URL(req.url,origin).searchParams;
  const redirect=target=>{res.writeHead(303,{Location:target});res.end();};
  const cookie=req.headers.cookie?.match(/(?:^|; )commons_steam_flow=([a-f0-9]{64})(?:;|$)/)?.[1];
  const bound=f=>{if(!cookie||!equal(hash(cookie),f.data.browser))reject(401,'Open this publish request in the same browser used for Steam sign-in.');};
  if(method==='GET'&&path==='/api/steam/config') {send(200,{steamPublishing:true,privateHostEnrollment:true,profileNames:Boolean(process.env.STEAM_WEB_API_KEY),portVerification:'unverified'});return true;}
  if(method==='POST'&&path==='/api/steam/device') {
   rate(ip+':steam-new',5);
   db.prepare('DELETE FROM steam_publish_flows WHERE expires<=?').run(Date.now());db.prepare('DELETE FROM steam_openid_nonces WHERE expires<=?').run(Date.now());
   if(db.prepare('SELECT COUNT(*) AS n FROM steam_publish_flows').get().n>=500)reject(429,'Publishing is busy. Try again shortly.');
   const connectionMode=b.connectionMode??'direct';
   const purpose=b.purpose??'publish';if(!['publish','enroll'].includes(purpose))reject(400,'Choose private host setup or public listing.');
   if(!['direct','relay'].includes(connectionMode))reject(400,'Choose a supported connection mode.');
   if(connectionMode==='relay'&&!relayEnabled())reject(503,'This community has not enabled relay hosting yet. Choose Direct connection for port-forwarded hosting.');
   if(connectionMode==='direct'&&!publicIPv4(ip?.replace(/^::ffff:/,'')))reject(400,'Publishing needs a public IPv4 connection. Private/VPN addresses cannot be advertised automatically.');
   if(!/^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/.test(b.hostId||'')||!['update22','update23','update28'].includes(b.gameBuild)||!Number.isInteger(b.port)||b.port<1024||b.port>65135||!Number.isInteger(b.capacity)||b.capacity<1||b.capacity>24||!validSecret(b.credentialHash))reject(400,'Check the server build, port and player limit.');
   if(!Array.isArray(b.rotation)||b.rotation.length>50||!b.rotation.every(m=>m&&typeof m.id==='string'&&/^\d{1,20}$/.test(m.id)&&typeof m.title==='string'&&m.title.length<=120&&typeof m.mode==='string'&&['CUSTOM','DM','TDM','SND','GUN'].includes(m.mode)&&typeof m.contentId==='string'&&/^\d{1,20}$/.test(m.contentId)))reject(400,'Invalid map rotation.');
   const id=secret(),proof=secret(),name=cleanName(b.name),address=connectionMode==='relay'?'Relay pending':ip.replace(/^::ffff:/,'')+':'+b.port;
   const data={hostId:b.hostId,name,address,connectionMode,purpose,legacyClient:b.purpose===undefined,gameBuild:b.gameBuild,capacity:b.capacity,credentialHash:b.credentialHash,rotation:b.rotation.map(m=>({id:m.id,title:m.title,mode:m.mode,contentId:m.contentId})),state:'pending'};
   const bearer=req.headers.authorization?.replace(/^Bearer /,'');
   if(bearer!==undefined){
    if(!validSecret(bearer)||!db.prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name='native_access_tokens'").get())reject(401,'Reconnect your Steam account in Commons.');
    const account=db.prepare('SELECT steam FROM native_access_tokens WHERE token=? AND build=? AND expires>?').get(hash(bearer),b.gameBuild,Date.now());
    if(!account||(process.env.STEAM_BLOCKED_IDS||'').split(',').map(s=>s.trim()).includes(account.steam))reject(401,'Reconnect your Steam account in Commons.');
    data.ownerSteam=await loadProfile(account.steam);data.ownerSteam.steamId=account.steam;data.state='authorized';data.accountCredential=hash(bearer);
   }
   db.prepare('INSERT INTO steam_publish_flows VALUES(?,?,?,?)').run(id,hash(proof),Date.now()+600000,JSON.stringify(data));
   send(201,{id,proof,authentication:data.accountCredential?'launcher-session':'browser',authorizationUrl:origin+'/api/steam/start?flow='+id,expiresInSeconds:600});return true;
  }
  if(method==='GET'&&path==='/api/steam/start') {
   const f=read(query.get('flow'));if(f.data.state!=='pending')reject(409,'This request has already been authorized.');
   const browser=secret();f.data.browser=hash(browser);f.data.state='signing-in';store(f);
   res.setHeader('Set-Cookie',`commons_steam_flow=${browser}; HttpOnly; SameSite=Lax; Path=/api/steam; Max-Age=600${process.env.COOKIE_SECURE==='1'?'; Secure':''}`);
   const returnTo=origin+'/api/steam/callback?flow='+f.id;
   const target=new URL('https://steamcommunity.com/openid/login');
   for(const [k,v] of Object.entries({ns:'http://specs.openid.net/auth/2.0',mode:'checkid_setup',return_to:returnTo,realm:origin+'/',identity:'http://specs.openid.net/auth/2.0/identifier_select',claimed_id:'http://specs.openid.net/auth/2.0/identifier_select'}))target.searchParams.set('openid.'+k,v);
   redirect(target.toString());return true;
  }
  if(method==='GET'&&path==='/api/steam/callback') {
   const f=read(query.get('flow'));bound(f);if(f.data.state!=='signing-in')reject(409,'Steam sign-in was already used.');
   if(pendingChecks>=4)reject(429,'Steam sign-in is busy. Try again shortly.');
   pendingChecks++;try {
   const identity=await verify(query,origin+'/api/steam/callback?flow='+f.id);
   if((process.env.STEAM_BLOCKED_IDS||'').split(',').map(s=>s.trim()).includes(identity.steamId))reject(403,'Publishing is unavailable for this Steam profile.');
   if(db.prepare('SELECT 1 FROM steam_openid_nonces WHERE nonce=?').get(identity.nonce))reject(401,'Steam sign-in was already used.');
   db.prepare('INSERT INTO steam_openid_nonces VALUES(?,?)').run(identity.nonce,Date.now()+600000);
   f.data.ownerSteam=await loadProfile(identity.steamId);f.data.state='authorized';store(f);redirect('/publish?flow='+f.id);return true;
   } finally {pendingChecks--;}
  }
  if(method==='GET'&&path==='/api/steam/preview') {
   const f=read(query.get('flow'));bound(f);
   send(200,{state:f.data.state,purpose:f.data.purpose||'publish',name:f.data.name,address:f.data.address,connectionMode:f.data.connectionMode||'direct',gameBuild:f.data.gameBuild,rotation:f.data.rotation,ownerSteam:f.data.ownerSteam||null});return true;
  }
  if(method==='POST'&&['/api/steam/publish','/api/steam/enroll'].includes(path)) {
   const f=read(b.id);
   if(f.data.accountCredential){
    const token=req.headers.authorization?.replace(/^Bearer /,'');
    if(!validSecret(token)||!equal(hash(token),f.data.accountCredential)||!validSecret(b.proof)||!equal(hash(b.proof),f.proof))reject(401,'Host approval credential rejected.');
    const account=db.prepare('SELECT steam FROM native_access_tokens WHERE token=? AND build=? AND expires>?').get(hash(token),f.data.gameBuild,Date.now());
    if(!account||account.steam!==f.data.ownerSteam.steamId)reject(401,'Reconnect your Steam account in Commons.');
   }else bound(f);
   if(f.data.state!=='authorized')reject(409,'Finish Steam sign-in before publishing.');
   const publishing=path==='/api/steam/publish';
   if(publishing!==((f.data.purpose||'publish')==='publish'))reject(409,'Approve the original visibility choice; start a new request to change it.');
   const d=f.data,owner='steam:'+d.ownerSteam.steamId;
   rate(owner+':publishing',10);
   if((process.env.STEAM_BLOCKED_IDS||'').split(',').map(s=>s.trim()).includes(d.ownerSteam.steamId))reject(403,'Publishing is unavailable for this Steam profile.');
   d.name=cleanName(d.name);
   const rows=db.prepare('SELECT * FROM servers WHERE owner=?').all(owner);
   const existing=rows.map(r=>({...r,data:JSON.parse(r.data)})).find(r=>r.data.launcherHostId===d.hostId);
   if(!existing&&rows.length>=5)reject(429,'This Steam profile has reached the five-server limit.');
   const id=existing?.id||randomUUID();
   const data={...(existing?.data||{}),launcherHostId:d.hostId,name:d.name,address:d.address,gameBuild:d.gameBuild,requiredBuild:d.gameBuild==='update28'?'Original PCVR Update 28 Hotfix 2':d.gameBuild==='update23'?'Original PCVR Update 23':'Original PCVR Update 22',published:publishing,capacity:d.capacity,region:existing?.data.region||'unknown',ownerSteam:d.ownerSteam,hostAuthorization:{steamId:d.ownerSteam.steamId,credentialHash:d.credentialHash,expiresAt:Date.now()+hostEnrollmentTtlMs},reachability:{status:'unverified',reason:'Public IP detected from the host connection. Game UDP forwarding and outside joining have not been verified.'},rotation:d.rotation.map(m=>({...m,availability:'unknown',loadedInMatch:'not-tested',verification:'listed only',url:'https://steamcommunity.com/sharedfiles/filedetails/?id='+m.id})),lastReport:existing?.data.lastReport??null,telemetry:existing?.data.telemetry||{source:'unknown',gameStatus:'unknown',currentMap:null,players:null,build:null}};
   data.connectionMode=d.connectionMode||'direct';
   if(publishing&&d.legacyClient)data.hostAuthorization.legacyPublicEnrollment=true;
   if(data.connectionMode==='relay')data.reachability={status:'unverified',reason:'Automatic relay selected. An outside-player join is still required.'};
   data.publication={name:data.name,address:data.address,gameBuild:data.gameBuild,requiredBuild:data.requiredBuild,capacity:data.capacity,region:data.region,rotation:data.rotation,ownerSteam:data.ownerSteam};
   data.publication.connectionMode=data.connectionMode;
   db.exec('BEGIN IMMEDIATE');try {
    if(existing)save({id,data});else db.prepare('INSERT INTO servers VALUES(?,?,?)').run(id,owner,JSON.stringify(data));
    db.prepare('INSERT INTO agents(server,token,code,expires,revoked) VALUES(?,?,NULL,0,0) ON CONFLICT(server) DO UPDATE SET token=excluded.token,code=NULL,revoked=0').run(id,d.credentialHash);
    f.data.state=publishing?'published':'enrolled';f.data.serverId=id;f.data.authorizationExpiresAt=data.hostAuthorization.expiresAt;store(f);db.exec('COMMIT');
   }catch(e){db.exec('ROLLBACK');throw e;}
   send(200,{serverId:id,published:publishing,authorizationExpiresAt:data.hostAuthorization.expiresAt,...(publishing?{url:origin+'/servers/'+id}:{})});return true;
  }
  if(method==='POST'&&path==='/api/steam/cancel') {
   const f=read(b.id);if(!validSecret(b.proof)||!equal(hash(b.proof),f.proof))reject(401,'Publish request credential rejected.');
   if(!['published','enrolled'].includes(f.data.state)){f.data.state='cancelled';store(f);}
   send(200,{state:f.data.state});return true;
  }
  if(method==='POST'&&path==='/api/steam/poll') {
   const f=read(b.id);if(!validSecret(b.proof)||!equal(hash(b.proof),f.proof))reject(401,'Publish request credential rejected.');
   const d=f.data;send(200,{state:d.state,...(['published','enrolled'].includes(d.state)?{serverId:d.serverId,published:d.state==='published',authorizationExpiresAt:d.authorizationExpiresAt,...(d.state==='published'?{url:origin+'/servers/'+d.serverId}:{}),ownerSteam:d.ownerSteam}: {})});return true;
  }
  if(method==='POST'&&['/api/steam/unpublish','/api/steam/revoke'].includes(path)) {
   const r=get(b.serverId),a=db.prepare('SELECT * FROM agents WHERE server=?').get(b.serverId);
   const token=req.headers.authorization?.replace(/^Bearer /,'');
   if(!r.data.ownerSteam||!validSecret(token)||!a||a.revoked||!equal(hash(token),a.token))reject(401,'Server publication credential rejected.');
   migrateVerifiedSteamHost(r,a);
   if(path==='/api/steam/revoke'){
    db.prepare('UPDATE agents SET revoked=1 WHERE server=?').run(b.serverId);
    // These tables exist in the directory; standalone publishing harnesses need not create them.
    if(db.prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name='relay_sessions'").get())db.prepare('DELETE FROM relay_sessions WHERE server=?').run(b.serverId);
    r.data.published=false;r.data.hostRuntime={running:false,reported:Date.now()};r.data.telemetry={...r.data.telemetry,relayState:'unavailable'};save(r);send(200,{revoked:true});return true;
   }
   r.data.published=false;save(r);send(200,{published:false});return true;
  }
  reject(404,'Route not found');
 };
}
