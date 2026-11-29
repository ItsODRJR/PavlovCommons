// Loopback-only protocol observation. Never logs auth header/body values and
// never fabricates a successful authentication or player session.
import http from 'node:http';
import { appendFileSync, mkdirSync,readFileSync,writeFileSync,renameSync } from 'node:fs';
import {publicDetails,freshState,reportFromDetails,nativeSuccess} from './native-protocol.mjs';
const port=Number(process.env.NATIVE_PROBE_PORT||3107);
const logFile=process.env.NATIVE_PROBE_SIDE==='server'?'.local/native-server-requests.jsonl':'.local/native-directory-requests.jsonl';
if(!Number.isInteger(port)||port<1024||port>65535)throw Error('Invalid probe port');
mkdirSync('.local',{recursive:true});
function shape(value,depth=0){
  if(depth>4)return 'depth-limit';
  if(Array.isArray(value))return {type:'array',length:value.length};
  if(value&&typeof value==='object')return Object.fromEntries(Object.entries(value).slice(0,60).map(([k,v])=>[k,shape(v,depth+1)]));
  return value===null?'null':typeof value;
}
http.createServer(async(req,res)=>{
  let size=0,chunks=[];
  for await(const chunk of req){size+=chunk.length;if(size>65536){res.writeHead(413);res.end();return;}chunks.push(chunk);}
  if(!req.url.startsWith('/')){res.writeHead(400);res.end();return;}
  // Treat repeated leading slashes as an origin-form path, not a new host.
  const url=new URL('http://localhost'+req.url);let bodyShape='none',body=null;
  if(size){try{body=JSON.parse(Buffer.concat(chunks).toString('utf8'));bodyShape=shape(body);}catch{bodyShape='non-json';}}
  const safePath=('/'+url.pathname.replace(/^\/+/,''))
    .replace(/\b\d{17}\b/g,'<account-id>').replace(/\b[0-9a-f]{32}\b/gi,'<id>');
  const record={time:new Date().toISOString(),method:req.method,path:safePath,queryKeys:[...url.searchParams.keys()],bodyBytes:size,bodyShape,authorizationPresent:Boolean(req.headers.authorization)};
  appendFileSync(logFile,JSON.stringify(record)+'\n');
  console.log(JSON.stringify(record));
  const send=(code,value)=>{const data=JSON.stringify(code===200?nativeSuccess(value):value);res.writeHead(code,{'Content-Type':'application/json','Cache-Control':'no-store','Content-Length':Buffer.byteLength(data),Connection:'close'});res.end(data);};
  if(process.env.NATIVE_PROBE_SIDE==='server'&&req.method==='POST'&&safePath==='/servers/v1/heartbeat'){
    try{
      const details=publicDetails(body),state={receivedAt:Date.now(),details,source:'native-heartbeat',authenticationVerified:false};
      writeFileSync('.local/native-server-state.pending',JSON.stringify(state),{mode:0o600});renameSync('.local/native-server-state.pending','.local/native-server-state.json');
      // This acknowledges receipt of a loopback report, not Steam/EAC identity.
      if(process.env.NATIVE_AGENT_CONFIG){
        const config=JSON.parse(readFileSync(process.env.NATIVE_AGENT_CONFIG,'utf8'));
        const reply=await fetch(config.directory+'/api/servers/'+config.serverId+'/heartbeat',{method:'POST',redirect:'error',signal:AbortSignal.timeout(2000),headers:{'Content-Type':'application/json',Authorization:'Bearer '+config.token},body:JSON.stringify(reportFromDetails(details))});
        if(!reply.ok)console.log('Directory report rejected: HTTP '+reply.status);
      }
      const registration=JSON.parse(readFileSync('.local/native-test-listing.json','utf8'));
      send(200,{hash:registration.nativeHash});return;
    }catch(e){console.log('Native report rejected: '+e.message);send(400,{error:'Native report rejected; inspect local setup.'});return;}
  }
  if(process.env.NATIVE_PROBE_SIDE!=='server'&&req.method==='POST'&&safePath==='/servers/v1/list'){
    try{
      const state=JSON.parse(readFileSync('.local/native-server-state.json','utf8'));
      const local=JSON.parse(readFileSync('.local/native-test-listing.json','utf8'));
      const reply=await fetch('http://127.0.0.1:3000/api/servers/'+local.listingId,{redirect:'error',signal:AbortSignal.timeout(2000)});
      if(!reply.ok)throw Error('Listing unpublished or unavailable');
      const listing=await reply.json();
      const servers=freshState(state)&&listing.published?[{...state.details,hash:state.details.hash||local.nativeHash,ip:local.ip,port:local.port}]:[];
      // Response envelope remains experimental until the native browser renders it.
      send(200,{servers});return;
    }catch(e){send(503,{error:'Published test server is unavailable'});return;}
  }
  send(501,{error:'Community protocol probe: this route is not implemented or authenticated.'});
}).listen(port,'127.0.0.1',()=>console.log('Native directory observation: http://127.0.0.1:'+port));
