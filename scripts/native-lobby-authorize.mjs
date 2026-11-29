// Optional headless HTTPS acceptance client. Uses real Steam browser consent,
// never a shared pilot key or a simulated provider. State contains secrets.
import {mkdir,stat,writeFile,rename} from 'node:fs/promises';
import {dirname,isAbsolute} from 'node:path';
import {randomUUID} from 'node:crypto';
const option=name=>process.argv.find(v=>v.startsWith('--'+name+'='))?.slice(name.length+3);
const base=option('directory'),build=option('build'),file=option('state');
async function main(){
  const u=new URL(base);
  if(u.protocol!=='https:'||u.username||u.password||u.pathname!=='/'||u.search||u.hash||!['update22','update28'].includes(build)||!file||!isAbsolute(file))throw Error('Use --directory=HTTPS_ORIGIN --build=update22|update28 --state=PRIVATE_ABSOLUTE_FILE');
  await mkdir(dirname(file),{recursive:true,mode:0o700});
  const folder=await stat(dirname(file));
  if(folder.mode&0o077||folder.uid!==process.getuid())throw Error('Use a private state folder owned by this user');
  async function api(path,body,token){
    const r=await fetch(u.origin+path,{method:'POST',headers:{'Content-Type':'application/json',...(token?{Authorization:'Bearer '+token}:{})},body:JSON.stringify(body),redirect:'error',signal:AbortSignal.timeout(15000)});
    const reader=r.body.getReader();let bytes=0;const chunks=[];
    try{for(;;){const {done,value}=await reader.read();if(done)break;bytes+=value.length;if(bytes>32768)throw Error('Response too large');chunks.push(Buffer.from(value));}}finally{await reader.cancel();}
    const v=JSON.parse(Buffer.concat(chunks).toString('utf8'));if(!r.ok)throw Error('HTTPS lobby request rejected: '+r.status);return v;
  }
  const flow=await api('/api/lobbies/auth/device',{build});
  if(!/^[a-f0-9]{64}$/.test(flow.id)||!/^[a-f0-9]{64}$/.test(flow.proof))throw Error('Invalid device request');
  const browser=new URL(flow.authorizationUrl);const q=[...browser.searchParams];
  if(browser.origin!==u.origin||browser.pathname!=='/api/lobbies/auth/start'||browser.username||browser.password||browser.hash||q.length!==1||q[0][0]!=='flow'||q[0][1]!==flow.id)throw Error('Unexpected authorization URL');
  const state={directory:u.origin,build,id:flow.id,proof:flow.proof};
  await writeFile(file,JSON.stringify(state),{mode:0o600,flag:'wx'});
  async function save(){const pending=file+'.'+randomUUID()+'.pending';await writeFile(pending,JSON.stringify(state),{mode:0o600,flag:'wx'});await rename(pending,file);}
  console.log('Open Steam sign-in in your own browser: '+browser.href);
  console.log('Authorize only if you initiated this check. Never share the private state file.');
  let token;
  const deadline=Date.now()+600000;
  while(Date.now()<deadline){
    await new Promise(r=>setTimeout(r,3000));
    const result=await api('/api/lobbies/auth/poll',{id:flow.id,proof:flow.proof});
    if(result.state==='authorized'){
      if(!/^[a-f0-9]{64}$/.test(result.token)||result.build!==build)throw Error('Invalid authorization');
      token=result.token;state.token=token;state.expiresAt=result.expiresAt;delete state.proof;await save();break;
    }
    if(result.state==='consumed')throw Error('Authorization was already consumed');
  }
  if(!token)throw Error('Steam sign-in timed out');
  console.log('Real Steam browser authorization completed over verified HTTPS.');
  if(!process.argv.includes('--check-stock'))return;
  const settings={bCompetitive:false,bHardcore:false,matchLength:9,matchType:'Normal',team0:[],team1:[],weaponFilter:'None'};
  const created=await api('/api/lobbies/'+build+'/request',{method:'POST',path:build==='update22'?'/v2/server/find/datacenter/SND/America':'/sessions/v1/create',body:build==='update22'?settings:{map:'datacenter',mode:'SND',region:'America',settings}},token);
  state.lobbyId=created.lobbyId;await save();
  const until=Date.now()+180000;
  while(Date.now()<until){
    await new Promise(r=>setTimeout(r,2000));
    const reply=await api('/api/lobbies/'+build+'/request',{method:build==='update22'?'GET':'POST',path:build==='update22'?'/v1/server/find/status/'+state.lobbyId:'/sessions/v1/status',body:build==='update22'?{}:{id:state.lobbyId}},token);
    const status=build==='update22'?reply.native.status:reply.native.session.status;
    if(['FULFILLED','Fullfilled'].includes(status)){
      state.stockWorkerReady=true;state.playerJoinTested=false;await save();
      console.log('Original worker reported stock-map readiness. No player join or playable match is claimed.');return;
    }
  }
  throw Error('Stock-map readiness did not complete within the check window');
}
main().catch(()=>{console.error('Native lobby authorization/check did not finish. Inspect service state without sharing credentials or raw state files.');process.exitCode=1;});
