// Control-plane fixtures only: these tests never start Pavlov or assert gameplay.
import test from 'node:test';
import assert from 'node:assert/strict';
import {DatabaseSync} from 'node:sqlite';
import {createNativeLobbyService} from '../lib/native-lobby-service.mjs';
import {nativeClientRequest} from '../lib/native-lobby-protocol.mjs';
const owner='76561198000000000',other='76561198000000001',third='76561198000000002';
const workerKey='b'.repeat(64),providerToken='c'.repeat(64),pilotKey='a'.repeat(64);
const installedStock={update22:'bridge containeryard datacenter hospital killhouse mainarea prisonbreak sand tutorial'.split(' '),update28:'bridge bunker containeryard datacenter datacenter_night foundation haguenau hospital industry industry_night killhouse odcontainers range sand sand_night santorini santorini_night siberia stanligrad stanligrad_night station station_night tutorial ww2range'.split(' ')};
const settings={bCompetitive:false,bHardcore:false,matchLength:9,matchType:'Normal',team0:[],team1:[],weaponFilter:'None'};
for(const build of ['update22','update28'])test(build+' idle warm preparation preserves exact revision gates and never grants readiness',()=>{
 const f=fixture(build,true);f.profile.onDemandWorkshop=true;
 const control=(action,body={})=>f.service.worker({path:'/_commons/runtime/'+action,method:'POST',headers:{serverkey:workerKey},body,remoteAddress:'127.0.0.1'});
 try{
  control('start');control('steam-ready',{connected:true});assert.throws(()=>f.worker('dispatch'));
  const id=f.service.request({steamId:owner,method:'POST',path:build==='update28'?'/sessions/v1/create':'/v2/server/find/UGC123/CUSTOM/America',body:build==='update28'?{map:'UGC123',mode:'CUSTOM',region:'America',settings}:settings,workshopManifestId:'456'}).lobbyId;
  assert.throws(()=>f.worker('dispatch'),e=>e.status===503);
  const warm=control('check',{warmPreparation:true});assert.equal(warm.restart,false);assert.deepEqual(warm.prepareInPlace,{id,map:'UGC123',manifestId:'456'});
  const proof={id,map:'UGC123',manifestId:'456',sha256:'f'.repeat(64)};
  for(const bad of [{map:'UGC999'},{manifestId:'789'},{sha256:'bad'},{id:'00000000-0000-0000-0000-000000000000'}])assert.throws(()=>control('content-staged',{...proof,...bad}),e=>e.status===409);
  assert.equal(control('content-staged',proof).accepted,true);assert.equal(control('content-staged',proof).accepted,true);
  assert.equal(control('check',{warmPreparation:true}).restart,false);
  assert.throws(()=>f.native(owner,'join',id),e=>e.status===409);
  f.worker('dispatch');f.worker('report',id);assert.equal(f.native(owner,'status',id).contentPreparation.state,'loading');
  assert.throws(()=>f.native(owner,'join',id),e=>e.status===409);
  assert.throws(()=>control('content-ready',{...proof,sha256:'e'.repeat(64)}),e=>e.status===409);
  control('content-ready',proof);assert.ok(f.native(owner,'join',id).native.connectUrl);
  assert.throws(()=>control('content-staged',{...proof,sha256:'e'.repeat(64)}),e=>e.status===409);
  control('stop');assert.equal(f.db.prepare('SELECT COUNT(*) AS n FROM lobby_staged').get().n,0);
 }finally{f.db.close();}
});
test('warm stock dispatch has a bounded polling grace before normal recycle fallback',()=>{
 const f=fixture('update28',true);
 const control=(action,body={})=>f.service.worker({path:'/_commons/runtime/'+action,method:'POST',headers:{serverkey:workerKey},body,remoteAddress:'127.0.0.1'});
 try{
  control('start');control('steam-ready',{connected:true});assert.throws(()=>f.worker('dispatch'));
  f.native(owner,'create');assert.equal(control('check',{warmPreparation:true}).restart,false);
  f.tick(10001);assert.equal(control('check',{warmPreparation:true}).restart,true);
 }finally{f.db.close();}
});
for(const build of ['update22','update28'])test(build+' startup stages expose elapsed time and heartbeat without granting readiness',()=>{
 const f=fixture(build,true);try{
  assert.throws(()=>f.worker('dispatch'));
  const id=f.native(owner,'create').lobbyId;
  const control=(stage,override={})=>f.service.worker({path:'/_commons/runtime/startup-progress',method:'POST',headers:{serverkey:workerKey},body:{id,stage,...override},remoteAddress:'127.0.0.1'});
  f.worker('dispatch');control('starting');f.tick(21000);
  let progress=f.native(owner,'status',id).serverPreparation;
  assert.equal(progress.stage,'starting');assert.equal(progress.elapsedSeconds,21);assert.equal(progress.heartbeatAgeSeconds,21);
  control('steam');f.tick(5000);progress=f.native(owner,'status',id).serverPreparation;
  assert.equal(progress.elapsedSeconds,26);assert.equal(progress.stageSeconds,5);assert.equal(progress.stage,'steam');
  assert.throws(()=>control('ready'),e=>e.status===400);
  assert.throws(()=>control('loading',{id:'00000000-0000-0000-0000-000000000000'}),e=>e.status===409);
  f.worker('report',id);assert.equal(f.native(owner,'status',id).serverPreparation.stage,'ready');
 }finally{f.db.close();}
});
for(const build of ['update22','update28'])test(build+' byte progress is exact-allocation scoped and cannot grant join readiness',()=>{
  const f=fixture(build,true);f.profile.onDemandWorkshop=true;
  try{
    assert.throws(()=>f.worker('dispatch'),e=>e.status===503);
    const v=f.service.request({steamId:owner,method:'POST',path:build==='update28'?'/sessions/v1/create':'/v2/server/find/UGC123/CUSTOM/America',body:build==='update28'?{map:'UGC123',mode:'CUSTOM',region:'America',settings}:settings,workshopManifestId:'456'});
    assert.throws(()=>f.worker('dispatch'),e=>e.status===503);
    const body={id:v.lobbyId,map:'UGC123',manifestId:'456',stage:'downloading',downloaded:64,total:100};
    const progress=change=>f.service.worker({path:'/_commons/runtime/content-progress',method:'POST',headers:{serverkey:workerKey},remoteAddress:'127.0.0.1',body:{...body,...change}});
    assert.equal(progress({}).accepted,true);
    assert.deepEqual(f.native(owner,'status',v.lobbyId).contentPreparation,{state:'downloading',message:'Preparing the selected Steam map on the community server.',downloaded:64,total:100});
    assert.throws(()=>f.native(owner,'join',v.lobbyId),e=>e.status===409);
    for(const bad of [{stage:'ready'},{downloaded:101},{total:0},{total:1073741825},{downloaded:NaN}])assert.throws(()=>progress(bad),e=>e.status===400);
    assert.throws(()=>progress({manifestId:'789'}),e=>e.status===409);
    assert.throws(()=>progress({map:'UGC124'}),e=>e.status===409);
    f.native(owner,'cancel',v.lobbyId);assert.throws(()=>progress({}),e=>e.status===409);
  }finally{f.db.close();}
});
for(const build of ['update22','update28'])test(build+' missing client map waits before dispatch, only its owner can release it, and abandoned preparation expires',()=>{
  const f=fixture(build,true);
  f.profile.onDemandWorkshop=true;
  const create=()=>f.service.request({steamId:owner,method:'POST',path:build==='update28'?'/sessions/v1/create':'/v2/server/find/UGC123/CUSTOM/America',body:build==='update28'?{map:'UGC123',mode:'CUSTOM',region:'America',settings}:settings,workshopManifestId:'456',clientContentReady:false});
  const ready=who=>f.service.request({steamId:who,method:build==='update28'?'POST':'GET',path:build==='update28'?'/sessions/v1/status':`/v1/server/find/status/${id}`,body:build==='update28'?{id}:{},clientContentReady:true});
  let id;
  try{
    assert.throws(()=>f.worker('dispatch'),e=>e.status===503);
    id=create().lobbyId;
    f.tick(91000);f.restart();
    // Pending downloads survive the ordinary queue deadline and a restart.
    assert.equal(f.native(owner,'status',id).lobbyId,id);
    assert.throws(()=>f.worker('dispatch'),e=>e.status===503);
    ready(other);
    assert.throws(()=>f.worker('dispatch'),e=>e.status===503);
    ready(owner);
    f.tick(80000);
    assert.equal(f.native(owner,'status',id).lobbyId,id);
    assert.equal(f.db.prepare('SELECT provider FROM native_pilot_sessions WHERE id=?').get(id).provider,null);
    assert.throws(()=>f.worker('dispatch'),e=>e.status===503); // Supervisor must still prepare the server package.
    assert.equal(f.db.prepare('SELECT provider FROM native_pilot_sessions WHERE id=?').get(id).provider,'one');
    f.native(owner,'cancel',id);
    // Clear the simulated runtime lifecycle before the next allocation.
    f.db.prepare('DELETE FROM lobby_worker_runtime').run();
    assert.throws(()=>f.worker('dispatch'),e=>e.status===503);
    id=create().lobbyId;
    f.tick(900001);
    assert.throws(()=>ready(owner),e=>e.status===410);
    assert.equal(f.service.health().active,0);
  }finally{f.db.close();}
});
function fixture(build='update28',broad=false){
  const db=new DatabaseSync(':memory:');db.exec('PRAGMA foreign_keys=ON');let time=100000;
  const profile={build,instances:[{id:'one',address:'8.8.8.8',port:19320,maps:['datacenter'],modes:['SND'],regions:['America'],enabled:true,workerKey,providerToken}]};
  if(broad){profile.allowBroadCapabilities=true;profile.stockMaps=installedStock[build];profile.instances[0].maps=['*'];profile.instances[0].modes=['*'];}
  let service=createNativeLobbyService({db,profile,pilotKey,now:()=>time});
  const native=(who,action,id)=>service.request({steamId:who,method:build==='update22'&&action!=='create'?'GET':'POST',path:build==='update28'?'/sessions/v1/'+action:action==='create'?'/v2/server/find/datacenter/SND/America':action==='join'?`/v1/server/join/${id}/${who}`:`/v1/server/find/${action}/${id}`,body:action==='create'?(build==='update22'?settings:{map:'datacenter',mode:'SND',region:'America',settings}):build==='update22'?{}:{id}});
  const worker=(action,id)=>service.worker({remoteAddress:'127.0.0.1',method:build==='update22'?'GET':'POST',headers:{serverkey:workerKey},path:build==='update22'?(action==='dispatch'?`/v1/server/query/America/19320/${workerKey}`:`/v1/server/ready/${id}/${workerKey}`):'/sessions/v1/server/'+action,body:action==='dispatch'?{region:'America',port:19320}:{id,status:'Fullfilled',progress:1}});
  return {db,profile,get service(){return service;},native,worker,tick:ms=>time+=ms,restart(){service=createNativeLobbyService({db,profile,pilotKey,now:()=>time});}};
}
for(const build of ['update22','update28'])test(build+' public Steam access, capacity, restart, expiry and reuse (simulated worker)',()=>{
  const f=fixture(build);try{
    assert.throws(()=>f.native(owner,'create'),e=>e.status===503);
    assert.throws(()=>f.worker('dispatch'),e=>e.status===503); // Authenticated idle worker, no queue.
    const created=f.native(owner,'create'),id=created.lobbyId;
    assert.throws(()=>f.native(owner,'create'),e=>e.status===429); // Physical capacity applies equally to every account.
    const queued=f.native(other,'create');assert.equal(queued.serverPreparation.stage,'waiting');
    assert.throws(()=>f.native(third,'create'),e=>e.status===429);
    f.native(other,'cancel',queued.lobbyId);
    assert.ok(f.native(other,'status',id).native);
    assert.throws(()=>f.native(other,'join',id),e=>e.status===409);
    assert.throws(()=>f.native(other,'cancel',id),e=>e.status===403);
    assert.throws(()=>f.native(owner,'join',id),e=>e.status===409);
    const assignment=f.worker('dispatch');assert.equal(assignment.session?.id||assignment.id,id);
    f.worker('report',id);
    assert.throws(()=>f.native(other,'cancel',id),e=>e.status===403);
    const connected=f.native(other,'join',id).native.connectUrl;
    assert.ok(connected.startsWith('open 8.8.8.8:19320'));
    if(build==='update22'){assert.ok(connected.includes('?key='));assert.ok(!connected.includes(workerKey));}
    f.restart();
    assert.throws(()=>f.native(owner,'join',id),e=>e.status===409); // Never guess worker readiness after restart.
    f.worker('report',id);
    assert.equal(f.native(other,'join',id).native.connectUrl,connected);
    f.tick(91000);f.service.health();
    assert.throws(()=>f.native(owner,'join',id),e=>e.status===410&&/stopped reporting/.test(e.message));
    assert.throws(()=>f.worker('dispatch'),e=>e.status===409);
    f.service.worker({path:'/_commons/runtime/start',method:'POST',headers:{serverkey:workerKey},body:{},remoteAddress:'127.0.0.1'});
    assert.throws(()=>f.worker('dispatch'),e=>e.status===503);
    const second=f.native(third,'create');assert.notEqual(second.lobbyId,id);
    f.worker('dispatch');f.worker('report',second.lobbyId);
    const joined=f.native(third,'join',second.lobbyId).native.connectUrl;
    assert.ok(joined.startsWith('open 8.8.8.8:19320'));
    if(build==='update22')assert.notEqual(joined,connected);
    assert.ok(f.native(other,'join',second.lobbyId).native.connectUrl);
  }finally{f.db.close();}
});
for(const build of ['update22','update28'])test(build+' broad selection preserves original IDs, separates preferences from America dispatch and recovers after failures (simulated SDK)',()=>{
  const f=fixture(build,true);
  const control=(action,body={})=>f.service.worker({path:'/_commons/runtime/'+action,method:'POST',headers:{serverkey:workerKey},body,remoteAddress:'127.0.0.1'});
  const create=(map,mode,region)=>f.service.request({steamId:owner,method:'POST',path:build==='update22'?`/v2/server/find/${map}/${mode}/${region}`:'/sessions/v1/create',body:build==='update22'?settings:{map,mode,region,settings}});
  const idle=()=>{control('start');assert.throws(()=>f.worker('dispatch'),e=>e.status===503);};
  try{
    for(const [map,mode,region] of [['datacenter','TDM','America'],['sand','DM','Europe'],['bridge','GUN','Asia-Pacific'],['datacenter','SND','Asia']]){
      idle();const created=create(map,mode,region),id=created.lobbyId;
      assert.equal(created.routing.hostingRegion,'America');assert.equal(created.routing.requestedRegion,region==='Asia'?'Asia-Pacific':region);assert.equal(created.routing.fallback,region!=='America');assert.equal(created.selectionVerified,false);
      const wire=f.worker('dispatch'),assignment=wire.session||wire;
      assert.equal(assignment.region,'America');assert.equal(assignment.map,map);assert.equal(assignment.mode,mode);assert.equal(assignment.requestedRegion,undefined);
      f.worker('report',id);f.restart();f.worker('report',id);
      assert.deepEqual(f.native(owner,'status',id).routing,created.routing);
      control('fail',{code:'worker_crash'});
      assert.throws(()=>f.native(owner,'status',id),e=>e.status===410&&/worker crashed/.test(e.message));
    }
    idle();assert.throws(()=>create('commons_missing_probe','DM','America'),e=>e.status===422&&/no substitute/i.test(e.message));
    assert.throws(()=>create('UGC1773275497','CUSTOM','Europe'),e=>e.status===422&&/matching Steam revision/.test(e.message));
    assert.equal(f.service.health().active,0);
    // A root-verified preinstalled receipt is supplied here only as a fixture.
    f.profile.workshopContent={UGC1773275497:{manifestId:'5120556982375226963',sha256:'d'.repeat(64)}};
    const workshop=create('UGC1773275497','CUSTOM','Europe');const wire=f.worker('dispatch');assert.equal((wire.session||wire).map,'UGC1773275497');
    control('fail',{code:'content_unavailable'});assert.throws(()=>f.native(owner,'status',workshop.lobbyId),e=>e.status===410&&/missing\/incompatible/.test(e.message));
    idle();const pending=create('datacenter','TDM','Europe');f.native(owner,'cancel',pending.lobbyId);assert.equal(f.service.health().active,0);
    const timeout=create('bridge','SND','Asia-Pacific');f.worker('dispatch');
    // Progress reports must not extend the absolute startup deadline forever.
    if(build==='update28')for(let n=0;n<11;n++){f.tick(10000);f.service.worker({path:'/sessions/v1/server/report',method:'POST',headers:{serverkey:workerKey},body:{id:timeout.lobbyId,status:'InProgress',progress:.5},remoteAddress:'127.0.0.1'});}
    f.tick(build==='update28'?10001:120001);
    assert.throws(()=>f.native(owner,'status',timeout.lobbyId),e=>e.status===410&&/startup timed out/.test(e.message));assert.equal(f.service.health().active,0);
    idle();assert.ok(create('sand','DM','America').lobbyId);
  }finally{f.db.close();}
});
test('broad capabilities never accept console/path injection, malformed Workshop IDs or forged regions',()=>{
  assert.equal(nativeClientRequest('update22','POST','/v2/server/find/CUSTOM/UGC1773275497/Europe',settings,owner).draft.map,'UGC1773275497');
  for(const change of [{map:'../datacenter'},{map:'UGC1;quit'},{map:'UGC0'},{map:'UGC01'},{map:'UGC18446744073709551616'},{mode:'SND;quit'},{mode:'../../DM'},{region:'Europe;quit'},{region:'__proto__'}]){
    assert.throws(()=>nativeClientRequest('update28','POST','/sessions/v1/create',{map:'datacenter',mode:'SND',region:'Europe',settings,...change},owner),e=>e.status===400);
  }
});
test('native routes reject worker administration, mixed builds, forged player IDs and invalid region selections',()=>{
  const id='12345678-1234-1234-1234-123456789012';
  for(const path of ['/sessions/v1/server/dispatch','/sessions/v1/server/report','/api/enroll','https://example.test'])assert.throws(()=>nativeClientRequest('update28','POST',path,{},owner));
  assert.throws(()=>nativeClientRequest('update22','GET',`/v1/server/join/${id}/${other}`,{},owner),e=>e.status===403);
  assert.throws(()=>nativeClientRequest('update28','POST','/sessions/v1/create',{map:'datacenter',mode:'SND',region:'Unknown',settings},owner),e=>e.status===400);
  assert.throws(()=>nativeClientRequest('update22','GET','/v1/server/query/America/19320/'+workerKey,{},owner),e=>e.status===404);
  assert.throws(()=>nativeClientRequest('update22','POST','/sessions/v1/create',{},owner),e=>e.status===404);
});
test('pending allocations expire and worker/profile identity is retained without credential changes',()=>{
  const f=fixture();try{
    assert.throws(()=>f.worker('dispatch'));
    const first=f.native(owner,'create');f.tick(91000);f.restart();
    assert.throws(()=>f.worker('dispatch'),e=>e.status===503);
    const second=f.native(owner,'create');assert.notEqual(second.lobbyId,first.lobbyId);
    f.worker('dispatch');f.worker('report',second.lobbyId);
    assert.ok(f.native(owner,'join',second.lobbyId).native.connectUrl.startsWith('open 8.8.8.8:19320'));
    const keyBefore=f.profile.instances[0].workerKey;
    f.restart();f.worker('report',second.lobbyId);assert.equal(f.profile.instances[0].workerKey,keyBefore);
  }finally{f.db.close();}
});
test('owned worker process restarts invalidate readiness and expired allocations require a fresh process',()=>{
  const f=fixture();const control=action=>f.service.worker({path:'/_commons/runtime/'+action,method:'POST',headers:{serverkey:workerKey},body:{},remoteAddress:'127.0.0.1'});
  try{
    control('start');assert.throws(()=>f.worker('dispatch'));
    f.tick(10000);assert.equal(control('check').restart,false);
    f.tick(10000);assert.equal(f.service.health().availableWorkers,1);
    const id=f.native(owner,'create').lobbyId;
    assert.equal(control('check').restart,true); // Fresh owned process picks up an idle SDK allocation.
    control('stop');control('start');assert.equal(control('check').restart,false);
    f.worker('dispatch');f.worker('report',id);
    const before=f.native(owner,'join',id).native.connectUrl;
    control('stop');assert.throws(()=>f.native(owner,'join',id),e=>e.status===409);
    control('start');f.worker('dispatch');f.worker('report',id);
    assert.equal(f.native(owner,'join',id).native.connectUrl,before);
    f.tick(91000);assert.equal(control('check').restart,true);
    assert.throws(()=>f.native(owner,'join',id),e=>e.status===410);
    control('start');assert.equal(control('check').restart,false);
    assert.equal(f.service.health().availableWorkers,0);
  }finally{f.db.close();}
});

