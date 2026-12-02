import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync,writeFileSync,readFileSync,existsSync,rmSync,chmodSync} from 'node:fs';
import {join,resolve} from 'node:path';
import {tmpdir} from 'node:os';
import {spawnSync} from 'node:child_process';
import {nativeInstanceProfile,nativePoolLimits} from '../lib/native-instance-profiles.mjs';
const profile=()=>({version:1,build:'update28',clientPort:4130,workerPort:4131,pilotKey:'a'.repeat(64),allowBroadCapabilities:true,instances:[{id:'one',address:'8.8.8.8',port:19328,maps:['*'],modes:['*'],regions:['America'],enabled:true,workerKey:'b'.repeat(64),providerToken:'c'.repeat(64)}]});
test('pool capacity validation accepts many distinct hosts and rejects collisions and unsafe limits',()=>{
 const p=profile();p.instances=Array.from({length:50},(_,i)=>({...p.instances[0],id:'host-'+i,address:'8.8.4.'+(i+1)}));
 assert.equal(nativeInstanceProfile(p).instances.length,50);
 p.instances[49].address=p.instances[0].address;assert.throws(()=>nativeInstanceProfile(p),/Overlapping/);
 assert.deepEqual(nativePoolLimits(undefined,50),{maxQueued:50,queueTimeoutSeconds:90});
 for(const value of [{maxQueued:-1},{maxQueued:1.5},{queueTimeoutSeconds:0},{maxQueued:1025},{unbounded:true}])assert.throws(()=>nativePoolLimits(value,1));
});
test('operator tool adds disabled private bundles, adjusts limits, drains/removes, and keeps keys out of output',{skip:process.platform!=='win32'&&process.getuid()!==0},()=>{
 const folder=mkdtempSync(join(tmpdir(),'commons-pool-')),config=join(folder,'service.json'),bundle=join(folder,'bundle');
 const p=profile();writeFileSync(config,JSON.stringify(p),{mode:0o600});
 const call=(command,...args)=>spawnSync(process.execPath,[resolve('scripts/native-worker-pool.mjs'),command,'--config',config,...args],{encoding:'utf8',windowsHide:true});
 try{
  let r=call('add','--id','two','--address','8.8.4.4','--port','19328','--output',bundle);assert.equal(r.status,0,r.stderr);
  const added=JSON.parse(readFileSync(config)).instances[1],worker=JSON.parse(readFileSync(join(bundle,'worker.json')));
  assert.equal(added.enabled,false);assert.equal(worker.key,added.workerKey);assert.notEqual(added.workerKey,added.providerToken);
  assert.ok(!r.stdout.includes(added.workerKey)&&!r.stdout.includes(added.providerToken));
  assert.ok(!readFileSync(join(bundle,'runtime.json'),'utf8').includes(added.providerToken));
  r=call('resume','--id','two');assert.equal(r.status,0,r.stderr);assert.equal(JSON.parse(readFileSync(config)).instances[1].enabled,true);
  r=call('limits','--max-queued','12','--queue-timeout-seconds','180');assert.equal(r.status,0,r.stderr);assert.equal(JSON.parse(readFileSync(config)).pool.maxQueued,12);
  const before=readFileSync(config,'utf8');r=call('limits','--max-queued','-1');assert.notEqual(r.status,0);assert.equal(readFileSync(config,'utf8'),before);
  r=call('remove','--id','two');assert.notEqual(r.status,0);
  assert.equal(call('drain','--id','two').status,0);assert.equal(call('remove','--id','two').status,0);
  assert.equal(JSON.parse(readFileSync(config)).instances.length,1);assert.ok(!existsSync(config+'.pool-lock'));
  const badBundle=join(folder,'invalid');r=call('add','--id','one','--address','8.8.4.4','--port','19328','--output',badBundle);assert.notEqual(r.status,0);assert.ok(!existsSync(badBundle));
 }finally{rmSync(folder,{recursive:true,force:true});}
});
