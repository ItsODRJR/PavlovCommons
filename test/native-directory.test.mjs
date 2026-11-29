import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync,mkdirSync,writeFileSync,readFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import net from 'node:net';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {startDirectory,client,enroll,pause} from '../scripts/harness.mjs';

test('observed native report reaches directory with scoped enrollment while join stays blocked',async()=>{
 const temp=mkdtempSync(join(tmpdir(),'pavlov-native-'));mkdirSync(join(temp,'.local'));
 const directory=await startDirectory(join(temp,'db.sqlite'),300);
 let bridge;
 try{
  const api=client(directory.base);
  await api('/signup','POST',{email:'native-fixture@example.test',password:'long fixture password'});
  const server=(await api('/servers','POST',{name:'Native protocol fixture',address:'127.0.0.1:7777'})).body;
  await api('/servers/'+server.id,'PATCH',{published:true,rotation:[{id:'2004059036',title:'Cooking fixture',mode:'CUSTOM'}]});
  const enrollment=await api('/servers/'+server.id+'/enrollment','POST',{});
  const config=join(temp,'agent.json');await enroll(directory.base,enrollment.body.code,config);
  const before=readFileSync(config,'utf8');
  writeFileSync(join(temp,'.local/native-test-listing.json'),JSON.stringify({listingId:server.id,nativeHash:server.id.replaceAll('-',''),ip:'127.0.0.1',port:7777}));
  const socket=net.createServer();socket.listen(0,'127.0.0.1');await once(socket,'listening');const port=socket.address().port;await new Promise(r=>socket.close(r));
  bridge=spawn(process.execPath,[resolve('scripts/native-directory-probe.mjs')],{cwd:temp,env:{...process.env,NATIVE_PROBE_PORT:String(port),NATIVE_PROBE_SIDE:'server',NATIVE_AGENT_CONFIG:config},stdio:['ignore','ignore','inherit']});
  const base='http://127.0.0.1:'+port;
  let ready=false;
  for(let attempt=0;attempt<60;attempt++){try{await fetch(base);ready=true;break;}catch{await pause(50);}}
  assert.equal(ready,true);
  const response=await fetch(base+'/servers/v1/heartbeat',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({details:{hash:'',ip:'',port:7777,name:'Native protocol fixture',description:'',gameMode:'CUSTOM',mapLabel:'Cooking',mapId:'UGC2004059036',slots:0,maxSlots:8,bPasswordProtected:false,bSecured:true,tags:[],adminPassword:'never-project'}})});
  assert.equal(response.status,200);assert.equal((await response.json()).result,'Success');
  const view=(await api('/servers/'+server.id)).body;
  assert.equal(view.telemetry.source,'native-heartbeat');assert.equal(view.telemetry.currentMap,'UGC2004059036');assert.equal(view.telemetry.players,0);assert.equal(view.telemetry.build,null);
  assert.equal(view.join.status,'blocked');assert.equal(view.launch.protectedSession,'unverified');
  assert.equal(readFileSync(config,'utf8'),before);
  const state=JSON.parse(readFileSync(join(temp,'.local/native-server-state.json'),'utf8'));
  assert.equal(state.details.adminPassword,undefined);assert.equal(state.authenticationVerified,false);
  await pause(400);assert.equal((await api('/servers/'+server.id)).body.gameStatus,'unknown');
 }finally{
  if(bridge&&bridge.exitCode===null){const exited=once(bridge,'exit');bridge.kill();await exited;}
  await directory.stop();
 }
});
