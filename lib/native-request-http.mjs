// Narrow, read-only gateway during a zero-disconnect directory upgrade.
// Authentication mutations stay on the primary directory process.
import {isIP} from 'node:net';
import {randomUUID} from 'node:crypto';
import {traceSelection,traceResult} from './native-trace.mjs';
export function nativeRequestHandler({route,origin,now=Date.now}) {
  if(new URL(origin).protocol!=='https:'||new URL(origin).origin!==origin)throw Error('Exact HTTPS origin required');
  const buckets=new Map();
  const fail=(status,message)=>{throw Object.assign(Error(message),{status});};
  function rate(key,limit){
    const minute=Math.floor(now()/60000);
    if(buckets.size>=10000)for(const [k,v] of buckets)if(v.minute!==minute)buckets.delete(k);
    let b=buckets.get(key);
    if(!b||b.minute!==minute){if(!b&&buckets.size>=10000)fail(429,'Gateway busy');b={minute,count:0};buckets.set(key,b);}
    if(++b.count>limit)fail(429,'Too many lobby requests');
  }
  return async(req,res)=>{
    req.commonsTraceId=randomUUID();let selection={build:'unknown',operation:'invalid'};
    const send=(status,body)=>{traceResult('gateway',req.commonsTraceId,selection,status,body);res.writeHead(status,{'Content-Type':'application/json','Cache-Control':'no-store','X-Commons-Request-Id':req.commonsTraceId});res.end(JSON.stringify(body));};
    try{
      if(!['127.0.0.1','::1','::ffff:127.0.0.1'].includes(req.socket.remoteAddress))fail(403,'Private gateway');
      if(req.headers.host!==new URL(origin).host||req.headers['x-forwarded-proto']!=='https')fail(403,'HTTPS proxy required');
      if(req.headers.origin&&req.headers.origin!==origin)fail(403,'Cross-site request rejected');
      if(req.headers['sec-fetch-site']==='cross-site')fail(403,'Cross-site request rejected');
      const ip=req.headers['x-commons-client-ip'];if(typeof ip!=='string'||!isIP(ip))fail(403,'Trusted client address required');
      rate(ip+':gateway',600);
      const path=req.url,method=req.method;
      if(!(method==='GET'&&path==='/api/lobbies/config')&&!(method==='POST'&&/^\/api\/lobbies\/(update22|update28)\/request$/.test(path)))fail(404,'Unknown gateway route');
      if(Number(req.headers['content-length']||0)>32768)fail(413,'Request too large');
      let b={};
      if(method==='POST'){
        if(!/^application\/json(?:;|$)/i.test(req.headers['content-type']||''))fail(415,'JSON required');
        const chunks=[];let bytes=0;
        for await(const chunk of req){bytes+=chunk.length;if(bytes>32768)fail(413,'Request too large');chunks.push(chunk);}
        try{b=JSON.parse(Buffer.concat(chunks).toString('utf8'));}catch{fail(400,'Invalid JSON');}
        if(!b||typeof b!=='object'||Array.isArray(b))fail(400,'JSON object required');
        selection=traceSelection(/^\/api\/lobbies\/(update22|update28)\//.exec(path)?.[1],b);
      }
      await route({path,method,b,req,res,ip,send,rate});
    }catch(e){send(e.status||500,{error:e.status?e.message:'Lobby gateway failed'});}
  };
}
