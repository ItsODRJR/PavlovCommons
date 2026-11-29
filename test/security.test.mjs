import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {startDirectory} from '../scripts/harness.mjs';
import {nativeListings,publicIPv4} from '../lib/discovery.mjs';
test('public discovery isolates builds, expires reports, and rejects local network addresses',()=>{
 const listing={id:'a-b',published:true,gameBuild:'update22',agentStatus:'reporting',address:'8.8.8.8:7788',name:'Host',capacity:8,telemetry:{source:'unknown',players:null},rotation:[]};
 const result=nativeListings([listing],'update22');
 assert.equal(result.length,1);assert.equal(result[0].hash,'ab');assert.equal(Object.hasOwn(result[0],'slots'),false);
 assert.equal(nativeListings([listing],'update28').length,0);
 for(const patch of [{published:false},{agentStatus:'timed out'},{address:'127.0.0.1:7788'},{address:'172.19.1.2:7788'},{telemetry:{source:'simulator'}}])assert.equal(nativeListings([{...listing,...patch}],'update22').length,0);
 for(const ip of ['10.1.2.3','192.168.1.2','169.254.1.2','100.64.1.2','224.0.0.1','::1','host.example'])assert.equal(publicIPv4(ip),false);
});
test('production closes registration, rejects cross-site writes, trusts only loopback proxy IP',async()=>{
 const dir=mkdtempSync(join(tmpdir(),'commons-security-'));
 const host=await startDirectory(join(dir,'db.sqlite'),90000,0,{NODE_ENV:'production',PUBLIC_ORIGIN:'https://directory.example.test',COOKIE_SECURE:'1',TRUST_PROXY:'loopback',SIGNUP_ENABLED:'0'});
 try{
  let r=await fetch(host.base+'/api/signup',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({email:'a@example.test',password:'long enough password'})});assert.equal(r.status,403);
  r=await fetch(host.base+'/api/login',{method:'POST',headers:{'Content-Type':'application/json',Origin:'https://evil.example'},body:'{}'});assert.equal(r.status,403);
  r=await fetch(host.base+'/api/login',{method:'POST',headers:{'Content-Type':'text/plain'},body:'{}'});assert.equal(r.status,415);
  for(let i=0;i<21;i++)r=await fetch(host.base+'/api/login',{method:'POST',headers:{'Content-Type':'application/json','X-Commons-Client-IP':'8.8.4.4'},body:'{}'});
  assert.equal(r.status,429);
  r=await fetch(host.base+'/api/login',{method:'POST',headers:{'Content-Type':'application/json','X-Commons-Client-IP':'1.1.1.1'},body:'{}'});assert.equal(r.status,400);
  r=await fetch(host.base+'/v1/servers');assert.deepEqual(await r.json(),{servers:[]});
  r=await fetch(host.base+'/servers/v1/list',{method:'POST',headers:{'Content-Type':'application/json'},body:'{}'});assert.deepEqual(await r.json(),{servers:[],result:'Success'});
  r=await fetch(host.base+'/api/login',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({oversized:'x'.repeat(33000)})});assert.equal(r.status,413);
 }finally{await host.stop();}
});
