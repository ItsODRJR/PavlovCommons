import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,mkdir,writeFile,readFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve} from 'node:path';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import net from 'node:net';

for(const version of [21,22])test('Update '+version+' discovery isolates builds, expires observations and refuses unsupported authentication',async()=>{
 const root=await mkdtemp(join(tmpdir(),'commons-legacy21-'));
 const socket=net.createServer();socket.listen(0,'127.0.0.1');await once(socket,'listening');
 const port=socket.address().port;await new Promise(resolve=>socket.close(resolve));
 await mkdir(join(root,'.local'));
 const state=join(root,'.local/legacy'+version+'-state.json');
 const details={hash:'test-listing',name:'Test',ip:'127.0.0.1',port:7799};
 await writeFile(state,JSON.stringify({receivedAt:Date.now(),advertise:true,details,players:null}));
 await writeFile(join(root,'.local/legacy'+(version===21?22:21)+'-state.json'),JSON.stringify({receivedAt:Date.now(),advertise:true,details:{...details,hash:'wrong-build'}}));
 const child=spawn(process.execPath,[resolve('scripts/legacy21-directory.mjs')],{cwd:root,env:{...process.env,LEGACY21_PORT:String(port),LEGACY21_MONITOR:'0',LEGACY_BUILD:'update'+version},stdio:['ignore','pipe','pipe']});
 try{
  await Promise.race([once(child.stdout,'data'),once(child,'exit').then(()=>{throw Error('Adapter exited before listening');})]);
  const base=`http://127.0.0.1:${port}`;
  assert.deepEqual(await (await fetch(base+'/v1/servers')).json(),{servers:[details]});
  for(const receivedAt of [Date.now()-16000,Date.now()+60000]){
   await writeFile(state,JSON.stringify({receivedAt,advertise:true,details}));
   assert.deepEqual(await (await fetch(base+'/v1/servers')).json(),{servers:[]});
  }
  const auth=await fetch(base+'/v1/session',{method:'POST',body:JSON.stringify({ticket:'test-secret-must-not-be-logged'})});
  assert.equal(auth.status,501);
  assert.equal((await readFile(join(root,'.local/legacy'+version+'-requests.jsonl'),'utf8')).includes('test-secret-must-not-be-logged'),false);
 }finally{child.kill();await once(child,'exit');await rm(root,{recursive:true,force:true});}
});
