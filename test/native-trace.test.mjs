import test from 'node:test';import assert from 'node:assert/strict';
import {traceSelection,traceResult} from '../lib/native-trace.mjs';
test('client traces keep map/options but exclude headers, identities, join keys and malformed fields',()=>{
 const secret='a'.repeat(64),steam='76561198000000000';
 const envelope={method:'POST',path:'/sessions/v1/create',body:{map:'UGC1411741987',mode:'CUSTOM',region:'Europe',settings:{bCompetitive:true,bHardcore:false,matchLength:9,matchType:'Normal',weaponFilter:'HandGunsOnly',team0:[steam],team1:[],password:secret}},authorization:secret,workshopManifestId:'7518334559939523142'};
 const selection=traceSelection('update28',envelope);assert.equal(selection.map,'UGC1411741987');assert.equal(selection.options.team0Count,1);assert.equal(selection.options.weaponFilter,'HandGunsOnly');
 let lines=[];const old=console.log;console.log=v=>lines.push(v);
 try{traceResult('gateway','trace',selection,422,{error:'Rejected Bearer '+secret+' secret '+secret,native:{connectUrl:'open 8.8.8.8?key='+secret}});}finally{console.log=old;}
 assert.equal(lines.length,1);assert.ok(!lines[0].includes(secret));assert.ok(!lines[0].includes(steam));assert.ok(!lines[0].includes('connectUrl'));assert.ok(!lines[0].includes('password'));
 assert.equal(traceSelection('update28',{...envelope,body:{map:secret,mode:'DM',settings:{}}}).map,null);
 assert.equal(traceSelection('update22',{path:'/v2/server/find/SND/SAND/America',body:envelope.body.settings}).map,'SAND');
});
