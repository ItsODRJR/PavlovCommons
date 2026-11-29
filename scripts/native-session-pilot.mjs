// A separate loopback-only development service. Never install behind a public proxy.
import http from 'node:http';
import {DatabaseSync} from 'node:sqlite';
import {randomBytes,randomUUID} from 'node:crypto';
import {mkdir,writeFile} from 'node:fs/promises';
import {resolve,join} from 'node:path';
import {createNativeSessionPilot} from '../lib/native-session-pilot.mjs';

const check=process.argv.includes('--check');
const folder=resolve('.local','native-session-pilot-'+randomUUID());
await mkdir(folder,{recursive:true,mode:0o700});
const pilotToken=randomBytes(32).toString('hex'),providerToken=randomBytes(32).toString('hex');
const db=new DatabaseSync(join(folder,'sessions.sqlite'));
const coordinator=createNativeSessionPilot({db,pilotToken,providers:[{id:'pilot-provider',token:providerToken,maps:['datacenter'],modes:['SND'],regions:['America']}]});
const server=http.createServer(async(req,res)=>{
  res.setHeader('Content-Type','application/json');res.setHeader('Cache-Control','no-store');
  let status=200,answer;
  try {
    const local=server.address(),expected='127.0.0.1:'+local.port;
    if(req.headers.host!==expected||req.headers['x-forwarded-for']||req.headers['x-commons-client-ip']||req.headers.origin&&req.headers.origin!=='http://'+expected)throw Object.assign(Error('Pilot origin rejected'),{status:403});
    if(req.method==='GET'&&req.url==='/_commons/native-health')answer={pilot:true,scope:'loopback-only',gameServerAssigned:false,joinWireVerified:false};
    else {
      if(!/^application\/json(?:;|$)/i.test(req.headers['content-type']||''))throw Object.assign(Error('JSON required'),{status:415});
      let bytes=0;const chunks=[];
      for await(const c of req){bytes+=c.length;if(bytes>32768)throw Object.assign(Error('Request too large'),{status:413});chunks.push(c);}
      let body;try{body=JSON.parse(Buffer.concat(chunks).toString('utf8'));}catch{throw Object.assign(Error('Invalid JSON'),{status:400});}
      answer=coordinator.route({path:req.url,method:req.method,body,headers:req.headers,remoteAddress:req.socket.remoteAddress});
    }
  }catch(error){status=error.status||500;answer={result:'Error',error:status===500?'Native pilot request failed':error.message};}
  res.writeHead(status);res.end(JSON.stringify(answer));
});
server.requestTimeout=5000;server.headersTimeout=5000;server.maxConnections=16;server.maxHeadersCount=32;
const port=check?0:3130;
await new Promise((yes,no)=>{server.once('error',no);server.listen(port,'127.0.0.1',yes);});
const origin='http://127.0.0.1:'+server.address().port;
await writeFile(join(folder,'client.json'),JSON.stringify({enabled:true,origin,token:pilotToken}),{mode:0o600});
await writeFile(join(folder,'provider.json'),JSON.stringify({origin,id:'pilot-provider',token:providerToken}),{mode:0o600});
console.log('Native session coordinator pilot: '+origin);
console.log('No game binaries are launched; native join-key verification is disabled.');
console.log('Private configuration directory: '+folder);
async function close(){await new Promise(r=>server.close(r));db.close();}
if(check) {
  try {
    async function post(path,body,provider=false) {
      const r=await fetch(origin+'/sessions/v1/'+path,{method:'POST',headers:{'Content-Type':'application/json',Authorization:'Bearer '+(provider?providerToken:pilotToken),...(provider?{'X-Commons-Provider':'pilot-provider'}:{})},body:JSON.stringify(body),signal:AbortSignal.timeout(3000)});
      return {status:r.status,...await r.json()};
    }
    const created=await post('create',{map:'datacenter',mode:'SND',region:'America',settings:{bCompetitive:false,bHardcore:false,matchLength:9,matchType:'Normal',team0:[],team1:[],weaponFilter:'None'}});
    if(created.status!==200||created.session.status!=='Pending')throw Error('Session was not queued');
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
