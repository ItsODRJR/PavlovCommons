// Real localhost HTTP with simulated worker messages. No engine/player evidence.
import test from 'node:test';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import net from 'node:net';
import {mkdtemp,writeFile,readFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {startDirectory} from '../scripts/harness.mjs';
async function port(){const s=net.createServer();await new Promise(r=>s.listen(0,'127.0.0.1',r));const p=s.address().port;await new Promise(r=>s.close(r));return p;}
for(const build of ['update22','update28'])test(build+' private HTTP denies unauthorized ingress and resumes its own simulated assignment',async()=>{
  const folder=await mkdtemp(join(tmpdir(),'commons-production-native-'));
  const clientPort=await port();let workerPort=await port();while(workerPort===clientPort)workerPort=await port();
  const config=join(folder,'service.json'),keyFile=join(folder,'gateway.key');
  const gate='d'.repeat(64),worker='b'.repeat(64),steamId='76561198000000000';
  await writeFile(keyFile,gate,{mode:0o600});
  await writeFile(config,JSON.stringify({version:1,build,clientPort,workerPort,database:join(folder,'sessions.sqlite'),gatewayKeyFile:keyFile,pilotKey:'a'.repeat(64),instances:[{id:'one',build,address:'8.8.8.8',port:19320,maps:['datacenter'],modes:['SND'],regions:['America'],enabled:true,providerToken:'c'.repeat(64),workerKey:worker}]}),{mode:0o600});
  let child;
  async function start(){
    child=spawn(process.execPath,[resolve('scripts/native-lobby-service.mjs'),'--config='+config],{stdio:['ignore','pipe','pipe']});
    child.stderr.resume();let out='';child.stdout.on('data',c=>out+=c);
    const deadline=Date.now()+10000;
    while(!out.includes('ready (private loopback only)')){if(child.exitCode!==null)throw Error('Private coordinator startup failed');if(Date.now()>deadline)throw Error('Private coordinator startup timed out');await new Promise(r=>setTimeout(r,10));}
  }
  async function stop(){if(child&&child.exitCode===null){const exited=once(child,'exit');child.kill();await exited;}}
  async function rpc(path,body,headers={Authorization:'Bearer '+gate}){
    const r=await fetch('http://127.0.0.1:'+clientPort+path,{method:body===undefined?'GET':'POST',headers:{'Content-Type':'application/json',...headers},...(body===undefined?{}:{body:JSON.stringify(body)})});return {status:r.status,body:await r.json()};
  }
  const settings={bCompetitive:false,bHardcore:false,matchLength:9,matchType:'Normal',team0:[],team1:[],weaponFilter:'None'};
  function native(action,id){return {steamId,method:build==='update22'&&action!=='create'?'GET':'POST',path:build==='update28'?'/sessions/v1/'+action:action==='create'?'/v2/server/find/datacenter/SND/America':action==='join'?`/v1/server/join/${id}/${steamId}`:`/v1/server/find/${action}/${id}`,body:action==='create'?(build==='update22'?settings:{map:'datacenter',mode:'SND',region:'America',settings}):build==='update22'?{}:{id}};}
  async function report(action,id,credential=worker){
    const path=build==='update22'?(action==='dispatch'?`/v1/server/query/America/19320/${credential}`:`/v1/server/ready/${id}/${credential}`):'/sessions/v1/server/'+action;
    const r=await fetch('http://127.0.0.1:'+workerPort+path,{method:build==='update22'?'GET':'POST',headers:{'Content-Type':'text/json',ServerKey:credential},...(build==='update22'?{}:{body:JSON.stringify(action==='dispatch'?{port:19320,region:'America'}:{id,status:'Fullfilled',progress:1})})});return {status:r.status,body:await r.json()};
  }
  try{
    await start();assert.equal((await rpc('/health',undefined,{})).status,401);
    assert.equal((await rpc('/health',undefined,{Authorization:'Bearer '+gate,Origin:'https://evil.example'})).status,403);
    assert.equal((await rpc('/health',undefined,{Authorization:'Bearer '+gate,'X-Forwarded-For':'8.8.8.8'})).status,403);
    assert.equal((await report('dispatch',undefined,'e'.repeat(64))).status,401);
    assert.equal((await rpc('/request',native('create'))).status,503);
    const idle=await report('dispatch');assert.equal(idle.status,200);assert.equal(idle.body.result,'NoSession');
    const created=await rpc('/request',native('create'));assert.equal(created.status,200);const id=created.body.lobbyId;
    assert.equal((await rpc('/request',{...native('status',id),steamId:'76561198000000001'})).status,403);
    assert.equal((await report('dispatch')).status,200);assert.equal((await report('report',id)).status,200);
    const before=await rpc('/request',native('join',id));assert.equal(before.status,200);
    await stop();await start();
    assert.equal((await rpc('/request',native('join',id))).status,409);
    assert.equal((await report('report',id)).status,200);
    assert.deepEqual((await rpc('/request',native('join',id))).body,before.body);
    assert.equal(await readFile(keyFile,'utf8'),gate);
  }finally{await stop();await rm(folder,{recursive:true,force:true});}
});
test('public directory leaves pilot/worker APIs closed and rejects unauthorized lobby writes',async()=>{
  const folder=await mkdtemp(join(tmpdir(),'commons-native-directory-'));
  const host=await startDirectory(join(folder,'directory.sqlite'),90000,0,{NODE_ENV:'production',PUBLIC_ORIGIN:'https://community.example',COOKIE_SECURE:'1',SIGNUP_ENABLED:'0'});
  try{
    let r=await fetch(host.base+'/api/lobbies/config');const v=await r.json();assert.equal(v.region,'America');assert.equal(v.builds.update22.configured,false);
    for(const path of ['/api/lobbies/update22/request','/api/lobbies/update28/request']){r=await fetch(host.base+path,{method:'POST',headers:{'Content-Type':'application/json'},body:'{}'});assert.equal(r.status,401);}
    r=await fetch(host.base+'/api/lobbies/update28/request',{method:'POST',headers:{'Content-Type':'application/json',Origin:'https://evil.example'},body:'{}'});assert.equal(r.status,403);
    r=await fetch(host.base+'/api/lobbies/update28/request',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({large:'x'.repeat(33000)})});assert.equal(r.status,413);
    for(const path of ['/api/lobbies/update22/server/dispatch','/sessions/v1/server/report']){r=await fetch(host.base+path,{method:'POST',headers:{'Content-Type':'application/json'},body:'{}'});assert.equal(r.status,404);}
  }finally{await host.stop();await rm(folder,{recursive:true,force:true});}
});
