import test from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import {DatabaseSync} from 'node:sqlite';
import {createHash} from 'node:crypto';
import {nativeRequestHandler} from '../lib/native-request-http.mjs';
import {createNativeLobbyGateway} from '../lib/native-lobby-gateway.mjs';
test('narrow HTTP gateway preserves Steam authorization and rejects private/mutating paths and bad bodies',async()=>{
 const db=new DatabaseSync(':memory:');
 createNativeLobbyGateway({db});
 const token='a'.repeat(64),steam='76561198000000000';
 db.prepare('INSERT INTO native_access_tokens VALUES(?,?,?,?,?)').run(createHash('sha256').update(token).digest('hex'),steam,'update22',Date.now()+60000,Date.now());
 db.exec('PRAGMA query_only=ON');let forwarded;
 const route=createNativeLobbyGateway({db,configs:{update22:{origin:'http://127.0.0.1:4140',key:'b'.repeat(64)}},fetcher:async(url,options)=>{forwarded=JSON.parse(options.body);return new Response(JSON.stringify({lobbyId:'test',routing:{hostingRegion:'America'}}));}});
 const server=http.createServer(nativeRequestHandler({route,origin:'https://example.test'}));
 await new Promise(r=>server.listen(0,'127.0.0.1',r));
 const request=(path,body={},extra={})=>new Promise((resolve,reject)=>{
  const request=http.request({hostname:'127.0.0.1',port:server.address().port,path,method:'POST',headers:{host:'example.test','x-forwarded-proto':'https','x-commons-client-ip':'8.8.8.8','content-type':'application/json',authorization:'Bearer '+token,...extra}},res=>{res.resume();res.on('end',()=>resolve({status:res.statusCode}));});
  request.on('error',reject);request.end(typeof body==='string'?body:JSON.stringify(body));
 });
 try{
  const body={method:'POST',path:'/v2/server/find/TDM/SAND/Europe',body:{bCompetitive:true,bHardcore:true,matchLength:30,matchType:'Normal',team0:[],team1:[],weaponFilter:'HandGunsOnly'}};
  assert.equal((await request('/api/lobbies/update22/request',body)).status,200);
  assert.equal(forwarded.steamId,steam);assert.deepEqual(forwarded.body,body.body);assert.equal(forwarded.path,body.path);
  for(const [path,payload,headers,code] of [
   ['/api/lobbies/update22/request',body,{authorization:''},401],
   ['/api/lobbies/update28/request',body,{},401],
   ['/api/lobbies/update22/request',body,{origin:'https://evil.test'},403],
   ['/api/lobbies/update22/request',body,{'x-commons-client-ip':'forged'},403],
   ['/api/lobbies/update22/request','{',{},400],
   ['/api/lobbies/update22/request','x'.repeat(32769),{},413],
   ['/api/lobbies/update22/logout',{}, {},404],
   ['/api/lobbies/auth/device',{}, {},404],
   ['/sessions/v1/server/dispatch',{}, {},404],
   ['/api/lobbies/update22/request',{...body,path:'/v1/server/query/America/19320/'+'c'.repeat(64)}, {},404]
  ])assert.equal((await request(path,payload,headers)).status,code,path);
  assert.equal(db.prepare('SELECT COUNT(*) n FROM native_access_tokens').get().n,1);
 }finally{await new Promise(r=>server.close(r));db.close();}
});