for(const build of ['update22','update28'])test(build+' creator leave transfers control without stopping players; trusted zero closes empty lobby after grace',()=>{
 const f=fixture(build);
 const population=(id,count)=>f.service.worker({remoteAddress:'127.0.0.1',method:build==='update22'?'GET':'POST',headers:{serverkey:workerKey},path:build==='update22'?`/v1/server/report/${id}/${workerKey}/America/datacenter/Datacenter/SND/${count}`:'/sessions/v1/server/report',body:{id,playerCount:count}});
 try{
  assert.throws(()=>f.worker('dispatch'));const id=f.native(owner,'create').lobbyId;f.worker('dispatch');f.worker('report',id);
  f.native(owner,'join',id);f.native(other,'join',id);population(id,2);
  f.native(owner,'cancel',id);f.native(owner,'cancel',id);
  assert.equal(f.db.prepare("SELECT steam FROM lobby_members WHERE session=? AND role='owner'").get(id).steam,other);
  population(id,1);assert.ok(f.native(other,'status',id).native);
  population(id,0);f.tick(10000);assert.equal(f.service.health().active,1);
  population(id,1);f.tick(10000);assert.equal(f.service.health().active,1);
  population(id,0);f.tick(15001);assert.equal(f.service.health().active,0);
  assert.throws(()=>f.native(other,'status',id),e=>e.status===410&&/no players/.test(e.message));
  assert.equal(f.service.worker({path:'/_commons/runtime/check',method:'POST',headers:{serverkey:workerKey},body:{},remoteAddress:'127.0.0.1'}).restart,true);
 }finally{f.db.close();}
});
for(const build of ['update22','update28'])test(build+' unknown population never becomes zero and does not close an occupied-but-unmeasured match',()=>{
 const f=fixture(build);try{
  assert.throws(()=>f.worker('dispatch'));const id=f.native(owner,'create').lobbyId;f.worker('dispatch');f.worker('report',id);
  for(let n=0;n<14;n++){f.tick(10000);f.worker('report',id);}
  assert.equal(f.service.health().active,1);
  assert.equal(f.db.prepare('SELECT players FROM lobby_population WHERE session=?').get(id).players,null);
 }finally{f.db.close();}
});

