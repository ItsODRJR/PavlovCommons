import test from 'node:test';
import assert from 'node:assert/strict';
import {DatabaseSync} from 'node:sqlite';
import {createHash,createHmac,randomUUID} from 'node:crypto';
import {mkdtempSync,writeFileSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {createRelayServices} from '../lib/relay.mjs';
import {nativeListings} from '../lib/discovery.mjs';
const hash=s=>createHash('sha256').update(s).digest('hex');
function harness() {
 const folder=mkdtempSync(join(tmpdir(),'commons-relay-test-')),cert=join(folder,'cert.pem');
 writeFileSync(cert,'-----BEGIN CERTIFICATE-----\nfixture public certificate\n-----END CERTIFICATE-----\n');
 const db=new DatabaseSync(':memory:');db.exec('CREATE TABLE servers(id TEXT PRIMARY KEY,owner TEXT,data TEXT);CREATE TABLE agents(server TEXT PRIMARY KEY,token TEXT,revoked INTEGER);');
 const get=id=>{const r=db.prepare('SELECT * FROM servers WHERE id=?').get(id);if(!r)throw Error('Missing fixture');return {...r,data:JSON.parse(r.data)};};
 const save=r=>db.prepare('UPDATE servers SET data=? WHERE id=?').run(JSON.stringify(r.data),r.id);
 const env={NODE_ENV:'test',RELAY_ENABLED:'1',RELAY_SIGNING_KEY:'c'.repeat(64),RELAY_CA_FILE:cert,RELAY_PUBLIC_IPV4:'8.8.8.8',RELAY_HOST:'8.8.8.8',RELAY_TLS_NAME:'commons-relay',RELAY_QUIC_PORT:'7000',RELAY_PORT_START:'22000',RELAY_CAPACITY:'2'};
 const relay=createRelayServices({db,get,save,env,listen:false});
 function add(mode='relay') {const id=randomUUID(),token='a'.repeat(64);db.prepare('INSERT INTO servers VALUES(?,?,?)').run(id,'fixture',JSON.stringify({name:'Server',connectionMode:mode,published:true,address:'47.1.2.3:17828',lastReport:Date.now(),hostRuntime:{running:true},telemetry:{relayState:'active'}}));db.prepare('INSERT INTO agents VALUES(?,?,0)').run(id,hash(token));return {id,token};}
 async function call(host,action,b={}) {let output;await relay.route({path:'/api/servers/'+host.id+'/'+action,method:'POST',b,req:{headers:{authorization:'Bearer '+host.token}},ip:'1.1.1.1',send:(status,body)=>output={status,body}});return output;}
 return {relay,db,get,save,env,add,call,close(){db.close();rmSync(folder,{recursive:true,force:true});}};
}
test('relay allocation is scoped, stable, private and bounded',async()=>{
 const h=harness();try {
  const a=h.add(),b=h.add();
  const first=(await h.call(a,'relay')).body,again=(await h.call(a,'relay')).body;
  assert.equal(first.gamePort,again.gamePort);assert.equal(first.statusPort,first.gamePort+400);
  assert.notEqual((await h.call(b,'relay')).body.gamePort,first.gamePort);
  assert(!JSON.stringify(first).includes(a.token));
  await assert.rejects(h.call({...a,token:'b'.repeat(64)},'relay'),/credential/);
  await assert.rejects(h.call(h.add(),'relay'),/full/);
  assert.equal(h.relay.decorate(a.id,h.get(a.id).data).address,'8.8.8.8:'+first.gamePort);
  assert.equal(h.relay.decorate(a.id,h.get(a.id).data).relayStatus,'unavailable');
  const rebuilt=createRelayServices({db:h.db,get:h.get,save:h.save,env:h.env,listen:false});
  let body;await rebuilt.route({path:'/api/servers/'+a.id+'/relay',method:'POST',req:{headers:{authorization:'Bearer '+a.token}},send:(s,b)=>body=b});
  assert.equal(body.gamePort,first.gamePort);
 }finally{h.close();}
});
test('private enrolled relay is independent of visibility; renewal, expiry, blocking, stop and revocation remain enforced',async()=>{
 const h=harness();try{
  const a=h.add(),r=h.get(a.id),steam='76561198000000000';r.data.published=false;r.data.ownerSteam={steamId:steam};
  r.data.hostAuthorization={steamId:steam,credentialHash:hash(a.token),expiresAt:Date.now()+3600000};h.save(r);
  const first=(await h.call(a,'relay')).body,runId=randomUUID(),request={ticket:first.ticket,runId,action:'ready'};
  h.relay.authorize(request);assert(h.relay.active(a.id));
  const renewed=(await h.call(a,'relay')).body;assert.equal(renewed.gamePort,first.gamePort);assert.notEqual(renewed.ticket,first.ticket);
  r.data.published=true;h.save(r);r.data.published=false;h.save(r);assert(h.relay.active(a.id));assert.equal((await h.call(a,'relay')).body.gamePort,first.gamePort);
  const rebuilt=createRelayServices({db:h.db,get:h.get,save:h.save,env:h.env,listen:false});assert.equal(rebuilt.authorize({...request,action:'authorize'}).serverId,a.id);
  assert.deepEqual(nativeListings([{...r.data,id:a.id,gameBuild:'update22',agentStatus:'reporting',gameStatus:'online',relayStatus:'active',address:'8.8.8.8:'+first.gamePort}],'update22'),[]);
  r.data.hostRuntime.running=false;h.save(r);await assert.rejects(h.call(a,'relay'),/stopped|Start/);assert.throws(()=>h.relay.authorize({...request,action:'ping'}),/stopped|Start/);assert(!h.relay.active(a.id));
  r.data.hostRuntime.running=true;r.data.lastReport=Date.now()-90001;h.save(r);await assert.rejects(h.call(a,'relay'),/stale/);
  r.data.lastReport=Date.now();r.data.hostAuthorization.expiresAt=Date.now()-1;h.save(r);await assert.rejects(h.call(a,'relay'),/expired/);assert.throws(()=>h.relay.authorize(request),/expired/);
  r.data.hostAuthorization.expiresAt=Date.now()+3600000;h.save(r);h.env.STEAM_BLOCKED_IDS=steam;await assert.rejects(h.call(a,'relay'),/Steam account/);assert.throws(()=>h.relay.authorize(request),/Steam account/);delete h.env.STEAM_BLOCKED_IDS;
  h.db.prepare('UPDATE agents SET revoked=1 WHERE server=?').run(a.id);await assert.rejects(h.call(a,'relay'),/credential/);assert.throws(()=>h.relay.authorize(request),/revoked/);
 }finally{h.close();}
});
test('historically Steam-approved hosts retain private relay after unpublishing without changing credentials',async()=>{
 const h=harness();try{
  const a=h.add(),r=h.get(a.id);r.data.published=false;r.data.ownerSteam={steamId:'76561198000000000'};r.data.publication={ownerSteam:r.data.ownerSteam};delete r.data.hostRuntime;h.save(r);
  const before=h.db.prepare('SELECT token FROM agents WHERE server=?').get(a.id).token;
  const lease=(await h.call(a,'relay')).body;assert(lease.ticket);assert.equal(h.get(a.id).data.published,false);assert.equal(h.get(a.id).data.hostAuthorization.legacyPublicEnrollment,true);assert.equal(h.db.prepare('SELECT token FROM agents WHERE server=?').get(a.id).token,before);
  const unapproved=h.add(),draft=h.get(unapproved.id);draft.data.published=false;draft.data.ownerSteam=r.data.ownerSteam;h.save(draft);
  await assert.rejects(h.call(unapproved,'relay'),/private Steam host setup/);
 }finally{h.close();}
});
test('signed sessions reject forged, stale and revoked credentials and isolate sessions',async()=>{
 const h=harness();try {
  const a=h.add(),ticket=(await h.call(a,'relay')).body.ticket,runId=randomUUID();
  const request={ticket,runId,action:'authorize'};
  assert.equal(h.relay.authorize(request).serverId,a.id);
  assert.throws(()=>h.relay.authorize({...request,ticket:ticket+'1'}),/rejected/);
  const payload=JSON.parse(Buffer.from(ticket.split('.')[0],'base64url'));
  for(const expiresAt of [Date.now()-1,Date.now()+999999]) {
   const raw=Buffer.from(JSON.stringify({...payload,expiresAt})).toString('base64url');
   const signed=raw+'.'+createHmac('sha256',Buffer.from(h.env.RELAY_SIGNING_KEY,'hex')).update(raw).digest('hex');
   assert.throws(()=>h.relay.authorize({...request,ticket:signed}),/expired/);
  }
  h.relay.authorize({...request,action:'ready'});assert(h.relay.active(a.id));
  assert.throws(()=>h.relay.authorize({...request,runId:randomUUID(),action:'ping'}),/replaced/);
  h.db.prepare('UPDATE agents SET token=? WHERE server=?').run(hash('b'.repeat(64)),a.id);
  assert.throws(()=>h.relay.authorize({...request,action:'ping'}),/revoked/);assert(!h.relay.active(a.id));
  h.db.prepare('UPDATE agents SET token=?,revoked=1 WHERE server=?').run(hash(a.token),a.id);
  assert.throws(()=>h.relay.authorize(request),/revoked/);
 }finally{h.close();}
});
test('direct mode remains explicit and unavailable relays never enter native discovery',async()=>{
 const h=harness();try {
  const a=h.add();await h.call(a,'connection',{mode:'direct',port:17828});
  assert.equal(h.get(a.id).data.address,'1.1.1.1:17828');
  await assert.rejects(h.call(a,'relay'),/Automatic relay/);
  await h.call(a,'connection',{mode:'relay'});assert.equal(h.get(a.id).data.address,'Relay pending');
  const listing={id:a.id,name:'Relay',published:true,gameBuild:'update22',agentStatus:'reporting',gameStatus:'online',address:'8.8.8.8:22000',connectionMode:'relay',relayStatus:'unavailable',telemetry:{source:'unknown'},rotation:[]};
  assert.deepEqual(nativeListings([listing],'update22'),[]);
  assert.equal(nativeListings([{...listing,relayStatus:'active'}],'update22').length,1);
 }finally{h.close();}
});
