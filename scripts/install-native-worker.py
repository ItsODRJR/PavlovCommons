#!/usr/bin/env python3
"""Import a licensed original Steam server, then optionally activate its prepared worker.
Never downloads, redistributes, modifies authentication, or overwrites an existing build.
"""
import argparse
import datetime
import grp
import importlib.util
import json
import os
from pathlib import Path
import shutil
import socket
import stat
import subprocess
import uuid

ROOT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('native_runtime',ROOT/'agent/native_instance_runtime.py')
runtime=importlib.util.module_from_spec(spec);spec.loader.exec_module(runtime)

def validate_game(path,build):
    import hashlib
    exe=path/'Pavlov/Binaries/Linux/PavlovServer'
    digest=hashlib.sha256()
    with exe.open('rb') as f:
        for chunk in iter(lambda:f.read(1024*1024),b''):digest.update(chunk)
    if digest.hexdigest()!=runtime.BUILDS[build]:raise ValueError('Original executable hash does not match '+build)
    if not any(p.is_file() and p.stat().st_size>1024*1024 for p in (path/'Pavlov/Content/Paks').glob('*.pak')):raise ValueError('Original stock-map PAK content is missing')

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('build',choices=runtime.BUILDS);p.add_argument('--source');p.add_argument('--activate',action='store_true')
    a=p.parse_args()
    if os.getuid()!=0:raise ValueError('Installation requires root')
    dest=Path('/srv/pavlov-native')/a.build
    if a.source:
        source=Path(a.source).resolve(strict=True);validate_game(source,a.build)
        if dest.exists() and any(dest.iterdir()):raise ValueError('Destination is not empty; existing content is preserved')
        total=0
        for f in source.rglob('*'):
            s=f.lstat()
            if stat.S_ISLNK(s.st_mode):
                if not f.resolve(strict=True).is_relative_to(source):raise ValueError('Source symlink leaves the Steam download')
            elif stat.S_ISREG(s.st_mode):total+=s.st_size
            elif not stat.S_ISDIR(s.st_mode):raise ValueError('Source contains a special file')
        if shutil.disk_usage(dest.parent).free<total+2*1024**3:raise ValueError('Insufficient safe free space for import')
        stage=dest.with_name('.'+a.build+'-'+uuid.uuid4().hex)
        shutil.copytree(source,stage,symlinks=True)
        validate_game(stage,a.build)
        group=grp.getgrnam('pavlov-worker-'+a.build).gr_gid
        for f in [stage,*stage.rglob('*')]:
            if f.is_symlink():continue
            s=f.stat();os.chown(f,0,group);os.chmod(f,0o750 if f.is_dir() or s.st_mode&0o111 else 0o640)
        # download_depot manifests can omit Unix executable permission metadata.
        # This exact executable has already passed the original SHA-256 check.
        (stage/'Pavlov/Binaries/Linux/PavlovServer').chmod(0o750)
        if dest.exists():dest.rmdir() # Refuses anything except the prepared empty directory.
        stage.rename(dest)
        print('Imported verified original '+a.build+' content into its private worker tree.')
    validate_game(dest,a.build)
    config=Path('/etc/pavlov-native-workers')/a.build/'runtime.json'
    runtime.validate(runtime.load(config))
    if a.build=='update22' and runtime.load(config).get('onDemandWorkshop'):
        spec=importlib.util.spec_from_file_location('u22_content_patch',ROOT/'agent/u22_content_patch.py')
        patch=importlib.util.module_from_spec(spec);spec.loader.exec_module(patch)
        original=dest/'Pavlov/Binaries/Linux/PavlovServer'
        patch.prepare(original,original.parent)

    if not a.activate:return
    service=Path('/etc/pavlov-native')/a.build/'service.json';profile=json.loads(service.read_text())
    if profile['build']!=a.build or not profile['instances']:raise ValueError('Review coordinator profile before activation')
    worker=runtime.load(Path(runtime.load(config)['worker']))
    instance=next((i for i in profile['instances'] if i['id']==worker['id']),None)
    if not instance or instance['workerKey']!=worker['key'] or instance['port']!=worker['port']:raise ValueError('Default runtime does not match a declared worker')
    unit='pavlov-native-worker@'+a.build+'.service'
    if instance['enabled'] and subprocess.run(['systemctl','is-active','--quiet',unit]).returncode==0:
        print('Worker already active; identity and credentials unchanged.');return
    ports=[instance['port'],instance['port']+400]
    for port in ports:
        with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sock:sock.bind(('0.0.0.0',port))
    stamp=datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%S')
    archive=Path('/var/backups/pavlov-native-activation')/(a.build+'-'+stamp);archive.mkdir(parents=True,mode=0o700)
    os.chmod(archive.parent,0o700);shutil.copy2(service,archive/'service.json')
    database=Path(profile['database'])
    if database.exists():
        out=Path('/var/backups/pavlov-native-'+a.build)/('pre-activation-'+stamp+'.sqlite')
        subprocess.run(['runuser','-u','pavlov-native-'+a.build,'--','python3',str(ROOT/'scripts/backup-directory.py'),'--database',str(database),'--output',str(out)],check=True)
    subprocess.run(['firewall-cmd','--state'],check=True)
    for port in ports:
        subprocess.run(['firewall-cmd','--add-port='+str(port)+'/udp'],check=True)
        subprocess.run(['firewall-cmd','--permanent','--add-port='+str(port)+'/udp'],check=True)
    instance['enabled']=True
    pending=service.with_suffix('.pending')
    fd=os.open(pending,os.O_CREAT|os.O_EXCL|os.O_WRONLY,0o600)
    with os.fdopen(fd,'w') as f:json.dump(profile,f,indent=2);f.write('\n')
    os.chown(pending,0,grp.getgrnam('pavlov-native-'+a.build).gr_gid);os.chmod(pending,0o640);pending.replace(service)
    subprocess.run(['systemctl','reload','pavlov-native@'+a.build],check=True)
    subprocess.run(['systemctl','enable','--now',unit],check=True)
    print('Activated one '+a.build+' America worker. UDP '+str(ports[0])+' and '+str(ports[1])+' allowed; outside-player testing is still required.')

if __name__=='__main__':main()