test('new empty temporary lobby allows initial joins before closing, without affecting persistent listings',()=>{
 const f=fixture();try{
  assert.throws(()=>f.worker('dispatch'));const id=f.native(owner,'create').lobbyId;f.worker('dispatch');f.worker('report',id);
  const report=()=>f.service.worker({remoteAddress:'127.0.0.1',method:'POST',headers:{serverkey:workerKey},path:'/sessions/v1/server/report',body:{id,playerCount:0}});
  for(let n=0;n<11;n++){f.tick(10000);report();}
  assert.equal(f.service.health().active,1);f.tick(10001);assert.equal(f.service.health().active,0);
 }finally{f.db.close();}
});

test('fresh positive worker population renews a long-running temporary match',()=>{
 const f=fixture();try{
  assert.throws(()=>f.worker('dispatch'));const id=f.native(owner,'create').lobbyId;f.worker('dispatch');f.worker('report',id);
  for(let n=0;n<365;n++){
   f.tick(20000);f.service.worker({remoteAddress:'127.0.0.1',method:'POST',headers:{serverkey:workerKey},path:'/sessions/v1/server/report',body:{id,playerCount:1}});
  }
  assert.equal(f.service.health().active,1);
 }finally{f.db.close();}
});

// Exercise the complete client -> coordinator -> worker selection, including
// U22's mode-first path and uppercase map identifiers (not gameplay evidence).
for (const build of ['update22','update28']) test(build+' preserves map, mode and options across the selection matrix',()=>{
  for(const map of installedStock[build]) for(const mode of ['SND','TDM','DM','GUN','CUSTOM','TTT','WW2','KOTH','OITC','TANKTDM','ZOMBIES','HIDE','NEW_MODE']) for(const region of ['America','Europe','AsiaPacific']) {
    const f=fixture(build,true);
    try {
      assert.throws(()=>f.worker('dispatch'),e=>e.status===503);
      const options={...settings,bCompetitive:true,bHardcore:true,matchLength:25,matchType:'Normal',weaponFilter:'HandGunsOnly'};
      const created=f.service.request({steamId:owner,method:'POST',path:build==='update22'?`/v2/server/find/${mode}/${map.toUpperCase()}/${region}`:'/sessions/v1/create',body:build==='update22'?options:{map:map.toUpperCase(),mode,region,settings:options}});
      const response=f.worker('dispatch'),assignment=response.session||response;
      assert.equal(assignment.map,map);
      assert.equal(assignment.mode,mode);
      assert.equal(assignment.region,'America');
      assert.deepEqual(assignment.settings,options);
      assert.equal(created.selection.map,map);
      assert.equal(created.selection.mode,mode);
    } finally {f.db.close();}
  }
});

