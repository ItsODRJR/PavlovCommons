#!/usr/bin/env python3
"""Private read-only platform checks. Emits counts/health only, never keys or player data."""
import argparse,json,shutil,sqlite3,subprocess,time
from contextlib import closing
from pathlib import Path
from urllib.request import Request,urlopen,build_opener,ProxyHandler,HTTPRedirectHandler
class NoRedirect(HTTPRedirectHandler):
 def redirect_request(self,*args,**kwargs):return None
def restore_check(path):
 with closing(sqlite3.connect(path.resolve().as_uri()+'?mode=ro',uri=True)) as source,closing(sqlite3.connect(':memory:')) as restored:
  source.backup(restored)
  return restored.execute('PRAGMA integrity_check').fetchone()[0]=='ok'
def backup_state(folder,now=time.time,max_age=36*3600):
 files=[p for p in folder.glob('*.sqlite') if p.is_file() and not p.is_symlink()]
 if not files:return {'healthy':False,'reason':'missing'}
 latest=max(files,key=lambda p:p.stat().st_mtime);age=max(0,int(now()-latest.stat().st_mtime))
 try:valid=restore_check(latest)
 except (OSError,sqlite3.Error):valid=False
 return {'healthy':age<=max_age and valid,'ageSeconds':age,'restoredIntegrity':valid}
def fetch(url,token=None):
 headers={'Authorization':'Bearer '+token} if token else {}
 with build_opener(ProxyHandler({}),NoRedirect()).open(Request(url,headers=headers),timeout=5) as response:raw=response.read(32769)
 if len(raw)>32768:raise ValueError('Oversized health response')
 return json.loads(raw)
def run():
 checks={};details={}
 for unit in ['pavlov-directory','pavlov-native@update22','pavlov-native@update28','pavlov-native-worker@update22','pavlov-native-worker@update28','pavlov-workshop-download','pavlov-native-request-gateway','pavlov-relay']:
  checks['service:'+unit]=subprocess.run(['systemctl','is-active','--quiet',unit],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode==0
 for build in ['update22','update28']:
  try:
   config=json.loads((Path('/etc/pavlov-native')/build/'service.json').read_text());token=Path(config['gatewayKeyFile']).read_text().strip()
   value=fetch('http://127.0.0.1:'+str(config['clientPort'])+'/health',token)
   details[build]={k:value[k] if type(value.get(k)) is int and 0<=value[k]<=100000 else None for k in ['capacity','active','queued','availableWorkers','drainingWorkers']}
   checks['worker-capacity:'+build]=value.get('availableWorkers',0)>0 or value.get('acceptingCapacity',0)==0
  except Exception:checks['worker-capacity:'+build]=False
  state=backup_state(Path('/var/backups/pavlov-native-'+build));checks['backup:'+build]=state['healthy'];details['backup:'+build]=state
 try:checks['directory-api']=fetch('http://127.0.0.1:3000/api/health').get('status')=='ok'
 except Exception:checks['directory-api']=False
 # Exact backup directory may be set by the operator, not a URL or request input.
 state=backup_state(Path('/var/backups/pavlov-directory'));checks['backup:directory']=state['healthy'];details['backup:directory']=state
 disk=shutil.disk_usage('/var/lib');details['disk']={'freeGiB':round(disk.free/2**30,1),'freePercent':round(disk.free/disk.total*100,1)}
 checks['disk-headroom']=disk.free>=5*2**30 and disk.free/disk.total>=.05
 mem={}
 for line in Path('/proc/meminfo').read_text().splitlines():
  name,_,value=line.partition(':')
  if name in ['MemTotal','MemAvailable']:mem[name]=int(value.strip().split()[0])*1024
 details['memory']={'availableMiB':round(mem.get('MemAvailable',0)/2**20),'totalMiB':round(mem.get('MemTotal',0)/2**20)}
 checks['memory-headroom']=mem.get('MemAvailable',0)>=256*2**20
 return {'schema':1,'healthy':all(checks.values()),'checks':checks,'details':details}
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--restore-check',type=Path);a=p.parse_args()
 if a.restore_check:
  healthy=restore_check(a.restore_check);print(json.dumps({'backupRestoreHealthy':healthy}));raise SystemExit(0 if healthy else 1)
 result=run();print(json.dumps(result,indent=2));raise SystemExit(0 if result['healthy'] else 1)
if __name__=='__main__':main()
