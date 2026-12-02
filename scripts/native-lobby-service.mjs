// Production private coordinator. This does NOT expose the developer pilot listener.
import http from 'node:http';
import {traceSelection,traceResult} from '../lib/native-trace.mjs';
import {DatabaseSync} from 'node:sqlite';
import {readFileSync,mkdirSync,chmodSync} from 'node:fs';
import {dirname,resolve,isAbsolute} from 'node:path';
import {nativeInstanceProfile} from '../lib/native-instance-profiles.mjs';
import {createNativeLobbyService,equalLobbySecret} from '../lib/native-lobby-service.mjs';
import {lobbySecret,lobbyError as fail} from '../lib/native-lobby-protocol.mjs';
import {loadNativeWorkshopContent} from '../lib/native-workshop-content.mjs';
const file=process.argv.find(v=>v.startsWith('--config='))?.slice(9);
if(!file||process.argv.length!==3)throw Error('Provide one private coordinator configuration');
async function loadConfiguration(){
const raw=JSON.parse(readFileSync(file,'utf8'));
const validated=nativeInstanceProfile(raw);
const profile={...validated,pool:raw.pool,allowBroadCapabilities:raw.allowBroadCapabilities===true,instances:validated.instances.map(i=>({...i,...raw.instances.find(r=>r.id===i.id)}))};
if(raw.allowBroadCapabilities===true&&(!Array.isArray(raw.stockMaps)||!raw.stockMaps.length||raw.stockMaps.length>128||raw.stockMaps.some(m=>typeof m!=='string'||!/^[a-z][a-z0-9_]{0,63}$/.test(m))))throw Error('Broad selection requires the verified build installed-stock-map catalog');
profile.stockMaps=raw.stockMaps||[];
profile.onDemandWorkshop=raw.onDemandWorkshop===true;
profile.workshopRevisions=raw.workshopRevisions||{};
if(!profile.workshopRevisions||typeof profile.workshopRevisions!=='object'||Array.isArray(profile.workshopRevisions)||Object.keys(profile.workshopRevisions).length>100||Object.entries(profile.workshopRevisions).some(([id,v])=>!/^UGC[1-9][0-9]{0,19}$/.test(id)||BigInt(id.slice(3))>18446744073709551615n||typeof v!=='string'||! /^[1-9][0-9]{0,19}$/.test(v)||BigInt(v)>18446744073709551615n))throw Error('Invalid exact Workshop revision defaults');
profile.workshopContent=await loadNativeWorkshopContent(profile.build,raw.workshopContent);
if(!Number.isInteger(raw.clientPort)||!Number.isInteger(raw.workerPort)||raw.clientPort===raw.workerPort||typeof raw.database!=='string'||!isAbsolute(raw.database))throw Error('Invalid private coordinator configuration');
const gatewayKey=readFileSync(raw.gatewayKeyFile,'utf8').trim();
if(!lobbySecret.test(gatewayKey))throw Error('Invalid private gateway credential');
if([raw.pilotKey,...profile.instances.flatMap(i=>[i.providerToken,i.workerKey])].includes(gatewayKey))throw Error('Gateway credential must be separate from worker and dispatch credentials');
return {raw,profile,gatewayKey};
}
let {raw,profile,gatewayKey}=await loadConfiguration();
const database=resolve(raw.database);mkdirSync(dirname(database),{recursive:true,mode:0o700});
const db=new DatabaseSync(database);chmodSync(database,0o600);db.exec('PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;');
const service=createNativeLobbyService({db,profile,pilotKey:raw.pilotKey});
function handler(workerIngress=false){return async(req,res)=>{
  let status=200,answer,selection;
  const traceId=/^[a-f0-9-]{36}$/.test(req.headers['x-commons-request-id']||'')?req.headers['x-commons-request-id']:undefined;
  try {
    const expected='127.0.0.1:'+(workerIngress?raw.workerPort:raw.clientPort);
    if(!['127.0.0.1','::1','::ffff:127.0.0.1'].includes(req.socket.remoteAddress)||req.headers.host!==expected||req.headers.origin||req.headers['x-forwarded-for']||req.headers['x-commons-client-ip'])fail(403,'Private coordinator origin rejected');
    if(!workerIngress&&!equalLobbySecret(req.headers.authorization,'Bearer '+gatewayKey))fail(401,'Gateway authorization rejected');
    if(req.method==='GET'&&req.url==='/health'&&!workerIngress)answer=service.health();
    else {
      if(req.method!=='POST'&&!(workerIngress&&profile.build==='update22'&&req.method==='GET'))fail(405,'Unsupported private method');
      if(req.method==='POST'&&!/^(application|text)\/json(?:;|$)/i.test(req.headers['content-type']||''))fail(415,'JSON required');
      let bytes=0;const chunks=[];
      for await(const chunk of req){bytes+=chunk.length;if(bytes>32768)fail(413,'Request too large');chunks.push(chunk);}
      let body;try{body=JSON.parse(Buffer.concat(chunks).toString('utf8')||'{}');}catch{fail(400,'Invalid JSON');}
      if(!body||typeof body!=='object'||Array.isArray(body))fail(400,'JSON object required');
      if(workerIngress)answer=await service.worker({path:req.url,method:req.method,body,headers:req.headers,remoteAddress:req.socket.remoteAddress});
      else if(req.url==='/request'){selection=traceSelection(profile.build,body);answer=service.request(body);}
      else fail(404,'Unknown private route');
    }
  }catch(error){
    // Original SDKs recognize NoSession; an arbitrary error causes worker exit.
    if(workerIngress&&error.status===503&&error.message==='No queued session')answer={result:'NoSession'};
    else {status=error.status||500;answer={error:status===500?'Native lobby request failed':error.message};}
  }
  if(selection)traceResult('coordinator',traceId,selection,status,answer);
  res.writeHead(status,{'Content-Type':'application/json','Cache-Control':'no-store'});res.end(JSON.stringify(answer));
};}
let reloading=false;
async function reload(){
  if(reloading)return;
  reloading=true;
  try{
    const next=await loadConfiguration();
    if(next.raw.clientPort!==raw.clientPort||next.raw.workerPort!==raw.workerPort||resolve(next.raw.database)!==database||next.raw.pilotKey!==raw.pilotKey||next.gatewayKey!==gatewayKey)throw Error('Private transport identity cannot change on reload');
    const health=service.reconfigure(next.profile);
    raw=next.raw;profile=next.profile;
    console.log('Worker pool reloaded: '+health.capacity+' enabled, '+health.drainingWorkers+' draining; active matches preserved');
  }catch{console.error('Worker pool reload rejected; previous configuration and matches preserved');}
  finally{reloading=false;}
}
process.on('SIGHUP',reload);
const client=http.createServer(handler()),worker=http.createServer(handler(true));
for(const s of [client,worker]){s.requestTimeout=5000;s.headersTimeout=5000;s.maxConnections=1024;s.maxHeadersCount=24;}
await Promise.all([[client,raw.clientPort],[worker,raw.workerPort]].map(([s,p])=>new Promise((yes,no)=>{s.once('error',no);s.listen(p,'127.0.0.1',yes);})));
const timer=setInterval(()=>{try{service.expire();}catch{console.error('Native lobby maintenance failed');}},5000);timer.unref();
console.log('Native lobby coordinator '+profile.build+' ready (private loopback only)');
for(const sig of ['SIGTERM','SIGINT'])process.on(sig,async()=>{clearInterval(timer);await Promise.all([client,worker].map(s=>new Promise(r=>s.close(r))));db.close();process.exit(0);});