for(const build of ['update22','update28']) test(build+' one Steam account can create multiple lobbies when workers are free',()=>{
  const f=fixture(build);
  try {
    f.profile.instances.push({...f.profile.instances[0],id:'two',port:19321,workerKey:'d'.repeat(64),providerToken:'e'.repeat(64)});
    f.restart();
    assert.throws(()=>f.worker('dispatch'),e=>e.status===503);
    const first=f.native(owner,'create');
    const second=f.native(owner,'create');
    assert.notEqual(first.lobbyId,second.lobbyId);
    assert.equal(f.service.health().active,2);
    assert.throws(()=>f.native(owner,'create'),e=>e.status===429);
    assert.throws(()=>f.native(other,'cancel',first.lobbyId),e=>e.status===403);
    f.native(owner,'cancel',first.lobbyId);
    assert.ok(f.native(owner,'create').lobbyId);
  } finally { f.db.close(); }
});

for(const build of ['update22','update28'])test(build+' original 30-second SDK cadence tolerates jitter but silence still expires',()=>{
 const f=fixture(build);try{
  assert.throws(()=>f.worker('dispatch'));const id=f.native(owner,'create').lobbyId;f.worker('dispatch');f.worker('report',id);
  for(let n=0;n<3;n++){f.tick(31000);f.worker('report',id);assert.equal(f.service.health().active,1);}
  f.tick(89999);assert.equal(f.service.health().active,1);f.tick(1);assert.equal(f.service.health().active,0);
  assert.throws(()=>f.native(owner,'status',id),e=>e.status===410&&/stopped reporting/.test(e.message));
 }finally{f.db.close();}
});

