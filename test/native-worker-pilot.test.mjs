import test from 'node:test';
import assert from 'node:assert/strict';
import {DatabaseSync} from 'node:sqlite';
import {createNativeSessionPilot} from '../lib/native-session-pilot.mjs';
import {createNativeWorkerPilot} from '../lib/native-worker-pilot.mjs';

test('original worker reports are scoped, partial, and cannot announce readiness before the actual report',()=>{
  const db=new DatabaseSync(':memory:'),pilotToken='a'.repeat(64),providerToken='b'.repeat(64),workerKey='c'.repeat(64);
  const coordinator=createNativeSessionPilot({db,pilotToken,allowUnverifiedNativeTrial:true,providers:[{id:'pilot-provider',token:providerToken,maps:['datacenter'],modes:['SND','TDM'],regions:['America']}]});
  const worker=createNativeWorkerPilot({coordinator,providerToken,workerKey,address:'172.19.1.2',port:19280});
  assert.throws(()=>createNativeWorkerPilot({coordinator,providerToken,workerKey,address:'172.19.1.2;quit',port:19280}),/configuration/);
  const client=(path,body)=>coordinator.route({path:'/sessions/v1/'+path,method:'POST',body,headers:{authorization:'Bearer '+pilotToken},remoteAddress:'127.0.0.1'});
  const call=(path,body,extra={})=>worker.route({path:'/sessions/v1/server/'+path,method:'POST',body,headers:{serverkey:workerKey},remoteAddress:'127.0.0.1',...extra});
  try {
    assert.throws(()=>call('dispatch',{port:19280,region:'America'}),/queued/);
    const {session}=client('create',{map:'datacenter',mode:'SND',region:'America',settings:{bCompetitive:false,bHardcore:false,matchLength:9,matchType:'Normal',team0:[],team1:[],weaponFilter:'None'}});
    assert.throws(()=>call('dispatch',{port:19280,region:'America'},{headers:{serverkey:'forged'}}),/authorization/);
    assert.throws(()=>call('dispatch',{port:7777,region:'America'}),/endpoint/);
    call('dispatch',{port:19280,region:'America'});
    assert.throws(()=>worker.connectUrl(session.id),/readiness/);
    call('report',{id:session.id}); // The stock worker first reports only its ID.
    assert.equal(client('status',{id:session.id}).session.status,'Dispatching');
    assert.throws(()=>call('report',{id:'another',status:'Fullfilled'}),/mismatch/);
    call('report',{id:session.id,status:'Fullfilled',playerCount:0,maxPlayerCount:10});
    assert.equal(worker.connectUrl(session.id),'open 172.19.1.2:19280');
    call('report',{id:session.id,playerCount:1,maxPlayerCount:10});
    assert.equal(client('status',{id:session.id}).session.status,'Fullfilled');
    const resumed=createNativeWorkerPilot({coordinator,providerToken,workerKey,address:'172.19.1.2',port:19280});
    resumed.route({path:'/sessions/v1/server/report',method:'POST',body:{id:session.id,playerCount:1,maxPlayerCount:10},headers:{serverkey:workerKey},remoteAddress:'127.0.0.1'});
    assert.equal(resumed.connectUrl(session.id),'open 172.19.1.2:19280');
    client('cancel',{id:session.id});
    assert.equal(client('status',{id:session.id}).session.status,'Fullfilled');
    call('report',{id:session.id,status:'Ended',playerCount:0,maxPlayerCount:10});
    const second=client('create',{map:'datacenter',mode:'TDM',region:'America',settings:{bCompetitive:false,bHardcore:false,matchLength:9,matchType:'Normal',team0:[],team1:[],weaponFilter:'None'}}).session;
    assert.equal(call('dispatch',{port:19280,region:'America'}).session.mode,'TDM');
    assert.throws(()=>worker.connectUrl(second.id),/readiness/);
    assert.throws(()=>call('report',{id:session.id,status:'Fullfilled'}),/mismatch/);
    call('report',{id:second.id,status:'Fullfilled',playerCount:0,maxPlayerCount:10});
    assert.equal(worker.connectUrl(second.id),'open 172.19.1.2:19280');
  }finally{db.close();}
});
