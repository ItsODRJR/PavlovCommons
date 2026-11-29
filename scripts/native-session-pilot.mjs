// A separate loopback-only development service. Never install behind a public proxy.
import http from 'node:http';
import {DatabaseSync} from 'node:sqlite';
import {randomBytes,randomUUID} from 'node:crypto';
import {mkdir,writeFile,readFile,realpath} from 'node:fs/promises';
import {resolve,join,dirname,basename} from 'node:path';
import {createNativeSessionPilot} from '../lib/native-session-pilot.mjs';
import {createNativeWorkerPilot} from '../lib/native-worker-pilot.mjs';

const check=process.argv.includes('--check');
const nativeTrial=process.argv.includes('--native-trial');
if(check&&nativeTrial)throw Error('The simulator check cannot enable a native trial');
const nativeAddress=process.argv.find(v=>v.startsWith('--native-address='))?.split('=')[1];
if(nativeTrial&&!nativeAddress)throw Error('Explicit local trial address required');
const resume=process.argv.find(v=>v.startsWith('--resume='))?.slice('--resume='.length);
if(check&&resume)throw Error('The simulator check cannot resume a native trial');
const folder=resolve(resume||join('.local','native-session-pilot-'+randomUUID()));
if(resume&&(dirname(folder)!==resolve('.local')||!/^native-session-pilot-[a-f0-9-]{36}$/.test(basename(folder))||await realpath(folder)!==folder))throw Error('Resume requires an existing private pilot directory within this checkout');
await mkdir(folder,{recursive:true,mode:0o700});
async function saved(name){const raw=await readFile(join(folder,name),'utf8');if(raw.length>4096)throw Error('Invalid private pilot configuration');return JSON.parse(raw);}
const pilotToken=resume?(await saved('client.json')).token:randomBytes(32).toString('hex'),providerToken=resume?(await saved('provider.json')).token:randomBytes(32).toString('hex');
const db=new DatabaseSync(join(folder,'sessions.sqlite'));
const coordinator=createNativeSessionPilot({db,pilotToken,allowUnverifiedNativeTrial:nativeTrial,providers:[{id:'pilot-provider',token:providerToken,maps:['datacenter'],modes:['SND','TDM','DM','GUN'],regions:['America']}]});
const workerKey=resume&&nativeTrial?(await saved('worker.json')).key:randomBytes(32).toString('hex');
const worker=nativeTrial?createNativeWorkerPilot({coordinator,workerKey,providerToken,address:nativeAddress,port:19280}):null;
function handler(workerIngress=false){return async(req,res)=>{
  res.setHeader('Content-Type','application/json');res.setHeader('Cache-Control','no-store');
  let status=200,answer;
  try {
    const local=(workerIngress?workerServer:server).address(),expected='127.0.0.1:'+local.port;
    if(req.headers.host!==expected||req.headers['x-forwarded-for']||req.headers['x-commons-client-ip']||req.headers.origin&&req.headers.origin!=='http://'+expected)throw Object.assign(Error('Pilot origin rejected'),{status:403});
    if(req.method==='GET'&&req.url==='/_commons/native-health')answer={pilot:true,scope:'loopback-only',gameServerAssigned:false,joinWireVerified:false};
    else {
      if(!/^(?:application|text)\/json(?:;|$)/i.test((req.headers['content-type']||'').trim()))throw Object.assign(Error('JSON required'),{status:415});
      let bytes=0;const chunks=[];
      for await(const c of req){bytes+=c.length;if(bytes>32768)throw Object.assign(Error('Request too large'),{status:413});chunks.push(c);}
      let body;try{body=JSON.parse(Buffer.concat(chunks).toString('utf8'));}catch{throw Object.assign(Error('Invalid JSON'),{status:400});}
      const request={path:req.url,method:req.method,body,headers:req.headers,remoteAddress:req.socket.remoteAddress};
      answer=workerIngress?worker.route(request):coordinator.route(request);
      if(!workerIngress&&worker&&req.url==='/sessions/v1/join')answer={result:'Success',connectUrl:worker.connectUrl(body.id)};
    }
  }catch(error){status=error.status||500;answer={result:'Error',error:status===500?'Native pilot request failed':error.message};}
  res.writeHead(status);res.end(JSON.stringify(answer));
};}
const server=http.createServer(handler());
const workerServer=worker?http.createServer(handler(true)):null;
server.requestTimeout=5000;server.headersTimeout=5000;server.maxConnections=16;server.maxHeadersCount=32;
const port=check?0:3130;
await new Promise((yes,no)=>{server.once('error',no);server.listen(port,'127.0.0.1',yes);});
if(workerServer){workerServer.requestTimeout=5000;workerServer.headersTimeout=5000;workerServer.maxConnections=4;workerServer.maxHeadersCount=32;await new Promise((yes,no)=>{workerServer.once('error',no);workerServer.listen(3131,'127.0.0.1',yes);});}
const origin='http://127.0.0.1:'+server.address().port;
await writeFile(join(folder,'client.json'),JSON.stringify({enabled:true,origin,token:pilotToken}),{mode:0o600});
await writeFile(join(folder,'provider.json'),JSON.stringify({origin,id:'pilot-provider',token:providerToken}),{mode:0o600});
if(worker)await writeFile(join(folder,'worker.json'),JSON.stringify({origin:'http://127.0.0.1:3131',key:workerKey,port:19280,region:'America'}),{mode:0o600});
console.log('Native session coordinator pilot: '+origin);
console.log(nativeTrial?'ISOLATED NATIVE TRIAL: readiness requires an authenticated original worker report; player handshake remains under test.':'No game binaries are launched; native join-key verification is disabled.');
console.log('Private configuration directory: '+folder);
async function close(){if(workerServer)await new Promise(r=>workerServer.close(r));await new Promise(r=>server.close(r));db.close();}
if(check) {
  try {
    async function post(path,body,provider=false,contentType='application/json') {
      const r=await fetch(origin+'/sessions/v1/'+path,{method:'POST',headers:{'Content-Type':contentType,Authorization:'Bearer '+(provider?providerToken:pilotToken),...(provider?{'X-Commons-Provider':'pilot-provider'}:{})},body:JSON.stringify(body),signal:AbortSignal.timeout(3000)});
      return {status:r.status,...await r.json()};
    }
    const created=await post('create',{map:'datacenter',mode:'SND',region:'America',settings:{bCompetitive:false,bHardcore:false,matchLength:9,matchType:'Normal',team0:[],team1:[],weaponFilter:'None'}},false,'text/json');
    if(created.status!==200||created.session.status!=='Pending')throw Error('Session was not queued');
    const plain=await post('status',{id:created.session.id},false,'text/plain');
    if(plain.status!==415)throw Error('Browser simple content type was accepted');
    const assignment=await post('server/dispatch',{},true);
    if(assignment.session?.id!==created.session.id)throw Error('Wrong provider assignment');
    await post('server/report',{id:created.session.id,dispatchKey:assignment.session.key,status:'InProgress',progress:0.5,source:'simulator'},true);
    const observed=await post('status',{id:created.session.id});if(observed.session?.progress!==0.5)throw Error('Progress lost');
    const blocked=await post('server/report',{id:created.session.id,dispatchKey:assignment.session.key,status:'Fullfilled',progress:1,joinKey:'UNVERIFIED'},true);
    if(blocked.status!==409)throw Error('Unverified game readiness was accepted');
    const ended=await post('cancel',{id:created.session.id});if(ended.session?.status!=='Ended')throw Error('Cancellation failed');
    console.log('PASS: real HTTP queue, scoped assignment, observed progress, cancellation and join-verification gate. SIMULATED PROVIDER; no Pavlov match tested.');
  }finally{await close();}
}else {
  for(const signal of ['SIGTERM','SIGINT'])process.on(signal,()=>close().then(()=>process.exit(0)));
}
