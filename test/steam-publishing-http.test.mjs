import test from 'node:test';
import assert from 'node:assert/strict';
import {DatabaseSync} from 'node:sqlite';
import {createHash} from 'node:crypto';
import {mkdtempSync,writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {startDirectory,pause} from '../scripts/harness.mjs';
test('production Steam onboarding is accountless, origin checked, rate limited and never trusts a submitted public address',async()=>{
 const folder=mkdtempSync(join(tmpdir(),'commons-steam-http-')),dbPath=join(folder,'directory.sqlite');
 const host=await startDirectory(dbPath,100,0,{NODE_ENV:'production',PUBLIC_ORIGIN:'https://directory.example',COOKIE_SECURE:'1',TRUST_PROXY:'loopback',SIGNUP_ENABLED:'0',STEAM_WEB_API_KEY:''});
 const payload={hostId:'11111111-1111-4111-8111-111111111111',name:'Community test',gameBuild:'update28',port:17828,capacity:8,credentialHash:'a'.repeat(64),rotation:[],address:'127.0.0.1:22',steamId:'forged'};
 const request=(path,body,headers={})=>fetch(host.base+path,{method:'POST',headers:{'Content-Type':'application/json','X-Commons-Client-IP':'8.8.8.8',...headers},body:JSON.stringify(body),redirect:'manual'});
 try {
  assert.equal((await request('/api/signup',{email:'test@example.test',password:'long test password'})).status,403);
  assert.equal((await request('/api/steam/device',payload,{Origin:'https://evil.example'})).status,403);
  assert.equal((await request('/api/steam/device',payload,{'X-Commons-Client-IP':'192.168.1.1'})).status,400);
  const config=await (await fetch(host.base+'/api/steam/config')).json();assert.equal(config.steamPublishing,true);assert.equal(config.profileNames,false);
  const device=await request('/api/steam/device',payload);assert.equal(device.status,201);const flow=await device.json();
  const start=await fetch(host.base+'/api/steam/start?flow='+flow.id,{redirect:'manual'});assert.equal(start.status,303);assert.match(start.headers.get('Location'),/^https:\/\/steamcommunity\.com\/openid\/login\?/);
  assert.match(start.headers.get('Set-Cookie'),/HttpOnly; SameSite=Lax; Path=\/api\/steam; Max-Age=600; Secure/);
  const cookie=start.headers.get('Set-Cookie').split(';')[0];
  const preview=await (await fetch(host.base+'/api/steam/preview?flow='+flow.id,{headers:{Cookie:cookie}})).json();assert.equal(preview.address,'8.8.8.8:17828');assert.equal(preview.ownerSteam,null);
  assert.equal((await request('/api/steam/publish',{id:flow.id},{Cookie:cookie})).status,409);
  assert.equal((await request('/api/steam/poll',{id:flow.id,proof:'b'.repeat(64)})).status,401);
  for(let n=0;n<4;n++)await request('/api/steam/device',payload);
  assert.equal((await request('/api/steam/device',payload)).status,429);
  const db=new DatabaseSync(dbPath);assert.equal(db.prepare('SELECT COUNT(*) AS n FROM users').get().n,0);assert.equal(db.prepare('SELECT COUNT(*) AS n FROM servers').get().n,0);db.close();
 }finally {await host.stop();}
});
test('private enrolled host stays out of real HTTP discovery and stopped/expired/revoked hosts cannot lease relay',async()=>{
 const folder=mkdtempSync(join(tmpdir(),'commons-private-relay-http-')),dbPath=join(folder,'directory.sqlite'),cert=join(folder,'cert.pem');
 writeFileSync(cert,'-----BEGIN CERTIFICATE-----\nfixture certificate, no TLS transport in this HTTP test\n-----END CERTIFICATE-----');
 const host=await startDirectory(dbPath,100,0,{RELAY_ENABLED:'1',RELAY_PUBLIC_IPV4:'8.8.8.8',RELAY_HOST:'8.8.8.8',RELAY_QUIC_PORT:'7000',RELAY_TLS_NAME:'fixture',RELAY_CA_FILE:cert,RELAY_SIGNING_KEY:'c'.repeat(64),RELAY_AUTH_PORT:'0',RELAY_CAPACITY:'2'});
 const token='a'.repeat(64),hash=createHash('sha256').update(token).digest('hex'),id='11111111-1111-4111-8111-111111111111';
 const data={name:'Private fixture',connectionMode:'relay',published:false,address:'Relay pending',gameBuild:'update22',rotation:[],lastReport:null,telemetry:{source:'unknown',gameStatus:'unknown'},ownerSteam:{steamId:'76561198000000000'},hostAuthorization:{steamId:'76561198000000000',credentialHash:hash,expiresAt:Date.now()+3600000}};
 const db=new DatabaseSync(dbPath);db.prepare('INSERT INTO servers VALUES(?,?,?)').run(id,'steam:76561198000000000',JSON.stringify(data));db.prepare('INSERT INTO agents VALUES(?,?,NULL,0,0)').run(id,hash);
 const post=(route,b={})=>fetch(host.base+route,{method:'POST',headers:{'Content-Type':'application/json',Authorization:'Bearer '+token},body:JSON.stringify(b)});
 const heartbeat=running=>post('/api/servers/'+id+'/heartbeat',{source:'unknown',gameStatus:running?'unknown':'offline',hostRunning:running,currentMap:null,players:null,build:null});
 try{
  assert.equal((await post('/api/servers/'+id+'/relay')).status,409);
  assert.equal((await heartbeat(true)).status,200);
  const first=await (await post('/api/servers/'+id+'/relay')).json();assert(first.ticket);
  assert.equal((await (await post('/api/servers/'+id+'/relay')).json()).gamePort,first.gamePort);
  assert.equal((await fetch(host.base+'/api/servers/'+id)).status,404);assert.deepEqual(await (await fetch(host.base+'/api/servers')).json(),[]);
  assert.deepEqual((await (await fetch(host.base+'/v1/servers?build=update22')).json()).servers,[]);
  data.published=true;db.prepare('UPDATE servers SET data=? WHERE id=?').run(JSON.stringify({...JSON.parse(db.prepare('SELECT data FROM servers WHERE id=?').get(id).data),published:true}),id);
  const publicView=await (await fetch(host.base+'/api/servers/'+id)).json();assert.equal(publicView.hostAuthorization,undefined);assert.equal(publicView.hostRuntime,undefined);assert(!JSON.stringify(publicView).includes(hash));
  assert.equal((await post('/api/steam/unpublish',{serverId:id})).status,200);assert.equal((await post('/api/servers/'+id+'/relay')).status,200);
  assert.equal((await heartbeat(false)).status,200);assert.equal((await post('/api/servers/'+id+'/relay')).status,409);
  await heartbeat(true);const stored=JSON.parse(db.prepare('SELECT data FROM servers WHERE id=?').get(id).data);stored.hostAuthorization.expiresAt=0;db.prepare('UPDATE servers SET data=? WHERE id=?').run(JSON.stringify(stored),id);
  assert.equal((await post('/api/servers/'+id+'/relay')).status,401);
  stored.hostAuthorization.expiresAt=Date.now()+3600000;db.prepare('UPDATE servers SET data=? WHERE id=?').run(JSON.stringify(stored),id);
  assert.equal((await post('/api/steam/revoke',{serverId:id})).status,200);
  assert.equal(db.prepare('SELECT revoked FROM agents WHERE server=?').get(id).revoked,1);
  assert.equal((await post('/api/servers/'+id+'/relay')).status,401);
 }finally{db.close();await host.stop();}
});
test('authenticated Steam-host reports retain identity and rotation while updating the observed public address and expiring to unknown',async()=>{
 const folder=mkdtempSync(join(tmpdir(),'commons-steam-report-')),dbPath=join(folder,'directory.sqlite');
 const host=await startDirectory(dbPath,100,0,{TRUST_PROXY:'loopback'});
 const token='a'.repeat(64),hash=createHash('sha256').update(token).digest('hex');const id='steam-host-fixture';
 const rotation=[{id:'1773275497',title:'ttt_town',mode:'CUSTOM',contentId:'5120556982375226963'}];
 const data={name:'Steam host',address:'8.8.8.8:17822',gameBuild:'update22',published:true,region:'unknown',capacity:8,ownerSteam:{steamId:'76561198000000000',displayName:'Verified name'},reachability:{status:'unverified'},rotation,lastReport:null,telemetry:{source:'unknown',gameStatus:'unknown',players:null,currentMap:null,build:null}};
 const db=new DatabaseSync(dbPath);db.prepare('INSERT INTO servers VALUES(?,?,?)').run(id,'steam:76561198000000000',JSON.stringify(data));db.prepare('INSERT INTO agents VALUES(?,?,NULL,0,0)').run(id,hash);
 try {
  const r=await fetch(host.base+'/api/servers/'+id+'/heartbeat',{method:'POST',headers:{'Content-Type':'application/json',Authorization:'Bearer '+token,'X-Commons-Client-IP':'1.1.1.1'},body:JSON.stringify({source:'unknown',gameStatus:'unknown',players:null,currentMap:null,build:null,port:17828})});assert.equal(r.status,200);
  const listing=await (await fetch(host.base+'/api/servers/'+id)).json();assert.equal(listing.address,'1.1.1.1:17828');assert.equal(listing.id,id);assert.deepEqual(listing.rotation,rotation);assert.equal(listing.gameStatus,'unknown');assert.equal(listing.telemetry.players,null);assert.equal(listing.reachability.status,'unverified');assert.equal(db.prepare('SELECT token FROM agents WHERE server=?').get(id).token,hash);
  await pause(130);assert.equal((await (await fetch(host.base+'/api/servers/'+id)).json()).agentStatus,'timed out');
 }finally {db.close();await host.stop();}
});
