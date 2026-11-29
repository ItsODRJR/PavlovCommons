import test from 'node:test';
import assert from 'node:assert/strict';
import {nativeListings} from '../lib/discovery.mjs';
test('explicitly offline game processes are excluded while fresh unknown telemetry stays unverified',()=>{
 const server={id:'one',published:true,gameBuild:'update22',agentStatus:'reporting',address:'8.8.8.8:17828',name:'Host',gameStatus:'offline',telemetry:{source:'unknown',players:null},rotation:[]};
 assert.deepEqual(nativeListings([server],'update22'),[]);
 const unknown=nativeListings([{...server,gameStatus:'unknown'}],'update22');assert.equal(unknown.length,1);assert.equal(unknown[0].slots,undefined);assert.match(unknown[0].description,/unverified/);
});
