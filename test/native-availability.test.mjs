import test from 'node:test';
import assert from 'node:assert/strict';
import {nativeListings} from '../lib/discovery.mjs';
test('explicitly offline game processes are excluded while fresh unknown telemetry stays unverified',()=>{
 const server={id:'one',published:true,gameBuild:'update22',agentStatus:'reporting',address:'8.8.8.8:17828',name:'Host',gameStatus:'offline',telemetry:{source:'unknown',players:null},rotation:[]};
 assert.deepEqual(nativeListings([server],'update22'),[]);
 const unknown=nativeListings([{...server,gameStatus:'unknown'}],'update22');assert.equal(unknown.length,1);assert.equal(unknown[0].slots,undefined);assert.match(unknown[0].description,/unverified/);
});

test('Update 23 discovery never substitutes a different build',()=>{
 const listing={id:'u23',published:true,gameBuild:'update23',agentStatus:'reporting',address:'8.8.8.8:17823',name:'U23',gameStatus:'online',telemetry:{source:'rcon',players:1},rotation:[]};
 assert.equal(nativeListings([listing],'update23').length,1);
 assert.equal(nativeListings([listing],'update22').length,0);
 assert.equal(nativeListings([listing],'update28').length,0);
});
