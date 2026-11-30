// Publication is visibility; enrollment is authorization. Never conflate them.
export const hostEnrollmentTtlMs=30*86400000;
export function migrateVerifiedSteamHost(record,agent,now=Date.now()) {
  const data=record.data,steam=data.ownerSteam?.steamId;
  if(data.hostAuthorization||!agent||agent.revoked||!/^7656119\d{10}$/.test(steam||''))return false;
  // A historical Steam approval and the same scoped credential already allowed
  // this host to relay. Hiding that record must not remove its existing access.
  if(data.publication?.ownerSteam?.steamId!==steam)return false;
  data.hostAuthorization={steamId:steam,credentialHash:agent.token,expiresAt:now+hostEnrollmentTtlMs,legacyPublicEnrollment:true};
  return true;
}
export function hostRelayAuthorization(record,agent,{now=Date.now(),blockedIds=''}={}) {
  const fail=(status,message)=>{throw Object.assign(Error(message),{status});};
  if(!agent||agent.revoked||!agent.token)fail(401,'Host enrollment is revoked. Complete Steam host setup again.');
  const data=record.data,steam=data.ownerSteam?.steamId;
  if(steam&&blockedIds.split(',').map(x=>x.trim()).includes(steam))fail(403,'Relay hosting is unavailable for this Steam account.');
  const grant=data.hostAuthorization;
  if(grant){
    if(!steam||grant.steamId!==steam||grant.credentialHash!==agent.token||!Number.isSafeInteger(grant.expiresAt)||grant.expiresAt<=now)fail(401,'Host authorization expired or changed. Renew Steam host setup.');
  }else if(!data.published){
    // Existing public scoped enrollments remain compatible. A draft/private
    // host must use the new explicit Steam-approved enrollment flow.
    fail(409,'Complete private Steam host setup in the updated launcher. Public listing can stay off.');
  }
  return {verifiedPrivate:Boolean(grant),explicitRunning:Boolean(grant&&!grant.legacyPublicEnrollment),now};
}
export function requireRunningRelayHost(record,agent,options={}) {
  const state=hostRelayAuthorization(record,agent,options),data=record.data;
  const fresh=Number.isSafeInteger(data.lastReport)&&state.now>=data.lastReport&&state.now-data.lastReport<90000;
  if(!fresh||data.hostRuntime?.running===false||data.telemetry?.gameStatus==='offline'||(state.explicitRunning&&data.hostRuntime?.running!==true))throw Object.assign(Error('Start the enrolled host before requesting relay access; stopped or stale hosts cannot renew leases.'),{status:409});
  return state;
}
