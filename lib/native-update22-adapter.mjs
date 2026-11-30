// Original Update 22 wire protocol. Secrets in legacy paths must never be logged.
import {nativeModePattern} from './native-instance-profiles.mjs';
const reject=(status,message)=>{throw Object.assign(Error(message),{status});};
const idPattern=/^[a-f0-9-]{36}$/;
function parts(path){if(typeof path!=='string'||path.length>2048||path.includes('?'))reject(400,'Invalid legacy session path');return path.split('/').filter(Boolean).map(v=>decodeURIComponent(v));}
export function legacyWorkerKey(path){const p=parts(path);if(p[0]!=='v1'||p[1]!=='server')return null;return p[2]==='query'&&p.length===6?p[5]:['ready','report','terminate'].includes(p[2])?p[4]:null;}
export function createUpdate22Adapter({coordinator,workers}) {
  const call=(name,request,body)=>coordinator.route({...request,path:'/sessions/v1/'+name,method:'POST',body});
  function client(request){
    const p=parts(request.path);
    if(request.method==='POST'&&p.length===6&&p.slice(0,3).join('/')==='v2/server/find'){
      let [map,mode,region]=p.slice(3);if(nativeModePattern.test(map)&&(/^UGC[0-9]+$/i.test(mode)||!nativeModePattern.test(mode)))[map,mode]=[mode,map];
      const answer=call('create',request,{map,mode,region,settings:request.body});return {id:answer.session.id};
    }
    if(request.method!=='GET'||p[0]!=='v1'||p[1]!=='server')reject(404,'Unknown Update 22 client route');
    if(p[2]==='find'&&['status','cancel'].includes(p[3])&&p.length===5){
      const answer=call(p[3]==='cancel'?'cancel':'status',request,{id:p[4]}),s=answer.session;
      if(p[3]==='cancel')return {result:'OK'};
      if(s.status==='Ended')reject(409,'Session ended');
      return {status:s.status==='Fullfilled'?'FULFILLED':s.status==='Pending'?'PENDING':'FULFILLING',...(s.status==='Fullfilled'?{gameSession:s.id}:{})};
    }
    if(p[2]==='join'&&p.length===5){
      if(!idPattern.test(p[3])||!/^\d{1,20}$/.test(p[4]))reject(400,'Invalid legacy join');
      const answer=call('join',request,{id:p[3]});if(answer.session.status!=='Fullfilled')reject(409,'Original server is not ready');
      const worker=workers.find(w=>w.adapter.owns(p[3]));if(!worker)reject(409,'Session worker unavailable');return {connectUrl:worker.adapter.connectUrl(p[3],{legacySessionKey:true})};
    }
    if(p[2]==='get'&&p[3]==='full'&&p.length===5){const s=coordinator.describe(p[4],request.headers);return {id:s.id,...s.draft};}
    reject(404,'Unknown Update 22 client route');
  }
  function worker(request){
    const p=parts(request.path),key=legacyWorkerKey(request.path),instance=workers.find(w=>w.key===key);
    if(!instance)reject(401,'Worker authorization rejected');
    if(request.method!=='GET')reject(405,'Legacy worker requires GET');
    const forward=(path,body)=>instance.adapter.route({...request,path:'/sessions/v1/server/'+path,method:'POST',body,headers:{serverkey:key}});
    if(p[2]==='query'){
      const assignment=forward('dispatch',{region:p[3],port:Number(p[4])}).session;
      return {result:'OK',...assignment};
    }
    const id=p[3];if(!idPattern.test(id))reject(400,'Invalid legacy assignment');
    if(p[2]==='ready'&&p.length===5)forward('report',{id,status:'Fullfilled',progress:1});
    else if(p[2]==='terminate'&&p.length===5)forward('report',{id,status:'Ended',progress:1});
    else if(p[2]==='report'&&p.length===10){
      if(!/^\d{1,3}$/.test(p[9]))reject(400,'Invalid legacy player count');
      forward('report',{id,playerCount:Number(p[9])});
    }else reject(404,'Unknown Update 22 worker route');
    return {result:'OK'};
  }
  return {client,worker};
}
