// Real encrypted relay transport; the game is explicitly simulated by local UDP echoes.
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {randomUUID,randomBytes} from 'node:crypto';
import {mkdir,writeFile,readFile} from 'node:fs/promises';
import {createServer} from 'node:net';
import dgram from 'node:dgram';
import {resolve,join} from 'node:path';

const root=resolve(import.meta.dirname,'..');
const folder=join(root,'.local','relay-demo-'+randomUUID());await mkdir(folder,{recursive:true,mode:0o700});
const suffix=process.platform==='win32'?'.exe':'';
const binary=join(root,'relay-core','target','debug','commons-relay'+suffix);
const certTool=join(root,'relay-core','target','debug','examples','make-cert'+suffix);
const children=new Set(),sockets=new Set();let logs='';
const delay=ms=>new Promise(r=>setTimeout(r,ms));
function child(command,args,env={}) {
 const p=spawn(command,args,{cwd:root,env:{...process.env,...env},stdio:['ignore','pipe','pipe'],windowsHide:true});children.add(p);
 for(const s of [p.stdout,p.stderr])s.on('data',data=>{logs=(logs+data.toString()).slice(-32768);});
 p.on('exit',()=>children.delete(p));return p;
}
async function run(command,args) {const p=child(command,args);const [code]=await once(p,'exit');if(code!==0)throw Error('Demo prerequisite failed');}
async function freeTcp() {const s=createServer();s.listen(0,'127.0.0.1');await once(s,'listening');const p=s.address().port;await new Promise(r=>s.close(r));return p;}
async function udp(port=0) {const s=dgram.createSocket('udp4');sockets.add(s);s.on('close',()=>sockets.delete(s));await new Promise((yes,no)=>{s.once('error',no);s.bind(port,'127.0.0.1',yes);});return s;}
async function stop(p){if(p.exitCode!==null)return;const exit=once(p,'exit');p.kill();await exit;}
async function until(test,ms=35000){const end=Date.now()+ms;let last;while(Date.now()<end){try{if(await test())return;}catch(e){last=e;}await delay(150);}throw Error('Relay demo timed out'+(last?': '+last.message:''));}
let origin,cookie;
async function api(path,method='GET',body,token) {
 const r=await fetch(origin+path,{method,headers:{...(body?{'Content-Type':'application/json'}:{}),...(cookie?{Cookie:cookie}:{}),...(token?{Authorization:'Bearer '+token}:{})},...(body?{body:JSON.stringify(body)}:{}),signal:AbortSignal.timeout(4000)});
 if(r.headers.get('set-cookie'))cookie=r.headers.get('set-cookie').split(';')[0];
 const data=await r.json();if(!r.ok)throw Object.assign(Error(data.error||'Demo API failed'),{status:r.status});return data;
}
async function probe(port,label='real relay round trip') {
 const s=await udp();const payload=Buffer.from(label+' '+randomUUID());
 try{return await new Promise((yes,no)=>{
  const timer=setTimeout(()=>no(Error('UDP echo timeout')),1500);
  s.once('message',data=>{clearTimeout(timer);data.equals(payload)?yes(true):no(Error('Cross-client response mismatch'));});
  s.send(payload,port,'127.0.0.1');
 });}finally{s.close();}
}
try {
 console.log('SIMULATED GAME / REAL ENCRYPTED RELAY TRANSPORT');
 await run('cargo',['build','--locked','--manifest-path','relay-core/Cargo.toml','--examples','--bin','commons-relay']);
 await run(certTool,[folder,'localhost']);
 const directoryPort=await freeTcp(),authPort=await freeTcp(),q=await udp();const quicPort=q.address().port;q.close();
 let gamePort;
 for(let candidate=29000;candidate<29400;candidate++){
  let a,b;try{a=await udp(candidate);b=await udp(candidate+400);gamePort=candidate;a.close();b.close();break;}catch{try{a?.close();}catch{}try{b?.close();}catch{}}
 }
 if(!gamePort)throw Error('No free relay test ports');
 let echoGame,echoStatus,localPort;
 for(let p=34000;p<34400;p++){try{echoGame=await udp(p);echoStatus=await udp(p+400);localPort=p;break;}catch{try{echoGame?.close();}catch{}try{echoStatus?.close();}catch{}}}
 if(!localPort)throw Error('No free local demo ports');
 for(const echo of [echoGame,echoStatus])echo.on('message',(data,from)=>echo.send(data,from.port,from.address));
 const env={PORT:String(directoryPort),BIND:'127.0.0.1',NODE_ENV:'development',DB_PATH:join(folder,'directory.sqlite'),PUBLIC_ORIGIN:'http://127.0.0.1:'+directoryPort,RELAY_ENABLED:'1',RELAY_PUBLIC_IPV4:'127.0.0.1',RELAY_HOST:'127.0.0.1',RELAY_QUIC_PORT:String(quicPort),RELAY_TLS_NAME:'localhost',RELAY_CA_FILE:join(folder,'relay-cert.pem'),RELAY_SIGNING_KEY:randomBytes(32).toString('hex'),RELAY_AUTH_PORT:String(authPort),RELAY_PORT_START:String(gamePort),RELAY_CAPACITY:'1'};
 origin=env.PUBLIC_ORIGIN;let directory=child(process.execPath,['server.mjs'],env);
 await until(()=>api('/api/health').then(x=>x.status==='ok'));
 await api('/api/signup','POST',{email:'relay-demo@example.test',password:randomBytes(24).toString('hex')});
 const server=await api('/api/servers','POST',{name:'Relay transport demo - no game',address:'127.0.0.1:'+localPort,gameBuild:'update22'});
 const rotation=[{id:'1773275497',title:'ttt_town',mode:'CUSTOM'},{id:'2004059036',title:'Cooking',mode:'CUSTOM'},{id:'1678093923',title:'Listed fixture',mode:'CUSTOM'}];
 await api('/api/servers/'+server.id,'PATCH',{published:true,rotation});
 const code=await api('/api/servers/'+server.id+'/enrollment','POST',{});const enrollment=await api('/api/enroll','POST',{code:code.code});
 const identity={...enrollment,directory:origin};const identityFile=join(folder,'agent-config.json');await writeFile(identityFile,JSON.stringify(identity),{mode:0o600});
 const relayFile=join(folder,'relay.json');await writeFile(relayFile,JSON.stringify({bind:'127.0.0.1:'+quicPort,certificate:join(folder,'relay-cert.pem'),privateKey:join(folder,'relay-key.pem'),authorizationUrl:'http://127.0.0.1:'+authPort+'/authorize',portStart:gamePort,capacity:1}),{mode:0o600});
 let relay=child(binary,[relayFile]);let host=child(binary,['host',identityFile,String(localPort)]);
 const heartbeat=()=>api('/api/servers/'+server.id+'/heartbeat','POST',{source:'simulator',gameStatus:'unknown',currentMap:null,players:null,build:null},enrollment.token);
 await heartbeat();const ready=()=>api('/api/servers/'+server.id).then(s=>s.relayStatus==='active');
 await until(ready);await Promise.all([probe(gamePort,'player-a'),probe(gamePort,'player-b'),probe(gamePort+400,'status')]);
 console.log('PASS: two clients, status UDP and authenticated QUIC forwarding');
 const before=await api('/api/servers/'+server.id);
 await stop(directory);directory=child(process.execPath,['server.mjs'],env);await until(()=>api('/api/health').then(x=>x.status==='ok'));await delay(5500);await until(async()=>await ready()&&await probe(gamePort));
 console.log('PASS: directory restart, stable relay allocation and enrollment');
 await stop(host);host=child(binary,['host',identityFile,String(localPort)]);await until(async()=>await ready()&&await probe(gamePort));
 console.log('PASS: host restart and recovery');
 await stop(relay);relay=child(binary,[relayFile]);await until(async()=>await ready()&&await probe(gamePort));
 console.log('PASS: relay restart and recovery');
 const after=await api('/api/servers/'+server.id);
 if(after.id!==before.id||after.address!==before.address||JSON.stringify(after.rotation)!==JSON.stringify(before.rotation))throw Error('Stable server state changed');
 if((await api('/api/servers')).filter(s=>s.id===server.id).length!==1)throw Error('Duplicate listing');
 await api('/api/servers/'+server.id+'/revoke','POST',{});await until(()=>api('/api/servers/'+server.id).then(s=>s.relayStatus==='unavailable'),10000);
 await delay(5500);
 let rejected=false;try{await heartbeat();}catch(e){rejected=e.status===401;}if(!rejected)throw Error('Revoked credential accepted');
 let exposed=false;try{await probe(gamePort);}catch{exposed=true;}if(!exposed)throw Error('Revoked tunnel still forwards');
 console.log('PASS: revocation closes the tunnel and rejects further reports');
 const evidence={date:new Date().toISOString(),scope:'SIMULATED GAME / REAL ENCRYPTED RELAY TRANSPORT',result:'passed',twoClients:true,statusUdp:true,directoryRestart:true,hostRestart:true,relayRestart:true,stableIdentity:true,stablePorts:true,rotationPreserved:true,enrollmentUnchanged:true,revocation:true,gameJoin:'not-tested',outsideNetwork:'not-tested'};
 await writeFile(join(folder,'evidence.json'),JSON.stringify(evidence,null,2));console.log('Evidence: '+join(folder,'evidence.json'));
}catch(error){console.error(error.message);console.error('Demo processes only; inspect private logs if needed.');process.exitCode=1;await writeFile(join(folder,'demo.log'),logs,{mode:0o600});console.error('Private demo log: '+join(folder,'demo.log'));}
finally {for(const p of [...children]){try{await stop(p);}catch{}}for(const s of [...sockets]){try{s.close();}catch{}}}
