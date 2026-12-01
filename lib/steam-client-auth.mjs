// Only Steam's secure response supplies identity. Never trust a client SteamID.
import {steamIdentity,lobbyError as fail} from './native-lobby-protocol.mjs';
export async function verifySteamClientTicket(ticket,{fetcher=fetch,key=process.env.STEAM_WEB_API_KEY}={}){
 if(typeof ticket!=='string'||ticket.length<80||ticket.length>8192||ticket.length%2||!/^[a-fA-F0-9]+$/.test(ticket))fail(400,'Invalid Steam session ticket');
 if(!key)fail(503,'This community has not enabled Steam client sign-in');
 const url=new URL('https://api.steampowered.com/ISteamUserAuth/AuthenticateUserTicket/v1/');
 url.searchParams.set('key',key);url.searchParams.set('appid','555160');url.searchParams.set('ticket',ticket);
 let reply;
 try {
  const r=await fetcher(url,{redirect:'error',signal:AbortSignal.timeout(8000)});
  if(!r.ok)fail(503,'Steam verification is temporarily unavailable');
  const reader=r.body.getReader(),chunks=[];let size=0;
  try{for(;;){const {done,value}=await reader.read();if(done)break;size+=value.length;if(size>16384)throw Error();chunks.push(Buffer.from(value));}}finally{await reader.cancel();}
  reply=JSON.parse(Buffer.concat(chunks).toString('utf8'));
 }catch{fail(503,'Steam verification is temporarily unavailable');}
 const p=reply?.response?.params;
 if(p?.result!=='OK'||!steamIdentity.test(p?.steamid||''))fail(401,'Steam could not verify this session. Open Steam and try again');
 return {steamId:p.steamid};
}
