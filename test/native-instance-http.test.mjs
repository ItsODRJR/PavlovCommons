import test from 'node:test';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import net from 'node:net';
import {mkdtemp,realpath,writeFile,readFile,rm} from 'node:fs/promises';
import {join,resolve,basename} from 'node:path';
import {tmpdir} from 'node:os';

async function freePort(){const s=net.createServer();await new Promise(r=>s.listen(0,'127.0.0.1',r));const p=s.address().port;await new Promise(r=>s.close(r));return p;}
test('real HTTP profile supports two simulated U22 workers and resumes credentials and live reports',async()=>{
 const folder=await realpath(await mkdtemp(join(tmpdir(),'commons-native-cli-'))),profileFile=join(folder,'profile.json');
 const clientPort=await freePort();let workerPort=await freePort();while(workerPort===clientPort)workerPort=await freePort();
 const instance=(id,port,mode,region)=>({id,address:'10.0.0.2',port,maps:['datacenter'],modes:[mode],regions:[region]});
 await writeFile(profileFile,JSON.stringify({version:1,build:'update22',clientPort,workerPort,instances:[instance('one',19320,'TDM','America'),instance('two',19330,'SND','Europe')]}));
 let processHandle;
 async function start(resume){
  processHandle=spawn(process.execPath,[resolve('scripts/native-session-pilot.mjs'),'--native-trial','--profile='+profileFile,...(resume?['--resume='+resume]:[])],{cwd:folder,stdio:['ignore','pipe','pipe'],windowsHide:true});
  let text='';processHandle.stdout.on('data',c=>text+=c);
  processHandle.stderr.resume();
  const deadline=Date.now()+10000;
  while(Date.now()<deadline){const path=text.match(/Private configuration directory: (.+)\r?\n/);if(path)return path[1].trim();if(processHandle.exitCode!==null)throw Error('Isolated profile service failed to start');await new Promise(r=>setTimeout(r,20));}
  throw Error('Isolated profile service startup timed out');
 }
 async function stop(){if(processHandle&&processHandle.exitCode===null){const exited=once(processHandle,'exit');processHandle.kill('SIGTERM');await exited;}}
 try{
  const state=await start(),client=JSON.parse(await readFile(join(state,'client.json'),'utf8'));
  const w1=JSON.parse(await readFile(join(state,'workers/one.json'),'utf8')),w2=JSON.parse(await readFile(join(state,'workers/two.json'),'utf8'));
  async function request(path,body,worker=false){const response=await fetch('http://127.0.0.1:'+(worker?workerPort:clientPort)+path,{method:body?'POST':'GET',headers:{Authorization:'Bearer '+client.token,...(body?{'Content-Type':'text/json'}:{})},...(body?{body:JSON.stringify(body)}:{}),signal:AbortSignal.timeout(3000)});return {status:response.status,body:await response.json()};}
  const settings={bCompetitive:false,bHardcore:false,matchLength:9,matchType:'Normal',team0:[],team1:[],weaponFilter:'None'};
  const a=await request('/v2/server/find/datacenter/TDM/America',settings),b=await request('/v2/server/find/datacenter/SND/Europe',settings);
  assert.equal(a.status,200);assert.equal(b.status,200);
  assert.equal((await request('/v1/server/query/America/19320/'+w1.key,undefined,true)).body.id,a.body.id);
  const assignment=(await request('/v1/server/query/Europe/19330/'+w2.key,undefined,true)).body;
  assert.equal(assignment.id,b.body.id);
  assert.notEqual(assignment.key,w2.key);
  assert.equal((await request('/v1/server/ready/'+b.body.id+'/'+w1.key,undefined,true)).status,403);
  assert.equal((await request('/v1/server/ready/'+b.body.id+'/'+w2.key,undefined,true)).status,200);
  assert.equal((await request('/v1/server/join/'+b.body.id+'/76561198000000000')).body.connectUrl,'open 10.0.0.2:19330?key='+assignment.key);
  await stop();await start(state);
  assert.equal(JSON.parse(await readFile(join(state,'client.json'),'utf8')).token,client.token);
  assert.equal(JSON.parse(await readFile(join(state,'workers/two.json'),'utf8')).key,w2.key);
  assert.equal((await request('/v1/server/report/'+b.body.id+'/'+w2.key+'/Europe/datacenter/Datacenter/SND/1',undefined,true)).status,200);
  assert.equal((await request('/v1/server/join/'+b.body.id+'/76561198000000000')).body.connectUrl,'open 10.0.0.2:19330?key='+assignment.key);
 }finally{await stop();assert(basename(folder).startsWith('commons-native-cli-'));assert.equal(await realpath(folder),folder);await rm(folder,{recursive:true,force:true});}
});
