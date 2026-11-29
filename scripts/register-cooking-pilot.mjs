// Reuse the existing local pilot owner/listing/enrollment; no new account or key.
import {readFileSync,writeFileSync} from 'node:fs';
import {client} from './harness.mjs';
const base='http://127.0.0.1:3000',api=client(base);
const account=JSON.parse(readFileSync('.local/pilot/operator.json','utf8'));
const config=JSON.parse(readFileSync('.local/pilot/agent.json','utf8'));
const auth=await api('/login','POST',account);if(auth.status!==200)throw Error('Existing pilot owner login failed');
const mine=(await api('/mine')).body;if(!mine.some(s=>s.id===config.serverId))throw Error('Existing enrollment/listing mismatch');
const route='/servers/'+config.serverId;
const saved=await api(route,'PATCH',{name:'Pavlov Commons - Cooking',address:'172.19.226.237:7777',capacity:8,region:'Local WSL test - external route unverified',rotation:[{id:'2004059036',title:'9.0 COOKING (mod)',mode:'CUSTOM',availability:'available',availabilityReason:'Original game downloaded and server-loaded this item. Player loading and joining unverified.'}]});
if(saved.status!==200)throw Error('Cooking draft update rejected');
const preview=await api(route);if(preview.body.rotation[0].id!=='2004059036')throw Error('Draft preview differs');
const published=await api(route,'PATCH',{published:true});if(published.status!==200)throw Error('Cooking publication failed');
config.directory=base;writeFileSync('.local/pilot/agent.json',JSON.stringify(config,null,2)+'\n',{mode:0o600});
writeFileSync('.local/native-test-listing.json',JSON.stringify({listingId:config.serverId,ip:'172.19.226.237',port:7777})+'\n');
console.log('Cooking published with existing stable listing/enrollment: '+base+'/servers/'+config.serverId);
