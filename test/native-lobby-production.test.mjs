// Control-plane fixtures only: these tests never start Pavlov or assert gameplay.
import test from 'node:test';
import assert from 'node:assert/strict';
import {DatabaseSync} from 'node:sqlite';
import {createNativeLobbyService} from '../lib/native-lobby-service.mjs';
import {nativeClientRequest} from '../lib/native-lobby-protocol.mjs';
const owner='76561198000000000',other='76561198000000001',third='76561198000000002';
const workerKey='b'.repeat(64),providerToken='c'.repeat(64),pilotKey='a'.repeat(64);
const settings={bCompetitive:false,bHardcore:false,matchLength:9,matchType:'Normal',team0:[],team1:[],weaponFilter:'None'};
function fixture(build='update28'){
  const db=new DatabaseSync(':memory:');db.exec('PRAGMA foreign_keys=ON');let time=100000;
  const profile={build,instances:[{id:'one',address:'8.8.8.8',port:19320,maps:['datacenter'],modes:['SND'],regions:['America'],enabled:true,workerKey,providerToken}]};
  let service=createNativeLobbyService({db,profile,pilotKey,now:()=>time});
  const native=(who,action,id)=>service.request({steamId:who,method:build==='update22'&&action!=='create'?'GET':'POST',path:build==='update28'?'/sessions/v1/'+action:action==='create'?'/v2/server/find/datacenter/SND/America':action==='join'?`/v1/server/join/${id}/${who}`:`/v1/server/find/${action}/${id}`,body:action==='create'?(build==='update22'?settings:{map:'datacenter',mode:'SND',region:'America',settings}):build==='update22'?{}:{id}});
  const worker=(action,id)=>service.worker({remoteAddress:'127.0.0.1',method:build==='update22'?'GET':'POST',headers:{serverkey:workerKey},path:build==='update22'?(action==='dispatch'?`/v1/server/query/America/19320/${workerKey}`:`/v1/server/ready/${id}/${workerKey}`):'/sessions/v1/server/'+action,body:action==='dispatch'?{region:'America',port:19320}:{id,status:'Fullfilled',progress:1}});
  return {db,profile,get service(){return service;},native,worker,tick:ms=>time+=ms,restart(){service=createNativeLobbyService({db,profile,pilotKey,now:()=>time});}};
}
for(const build of ['update22','update28'])test(build+' production authorization, invites, capacity, restart, expiry and reuse (simulated worker)',()=>{
  const f=fixture(build);try{
    assert.throws(()=>f.native(owner,'create'),e=>e.status===503);
    assert.throws(()=>f.worker('dispatch'),e=>e.status===503); // Authenticated idle worker, no queue.
    const created=f.native(owner,'create'),id=created.lobbyId;
    assert.throws(()=>f.native(owner,'create'),e=>e.status===409);
    assert.throws(()=>f.native(other,'create'),e=>e.status===429);
    for(const action of ['status','join','cancel'])assert.throws(()=>f.native(other,action,id),e=>e.status===403);
    assert.throws(()=>f.native(owner,'join',id),e=>e.status===409);
    const assignment=f.worker('dispatch');assert.equal(assignment.session?.id||assignment.id,id);
    f.worker('report',id);
    const invitation=f.service.invite({steamId:owner,sessionId:id});
    assert.equal(f.service.redeem({steamId:other,invite:invitation.invite}).lobbyId,id);
    assert.throws(()=>f.service.redeem({steamId:third,invite:invitation.invite}),e=>e.status===401);
    assert.throws(()=>f.native(other,'cancel',id),e=>e.status===403);
    const connected=f.native(other,'join',id).native.connectUrl;
    assert.ok(connected.startsWith('open 8.8.8.8:19320'));
    if(build==='update22'){assert.ok(connected.includes('?key='));assert.ok(!connected.includes(workerKey));}
    f.restart();
    assert.throws(()=>f.native(owner,'join',id),e=>e.status===409); // Never guess worker readiness after restart.
    f.worker('report',id);
    assert.equal(f.native(other,'join',id).native.connectUrl,connected);
    f.tick(31000);f.service.health();
    assert.throws(()=>f.native(owner,'join',id),e=>e.status===409);
    assert.throws(()=>f.worker('dispatch'),e=>e.status===409);
    f.service.worker({path:'/_commons/runtime/start',method:'POST',headers:{serverkey:workerKey},body:{},remoteAddress:'127.0.0.1'});
    assert.throws(()=>f.worker('dispatch'),e=>e.status===503);
    const second=f.native(third,'create');assert.notEqual(second.lobbyId,id);
    f.worker('dispatch');f.worker('report',second.lobbyId);
    const joined=f.native(third,'join',second.lobbyId).native.connectUrl;
    assert.ok(joined.startsWith('open 8.8.8.8:19320'));
    if(build==='update22')assert.notEqual(joined,connected);
    assert.throws(()=>f.native(other,'join',second.lobbyId),e=>e.status===403);
  }finally{f.db.close();}
});
test('native routes reject worker administration, mixed builds, forged player IDs and non-America selections',()=>{
  const id='12345678-1234-1234-1234-123456789012';
  for(const path of ['/sessions/v1/server/dispatch','/sessions/v1/server/report','/api/enroll','https://example.test'])assert.throws(()=>nativeClientRequest('update28','POST',path,{},owner));
  assert.throws(()=>nativeClientRequest('update22','GET',`/v1/server/join/${id}/${other}`,{},owner),e=>e.status===403);
  assert.throws(()=>nativeClientRequest('update28','POST','/sessions/v1/create',{map:'datacenter',mode:'SND',region:'Europe',settings},owner),e=>e.status===409);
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
    f.tick(31000);assert.equal(control('check').restart,true);
    assert.throws(()=>f.native(owner,'join',id),e=>e.status===409);
    control('start');assert.equal(control('check').restart,false);
    assert.equal(f.service.health().availableWorkers,0);
  }finally{f.db.close();}
});
