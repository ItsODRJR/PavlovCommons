#!/usr/bin/env node
// Private operator tool. Never expose this command through a player endpoint.
import {readFileSync,lstatSync,openSync,writeFileSync,closeSync,chmodSync,chownSync,renameSync,unlinkSync,mkdirSync} from 'node:fs';
import {resolve,join} from 'node:path';
import {randomBytes,randomUUID} from 'node:crypto';
import {nativeInstanceProfile,nativePoolLimits} from '../lib/native-instance-profiles.mjs';
import {publicIPv4} from '../lib/discovery.mjs';
const [command,...args]=process.argv.slice(2),options={};
for(let i=0;i<args.length;i+=2){if(!/^--[a-z-]+$/.test(args[i]||'')||!args[i+1]||args[i+1].startsWith('--')||Object.hasOwn(options,args[i]))throw Error('Use --name value options');options[args[i]]=args[i+1];}
const allowed={list:[],add:['--id','--address','--port','--output','--runtime-template'],drain:['--id'],resume:['--id'],remove:['--id'],limits:['--max-queued','--queue-timeout-seconds']};
if(!allowed[command]||!options['--config']||Object.keys(options).some(k=>k!=='--config'&&!allowed[command].includes(k)))throw Error('Use list/add/drain/resume/remove/limits --config PRIVATE_SERVICE_JSON (see docs/worker-pools.md)');
const path=resolve(options['--config']),stat=lstatSync(path);
if(!stat.isFile()||stat.isSymbolicLink()||(process.platform!=='win32'&&(stat.uid!==0||(stat.mode&0o027))))throw Error('Configuration must be a private root-owned regular file');
const lockPath=path+'.pool-lock';
let lock;
if(command!=='list')lock=openSync(lockPath,'wx',0o600);
try{
const original=readFileSync(path,'utf8'),profile=JSON.parse(original);
const check=()=>{nativeInstanceProfile(profile);nativePoolLimits(profile.pool,profile.instances.filter(i=>i.enabled).length);const keys=[profile.pilotKey,...profile.instances.flatMap(i=>[i.workerKey,i.providerToken])];if(keys.some(k=>! /^[a-f0-9]{64}$/.test(k))||new Set(keys).size!==keys.length)throw Error('Invalid or reused private credentials');};
check();
const summary=()=>({build:profile.build,enabled:profile.instances.filter(i=>i.enabled).length,policy:nativePoolLimits(profile.pool,profile.instances.filter(i=>i.enabled).length),workers:profile.instances.map(i=>({id:i.id,address:i.address,port:i.port,enabled:i.enabled===true,draining:i.draining===true}))});
let bundle;
if(command==='add'){
 const id=options['--id'],address=options['--address'],port=Number(options['--port']);
 if(!/^[a-zA-Z0-9_-]{1,48}$/.test(id||'')||!publicIPv4(address)||!options['--output'])throw Error('Add requires a unique --id, public --address, --port and a new private --output directory');
 const instance={id,build:profile.build,address,port,maps:profile.allowBroadCapabilities?['*']:[...profile.instances[0].maps],modes:profile.allowBroadCapabilities?['*']:[...profile.instances[0].modes],regions:['America'],enabled:false,providerToken:randomBytes(32).toString('hex'),workerKey:randomBytes(32).toString('hex')};
 profile.instances.push(instance);check();
 const folder=resolve(options['--output']),target='/etc/pavlov-native-slots/'+id;
 const template=options['--runtime-template']?JSON.parse(readFileSync(resolve(options['--runtime-template']),'utf8')):{};
 if(template.build&&template.build!==profile.build)throw Error('Runtime template belongs to another game build');
 const worker={id,build:profile.build,origin:'http://127.0.0.1:'+profile.workerPort,key:instance.workerKey,port,region:'America'};
 const runtime={...template,build:profile.build,game:template.game||'/srv/pavlov-native/'+profile.build,worker:target+'/worker.json',state:'/var/lib/pavlov-slot-'+id,production:true,warmPreparation:true};
 const unit=`[Unit]
Description=Pavlov game slot ${id}
After=network-online.target
Wants=network-online.target
[Service]
User=pavlov-worker-${profile.build}
Group=pavlov-worker-${profile.build}
ExecStart=/usr/bin/python3 /opt/pavlov-commons/agent/native_instance_runtime.py --config=${target}/runtime.json
WorkingDirectory=/var/lib/pavlov-slot-${id}
StateDirectory=pavlov-slot-${id}
StateDirectoryMode=0700
UMask=0077
Restart=on-failure
RestartSec=10
TimeoutStopSec=20
NoNewPrivileges=true
PrivateTmp=true
PrivateDevices=true
ProtectSystem=strict
ProtectHome=true
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true
RestrictSUIDSGID=true
CapabilityBoundingSet=
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6
MemoryMax=2G
CPUQuota=100%
TasksMax=128
LimitNOFILE=4096
LimitCORE=0
[Install]
WantedBy=multi-user.target
`;
 bundle={folder,files:{'worker.json':JSON.stringify(worker,null,2)+'\n','runtime.json':JSON.stringify(runtime,null,2)+'\n',['pavlov-slot-'+id+'.service']:unit}};
}else if(command==='limits'){
 profile.pool={...nativePoolLimits(profile.pool,profile.instances.filter(i=>i.enabled).length),...(options['--max-queued']!==undefined?{maxQueued:Number(options['--max-queued'])}:{}),...(options['--queue-timeout-seconds']!==undefined?{queueTimeoutSeconds:Number(options['--queue-timeout-seconds'])}:{})};
 check();
}else if(command!=='list'){
 const instance=profile.instances.find(i=>i.id===options['--id']);if(!instance)throw Error('Worker ID not found');
 if(command==='drain')instance.draining=true;
 if(command==='resume'){instance.enabled=true;instance.draining=false;}
 if(command==='remove'){
  if(!instance.draining&&instance.enabled)throw Error('Drain the worker and wait for its match to end before removing it');
  profile.instances=profile.instances.filter(i=>i!==instance);
 }
 check();
}
if(command!=='list'){
 // Compare before replacement so two administrators cannot silently lose edits.
 if(readFileSync(path,'utf8')!==original)throw Error('Configuration changed; retry with its current contents');
 if(bundle){mkdirSync(bundle.folder,{mode:0o700});chmodSync(bundle.folder,0o700);for(const [name,data] of Object.entries(bundle.files))writeFileSync(join(bundle.folder,name),data,{mode:0o600,flag:'wx'});}
 writeFileSync(path+'.backup-'+randomUUID(),original,{mode:0o600,flag:'wx'});
 const pending=path+'.pending-'+randomUUID();
 try{
  const fd=openSync(pending,'wx',0o600);try{writeFileSync(fd,JSON.stringify(profile,null,2)+'\n');}finally{closeSync(fd);}
  if(process.platform!=='win32'){chownSync(pending,stat.uid,stat.gid);chmodSync(pending,stat.mode&0o777);}
  if(readFileSync(path,'utf8')!==original)throw Error('Configuration changed before replacement; reload current contents');
  renameSync(pending,path);
 }finally{try{unlinkSync(pending);}catch(e){if(e.code!=='ENOENT')throw e;}}
 console.log('Private configuration saved. Reload the coordinator with systemctl reload pavlov-native@'+profile.build+'. Inspect its journal for acceptance. No running game was stopped.');
 if(bundle)console.log('Disabled worker bundle created at '+bundle.folder+'. Follow docs/worker-pools.md before enabling it.');
}
console.log(JSON.stringify(summary(),null,2));

}finally{if(lock!==undefined){closeSync(lock);unlinkSync(lockPath);}}
