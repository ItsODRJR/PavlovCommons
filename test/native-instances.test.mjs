import test from 'node:test';
import assert from 'node:assert/strict';
import {DatabaseSync} from 'node:sqlite';
import {createNativeSessionPilot} from '../lib/native-session-pilot.mjs';
import {createNativeWorkerPilot} from '../lib/native-worker-pilot.mjs';
import {nativeInstanceProfile} from '../lib/native-instance-profiles.mjs';
import {createUpdate22Adapter} from '../lib/native-update22-adapter.mjs';
const settings={bCompetitive:false,bHardcore:false,matchLength:9,matchType:'Normal',team0:[],team1:[],weaponFilter:'None'};
const token='a'.repeat(64),providerToken='b'.repeat(64),key='c'.repeat(64);
function fixture(build='update22'){
 const db=new DatabaseSync(':memory:');
 const coordinator=createNativeSessionPilot({db,pilotToken:token,build,allowUnverifiedNativeTrial:true,providers:[{id:'host-a',build,token:providerToken,maps:['datacenter'],modes:['SND','TDM'],regions:['America']}]});
 const adapter=createNativeWorkerPilot({coordinator,providerId:'host-a',providerToken,workerKey:key,address:'172.19.1.2',port:19320});
 const legacy=createUpdate22Adapter({coordinator,workers:[{id:'host-a',key,adapter}]});
 const request=(path,method='GET',body={})=>({path,method,body,headers:{authorization:'Bearer '+token},remoteAddress:'127.0.0.1'});
 return {db,coordinator,adapter,legacy,request};
}
test('instance profiles reject mixed builds, command text, duplicate identities and overlapping game/status ports',()=>{
 const p={version:1,build:'update22',clientPort:3140,workerPort:3141,instances:[{id:'first',address:'10.0.0.2',port:19320,maps:['datacenter'],modes:['TDM'],regions:['America']}]};
 assert.equal(nativeInstanceProfile(p).instances[0].build,'update22');
 for(const bad of [{...p,build:'unknown'},{...p,workerPort:3140},{...p,instances:[p.instances[0],p.instances[0]]},{...p,instances:[p.instances[0],{...p.instances[0],id:'second',port:19720}]},{...p,instances:[{...p.instances[0],address:'10.0.0.2;quit'}]}])assert.throws(()=>nativeInstanceProfile(bad));
});
test('session state and credentials stay isolated between the two original game builds',()=>{
 const a=fixture('update22'),b=fixture('update28');
 try{
  assert.throws(()=>createNativeSessionPilot({db:a.db,build:'update28',pilotToken:token}),/another game build/);
  const db=new DatabaseSync(':memory:');try{assert.throws(()=>createNativeSessionPilot({db,pilotToken:token,build:'update22',providers:[{id:'wrong',build:'update28',token:providerToken,maps:[],modes:[],regions:[]}]}),/does not match/);}finally{db.close();}
  const session=a.coordinator.route({...a.request('/sessions/v1/create','POST',{map:'datacenter',mode:'TDM',region:'America',settings})}).session;
  assert.throws(()=>b.coordinator.route(b.request('/sessions/v1/status','POST',{id:session.id})),/unavailable/);
 }finally{a.db.close();b.db.close();}
});
test('original Update 22 paths translate create, dispatch, actual readiness, join, reports and end',()=>{
 const h=fixture();try{
  const s=h.legacy.client(h.request('/v2/server/find/datacenter/TDM/America','POST',settings));
  assert.equal(h.legacy.client(h.request('/v1/server/find/status/'+s.id)).status,'PENDING');
  assert.throws(()=>h.legacy.worker(h.request('/v1/server/query/America/19320/'+'d'.repeat(64))),/authorization/);
  const assigned=h.legacy.worker(h.request('/v1/server/query/America/19320/'+key));assert.equal(assigned.result,'OK');assert.equal(assigned.id,s.id);assert.equal(assigned.mode,'TDM');
  assert.equal(h.legacy.client(h.request('/v1/server/find/status/'+s.id)).status,'FULFILLING');
  h.legacy.worker(h.request('/v1/server/ready/'+s.id+'/'+key));
  assert.equal(h.legacy.client(h.request('/v1/server/find/status/'+s.id)).gameSession,s.id);
  assert.equal(h.legacy.client(h.request('/v1/server/join/'+s.id+'/76561198000000000')).connectUrl,'open 172.19.1.2:19320?key='+assigned.key);
  assert.notEqual(assigned.key,key);
  assert.throws(()=>h.adapter.connectUrl('another-session',{legacySessionKey:true}),/readiness/);
  assert.equal(h.adapter.connectUrl(s.id),'open 172.19.1.2:19320');
  assert.equal(h.legacy.client(h.request('/v1/server/get/full/'+s.id)).map,'datacenter');
  h.legacy.worker(h.request('/v1/server/report/'+s.id+'/'+key+'/America/datacenter/Datacenter/TDM/1'));
  h.legacy.worker(h.request('/v1/server/terminate/'+s.id+'/'+key));
  assert.throws(()=>h.adapter.connectUrl(s.id,{legacySessionKey:true}),/readiness/);
  assert.throws(()=>h.legacy.client(h.request('/v1/server/find/status/'+s.id)),/ended/);
  assert.throws(()=>h.legacy.client(h.request('/v1/server/query/America/19320/'+key)),/Unknown/);
 }finally{h.db.close();}
});
test('two configurable instances receive only their supported mode and their own endpoint',()=>{
 const db=new DatabaseSync(':memory:');const p2='d'.repeat(64),k2='e'.repeat(64);
 const coordinator=createNativeSessionPilot({db,pilotToken:token,providers:[{id:'host-a',token:providerToken,maps:['datacenter'],modes:['TDM'],regions:['America']},{id:'host-b',token:p2,maps:['datacenter'],modes:['DM'],regions:['Europe']}],allowUnverifiedNativeTrial:true});
 const a=createNativeWorkerPilot({coordinator,providerId:'host-a',providerToken,workerKey:key,address:'10.0.0.2',port:19320});
 const b=createNativeWorkerPilot({coordinator,providerId:'host-b',providerToken:p2,workerKey:k2,address:'10.0.0.3',port:19330,regions:['Europe']});
 const create=(mode,region)=>coordinator.route({path:'/sessions/v1/create',method:'POST',body:{map:'datacenter',mode,region,settings},headers:{authorization:'Bearer '+token},remoteAddress:'127.0.0.1'}).session;
 const call=(worker,workerKey,body,path='dispatch')=>worker.route({path:'/sessions/v1/server/'+path,method:'POST',body,headers:{serverkey:workerKey},remoteAddress:'127.0.0.1'});
 try{
  const s1=create('TDM','America'),s2=create('DM','Europe');
  assert.equal(call(b,k2,{port:19330,region:'Europe'}).session.id,s2.id);assert.equal(call(a,key,{port:19320,region:'America'}).session.id,s1.id);
  assert.throws(()=>call(a,key,{id:s2.id,status:'Fullfilled'},'report'),/mismatch/);
  call(b,k2,{id:s2.id,status:'Fullfilled'},'report');assert.equal(b.connectUrl(s2.id),'open 10.0.0.3:19330');assert.throws(()=>a.connectUrl(s1.id),/readiness/);
 }finally{db.close();}
});

