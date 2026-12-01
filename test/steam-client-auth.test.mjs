import test from 'node:test';
import assert from 'node:assert/strict';
import {DatabaseSync} from 'node:sqlite';
import {verifySteamClientTicket} from '../lib/steam-client-auth.mjs';
import {createNativeLobbyGateway} from '../lib/native-lobby-gateway.mjs';
const steam='76561198000000000',other='76561198000000001';
test('Steam ticket verification uses the fixed game and trusts only the secure Steam response',async()=>{
 let calls=0;
 const fetcher=async url=>{calls++;assert.equal(url.origin,'https://api.steampowered.com');assert.equal(url.searchParams.get('appid'),'555160');assert.equal(url.searchParams.get('key'),'private');return Response.json({response:{params:{result:'OK',steamid:steam}}});};
 assert.deepEqual(await verifySteamClientTicket('ab'.repeat(120),{key:'private',fetcher}),{steamId:steam});
 for(const ticket of ['',true,'a'.repeat(81),'zz'.repeat(120),'a'.repeat(8194)])await assert.rejects(verifySteamClientTicket(ticket,{key:'private',fetcher}),{status:400});
 assert.equal(calls,1);
 await assert.rejects(verifySteamClientTicket('ab'.repeat(120),{key:'private',fetcher:async()=>Response.json({response:{params:{result:'FAIL',steamid:steam}}})}),{status:401});
 await assert.rejects(verifySteamClientTicket('ab'.repeat(120),{key:'private',fetcher:async()=>new Response('x'.repeat(16385))}),{status:503});
});
test('desktop sign-in rejects identity forgery and replay, reuses its own cached session, and remains revocable',async()=>{
 const db=new DatabaseSync(':memory:');let identity=steam,deny=false,calls=0;
 const route=createNativeLobbyGateway({db,configs:{update28:{},update22:{}},blocked:()=>new Set(deny?[identity]:[]),verifyTicket:async()=>{calls++;return {steamId:identity};},loadProfile:async id=>({steamId:id,displayName:'Player'})});
 async function call(b,path='/api/lobbies/auth/steam-client',headers={}){
  let result;
  try{await route({path,method:'POST',b,req:{url:path,headers:{host:'example.test',...headers}},res:{},ip:'8.8.8.8',rate(){},send:(status,value)=>{result={status,value};}});}catch(e){result={status:e.status||500};}
  return result;
 }
 try{
  assert.equal((await call({build:'update28',ticket:'ab'.repeat(120),steamId:other})).status,400);assert.equal(calls,0);
  const first=await call({build:'update28',ticket:'ab'.repeat(120)});assert.equal(first.status,200);assert.equal(first.value.account.steamId,steam);
  assert.equal((await call({build:'update28',ticket:'ab'.repeat(120)})).status,401);
  const reused=await call({build:'update28',ticket:'ac'.repeat(120),existingToken:first.value.token});assert.equal(reused.value.token,first.value.token);
  assert.equal(db.prepare('SELECT COUNT(*) AS n FROM native_access_tokens').get().n,1);
  identity=other;
  const switched=await call({build:'update28',ticket:'ad'.repeat(120),existingToken:first.value.token});assert.equal(switched.value.account.steamId,other);assert.notEqual(switched.value.token,first.value.token);
  assert.equal((await call({},'/api/lobbies/update22/logout',{authorization:'Bearer '+switched.value.token})).status,401);
  assert.equal((await call({},'/api/lobbies/update28/logout',{authorization:'Bearer '+switched.value.token})).status,200);
  deny=true;assert.equal((await call({build:'update28',ticket:'ae'.repeat(120)})).status,403);
  assert.equal(db.prepare('SELECT 1 FROM native_access_tokens WHERE token=?').get(first.value.token),undefined);
 }finally{db.close();}
});