test('original match options reject enum conversion failures instead of defaulting',()=>{
 for(const weaponFilter of ['None','HandGunsOnly','RiflesOnly','GrenadesOnly','KnivesOnly'])for(const matchType of ['Normal','NormalWithBots','Coop']){
  const options={...settings,weaponFilter,matchType};assert.deepEqual(nativeClientRequest('update28','POST','/sessions/v1/create',{map:'sand',mode:'DM',region:'America',settings:options},owner).draft.settings,options);
 }
 for(const change of [{weaponFilter:'Pistols'},{matchType:'Invented'}])assert.throws(()=>nativeClientRequest('update28','POST','/sessions/v1/create',{map:'sand',mode:'DM',region:'America',settings:{...settings,...change}},owner),e=>e.status===400&&/weapon filter/.test(e.message));
});

for(const build of ['update22','update28'])test(build+' on-demand revision is durable and joining waits for SDK plus owned content proof (simulated worker)',()=>{
 const f=fixture(build,true);f.profile.onDemandWorkshop=true;
 const control=(action,body={})=>f.service.worker({path:'/_commons/runtime/'+action,method:'POST',headers:{serverkey:workerKey},body,remoteAddress:'127.0.0.1'});
 const create=(revision='7518334559939523142')=>f.service.request({steamId:owner,method:'POST',path:build==='update22'?'/v2/server/find/CUSTOM/UGC1411741987/Europe':'/sessions/v1/create',body:build==='update22'?settings:{map:'UGC1411741987',mode:'CUSTOM',region:'Europe',settings},workshopManifestId:revision});
 try{
  assert.throws(()=>f.worker('dispatch'));
  for(const invalid of ['../123','0','18446744073709551616',123])assert.throws(()=>create(invalid),e=>e.status===400);
  const first=create(),id=first.lobbyId;assert.equal(first.contentPreparation.state,'queued');assert.throws(()=>f.worker('dispatch'),e=>e.status===503);
  assert.equal(control('check').restart,true);control('start');control('steam-ready',{connected:true});f.worker('dispatch');f.worker('report',id);
  assert.equal(first.selection.workshopManifestId,'7518334559939523142');
  assert.deepEqual(control('check').selection,{id,map:'UGC1411741987',manifestId:'7518334559939523142'});
  assert.equal(f.native(owner,'status',id).contentPreparation.state,'loading');let state=f.native(owner,'status',id).native;assert.equal(build==='update22'?state.status:state.session.status,build==='update22'?'FULFILLING':'InProgress');
  assert.throws(()=>f.native(other,'join',id),e=>e.status===409&&/preparing/.test(e.message));
  assert.throws(()=>control('content-ready',{id,manifestId:'1',sha256:'f'.repeat(64)}),e=>e.status===409);
  assert.equal(control('content-ready',{id,manifestId:'7518334559939523142',sha256:'f'.repeat(64)}).accepted,true);
  assert.ok(f.native(other,'join',id).native.connectUrl);assert.equal(f.native(owner,'status',id).contentPreparation.state,'ready');
  f.restart();f.worker('report',id);assert.ok(f.native(other,'join',id).native.connectUrl);
  control('start');control('steam-ready',{connected:true});f.worker('dispatch');f.worker('report',id);assert.throws(()=>f.native(owner,'join',id),e=>e.status===409);
  assert.equal(control('fail',{id:'00000000-0000-0000-0000-000000000000',code:'content_unavailable'}).accepted,false);
  assert.equal(f.service.health().active,1);control('fail',{id,code:'content_unavailable'});
  assert.throws(()=>f.native(owner,'status',id),e=>e.status===410);assert.equal(f.service.health().active,0);
  control('start');assert.throws(()=>f.worker('dispatch'));const second=create();assert.throws(()=>f.worker('dispatch'),e=>e.status===503);control('start');control('steam-ready',{connected:true});f.worker('dispatch');f.tick(120001);
  assert.throws(()=>f.native(owner,'status',second.lobbyId),e=>e.status===410&&/startup timed out/.test(e.message));
  assert.throws(()=>control('content-ready',{id:second.lobbyId,manifestId:'7518334559939523142',sha256:'f'.repeat(64)}),e=>e.status===409);
 }finally{f.db.close();}
});