test('opt-in broad capabilities dispatch stock and Workshop selections without weakening strict profiles',()=>{
 const db=new DatabaseSync(':memory:');
 const profile=nativeInstanceProfile({version:1,build:'update22',clientPort:3140,workerPort:3141,instances:[{id:'wide',address:'10.0.0.2',port:19320,maps:['*'],modes:['*'],regions:['America']}]});
 const coordinator=createNativeSessionPilot({db,pilotToken:token,build:'update22',allowUnverifiedNativeTrial:true,providers:[{...profile.instances[0],token:providerToken}]});
 const adapter=createNativeWorkerPilot({coordinator,workerKey:key,providerToken,providerId:'wide',address:'10.0.0.2',port:19320});
 const legacy=createUpdate22Adapter({coordinator,workers:[{key,adapter}]});
 const request=(path,method='GET',body={})=>({path,method,body,headers:{authorization:'Bearer '+token},remoteAddress:'127.0.0.1'});
 try{
  for(const [map,mode] of [['sand','TDM'],['bridge','OITC'],['UGC1773275497','CUSTOM']]){
   const created=legacy.client(request('/v2/server/find/'+map+'/'+mode+'/America','POST',settings));
   const assigned=legacy.worker(request('/v1/server/query/America/19320/'+key));
   assert.equal(assigned.id,created.id);assert.equal(assigned.map,map);assert.equal(assigned.mode,mode);
   assert.throws(()=>legacy.client(request('/v1/server/join/'+created.id+'/76561198000000000')),/ready/);
   legacy.worker(request('/v1/server/ready/'+created.id+'/'+key));
   assert.equal(legacy.client(request('/v1/server/join/'+created.id+'/76561198000000000')).connectUrl,'open 10.0.0.2:19320?key='+assigned.key);
   legacy.worker(request('/v1/server/terminate/'+created.id+'/'+key));
  }
  for(const path of ['/v2/server/find/..%2Fsand/TDM/America','/v2/server/find/sand/DM%3Bquit/America'])assert.throws(()=>legacy.client(request(path,'POST',settings)),/Unsupported/);
  assert.throws(()=>legacy.client(request('/v2/server/find/sand/TDM/Europe','POST',settings)),/No pilot worker supports/);
 }finally{db.close();}
});
