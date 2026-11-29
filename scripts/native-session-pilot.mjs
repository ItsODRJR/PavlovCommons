// A separate loopback-only development service. Never install behind a public proxy.
import http from 'node:http';
import {DatabaseSync} from 'node:sqlite';
import {randomBytes,randomUUID} from 'node:crypto';
import {mkdir,writeFile,readFile,realpath,lstat} from 'node:fs/promises';
import {resolve,join,dirname,basename} from 'node:path';
import {createNativeSessionPilot} from '../lib/native-session-pilot.mjs';
import {createNativeWorkerPilot} from '../lib/native-worker-pilot.mjs';
import {nativeInstanceProfile} from '../lib/native-instance-profiles.mjs';
import {createUpdate22Adapter} from '../lib/native-update22-adapter.mjs';

const check=process.argv.includes('--check');
if(process.argv.slice(2).some(v=>!['--check','--native-trial'].includes(v)&&!['--native-address=','--profile=','--resume='].some(p=>v.startsWith(p))))throw Error('Unsupported native coordinator option');
const nativeTrial=process.argv.includes('--native-trial');
if(check&&nativeTrial)throw Error('The simulator check cannot enable a native trial');
const nativeAddress=process.argv.find(v=>v.startsWith('--native-address='))?.split('=')[1];
const profileFile=process.argv.find(v=>v.startsWith('--profile='))?.slice('--profile='.length);
if(check&&profileFile)throw Error('The default simulator check does not run instance profiles');
if(nativeTrial&&!nativeAddress&&!profileFile)throw Error('Explicit local trial address or instance profile required');
const profile=nativeInstanceProfile(profileFile?JSON.parse(await readFile(profileFile,'utf8')):{version:1,build:'update28',clientPort:3130,workerPort:3131,instances:[{id:'pilot-provider',address:nativeAddress||'127.0.0.1',port:19280,maps:['datacenter'],modes:['SND','TDM','DM','GUN'],regions:['America']}]});
const resume=process.argv.find(v=>v.startsWith('--resume='))?.slice('--resume='.length);
if(check&&resume)throw Error('The simulator check cannot resume a native trial');
const folder=resolve(resume||join('.local','native-session-pilot-'+randomUUID()));
if(resume&&(dirname(folder)!==resolve('.local')||!/^native-session-pilot-[a-f0-9-]{36}$/.test(basename(folder))||(await lstat(folder)).isSymbolicLink()||dirname(await realpath(folder))!==await realpath(resolve('.local'))))throw Error('Resume requires an existing private pilot directory within this checkout');
await mkdir(folder,{recursive:true,mode:0o700});
async function saved(name){const raw=await readFile(join(folder,name),'utf8');if(raw.length>(name==='instances.json'?65536:4096))throw Error('Invalid private pilot configuration');return JSON.parse(raw);}
const pilotToken=resume?(await saved('client.json')).token:randomBytes(32).toString('hex');
let previousInstances=[];
if(resume){try{previousInstances=await saved('instances.json');}catch(error){if(error.code!=='ENOENT')throw error;previousInstances=[{id:'pilot-provider',providerToken:(await saved('provider.json')).token,workerKey:nativeTrial?(await saved('worker.json')).key:randomBytes(32).toString('hex')}];}}
const instances=profile.instances.map(i=>({...i,providerToken:previousInstances.find(p=>p.id===i.id)?.providerToken||randomBytes(32).toString('hex'),workerKey:previousInstances.find(p=>p.id===i.id)?.workerKey||randomBytes(32).toString('hex')}));
const providerToken=instances[0].providerToken;
const db=new DatabaseSync(join(folder,'sessions.sqlite'));
const coordinator=createNativeSessionPilot({db,pilotToken,build:profile.build,allowUnverifiedNativeTrial:nativeTrial,providers:instances.map(i=>({...i,token:i.providerToken}))});
const workers=nativeTrial?instances.map(i=>({key:i.workerKey,id:i.id,adapter:createNativeWorkerPilot({coordinator,workerKey:i.workerKey,providerToken:i.providerToken,address:i.address,port:i.port,providerId:i.id,regions:i.regions})})):[];
const worker=workers[0]?.adapter;
const legacy=profile.build==='update22'?createUpdate22Adapter({coordinator,workers}):null;
function handler(workerIngress=false){return async(req,res)=>{
  res.setHeader('Content-Type','application/json');res.setHeader('Cache-Control','no-store');
  let status=200,answer;
  try {
    const local=(workerIngress?workerServer:server).address(),expected='127.0.0.1:'+local.port;
    if(req.headers.host!==expected||req.headers['x-forwarded-for']||req.headers['x-commons-client-ip']||req.headers.origin&&req.headers.origin!=='http://'+expected)throw Object.assign(Error('Pilot origin rejected'),{status:403});
    if(req.method==='GET'&&req.url==='/_commons/native-health')answer={pilot:true,scope:'loopback-only',gameServerAssigned:false,joinWireVerified:false};
    else {
      if(!(legacy&&req.method==='GET')&&!/^(?:application|text)\/json(?:;|$)/i.test((req.headers['content-type']||'').trim()))throw Object.assign(Error('JSON required'),{status:415});
      let bytes=0;const chunks=[];
      for await(const c of req){bytes+=c.length;if(bytes>32768)throw Object.assign(Error('Request too large'),{status:413});chunks.push(c);}
      let body;try{body=bytes?JSON.parse(Buffer.concat(chunks).toString('utf8')):{};}catch{throw Object.assign(Error('Invalid JSON'),{status:400});}
      const request={path:req.url,method:req.method,body,headers:req.headers,remoteAddress:req.socket.remoteAddress};
      if(legacy)answer=workerIngress?legacy.worker(request):legacy.client(request);
      else {
        if(workerIngress){const selected=workers.find(w=>w.key===req.headers.serverkey);if(!selected)throw Object.assign(Error('Worker authorization rejected'),{status:401});answer=selected.adapter.route(request);}
        else answer=coordinator.route(request);
        if(!workerIngress&&workers.length&&req.url==='/sessions/v1/join'){const selected=workers.find(w=>w.adapter.owns(body.id));if(!selected)throw Object.assign(Error('Session has no assigned worker'),{status:409});answer={result:'Success',connectUrl:selected.adapter.connectUrl(body.id)};}
      }
    }
  }catch(error){status=error.status||500;answer=legacy?{error:status,message:status===500?'Native pilot request failed':error.message}:{result:'Error',error:status===500?'Native pilot request failed':error.message};}
  // Developer service only: explain client failures without URLs, player IDs or credentials.
  if(!workerIngress&&status>=400&&status<500)console.warn('Native client request rejected: HTTP '+status+' - '+(legacy?answer.message:answer.error));
  res.writeHead(status);res.end(JSON.stringify(answer));
};}
const server=http.createServer(handler());
const workerServer=worker?http.createServer(handler(true)):null;
server.requestTimeout=5000;server.headersTimeout=5000;server.maxConnections=16;server.maxHeadersCount=32;
const port=check?0:profile.clientPort;
await new Promise((yes,no)=>{server.once('error',no);server.listen(port,'127.0.0.1',yes);});
if(workerServer){workerServer.requestTimeout=5000;workerServer.headersTimeout=5000;workerServer.maxConnections=64;workerServer.maxHeadersCount=32;await new Promise((yes,no)=>{workerServer.once('error',no);workerServer.listen(profile.workerPort,'127.0.0.1',yes);});}
const origin='http://127.0.0.1:'+server.address().port;
await writeFile(join(folder,'client.json'),JSON.stringify({enabled:true,origin,token:pilotToken}),{mode:0o600});
await writeFile(join(folder,'provider.json'),JSON.stringify({origin,id:instances[0].id,token:providerToken}),{mode:0o600});
await writeFile(join(folder,'instances.json'),JSON.stringify(instances),{mode:0o600});
await writeFile(join(folder,'profile.json'),JSON.stringify(profile),{mode:0o600});
if(worker){await mkdir(join(folder,'workers'),{recursive:true,mode:0o700});for(const i of instances){const config={id:i.id,build:profile.build,origin:'http://127.0.0.1:'+profile.workerPort,key:i.workerKey,port:i.port,region:i.regions[0]};await writeFile(join(folder,'workers',i.id+'.json'),JSON.stringify(config),{mode:0o600});if(instances.length===1)await writeFile(join(folder,'worker.json'),JSON.stringify(config),{mode:0o600});}}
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
