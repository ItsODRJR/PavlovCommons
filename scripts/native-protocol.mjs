// Experimental observed Update 28 heartbeat/list vocabulary. No session auth.
export function publicDetails(body){
  const d=body?.details;
  if(!d||typeof d!=='object'||Array.isArray(d))throw Error('details object required');
  const result={};
  for(const key of ['hash','ip','name','description','gameMode','mapLabel','mapId']){
    if(typeof d[key]!=='string'||d[key].length>512)throw Error('Invalid '+key);
    result[key]=d[key];
  }
  for(const key of ['port','slots','maxSlots']){
    if(!Number.isInteger(d[key])||d[key]<0||d[key]>(key==='port'?65535:1000))throw Error('Invalid '+key);
    result[key]=d[key];
  }
  for(const key of ['bPasswordProtected','bSecured']){
    if(typeof d[key]!=='boolean')throw Error('Invalid '+key);result[key]=d[key];
  }
  result.tags=Array.isArray(d.tags)?d.tags.filter(v=>typeof v==='string'&&v.length<128).slice(0,32):[];
  return result;
}
export function freshState(state,now=Date.now()){
  return Boolean(state&&Number.isFinite(state.receivedAt)&&now>=state.receivedAt&&now-state.receivedAt<10000);
}
export function reportFromDetails(d){
  return {source:'native-heartbeat',gameStatus:'online',currentMap:d.mapId||d.mapLabel||null,players:d.slots,build:null};
}
export function nativeSuccess(value){return {...value,result:'Success'};}
