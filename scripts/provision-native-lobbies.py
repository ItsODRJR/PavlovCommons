#!/usr/bin/env python3
"""Prepare two America-only workers and private coordinator credentials, never overwrite them.
Run as root with --public-ipv4 and --node pointing to a maintained Node LTS.
This prepares files/accounts only. It does not start games, change a firewall,
or install Steam content. Review/install the accompanying systemd templates.
"""
import argparse
import grp
import ipaddress
import json
import os
from pathlib import Path
import pwd
import re
import secrets
import subprocess

def account(name):
    try: user = pwd.getpwnam(name)
    except KeyError:
        subprocess.run(['useradd','--system','--home','/var/lib/'+name,'--shell','/usr/sbin/nologin',name],check=True)
        user = pwd.getpwnam(name)
    if user.pw_uid == 0 or user.pw_shell not in ['/usr/sbin/nologin','/sbin/nologin']:
        raise ValueError('Existing account is not a restricted service identity: '+name)
    return user

def directory(path, mode, group='root', owner='root'):
    p = Path(path)
    if p.is_symlink(): raise ValueError('Refusing symlink configuration directory')
    p.mkdir(parents=True,exist_ok=True)
    os.chown(p,pwd.getpwnam(owner).pw_uid,grp.getgrnam(group).gr_gid)
    os.chmod(p,mode)
    return p

def private_json(path, data, group):
    p=Path(path)
    if p.exists():
        if p.is_symlink() or not p.is_file(): raise ValueError('Invalid existing private file')
        if p.stat().st_uid!=0 or p.stat().st_mode&0o007 or p.stat().st_mode&0o020:raise ValueError('Existing private file has unsafe ownership or permissions')
        return json.loads(p.read_text())
    fd=os.open(p,os.O_CREAT|os.O_EXCL|os.O_WRONLY,0o600)
    with os.fdopen(fd,'w') as f:json.dump(data,f,indent=2);f.write('\n')
    os.chown(p,0,grp.getgrnam(group).gr_gid);os.chmod(p,0o640)
    return data

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--public-ipv4',required=True);p.add_argument('--node',required=True)
    a=p.parse_args()
    if os.getuid()!=0:raise ValueError('Provisioning requires root')
    address=ipaddress.ip_address(a.public_ipv4)
    if address.version!=4 or not address.is_global:raise ValueError('A real public IPv4 is required')
    node=str(Path(a.node).resolve(strict=True))
    version=subprocess.check_output([node,'--version'],text=True).strip()
    m=re.fullmatch(r'v(\d+)\.(\d+)\.(\d+)',version)
    if not m or tuple(map(int,m.groups()))<(22,13,0):raise ValueError('Use maintained Node 24 LTS, API minimum22.13')
    account('pavlov-directory')
    directory('/etc/pavlov-native',0o755);directory('/etc/pavlov-native-workers',0o755)
    directory('/etc/pavlov-native-gateway',0o755);directory('/srv/pavlov-native',0o755)
    gateway={'creatorSteamIds':[],'allowAnyCreator':False}
    for build,client,worker,game in [('update22',4140,4141,19320),('update28',4130,4131,19328)]:
        coord='pavlov-native-'+build;runtime='pavlov-worker-'+build
        account(coord);account(runtime)
        gate='pavlov-native-gateway'+build[-2:]
        try:grp.getgrnam(gate)
        except KeyError:subprocess.run(['groupadd','--system',gate],check=True)
        for user in ['pavlov-directory',coord]:subprocess.run(['usermod','-a','-G',gate,user],check=True)
        config=directory('/etc/pavlov-native/'+build,0o750,coord)
        wc=directory('/etc/pavlov-native-workers/'+build,0o750,runtime)
        directory('/srv/pavlov-native/'+build,0o750,runtime)
        directory('/var/lib/'+coord,0o700,coord,coord)
        directory('/var/lib/'+runtime,0o700,runtime,runtime)
        directory('/var/backups/'+coord,0o700,coord,coord)
        key=Path('/etc/pavlov-native-gateway')/(build+'.key')
        if not key.exists():
            fd=os.open(key,os.O_CREAT|os.O_EXCL|os.O_WRONLY,0o600)
            with os.fdopen(fd,'w') as f:f.write(secrets.token_hex(32)+'\n')
            os.chown(key,0,grp.getgrnam(gate).gr_gid);os.chmod(key,0o640)
        if key.is_symlink() or not re.fullmatch(r'[a-f0-9]{64}',key.read_text().strip()):raise ValueError('Invalid existing gateway key')
        service=private_json(config/'service.json',{'version':1,'build':build,'clientPort':client,'workerPort':worker,'database':'/var/lib/'+coord+'/sessions.sqlite','gatewayKeyFile':str(key),'pilotKey':secrets.token_hex(32),'instances':[{'id':'america-'+build+'-one','build':build,'address':str(address),'port':game,'maps':['datacenter'],'modes':['SND'],'regions':['America'],'enabled':False,'providerToken':secrets.token_hex(32),'workerKey':secrets.token_hex(32)}]},coord)
        if service['build']!=build or service['clientPort']!=client or service['workerPort']!=worker or len(service['instances'])!=1:raise ValueError('Existing coordinator layout differs; review manually')
        instance=service['instances'][0]
        w=private_json(wc/'worker.json',{'id':instance['id'],'build':build,'origin':'http://127.0.0.1:'+str(worker),'key':instance['workerKey'],'port':instance['port'],'region':'America'},runtime)
        if w['build']!=build or w['key']!=instance['workerKey'] or w['port']!=instance['port']:raise ValueError('Existing worker credential or endpoint differs')
        private_json(wc/'runtime.json',{'build':build,'game':'/srv/pavlov-native/'+build,'worker':str(wc/'worker.json'),'state':'/var/lib/'+runtime,'production':True},runtime)
        gateway[build]={'origin':'http://127.0.0.1:'+str(client),'keyFile':str(key)}
    private_json('/etc/pavlov-commons/native-lobbies.json',gateway,'pavlov-directory')
    override=directory('/etc/systemd/system/pavlov-native@.service.d',0o755)
    target=override/'runtime.conf'
    if not target.exists():target.write_text('[Service]\nExecStart=\nExecStart='+node+' /opt/pavlov-commons/scripts/native-lobby-service.mjs --config=/etc/pavlov-native/%i/service.json\n')
    print('Prepared one America-only stock-map slot per build. Worker slots remain disabled until original Steam content validates.')

if __name__=='__main__':main()
