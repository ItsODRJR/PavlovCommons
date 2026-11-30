import test from 'node:test';
import assert from 'node:assert/strict';
import {DatabaseSync} from 'node:sqlite';
import {createNativeSessionPilot,nativeDraft} from '../lib/native-session-pilot.mjs';
const draft={map:'Datacenter',mode:'SND',region:'America',settings:{bCompetitive:false,bHardcore:false,matchLength:9,matchType:'Normal',team0:[],team1:[],weaponFilter:'None'}};
const clientToken='a'.repeat(64),providerToken='b'.repeat(64);
function fixture(options={}) {
  const db=new DatabaseSync(':memory:');let time=1000000;
  const config={db,pilotToken:clientToken,providers:[{id:'one',token:providerToken,maps:['datacenter'],modes:['SND'],regions:['America']}],now:()=>time,...options};
  const broker=createNativeSessionPilot(config);
  const call=(path,body={},provider=false)=>broker.route({path:'/sessions/v1/'+path,method:'POST',body,remoteAddress:'127.0.0.1',headers:{authorization:'Bearer '+(provider?providerToken:clientToken),...(provider?{'x-commons-provider':'one'}:{})}});
  return {db,call,config,broker,tick:n=>time+=n};
}
test('native captured request shape is bounded and unknown identity formats remain gated',()=>{
  assert.equal(nativeDraft(draft).map,'datacenter');
  assert.equal(nativeDraft({...draft,map:'UGC1773275497'}).map,'UGC1773275497');
  for(const bad of [{...draft,map:'../other'},{...draft,mode:'SND;cmd'},{...draft,settings:{...draft.settings,team0:['unverified-player']}},{...draft,settings:{...draft.settings,command:'exec'}},{...draft,steamId:'claimed-owner'}])assert.throws(()=>nativeDraft(bad));
});
test('real queue records stay Pending without a provider; private assignment keys never leak',()=>{
  const h=fixture();try {
    const created=h.call('create',draft);assert.equal(created.session.status,'Pending');
    const assignment=h.call('server/dispatch',{},true);assert.equal(assignment.session.id,created.session.id);
    assert.equal(assignment.session.map,'datacenter');assert.equal(assignment.session.settings.matchLength,9);
    const status=h.call('status',{id:created.session.id});assert.equal(status.session.status,'Dispatching');
    assert(!JSON.stringify(status).includes(assignment.session.key));
    h.call('server/report',{id:created.session.id,dispatchKey:assignment.session.key,status:'InProgress',progress:0.4,source:'simulator'},true);
    assert.equal(h.call('status',{id:created.session.id}).session.progress,0.4);
    assert.throws(()=>h.call('server/report',{id:created.session.id,dispatchKey:assignment.session.key,status:'Fullfilled',progress:1,joinKey:'unverified-key'},true),/unverified/);
  }finally{h.db.close();}
});
test('provider reconnects retain one assignment and one listing after coordinator recreation',()=>{
  const h=fixture();try {
    const a=h.call('create',draft),b=h.call('create',draft),first=h.call('server/dispatch',{},true);
    const again=h.call('server/dispatch',{},true);assert.deepEqual(first,again);assert.notEqual(first.session.id,b.session.id);
    const restarted=createNativeSessionPilot(h.config);
    const restored=restarted.route({path:'/sessions/v1/server/dispatch',method:'POST',body:{},remoteAddress:'127.0.0.1',headers:{authorization:'Bearer '+providerToken,'x-commons-provider':'one'}});
    assert.equal(restored.session.id,a.session.id);assert.equal(restored.session.key,first.session.key);
  }finally{h.db.close();}
});
test('authorization, scope, capacity, remote access and expired observations fail closed',()=>{
  const h=fixture();try {
    for(const remoteAddress of ['8.8.8.8','192.168.1.2'])assert.throws(()=>h.broker.route({path:'/sessions/v1/create',method:'POST',body:draft,remoteAddress,headers:{authorization:'Bearer '+clientToken}}),/loopback/);
    assert.throws(()=>h.broker.route({path:'/sessions/v1/create',method:'POST',body:draft,remoteAddress:'127.0.0.1',headers:{}}),/authorization/);
    const a=h.call('create',draft);h.call('create',draft);h.call('create',draft);h.call('create',draft);
    assert.throws(()=>h.call('create',draft),/full/);
    const p=h.call('server/dispatch',{},true);
    assert.throws(()=>h.call('server/report',{id:a.session.id,dispatchKey:'forged',status:'InProgress',progress:0},true),/credential/);
    h.tick(30001);assert.equal(h.call('status',{id:p.session.id}).session.status,'Ended');
    h.tick(60000);assert.equal(h.call('status',{id:a.session.id}).session.status,'Ended');
    assert.equal(h.call('create',draft).session.status,'Pending');
  }finally{h.db.close();}
});
test('cancel is idempotent for waiting sessions and does not kill an established match',()=>{
  const h=fixture({wireVerified:true});try {
    const a=h.call('create',draft);assert.equal(h.call('cancel',{id:a.session.id}).session.status,'Ended');
    assert.equal(h.call('cancel',{id:a.session.id}).session.status,'Ended');
    const b=h.call('create',draft),p=h.call('server/dispatch',{},true);
    h.call('server/report',{id:b.session.id,dispatchKey:p.session.key,status:'Fullfilled',progress:1,joinKey:'SIMULATED-JOIN-KEY',source:'simulator'},true);
    assert.equal(h.call('join',{id:b.session.id}).session.key,'SIMULATED-JOIN-KEY');
    assert.equal(h.call('cancel',{id:b.session.id}).session.status,'Fullfilled');
  }finally{h.db.close();}
});

test('unsupported selections fail before queuing and an ended match releases the worker for a different mode',()=>{
  const h=fixture({providers:[{id:'one',token:providerToken,maps:['datacenter'],modes:['SND','TDM'],regions:['America']}]});
  try {
    for(const unsupported of [{...draft,map:'othermap'},{...draft,mode:'GUN'},{...draft,region:'Europe'}])assert.throws(()=>h.call('create',unsupported),error=>error.status===409&&/No pilot worker supports/.test(error.message));
    assert.throws(()=>h.call('create',{...draft,region:'Other'}),error=>error.status===400);
    assert.equal(h.db.prepare('SELECT COUNT(*) AS n FROM native_pilot_sessions').get().n,0);
    const a=h.call('create',draft),first=h.call('server/dispatch',{},true);
    h.call('server/report',{id:a.session.id,dispatchKey:first.session.key,status:'Ended',progress:0},true);
    const secondDraft={...draft,mode:'TDM',settings:{...draft.settings,matchLength:17}};
    const b=h.call('create',secondDraft),second=h.call('server/dispatch',{},true);
    assert.notEqual(first.session.id,second.session.id);
    assert.equal(second.session.id,b.session.id);
    assert.equal(second.session.mode,'TDM');
    assert.equal(second.session.settings.matchLength,17);
  }finally{h.db.close();}
});
