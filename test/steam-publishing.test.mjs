import test from 'node:test';
import assert from 'node:assert/strict';
import {DatabaseSync} from 'node:sqlite';
import {createHash,randomUUID} from 'node:crypto';
import {cleanName,verifySteamAssertion,createSteamPublishing} from '../lib/steam-publishing.mjs';
const digest=s=>createHash('sha256').update(s).digest('hex');
const steamId='76561198000000000';
const returnTo='https://directory.example/api/steam/callback?flow=test';
function assertion(target=returnTo,nonce=new Date().toISOString().replace(/\.\d{3}Z$/,'Z')+'fixture') {
 return new URLSearchParams({'openid.ns':'http://specs.openid.net/auth/2.0','openid.mode':'id_res','openid.op_endpoint':'https://steamcommunity.com/openid/login','openid.claimed_id':'https://steamcommunity.com/openid/id/'+steamId,'openid.identity':'https://steamcommunity.com/openid/id/'+steamId,'openid.return_to':target,'openid.response_nonce':nonce,'openid.assoc_handle':'fixture','openid.signed':'op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle','openid.sig':'fixture'});
}
const fetcher=async(url,options)=>{
 assert.equal(url,'https://steamcommunity.com/openid/login');assert.equal(options.redirect,'error');assert.equal(options.body.get('openid.mode'),'check_authentication');
 return new Response('ns:http://specs.openid.net/auth/2.0\nis_valid:true\n');
};
test('Steam assertions require provider validation, exact return target, signed identity and fresh nonce',async()=>{
 const valid=assertion();assert.equal((await verifySteamAssertion(valid,returnTo,{fetcher})).steamId,steamId);
 for(const [key,value] of [['openid.return_to','https://evil.example/'],['openid.op_endpoint','https://evil.example/'],['openid.signed','identity'],['openid.identity','https://steamcommunity.com/openid/id/76561198000000001'],['openid.response_nonce','2000-01-01T00:00:00Zexpired']]) {
  const bad=assertion();bad.set(key,value);await assert.rejects(verifySteamAssertion(bad,returnTo,{fetcher}));
 }
 const duplicate=assertion();duplicate.append('openid.claimed_id','evil');await assert.rejects(verifySteamAssertion(duplicate,returnTo,{fetcher}));
 await assert.rejects(verifySteamAssertion(valid,returnTo,{fetcher:async()=>new Response('is_valid:false\n')}));
});
test('moderation rejects markup, controls, obvious slurs and spaced/leet evasions',()=>{
 assert.equal(cleanName('  My community server  '),'My community server');assert.equal(cleanName('Café VR'),'Café VR');
 for(const value of ['f u c k','sh1t','<script>','safe\u202Ename','x'.repeat(81),'ab'])assert.throws(()=>cleanName(value));
});
test('launcher Steam session approves only its own host flow and respects expiry, build scope and visibility',async()=>{
 const h=harness(()=>true),token='b'.repeat(64),wrong='c'.repeat(64);
 h.db.exec('CREATE TABLE native_access_tokens(token TEXT PRIMARY KEY,steam TEXT,build TEXT,expires INTEGER,created INTEGER)');
 h.db.prepare('INSERT INTO native_access_tokens VALUES(?,?,?,?,?)').run(digest(token),steamId,'update28',Date.now()+60000,Date.now());
 const headers={authorization:'Bearer '+token};
 try{
  const created=await h.call('/api/steam/device','POST',{...draft,gameBuild:'update28',purpose:'enroll',connectionMode:'relay'},'',undefined,headers);
  assert.equal(created.status,201);assert.equal(created.body.authentication,'launcher-session');
  const approval={id:created.body.id,proof:created.body.proof};
  assert.equal((await h.call('/api/steam/enroll','POST',approval,'',undefined,{authorization:'Bearer '+wrong})).status,401);
  assert.equal((await h.call('/api/steam/enroll','POST',{...approval,proof:wrong},'',undefined,headers)).status,401);
  assert.equal((await h.call('/api/steam/publish','POST',approval,'',undefined,headers)).status,409);
  const enrolled=await h.call('/api/steam/enroll','POST',approval,'',undefined,headers);assert.equal(enrolled.status,200);
  assert.equal(h.get(enrolled.body.serverId).data.published,false);assert.equal(h.get(enrolled.body.serverId).data.ownerSteam.steamId,steamId);
  assert.equal((await h.call('/api/steam/device','POST',{...draft,gameBuild:'update22'},'',undefined,headers)).status,401);
  h.db.prepare('UPDATE native_access_tokens SET expires=0').run();
  assert.equal((await h.call('/api/steam/device','POST',{...draft,gameBuild:'update28'},'',undefined,headers)).status,401);
 }finally{h.db.close();}
});
function harness(relayEnabled=()=>false) {
 const db=new DatabaseSync(':memory:');db.exec('CREATE TABLE servers(id TEXT PRIMARY KEY,owner TEXT,data TEXT);CREATE TABLE agents(server TEXT PRIMARY KEY,token TEXT,code TEXT,expires INTEGER,revoked INTEGER DEFAULT 0);');
 const get=id=>{const r=db.prepare('SELECT * FROM servers WHERE id=?').get(id);if(!r)throw Object.assign(Error('not found'),{status:404});return {...r,data:JSON.parse(r.data)};};
 const save=r=>db.prepare('UPDATE servers SET data=? WHERE id=?').run(JSON.stringify(r.data),r.id);
 const handle=createSteamPublishing({db,get,save,relayEnabled,view:r=>r.data,verify:(params,target)=>verifySteamAssertion(params,target,{fetcher}),loadProfile:async id=>({steamId:id,displayName:'Verified public name',profileUrl:'https://steamcommunity.com/profiles/'+id})});
 async function call(path,method='GET',b={},cookie='',ip='8.8.8.8',headers={}) {
  const output={headers:{}};const res={setHeader:(k,v)=>output.headers[k]=v,writeHead:(status,headers)=>{output.status=status;Object.assign(output.headers,headers);},end:()=>{}};
  try {await handle({path:path.split('?')[0],method,b,ip,req:{url:path,headers:{host:'directory.example',cookie,...headers}},res,send:(status,body)=>{output.status=status;output.body=body;},rate:()=>{}});}catch(e){output.status=e.status||500;output.body={error:e.message};}
  return output;
 }
 return {db,get,call};
}
const draft={hostId:'11111111-1111-4111-8111-111111111111',name:'Community server',gameBuild:'update22',port:17822,capacity:8,credentialHash:digest('a'.repeat(64)),rotation:[{id:'1773275497',title:'ttt_town',mode:'CUSTOM',contentId:'5120556982375226963'}]};
async function authorized(h,nonceSuffix='one',overrides={}) {
 const start=await h.call('/api/steam/device','POST',{...draft,...overrides,address:'127.0.0.1:22',steamId:'forged',displayName:'forged'});assert.equal(start.status,201);
 const flow=start.body;const redirect=await h.call('/api/steam/start?flow='+flow.id);assert.equal(redirect.status,303);
 const cookie=redirect.headers['Set-Cookie'].split(';')[0];const target=new URL(redirect.headers.Location).searchParams.get('openid.return_to');
 const params=assertion(target,new Date().toISOString().replace(/\.\d{3}Z$/,'Z')+nonceSuffix);params.set('flow',flow.id);
 const callback=await h.call('/api/steam/callback?'+params,'GET',{},cookie);assert.equal(callback.status,303);
 return {flow,cookie,params};
}
test('Steam publishing needs browser consent and polling proof, persists stable IDs and preserves original map revisions',async()=>{
 const h=harness();try {
  const {flow,cookie,params}=await authorized(h);
  assert.equal((await h.call('/api/steam/publish','POST',{id:flow.id})).status,401);
  assert.equal((await h.call('/api/steam/poll','POST',{id:flow.id,proof:'b'.repeat(64)})).status,401);
  const preview=await h.call('/api/steam/preview?flow='+flow.id,'GET',{},cookie);assert.equal(preview.body.ownerSteam.displayName,'Verified public name');assert.equal(preview.body.address,'8.8.8.8:17822');assert.equal(JSON.stringify(preview.body).includes(draft.credentialHash),false);
  assert.equal((await h.call('/api/steam/callback?'+params,'GET',{},cookie)).status,409);
  const published=await h.call('/api/steam/publish','POST',{id:flow.id},cookie);assert.equal(published.status,200);
  const listing=h.get(published.body.serverId);assert.equal(listing.owner,'steam:'+steamId);assert.equal(listing.data.reachability.status,'unverified');assert.equal(listing.data.telemetry.players,null);assert.equal(listing.data.rotation[0].contentId,'5120556982375226963');
  const poll=await h.call('/api/steam/poll','POST',{id:flow.id,proof:flow.proof});assert.equal(poll.body.serverId,listing.id);assert.equal(poll.body.token,undefined);
  const second=await authorized(h,'two');const again=await h.call('/api/steam/publish','POST',{id:second.flow.id},second.cookie);assert.equal(again.body.serverId,listing.id);assert.equal(h.db.prepare('SELECT COUNT(*) AS n FROM servers').get().n,1);
  const agent=h.db.prepare('SELECT * FROM agents WHERE server=?').get(listing.id);assert.equal(agent.token,draft.credentialHash);
  assert.equal((await h.call('/api/steam/unpublish','POST',{serverId:listing.id},'',undefined,{authorization:'Bearer '+'b'.repeat(64)})).status,401);
  assert.equal((await h.call('/api/steam/unpublish','POST',{serverId:listing.id},'',undefined,{authorization:'Bearer '+'a'.repeat(64)})).status,200);assert.equal(h.get(listing.id).data.published,false);assert.equal(h.db.prepare('SELECT token FROM agents WHERE server=?').get(listing.id).token,agent.token);
  h.db.prepare('UPDATE agents SET revoked=1 WHERE server=?').run(listing.id);assert.equal((await h.call('/api/steam/unpublish','POST',{serverId:listing.id},'',undefined,{authorization:'Bearer '+'a'.repeat(64)})).status,401);
 }finally {h.db.close();}
});
test('private Steam host setup needs explicit private approval and retains identity, credential and rotation through unpublishing',async()=>{
 const h=harness(()=>true);try{
  const first=await authorized(h,'private-setup',{purpose:'enroll',connectionMode:'relay'});
  assert.equal((await h.call('/api/steam/enroll','POST',{id:first.flow.id})).status,401);
  assert.equal((await h.call('/api/steam/publish','POST',{id:first.flow.id},first.cookie)).status,409);
  assert.equal(h.db.prepare('SELECT COUNT(*) AS n FROM servers').get().n,0);
  const preview=await h.call('/api/steam/preview?flow='+first.flow.id,'GET',{},first.cookie);assert.equal(preview.body.purpose,'enroll');
  const approved=await h.call('/api/steam/enroll','POST',{id:first.flow.id},first.cookie);assert.equal(approved.status,200);assert.equal(approved.body.published,false);assert.equal(approved.body.url,undefined);
  const id=approved.body.serverId,host=h.get(id);assert.equal(host.data.published,false);assert.equal(host.data.hostAuthorization.steamId,steamId);assert(host.data.hostAuthorization.expiresAt>Date.now());
  const poll=await h.call('/api/steam/poll','POST',{id:first.flow.id,proof:first.flow.proof});assert.equal(poll.body.state,'enrolled');assert.equal(poll.body.url,undefined);assert.equal(poll.body.published,false);assert.equal(poll.body.token,undefined);
  const again=await authorized(h,'private-renew',{purpose:'enroll',connectionMode:'relay'});const renewed=await h.call('/api/steam/enroll','POST',{id:again.flow.id},again.cookie);assert.equal(renewed.body.serverId,id);
  assert.equal(h.get(id).data.rotation[0].contentId,draft.rotation[0].contentId);assert.equal(h.db.prepare('SELECT token FROM agents WHERE server=?').get(id).token,draft.credentialHash);
  const publish=await authorized(h,'explicit-public',{connectionMode:'relay'});assert.equal((await h.call('/api/steam/publish','POST',{id:publish.flow.id},publish.cookie)).body.serverId,id);
  assert.equal(h.get(id).data.published,true);
  assert.equal((await h.call('/api/steam/unpublish','POST',{serverId:id},'',undefined,{authorization:'Bearer '+'a'.repeat(64)})).status,200);
  assert.equal(h.get(id).data.published,false);assert.equal(h.get(id).data.hostAuthorization.credentialHash,draft.credentialHash);assert.equal(h.db.prepare('SELECT revoked FROM agents WHERE server=?').get(id).revoked,0);
 }finally{h.db.close();}
});
test('private destinations, expired requests, forged identity, cookie mismatches and repeated nonces cannot publish',async()=>{
 const h=harness();try {
  for(const ip of ['127.0.0.1','192.168.1.1','100.64.1.1','198.51.100.1'])assert.equal((await h.call('/api/steam/device','POST',draft,'',ip)).status,400);
  const pending=await h.call('/api/steam/device','POST',draft);const start=await h.call('/api/steam/start?flow='+pending.body.id);const cookie=start.headers['Set-Cookie'].split(';')[0];
  assert.equal((await h.call('/api/steam/publish','POST',{id:pending.body.id},cookie)).status,409);
  assert.equal((await h.call('/api/steam/callback?flow='+pending.body.id,'GET',{},'commons_steam_flow='+'f'.repeat(64))).status,401);
  assert.equal((await h.call('/api/steam/callback?flow='+pending.body.id,'GET',{},cookie)).status,401);
  h.db.prepare('UPDATE steam_publish_flows SET expires=0 WHERE id=?').run(pending.body.id);assert.equal((await h.call('/api/steam/poll','POST',{id:pending.body.id,proof:pending.body.proof})).status,404);
  const first=await authorized(h,'sameNonce');const nonce=first.params.get('openid.response_nonce');
  const next=await h.call('/api/steam/device','POST',draft);const redirect=await h.call('/api/steam/start?flow='+next.body.id);const nextCookie=redirect.headers['Set-Cookie'].split(';')[0];const params=assertion(new URL(redirect.headers.Location).searchParams.get('openid.return_to'),nonce);params.set('flow',next.body.id);
  assert.equal((await h.call('/api/steam/callback?'+params,'GET',{},nextCookie)).status,401);
 }finally {h.db.close();}
});

