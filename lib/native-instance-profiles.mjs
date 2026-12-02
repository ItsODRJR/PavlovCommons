// Operator-declared capabilities; these do not claim a map has been live-tested.
import {isIP} from 'node:net';
const builds=new Set(['update22','update28']);
export const nativeModePattern=/^[A-Z][A-Z0-9_]{0,31}$/;
// U22 has emitted both map/mode and mode/map paths. Recognize mode tokens
// before applying the legacy casing fallback; uppercase stock map IDs are valid.
// This set disambiguates order only, and does not restrict accepted modes.
const familiarModes=new Set(['DM','TDM','SND','GUN','CUSTOM','TTT','WW2','KOTH','OITC','TANKTDM','ZOMBIES','HIDE']);
// Original stock IDs disambiguate mode-first uppercase paths even when a
// mode is absent from the familiar-mode hints. This grants no capability.
const stockIds=new Set('bridge bunker containeryard datacenter datacenter_night foundation haguenau hospital industry industry_night killhouse mainarea odcontainers prisonbreak range sand sand_night santorini santorini_night siberia stanligrad stanligrad_night station station_night tutorial ww2range'.split(' '));
export function legacySelection(first,second){
  const a=first.toUpperCase(),b=second.toUpperCase();
  const isMap=v=>stockIds.has(v.toLowerCase())||/^UGC[0-9]+$/i.test(v);
  const reversed=(!isMap(first)&&isMap(second)) || (familiarModes.has(a)&&!familiarModes.has(b))
    || (!familiarModes.has(b)&&nativeModePattern.test(first)&&(/^UGC[0-9]+$/i.test(second)||!nativeModePattern.test(second)));
  const [map,mode]=reversed?[second,first]:[first,second];
  return {map,mode:mode.toUpperCase()};
}
export const acceptsNativeCapability=(values,value)=>values.includes('*')||values.includes(value);
export const nativeRegionPreferences=['America','Europe','Asia-Pacific'];
export function nativeRegion(value){
  const regions={America:'America',Europe:'Europe',Asia:'Asia-Pacific',AsiaPacific:'Asia-Pacific','Asia Pacific':'Asia-Pacific','Asia-Pacific':'Asia-Pacific'};
  return typeof value==='string'&&Object.hasOwn(regions,value)?regions[value]:null;
}
function names(values,pattern){return Array.isArray(values)&&values.length>0&&values.length<=100&&values.every(v=>typeof v==='string'&&pattern.test(v))&&new Set(values).size===values.length;}
export function nativeInstanceProfile(value){
  if(!value||value.version!==1||!builds.has(value.build)||!Array.isArray(value.instances)||value.instances.length<1||value.instances.length>256)throw Error('Invalid native instance profile');
  const ports=[value.clientPort,value.workerPort];
  if(ports.some(p=>!Number.isInteger(p)||p<1024||p>65535)||ports[0]===ports[1])throw Error('Invalid native service ports');
  const ids=new Set(),endpoints=new Set();
  const instances=value.instances.map(i=>{
    if(typeof (i.enabled??false)!=='boolean'||typeof (i.draining??false)!=='boolean')throw Error('Invalid worker availability');
    if(i.build&&i.build!==value.build)throw Error('Mixed-build instance profiles are not allowed');
    if(!i||!/^[a-zA-Z0-9_-]{1,64}$/.test(i.id)||ids.has(i.id)||isIP(i.address)!==4||!Number.isInteger(i.port)||i.port<1024||i.port>65135)throw Error('Invalid or duplicate game instance');
    if(!names(i.maps,/^(?:\*|[a-z][a-z0-9_]{0,63}|UGC[0-9]{1,20})$/)||!names(i.modes,/^(?:\*|[A-Z][A-Z0-9_]{0,31})$/)||!names(i.regions,/^[a-zA-Z ]{1,32}$/))throw Error('Invalid instance capabilities');
    for(const port of [i.port,i.port+400]){const endpoint=i.address+':'+port;if(endpoints.has(endpoint))throw Error('Overlapping game instance ports');endpoints.add(endpoint);}
    ids.add(i.id);return {id:i.id,build:value.build,address:i.address,port:i.port,maps:[...i.maps],modes:[...i.modes],regions:[...i.regions]};
  });
  return {version:1,build:value.build,clientPort:value.clientPort,workerPort:value.workerPort,instances};
}

// Operator capacity policy; never supplied by a player or inferred from RAM.
export function nativePoolLimits(value,capacity){
  const pool=value??{};
  if(!pool||typeof pool!=='object'||Array.isArray(pool)||Object.keys(pool).some(k=>!['maxQueued','queueTimeoutSeconds'].includes(k)))throw Error('Invalid worker pool policy');
  const maxQueued=pool.maxQueued??capacity,queueTimeoutSeconds=pool.queueTimeoutSeconds??90;
  if(!Number.isInteger(maxQueued)||maxQueued<0||maxQueued>1024||!Number.isInteger(queueTimeoutSeconds)||queueTimeoutSeconds<30||queueTimeoutSeconds>900)throw Error('Invalid worker pool limits');
  return {maxQueued,queueTimeoutSeconds};
}
