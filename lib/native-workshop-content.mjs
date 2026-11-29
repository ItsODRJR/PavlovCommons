// Root-managed, build-specific receipts for preinstalled original Steam content.
// Never query or substitute the latest Workshop revision on a player request.
import {createHash} from 'node:crypto';
import {createReadStream} from 'node:fs';
import {realpath,stat} from 'node:fs/promises';
import {resolve,sep} from 'node:path';
export async function loadNativeWorkshopContent(build,entries={}) {
  if(!entries||typeof entries!=='object'||Array.isArray(entries)||Object.keys(entries).length>100)throw Error('Invalid private Workshop content catalog');
  const result={};
  for(const [map,item] of Object.entries(entries)){
    if(!/^UGC[1-9][0-9]{0,19}$/.test(map)||BigInt(map.slice(3))>18446744073709551615n||!item||item.build!==build||item.source!=='steam'||!/^\d{1,20}$/.test(item.manifestId)||! /^[a-f0-9]{64}$/.test(item.sha256)||item.nativeRevisionVerified!==true)throw Error('Workshop revision needs a build-specific verified original-native receipt');
    const file=await realpath(item.file),root=resolve('/srv/pavlov-native',build,'Pavlov/Content/Paks')+sep;
    const info=await stat(file);
    if(!file.startsWith(root)||!file.endsWith('.pak')||!info.isFile()||info.uid!==0||(info.mode&0o022))throw Error('Workshop package must be root-owned, immutable to workers and preinstalled for this build');
    const digest=createHash('sha256');for await(const chunk of createReadStream(file))digest.update(chunk);
    if(digest.digest('hex')!==item.sha256)throw Error('Pinned Workshop package changed');
    result[map]={manifestId:item.manifestId,sha256:item.sha256};
  }
  return result;
}
