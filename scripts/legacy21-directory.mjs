// Local Update 21 protocol adapter. Public discovery only; no Steam identity
// or successful player authentication is fabricated by this service.
import http from 'node:http';
import {appendFileSync,readFileSync,writeFileSync,renameSync,mkdirSync,readlinkSync} from 'node:fs';
import {resolve} from 'node:path';
const port=Number(process.env.LEGACY21_PORT||3109);
const build=process.env.LEGACY_BUILD||'update21';
if(!['update21','update22'].includes(build))throw Error('Unsupported legacy build');
const version=build==='update22'?22:21;
const prefix='.local/legacy'+version;
const gamePort=version===22?7788:7799;
if(!Number.isInteger(port)||port<1024||port>65535)throw Error('Invalid port');
mkdirSync('.local',{recursive:true});
if(process.env.LEGACY21_MONITOR==='1'){
  const refresh=()=>{
    try{
      const {pid}=JSON.parse(readFileSync('.local/'+build+'-ttt-process.json','utf8'));
      if(!Number.isInteger(pid)||readlinkSync('/proc/'+pid+'/exe')!==resolve('.local/'+build+'-server/Pavlov/Binaries/Linux/PavlovServer'))throw Error('Test server is not running');
      const log=readFileSync('.local/'+build+'-server/Pavlov/Saved/Logs/Pavlov.log','utf8');
      if(!log.includes('is '+pid+',')||!log.includes('StartPlay was called'))throw Error('This process has not reached StartPlay');
      const local=JSON.parse(readFileSync(prefix+'-listing.json','utf8'));
      const details={hash:local.hash,ip:local.ip,port:gamePort,name:'Pavlov Commons - ttt_town 2019 (U'+version+' test)',description:'Original Update '+version+' / September 2019 map. Join compatibility unverified.',gameMode:'CUSTOM',mapLabel:'ttt_town · September 2019',mapId:'UGC1773275497',maxSlots:8,bSecured:true,bPasswordProtected:false,tags:[]};
      // The native browser defaults an omitted slot count to zero. The platform
      // must retain unknown player counts; this is process/log observation.
      writeFileSync(prefix+'-state.pending',JSON.stringify({receivedAt:Date.now(),source:'process-and-log',gameStatus:'unknown',players:null,authenticationVerified:false,advertise:true,details}));renameSync(prefix+'-state.pending',prefix+'-state.json');
    }catch{/* Expiry removes a dead or not-yet-started server from native discovery. */}
  };
  refresh();setInterval(refresh,2000).unref();
}
function shape(v,depth=0){if(depth>3)return 'limit';if(Array.isArray(v))return {array:v.length};if(v&&typeof v==='object')return Object.fromEntries(Object.entries(v).slice(0,50).map(([k,x])=>[k,shape(x,depth+1)]));return v===null?'null':typeof v;}
http.createServer(async(req,res)=>{
  let bytes=0,chunks=[];for await(const c of req){bytes+=c.length;if(bytes>65536){res.writeHead(413);res.end();return;}chunks.push(c);}
  const url=new URL('http://localhost'+req.url);const path='/'+url.pathname.replace(/^\/+/, '');
  let body=null;try{body=JSON.parse(Buffer.concat(chunks).toString('utf8'));}catch{}
  appendFileSync(prefix+'-requests.jsonl',JSON.stringify({time:new Date().toISOString(),port,method:req.method,path:path.replace(/\b\d{17}\b/g,'<id>'),queryKeys:[...url.searchParams.keys()],bodyBytes:bytes,bodyShape:shape(body)})+'\n');
  function send(code,value){const text=JSON.stringify(value);res.writeHead(code,{'Content-Type':'application/json','Content-Length':Buffer.byteLength(text),'Cache-Control':'no-store',Connection:'close'});res.end(text);}
  if(path==='/v1/servers'&&req.method==='GET'){
    // Require fresh observation; process/log monitoring does not prove gameplay.
    let servers=[];
    try{const state=JSON.parse(readFileSync(prefix+'-state.json','utf8'));if(Date.now()-state.receivedAt>=0&&Date.now()-state.receivedAt<15000&&state.details&&state.advertise===true)servers=[state.details];}catch{}
    send(200,{servers});return;
  }
  if(/^\/v1\/server\/heartbeat\/\d+$/.test(path)&&req.method==='POST'){
    // Save private observation for schema verification. Never log credentials.
    const input=body?.details||body||{},details={};
    for(const key of ['hash','ip','name','description','gameMode','mapLabel','mapId','port','slots','maxSlots','bPasswordProtected','bSecured','tags'])if(Object.hasOwn(input,key))details[key]=input[key];
    writeFileSync(prefix+'-observed-heartbeat.pending',JSON.stringify({receivedAt:Date.now(),details}),{mode:0o600});renameSync(prefix+'-observed-heartbeat.pending',prefix+'-observed-heartbeat.json');
    send(200,{});return;
  }
  send(501,{error:'This public directory endpoint does not implement authentication or sessions.'});
}).listen(port,'127.0.0.1',()=>console.log('Update 21 local directory: 127.0.0.1:'+port));
