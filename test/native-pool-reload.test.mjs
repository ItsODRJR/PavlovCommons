// Real private HTTP + SIGHUP integration. Simulated reports are not gameplay proof.
import test from 'node:test';
import assert from 'node:assert/strict';
import net from 'node:net';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {mkdtemp,writeFile,rm} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {tmpdir} from 'node:os';
async function port(){const s=net.createServer();await new Promise(r=>s.listen(0,'127.0.0.1',r));const p=s.address().port;await new Promise(r=>s.close(r));return p;}
test('production HTTP pool grows live and invalid reload preserves the original join',{skip:process.platform==='win32',timeout:20000},async()=>{
 const folder=await mkdtemp(join(tmpdir(),'commons-pool-http-')),config=join(folder,'service.json'),gatewayKey='d'.repeat(64),workerKey='b'.repeat(64);
 const clientPort=await port();let workerPort=await port();while(workerPort===clientPort)workerPort=await port();
 const profile={version:1,build:'update28',clientPort,workerPort,database:join(folder,'sessions.sqlite'),gatewayKeyFile:join(folder,'gateway.key'),pilotKey:'a'.repeat(64),instances:[{id:'one',address:'8.8.8.8',port:19328,maps:['datacenter'],modes:['SND'],regions:['America'],enabled:true,workerKey,providerToken:'c'.repeat(64)}]};
 await writeFile(profile.gatewayKeyFile,gatewayKey,{mode:0o600});await writeFile(config,JSON.stringify(profile),{mode:0o600});
 const child=spawn(process.execPath,[resolve('scripts/native-lobby-service.mjs'),'--config='+config],{stdio:['ignore','pipe','pipe']});let logs='';child.stdout.on('data',b=>logs+=b);child.stderr.on('data',b=>logs+=b);
 const client='http://127.0.0.1:'+clientPort,worker='http://127.0.0.1:'+workerPort;
 const call=async(base,path,body)=>{const r=await fetch(base+path,{method:body===undefined?'GET':'POST',headers:{'Content-Type':'application/json',...(base===client?{Authorization:'Bearer '+gatewayKey}:{ServerKey:workerKey})},...(body===undefined?{}:{body:JSON.stringify(body)}),signal:AbortSignal.timeout(2000)});return {status:r.status,body:await r.json()};};
 const until=async(fn)=>{for(let i=0;i<100;i++){if(child.exitCode!==null)throw Error('Coordinator exited: '+logs);try{if(await fn())return;}catch{}await new Promise(r=>setTimeout(r,40));}throw Error('Coordinator observation timed out: '+logs);};
 const request=(path,body)=>call(client,'/request',{steamId:'76561198000000000',method:'POST',path,body});
 try{
  await until(async()=> (await call(client,'/health')).status===200);
  assert.equal((await call(worker,'/sessions/v1/server/dispatch',{port:19328,region:'America'})).body.result,'NoSession');
  const settings={bCompetitive:false,bHardcore:false,matchLength:9,matchType:'Normal',team0:[],team1:[],weaponFilter:'None'};
  const created=await request('/sessions/v1/create',{map:'datacenter',mode:'SND',region:'America',settings}),id=created.body.lobbyId;
  assert.equal(created.status,200);assert.equal((await call(worker,'/sessions/v1/server/dispatch',{port:19328,region:'America'})).status,200);
  assert.equal((await call(worker,'/sessions/v1/server/report',{id,status:'Fullfilled',progress:1})).status,200);
  const before=await request('/sessions/v1/join',{id});assert.equal(before.status,200);
  for(let i=2;i<=4;i++)profile.instances.push({...profile.instances[0],id:'host-'+i,address:'8.8.4.'+i,workerKey:(100+i).toString(16).padStart(64,'0'),providerToken:(200+i).toString(16).padStart(64,'0')});
  await writeFile(config,JSON.stringify(profile));child.kill('SIGHUP');
  await until(async()=> (await call(client,'/health')).body.capacity===4);
  assert.deepEqual((await request('/sessions/v1/join',{id})).body.native,before.body.native);
  profile.instances[0].port++;await writeFile(config,JSON.stringify(profile));child.kill('SIGHUP');
  await until(async()=>logs.includes('reload rejected'));
  assert.equal((await call(client,'/health')).body.capacity,4);
  assert.deepEqual((await request('/sessions/v1/join',{id})).body.native,before.body.native);
 }finally{if(child.exitCode===null){child.kill('SIGTERM');await once(child,'exit');}await rm(folder,{recursive:true,force:true});}
});