test('Update 22 private dispatch waits for an observed Steam connection callback (simulated SDK)',async()=>{
 const f=fixture('update22',true);f.profile.onDemandWorkshop=true;
 const control=(action,body={})=>f.service.worker({path:'/_commons/runtime/'+action,method:'POST',headers:{serverkey:workerKey},body,remoteAddress:'127.0.0.1'});
 try{
  assert.throws(()=>f.worker('dispatch'));
  const created=f.service.request({steamId:owner,method:'POST',path:'/v2/server/find/CUSTOM/UGC1411741987/America',body:settings,workshopManifestId:'7518334559939523142'});
  assert.throws(()=>f.worker('dispatch'),e=>e.status===503);control('start');
  let settled=false;const pending=f.worker('dispatch');pending.then(()=>settled=true);
  await new Promise(r=>setTimeout(r,20));assert.equal(settled,false);
  control('steam-ready',{connected:true});assert.equal((await pending).id,created.lobbyId);
 }finally{f.db.close();}
});

for(const build of ['update22','update28']) test(build+' next Start releases only the creators freshly verified empty previous match',()=>{
 for(const count of [0,1,null]){
  const f=fixture(build,true);try{
   assert.throws(()=>f.worker('dispatch'));const id=f.native(owner,'create').lobbyId;f.worker('dispatch');f.worker('report',id);f.native(owner,'join',id);
   const report=players=>f.service.worker({remoteAddress:'127.0.0.1',method:build==='update22'?'GET':'POST',headers:{serverkey:workerKey},path:build==='update22'?`/v1/server/report/${id}/${workerKey}/America/datacenter/Datacenter/SND/${players}`:'/sessions/v1/server/report',body:{id,playerCount:players}});
   if(count!==null){report(1);report(count);}
   if(count===0){const queued=f.native(other,'create');f.native(other,'cancel',queued.lobbyId);assert.ok(f.native(owner,'create').lobbyId);assert.equal(f.db.prepare('SELECT status FROM native_pilot_sessions WHERE id=?').get(id).status,'Ended');}
   else{assert.ok(f.native(owner,'create').lobbyId);assert.equal(f.db.prepare('SELECT status FROM native_pilot_sessions WHERE id=?').get(id).status,'Fullfilled');}
  }finally{f.db.close();}
 }
});
test('unidentified custom map reports the missing Workshop ID before capacity',()=>{
 const f=fixture('update28',true);try{
  assert.throws(()=>f.worker('dispatch'));f.native(owner,'create');
  assert.throws(()=>f.service.request({steamId:owner,method:'POST',path:'/sessions/v1/create',body:{map:'Toolgun',mode:'CUSTOM',region:'America',settings}}),e=>e.status===422&&/Workshop item ID/.test(e.message));
 }finally{f.db.close();}
});

