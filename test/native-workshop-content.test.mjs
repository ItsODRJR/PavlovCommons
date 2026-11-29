import test from 'node:test';
import assert from 'node:assert/strict';
import {loadNativeWorkshopContent} from '../lib/native-workshop-content.mjs';
test('Workshop catalog stays empty until an exact build-specific Steam revision is installed and verified',async()=>{
  assert.deepEqual(await loadNativeWorkshopContent('update22'),{});
  const item={build:'update28',source:'steam',manifestId:'5120556982375226963',sha256:'a'.repeat(64),nativeRevisionVerified:true,file:'/missing/pinned.pak'};
  for(const change of [{build:'update22'},{source:'latest-upload'},{nativeRevisionVerified:false},{manifestId:'latest'},{sha256:'unchecked'}]){
    await assert.rejects(loadNativeWorkshopContent('update28',{UGC1773275497:{...item,...change}}));
  }
  for(const id of ['UGC0','UGC01','UGC123;quit','../../package','UGC18446744073709551616'])await assert.rejects(loadNativeWorkshopContent('update28',{[id]:item}));
  await assert.rejects(loadNativeWorkshopContent('update28',{UGC1773275497:item}));
});