test('cancelled requests cannot later publish and the pending-flow limit remains independent of legacy accounts',async()=>{
 const h=harness();try {
  const {flow,cookie}=await authorized(h,'cancelled');
  assert.equal((await h.call('/api/steam/cancel','POST',{id:flow.id,proof:'b'.repeat(64)})).status,401);
  assert.equal((await h.call('/api/steam/cancel','POST',{id:flow.id,proof:flow.proof})).body.state,'cancelled');
  assert.equal((await h.call('/api/steam/publish','POST',{id:flow.id},cookie)).status,409);
  assert.equal(h.db.prepare('SELECT COUNT(*) AS n FROM servers').get().n,0);
 }finally {h.db.close();}
});

test('Steam moderation blocks pending approvals and quotas still allow updating an existing listing',async()=>{
 const h=harness(),previous=process.env.STEAM_BLOCKED_IDS;try {
  const waiting=await authorized(h,'before-block');process.env.STEAM_BLOCKED_IDS='  '+steamId+' , 76561198000000001';
  assert.equal((await h.call('/api/steam/publish','POST',{id:waiting.flow.id},waiting.cookie)).status,403);
  delete process.env.STEAM_BLOCKED_IDS;
  const identities=[];
  for(let n=0;n<5;n++) {
   const hostId=randomUUID();identities.push(hostId);
   const next=await authorized(h,'quota-'+n,{hostId});assert.equal((await h.call('/api/steam/publish','POST',{id:next.flow.id},next.cookie)).status,200);
  }
  const extra=await authorized(h,'over-quota',{hostId:randomUUID()});assert.equal((await h.call('/api/steam/publish','POST',{id:extra.flow.id},extra.cookie)).status,429);
  const update=await authorized(h,'update-at-quota',{hostId:identities[0]});assert.equal((await h.call('/api/steam/publish','POST',{id:update.flow.id},update.cookie)).status,200);assert.equal(h.db.prepare('SELECT COUNT(*) AS n FROM servers').get().n,5);
 }finally {if(previous===undefined)delete process.env.STEAM_BLOCKED_IDS;else process.env.STEAM_BLOCKED_IDS=previous;h.db.close();}
});