for(const build of ['update22','update28'])test(build+' cancelled empty unplayed match releases immediately, but stale/unknown counts and other members are protected',()=>{
 for(const scenario of ['empty','stale','unknown','other-member']){
  const f=fixture(build);try{
   assert.throws(()=>f.worker('dispatch'));const id=f.native(owner,'create').lobbyId;f.worker('dispatch');f.worker('report',id);
   if(scenario!=='unknown')f.db.prepare('UPDATE lobby_population SET players=0,reported=? WHERE session=?').run(100000,id);
   if(scenario==='stale'){f.tick(30001);f.db.prepare('UPDATE native_pilot_sessions SET reported=? WHERE id=?').run(130001,id);}
   if(scenario==='other-member')f.native(other,'join',id);
   f.native(owner,'cancel',id);f.native(owner,'cancel',id);
   assert.equal(f.db.prepare('SELECT status FROM native_pilot_sessions WHERE id=?').get(id).status,scenario==='empty'?'Ended':'Fullfilled');
  }finally{f.db.close();}
 }
});
for(const build of ['update22','update28'])test(build+' bounded waiting lobby dispatches after cancellation without stealing an occupied worker',()=>{
 const f=fixture(build);try{
  assert.throws(()=>f.worker('dispatch'));const first=f.native(owner,'create').lobbyId;f.worker('dispatch');f.worker('report',first);
  const next=f.native(other,'create').lobbyId;assert.equal(f.native(other,'status',next).serverPreparation.stage,'waiting');
  assert.throws(()=>f.native(third,'create'),e=>e.status===429);
  assert.throws(()=>f.native(other,'create'),e=>e.status===429);
  assert.throws(()=>f.native(other,'join',next),e=>e.status===409);
  assert.equal(f.db.prepare('SELECT provider FROM native_pilot_sessions WHERE id=?').get(next).provider,null);
  f.db.prepare('UPDATE lobby_population SET players=0,reported=? WHERE session=?').run(100000,first);
  f.native(owner,'cancel',first);
  f.service.worker({path:'/_commons/runtime/start',method:'POST',headers:{serverkey:workerKey},body:{},remoteAddress:'127.0.0.1'});
  const allocation=f.worker('dispatch');assert.equal(allocation.session?.id||allocation.id,next);
  f.native(other,'cancel',next);assert.equal(f.service.health().active,0);
 }finally{f.db.close();}
});
for(const build of ['update22','update28'])test(build+' next Start releases a fresh zero even when an earlier short visit missed population sampling',()=>{
 const f=fixture(build);try{
  assert.throws(()=>f.worker('dispatch'));const first=f.native(owner,'create').lobbyId;f.worker('dispatch');f.worker('report',first);
  f.db.prepare('UPDATE lobby_population SET players=0,reported=? WHERE session=?').run(100000,first);
  assert.ok(f.native(owner,'create').lobbyId);
  assert.equal(f.db.prepare('SELECT status FROM native_pilot_sessions WHERE id=?').get(first).status,'Ended');
 }finally{f.db.close();}
});

