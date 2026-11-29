import {isIP} from "node:net";
// Discovery has no administration, authentication or session-success endpoints.
export function publicIPv4(value) {
  if (isIP(value)!==4) return false;
  const [a,b]=value.split(".").map(Number);
  return !(a===0 || a===10 || a===127 || a>=224 || (a===169&&b===254) || (a===172&&b>=16&&b<=31) || (a===192&&[0,168].includes(b)) || (a===100&&b>=64&&b<=127) || (a===198&&[18,19,51].includes(b)) || (a===203&&b===0));
}
export function nativeListings(listings,build) {
  return listings.filter(s=>s.published && s.gameBuild===build && s.agentStatus==="reporting" && s.gameStatus!=="offline" && s.telemetry?.source!=="simulator" && (s.connectionMode!=="relay" || s.relayStatus==="active")).flatMap(s=>{
    const match=/^([0-9.]+):(\d{1,5})$/.exec(s.address || "");
    if (!match || !publicIPv4(match[1]) || +match[2]<1 || +match[2]>65535) return [];
    const map=s.telemetry?.currentMap || "";
    return [{hash:s.id.replaceAll("-",""),ip:match[1],port:+match[2],name:s.name,description:"Community-hosted "+build+"; public joining unverified",gameMode:s.rotation?.[0]?.mode || "CUSTOM",mapId:map,mapLabel:map,maxSlots:s.capacity || 0,...(Number.isInteger(s.telemetry?.players)?{slots:s.telemetry.players}:{}),tags:[]}];
  }).slice(0,500);
}
