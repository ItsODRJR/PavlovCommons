import test from 'node:test';
import assert from 'node:assert/strict';
import https from 'node:https';
import {spawn,spawnSync} from 'node:child_process';
import {mkdtemp,readFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {once} from 'node:events';
test('compiled launcher rejects an untrusted TLS certificate before sending an HTTP request', {skip:!process.env.TEST_NATIVE_LAUNCHER,timeout:20000}, async()=>{
  const root=await mkdtemp(join(tmpdir(),'commons-native-tls-'));let server;
  try{
    const generated=spawnSync('openssl',['req','-x509','-newkey','rsa:2048','-nodes','-days','1','-subj','/CN=localhost','-addext','subjectAltName=IP:127.0.0.1','-keyout',join(root,'key.pem'),'-out',join(root,'cert.pem')],{stdio:'ignore'});
    assert.equal(generated.status,0);let hits=0;
    server=https.createServer({key:await readFile(join(root,'key.pem')),cert:await readFile(join(root,'cert.pem'))},(req,res)=>{hits++;res.end('{"protocol":1,"region":"America"}');});
    await new Promise(r=>server.listen(0,'127.0.0.1',r));
    const child=spawn(process.env.TEST_NATIVE_LAUNCHER,['--native-lobby-check','https://127.0.0.1:'+server.address().port],{stdio:'ignore'});
    const [code]=await once(child,'exit');assert.equal(code,1);assert.equal(hits,0);
  }finally{if(server)await new Promise(r=>server.close(r));await rm(root,{recursive:true,force:true});}
});