for(const build of ['update22','update28'])test(build+' queued cancellation and deadline never disturb the running match',()=>{
 const f=fixture(build);try{
  assert.throws(()=>f.worker('dispatch'));const first=f.native(owner,'create').lobbyId;f.worker('dispatch');f.worker('report',first);
  let next=f.native(other,'create').lobbyId;f.native(other,'cancel',next);f.native(other,'cancel',next);
  assert.equal(f.db.prepare('SELECT status FROM native_pilot_sessions WHERE id=?').get(first).status,'Fullfilled');
  next=f.native(other,'create').lobbyId;
  // Keep the original worker alive while the bounded waiting request expires.
  for(let i=0;i<4;i++){f.tick(25000);f.worker('report',first);}
  assert.throws(()=>f.native(other,'status',next),e=>e.status===410&&/deadline/.test(e.message));
  assert.equal(f.db.prepare('SELECT status FROM native_pilot_sessions WHERE id=?').get(first).status,'Fullfilled');
 }finally{f.db.close();}
});

for(const build of ['update22','update28'])test(build+' live pool growth retains ready joins, drains without evicting, and rejects unsafe reloads atomically',()=>{
 const f=fixture(build);try{
  assert.throws(()=>f.worker('dispatch'));const first=f.native(owner,'create').lobbyId;f.worker('dispatch');f.worker('report',first);
  const before=f.native(owner,'join',first).native.connectUrl;
  const next=structuredClone(f.profile);
  for(let n=2;n<=5;n++)next.instances.push({...next.instances[0],id:'slot-'+n,address:'8.8.4.'+n,workerKey:(n+10).toString(16).padStart(64,'0'),providerToken:(n+100).toString(16).padStart(64,'0')});
  next.pool={maxQueued:7,queueTimeoutSeconds:120};
  assert.equal(f.service.reconfigure(next).capacity,5);
  assert.equal(f.service.health().maxQueued,7);
  assert.equal(f.native(owner,'join',first).native.connectUrl,before); // No re-handshake or key change.
  const invalid=structuredClone(next);invalid.instances[0].port++;
  assert.throws(()=>f.service.reconfigure(invalid),/Drain active/);
  assert.equal(f.native(owner,'join',first).native.connectUrl,before);
  const badKey=structuredClone(next);badKey.instances[4].workerKey=badKey.instances[0].workerKey;
  assert.throws(()=>f.service.reconfigure(badKey),/distinct/);
  assert.equal(f.service.health().capacity,5);
  next.instances[0].draining=true;f.service.reconfigure(next);
  assert.equal(f.service.health().drainingWorkers,1);
  assert.equal(f.native(owner,'join',first).native.connectUrl,before);
  // New slots keep the original build's dispatch/report protocol and join endpoint.
  const w=next.instances[1];
  const dispatch=()=>f.service.worker({remoteAddress:'127.0.0.1',method:build==='update22'?'GET':'POST',headers:{serverkey:w.workerKey},path:build==='update22'?`/v1/server/query/America/${w.port}/${w.workerKey}`:'/sessions/v1/server/dispatch',body:{region:'America',port:w.port}});
  assert.throws(dispatch,e=>e.status===503);
  const second=f.native(other,'create').lobbyId;
  const assigned=dispatch();assert.equal(assigned.session?.id||assigned.id,second);
  f.service.worker({remoteAddress:'127.0.0.1',method:build==='update22'?'GET':'POST',headers:{serverkey:w.workerKey},path:build==='update22'?`/v1/server/ready/${second}/${w.workerKey}`:'/sessions/v1/server/report',body:{id:second,status:'Fullfilled',progress:1}});
  assert.match(f.native(other,'join',second).native.connectUrl,/8\.8\.4\.2:19320/);
  f.db.prepare("UPDATE native_pilot_sessions SET status='Ended',join_key=NULL WHERE id=?").run(first);
  f.service.worker({path:'/_commons/runtime/start',method:'POST',headers:{serverkey:workerKey},body:{},remoteAddress:'127.0.0.1'});
  assert.throws(()=>f.worker('dispatch'),e=>e.status===503); // Draining slot takes no new match.
  next.instances=next.instances.filter(i=>i.id!=='one');
  f.service.reconfigure(next);assert.equal(f.service.health().capacity,4);
  assert.throws(()=>f.worker('dispatch'),e=>e.status===401);
  assert.match(f.native(other,'join',second).native.connectUrl,/8\.8\.4\.2/);
 }finally{f.db.close();}
});
for(const build of ['update22','update28'])test(build+' configurable waiting policy applies without client changes',()=>{
 const f=fixture(build);try{
  assert.throws(()=>f.worker('dispatch'));
  const next=structuredClone(f.profile);next.pool={maxQueued:0,queueTimeoutSeconds:45};f.service.reconfigure(next);
  const id=f.native(owner,'create').lobbyId;f.worker('dispatch');f.worker('report',id);
  assert.throws(()=>f.native(other,'create'),e=>e.status===429);
  next.pool.maxQueued=2;f.service.reconfigure(next);
  const queued=f.native(other,'create').lobbyId;
  f.tick(25000);f.worker('report',id);f.tick(21000);
  assert.throws(()=>f.native(other,'status',queued),e=>e.status===410&&/deadline/.test(e.message));
  assert.equal(f.native(owner,'join',id).native.connectUrl.includes('8.8.8.8'),true);
 }finally{f.db.close();}
});