test('relay publishing rejects unavailable communities and never stores a home address',async()=>{
 const disabled=harness();try {
  const rejected=await disabled.call('/api/steam/device','POST',{...draft,connectionMode:'relay'},'','47.1.2.3');
  assert.equal(rejected.status,503);
  assert.equal(disabled.db.prepare('SELECT COUNT(*) AS n FROM steam_publish_flows').get().n,0);
 }finally{disabled.db.close();}
 const h=harness(()=>true);try {
  // CGNAT/IPv6 sources can use the relay; they must not become public destinations.
  const start=await h.call('/api/steam/device','POST',{...draft,connectionMode:'relay'},'','2001:4860:4860::8888');
  assert.equal(start.status,201);
  const stored=h.db.prepare('SELECT * FROM steam_publish_flows WHERE id=?').get(start.body.id);
  assert(!JSON.stringify(stored).includes('2001:4860:4860::8888'));
  const {flow,cookie}=await authorized(h,'relay-publish',{connectionMode:'relay'});
  const result=await h.call('/api/steam/publish','POST',{id:flow.id},cookie);assert.equal(result.status,200);
  const data=h.get(result.body.serverId).data;
  assert.equal(data.connectionMode,'relay');assert.equal(data.address,'Relay pending');
  assert(!JSON.stringify(data).includes('8.8.8.8'));
 }finally{h.db.close();}
});
