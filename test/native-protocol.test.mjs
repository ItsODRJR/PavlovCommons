import test from 'node:test';
import assert from 'node:assert/strict';
import {publicDetails,freshState,reportFromDetails,nativeSuccess} from '../scripts/native-protocol.mjs';
const fixture={details:{hash:'test-only',ip:'127.0.0.1',port:7777,name:'Cooking fixture',description:'',gameMode:'CUSTOM',mapLabel:'Cooking',mapId:'UGC2004059036',slots:0,maxSlots:8,bPasswordProtected:false,bSecured:true,tags:[],password:'must-not-leave-host'}};
test('native heartbeat only projects observed public fields and preserves unknown build',()=>{
 const value=publicDetails(fixture);assert.equal(value.password,undefined);
 assert.deepEqual(reportFromDetails(value),{source:'native-heartbeat',gameStatus:'online',currentMap:'UGC2004059036',players:0,build:null});
 assert.throws(()=>publicDetails({details:{...fixture.details,port:70000}}));
 assert.throws(()=>publicDetails({details:{...fixture.details,bSecured:'true'}}));
});
test('native listing expires and cannot accept a future heartbeat as fresh',()=>{
 assert.equal(freshState({receivedAt:1000},1001),true);
 assert.equal(freshState({receivedAt:1000},11000),false);
 assert.equal(freshState({receivedAt:2000},1000),false);
 assert.equal(freshState(null),false);
});
test('legacy receipt/list success uses the required result envelope without authentication claims',()=>{
 const response=nativeSuccess({servers:[publicDetails(fixture)]});
 assert.equal(response.result,'Success');assert.equal(response.servers.length,1);
 assert.equal(response.authenticated,undefined);assert.equal(response.token,undefined);
});
