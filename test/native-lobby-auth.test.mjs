import test from 'node:test';
import assert from 'node:assert/strict';
import {DatabaseSync} from 'node:sqlite';
import {createNativeLobbyGateway,privateLobbyOrigin} from '../lib/native-lobby-gateway.mjs';
const steam='76561198000000000';
test('device auth requires Steam, browser binding, explicit approval and one-time proof; tokens are hashed, build-scoped and revocable',async()=>{
  const db=new DatabaseSync(':memory:');const previous=process.env.PUBLIC_ORIGIN;process.env.PUBLIC_ORIGIN='https://community.example';
  let nonce=0,time=100000,deny=false;const calls=[];
  const configs={creatorSteamIds:[],update22:{origin:'http://127.0.0.1:4140',key:'a'.repeat(64)},update28:{origin:'http://127.0.0.1:4130',key:'b'.repeat(64)}};
  const route=createNativeLobbyGateway({db,configs,now:()=>time,blocked:()=>new Set(deny?[steam]:[]),verify:async()=>({steamId:steam,nonce:'fixture-nonce-'+(++nonce)}),fetcher:async(url,options)=>{calls.push({url,options});return new Response(JSON.stringify({native:{result:'Success'},lobbyId:'fixture'}));}});
  async function call(path,b={},headers={},method='POST'){
    let status=200,value,location,cookie;
    const req={url:path,headers:{host:'community.example',...headers}};
    const res={setHeader(k,v){if(k==='Set-Cookie')cookie=v;},writeHead(s,h){status=s;location=h?.Location;},end(){}};
    try{assert.equal(await route({path:path.split('?')[0],method,b,req,res,ip:'8.8.8.8',send:(s,v)=>{status=s;value=v;},rate(){}}),true);}catch(e){status=e.status||500;}
    return {status,value,location,cookie};
  }
  async function authorize(build){
    const start=await call('/api/lobbies/auth/device',{build});assert.equal(start.status,201);
    const {id,proof}=start.value;
    assert.equal((await call('/api/lobbies/auth/poll',{id,proof:'0'.repeat(64)})).status,401);
    const browser=await call('/api/lobbies/auth/start?flow='+id,{}, {},'GET');assert.equal(browser.status,303);
    const cookie=browser.cookie.split(';')[0];assert.ok(browser.cookie.includes('HttpOnly'));
    assert.equal((await call('/api/lobbies/auth/callback?flow='+id,{}, {},'GET')).status,401);
    assert.equal((await call('/api/lobbies/auth/callback?flow='+id,{}, {cookie},'GET')).status,303);
    assert.equal((await call('/api/lobbies/auth/poll',{id,proof})).value.state,'verified');
    assert.equal((await call('/api/lobbies/auth/approve',{id})).status,401);
    assert.equal((await call('/api/lobbies/auth/approve',{id},{cookie})).status,200);
    const token=(await call('/api/lobbies/auth/poll',{id,proof})).value.token;
    assert.ok(token);assert.equal((await call('/api/lobbies/auth/poll',{id,proof})).value.state,'consumed');
    return token;
  }
  try{
    const token=await authorize('update22');
    assert.equal((await call('/api/lobbies/update22/invite',{}, {authorization:'Bearer '+token})).status,404);
    assert.equal((await call('/api/lobbies/update22/redeem',{}, {authorization:'Bearer '+token})).status,404);
    const settings={bCompetitive:false,bHardcore:false,matchLength:9,matchType:'Normal',team0:[],team1:[],weaponFilter:'None'};
    const create={method:'POST',path:'/v2/server/find/datacenter/SND/America',body:settings};
    assert.equal((await call('/api/lobbies/update22/request',create,{})).status,401);
    assert.equal(calls.length,0);
    assert.equal((await call('/api/lobbies/update22/request',create,{authorization:'Bearer '+token})).status,200);
    assert.equal(db.prepare('SELECT 1 FROM native_access_tokens WHERE token=?').get(token),undefined);
    assert.equal((await call('/api/lobbies/update28/request',{method:'POST',path:'/sessions/v1/status',body:{id:'12345678-1234-1234-1234-123456789012'}},{authorization:'Bearer '+token})).status,401);
    assert.equal((await call('/api/lobbies/update22/authorize-build',{build:'update28'})).status,401);
    assert.equal((await call('/api/lobbies/update22/authorize-build',{build:'update28',steamId:'76561198000000001'},{authorization:'Bearer '+token})).status,400);
    assert.equal((await call('/api/lobbies/update22/authorize-build',{build:'update22'},{authorization:'Bearer '+token})).status,400);
    const exchanged=await call('/api/lobbies/update22/authorize-build',{build:'update28'},{authorization:'Bearer '+token});
    assert.equal(exchanged.status,200);assert.equal(exchanged.value.build,'update28');
    assert.equal(exchanged.value.expiresAt,db.prepare("SELECT expires FROM native_access_tokens WHERE build='update22'").get().expires);
    assert.equal(db.prepare('SELECT 1 FROM native_access_tokens WHERE token=?').get(exchanged.value.token),undefined);
    assert.equal((await call('/api/lobbies/update22/logout',{}, {authorization:'Bearer '+exchanged.value.token})).status,401);
    deny=true;assert.equal((await call('/api/lobbies/update22/authorize-build',{build:'update28'},{authorization:'Bearer '+token})).status,401);deny=false;
    assert.equal((await call('/api/lobbies/update28/logout',{}, {authorization:'Bearer '+exchanged.value.token})).status,200);
    assert.equal((await call('/api/lobbies/update22/request',{method:'GET',path:'/v1/server/query/America/19320/'+'a'.repeat(64),body:{}},{authorization:'Bearer '+token})).status,404);
    assert.equal((await call('/api/lobbies/update22/request',{method:'GET',path:'/v1/server/find/status/12345678-1234-1234-1234-123456789012',body:{}},{authorization:'Bearer '+token})).status,200);
    assert.ok(calls[0].options.headers.Authorization==='Bearer '+'a'.repeat(64));
    assert.equal(JSON.parse(calls[0].options.body).steamId,steam);
    assert.ok(!JSON.stringify(calls[0]).includes(token));
    deny=true;assert.equal((await call('/api/lobbies/update22/logout',{}, {authorization:'Bearer '+token})).status,401);deny=false;
    assert.equal((await call('/api/lobbies/update22/logout',{}, {authorization:'Bearer '+token})).status,200);
    assert.equal((await call('/api/lobbies/update22/logout',{}, {authorization:'Bearer '+token})).status,401);
    const token2=await authorize('update28');time+=86400001;
    assert.equal((await call('/api/lobbies/update28/logout',{}, {authorization:'Bearer '+token2})).status,401);
  }finally{if(previous===undefined)delete process.env.PUBLIC_ORIGIN;else process.env.PUBLIC_ORIGIN=previous;db.close();}
});
test('coordinator addresses cannot redirect private gateway credentials to remote services',()=>{
  assert.equal(privateLobbyOrigin('http://127.0.0.1:4130'),'http://127.0.0.1:4130');
  for(const v of ['https://example.test','http://localhost:4130','http://127.0.0.1:4130/path','http://user:pass@127.0.0.1:4130','http://127.0.0.1:4130/?x=1','http://127.0.0.1:4130/#x'])assert.throws(()=>privateLobbyOrigin(v));
});
