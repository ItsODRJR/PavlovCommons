// Isolated original-server wire adapter. Never mount on the public directory.
import {timingSafeEqual} from 'node:crypto';
import {isIP} from 'node:net';

const reject=(status,message)=>{throw Object.assign(Error(message),{status});};
export function createNativeWorkerPilot({coordinator,workerKey,providerToken,address,port,providerId='pilot-provider',regions=['America']}) {
  if(!/^[a-zA-Z0-9_-]{1,64}$/.test(providerId))throw Error('Invalid provider identity');
  if(!/^[a-f0-9]{64}$/.test(workerKey)||!/^[a-f0-9]{64}$/.test(providerToken)||isIP(address)!==4||!Number.isInteger(port)||port<1024||port>65535)throw Error('Invalid isolated worker configuration');
  const headers={authorization:'Bearer '+providerToken,'x-commons-provider':providerId};
  const call=(path,body)=>coordinator.route({path:'/sessions/v1/server/'+path,method:'POST',body,headers,remoteAddress:'127.0.0.1'});
  let assignment=null,state='Dispatching',progress=0;
  function route({path,method,body,headers:incoming,remoteAddress}) {
    if(!['127.0.0.1','::1','::ffff:127.0.0.1'].includes(remoteAddress))reject(403,'Worker pilot is loopback only');
    const key=incoming.serverkey;
    if(typeof key!=='string'||Buffer.byteLength(key)!==64||!timingSafeEqual(Buffer.from(key),Buffer.from(workerKey)))reject(401,'Worker authorization rejected');
    if(method!=='POST'||!body||typeof body!=='object'||Array.isArray(body))reject(400,'Worker JSON POST required');
    if(path==='/sessions/v1/server/dispatch') {
      if(body.port!==port||!regions.includes(body.region))reject(409,'Worker does not match its configured endpoint');
      const reply=call('dispatch',{});
      if(!reply.session)reject(503,'No queued session');
      if(assignment?.id!==reply.session.id){state='Dispatching';progress=0;}
      assignment=reply.session;return reply;
    }
    if(path!=='/sessions/v1/server/report')reject(404,'Unknown worker route');
    if(!assignment){const restored=coordinator.assigned(headers);if(restored?.id===body.id){assignment=restored;state=restored.state;progress=restored.progress;}}
    if(!assignment||body.id!==assignment.id)reject(403,'Worker assignment mismatch');
    if(Object.keys(body).some(k=>!['id','status','progress','playerCount','maxPlayerCount'].includes(k)))reject(400,'Unmeasured worker field');
    const nextState=body.status??state,nextProgress=body.progress??(nextState==='Fullfilled'?1:progress);
    for(const field of ['playerCount','maxPlayerCount'])if(body[field]!==undefined&&(!Number.isInteger(body[field])||body[field]<0||body[field]>128))reject(400,'Invalid worker player count');
    const reply=call('report',{id:assignment.id,dispatchKey:assignment.key,status:nextState,progress:nextProgress,joinKey:assignment.key,source:'original-native-worker'});
    state=nextState;progress=nextProgress;return reply;
  }
  function connectUrl(id,{legacySessionKey=false}={}) {
    if(!assignment||id!==assignment.id||state!=='Fullfilled')reject(409,'Original server has not reported readiness');
    // UPavlovLobby passes this field to APlayerController::ConsoleCommand,
    // not ClientTravel. The endpoint is pinned above, never request text.
    // Update 22 PreLogin checks the key option against this match's dispatch key.
    // This is a match credential, never the worker's SERVERKEY.
    return 'open '+address+':'+port+(legacySessionKey?'?key='+assignment.key:'');
  }
  return {route,connectUrl,owns:id=>assignment?.id===id};
}
