// Deliberately allowlisted diagnostics. Never log envelopes, headers or native URLs.
import {legacySelection} from './native-instance-profiles.mjs';
const label=v=>typeof v==='string'&&/^[A-Za-z0-9_:-]{1,64}$/.test(v)&&!/^[a-f0-9]{64}$/i.test(v)?v:null;
export function traceSelection(build,envelope={}){
  const path=envelope.path;
  const operation=build==='update28'?/^\/sessions\/v1\/(create|status|join|cancel)$/.exec(path||'')?.[1]:/^\/v2\/server\/find\//.test(path||'')?'create':/^\/v1\/server\/(?:find\/)?(status|join|cancel|get)\//.exec(path||'')?.[1];
  const result={build,operation:operation||'invalid'};
  if(operation!=='create')return result;
  let body=envelope.body||{},settings=body.settings;
  if(build==='update22'){
    const p=typeof path==='string'?path.split('/'):[];
    if(p.length===7&&label(p[4])&&label(p[5]))body={...legacySelection(p[4],p[5]),region:p[6]};
    settings=envelope.body;
  }
  Object.assign(result,{map:label(body.map),mode:label(body.mode),requestedRegion:label(body.region),manifest:typeof envelope.workshopManifestId==='string'&&/^[1-9][0-9]{0,19}$/.test(envelope.workshopManifestId)?envelope.workshopManifestId:null});
  result.options={};
  for(const k of ['bCompetitive','bHardcore','matchLength','matchType','weaponFilter']){
    const v=settings?.[k];result.options[k]=typeof v==='boolean'||(Number.isSafeInteger(v)&&Math.abs(v)<=100000)?v:label(v);
  }
  for(const k of ['team0','team1'])result.options[k+'Count']=Array.isArray(settings?.[k])?settings[k].length:null;
  return result;
}
export function traceResult(layer,traceId,selection,status,answer){
  if(selection.operation!=='create'&&selection.operation!=='join'&&selection.operation!=='cancel'&&status<400)return;
  const error=typeof answer?.error==='string'?answer.error.replace(/Bearer\s+\S+/gi,'Bearer [redacted]').replace(/\b[a-f0-9]{64}\b/gi,'[redacted]').replace(/[^\x20-\x7e]/g,' ').slice(0,300):undefined;
  const id=answer?.lobbyId;
  console.log(JSON.stringify({event:'native-client-request',layer,traceId,...selection,status,...(error?{error}:{}),...(/^[a-f0-9-]{36}$/.test(id||'')?{allocationId:id}:{}),...(answer?.routing?{hostingRegion:label(answer.routing.hostingRegion)}:{})}));
}
