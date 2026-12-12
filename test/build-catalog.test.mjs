import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtempSync} from 'node:fs';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {startDirectory,client} from '../scripts/harness.mjs';

test('build selection is scoped to published snapshots and never promotes join compatibility',async()=>{
 const host=await startDirectory(join(mkdtempSync(join(tmpdir(),'commons-builds-')),'db.sqlite'));
 const owner=client(host.base),guest=client(host.base);
 try{
  const catalog=(await guest('/builds')).body;assert.equal(catalog.default,'update28');assert.equal(catalog.builds.update23.clientManifest,'5118327684760906906');assert.equal(catalog.builds.update22.clientManifest,'5248439082244650066');
  await owner('/signup','POST',{email:'builds@example.test',password:'a sufficiently long test password'});
  assert.equal((await owner('/servers','POST',{name:'Bad build',address:'example.test:7777',gameBuild:'invented'})).status,400);
  const listing=(await owner('/servers','POST',{name:'Classic',address:'example.test:7788',gameBuild:'update22'})).body;
  const path='/servers/'+listing.id;
  await owner(path,'PATCH',{published:true});
  let publicListing=(await guest(path)).body;
  assert.equal(publicListing.gameBuild,'update22');assert.match(publicListing.requiredBuild,/Update 22/);assert.equal(publicListing.join.status,'blocked');
  await owner(path,'PATCH',{gameBuild:'update28'});
  publicListing=(await guest(path)).body;assert.equal(publicListing.gameBuild,'update22');assert.match(publicListing.requiredBuild,/Update 22/);
  await owner(path,'PATCH',{published:true});publicListing=(await guest(path)).body;
  assert.equal(publicListing.gameBuild,'update28');assert.equal(publicListing.id,listing.id);assert.equal(publicListing.configuredVersion.serverBuildId,'8076883');
  const u23=(await owner('/servers','POST',{name:'U23 beta',address:'example.test:7799',gameBuild:'update23'})).body;
  await owner('/servers/'+u23.id,'PATCH',{published:true});
  const visible=(await guest('/servers/'+u23.id)).body;
  assert.equal(visible.gameBuild,'update23');assert.match(visible.requiredBuild,/Update 23/);
  const native=await fetch(host.base+'/v1/builds/update23/servers');assert.equal(native.status,200);assert.deepEqual((await native.json()).servers,[]);
 }finally{await host.stop();}
});
