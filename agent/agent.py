#!/usr/bin/env python3
"""Outbound-only directory agent. Local RCON secrets never leave the host."""
import argparse, hashlib, json, math, os, socket, tempfile, time
from urllib.request import Request, build_opener, HTTPRedirectHandler
from urllib.parse import urlparse
from urllib.error import HTTPError

class NoRedirect(HTTPRedirectHandler):
    """Enrollment codes and bearer credentials must stay at the configured URL."""
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None

def directory_url(value):
    if any(c.isspace() or c=='\x00' for c in value):
        raise ValueError('Directory URL must not contain whitespace or control characters')
    base=value.rstrip('/')
    url=urlparse(base)
    if (not url.hostname or url.username is not None or url.password is not None
            or url.query or url.fragment):
        raise ValueError('Directory URL must have a hostname and no credentials, query or fragment')
    if url.scheme!='https' and not(url.scheme=='http' and url.hostname in ('localhost','127.0.0.1','::1')):
        raise ValueError('HTTPS required except loopback demo')
    return base

def request(base, path, body, token=None):
    headers={'Content-Type':'application/json'}
    if token: headers['Authorization']='Bearer '+token
    with build_opener(NoRedirect()).open(Request(base+path, data=json.dumps(body).encode(), headers=headers),timeout=10) as r:
        raw=r.read(65537)
        if len(raw)>65536: raise ValueError('Directory response too large')
        result=json.loads(raw)
        if not isinstance(result,dict): raise ValueError('Directory response must be an object')
        return result

def store(path, data):
    directory=os.path.dirname(os.path.abspath(path))
    fd,tmp=tempfile.mkstemp(dir=directory)
    try:
        os.chmod(tmp,0o600)
        with os.fdopen(fd,'w') as f: json.dump(data,f); f.flush(); os.fsync(f.fileno())
        os.replace(tmp,path)
    finally:
        if os.path.exists(tmp): os.unlink(tmp)

def rcon(port, password):
    with socket.create_connection(('127.0.0.1',port),timeout=4) as sock:
        sock.settimeout(4)
        data=b''
        while len(data)<10:
            chunk=sock.recv(10-len(data))
            if not chunk: raise ValueError('RCON closed before prompt')
            data+=chunk
        if data!=b'Password: ': raise ValueError('Unexpected RCON prompt')
        sock.sendall(hashlib.md5(password.encode()).hexdigest().encode())
        f=sock.makefile('rb')
        if f.readline(256)!=b'Authenticated=1\r\n': raise ValueError('RCON authentication failed')
        sock.sendall(b'ServerInfo\n')
        data=b''
        while not data.endswith(b'\r\n'):
            chunk=f.readline(65536)
            if not chunk: raise ValueError('RCON closed before response')
            data+=chunk
            if len(data)>65536: raise ValueError('RCON response too large')
        reply=json.loads(data)
        if reply.get('Successful') is not True: raise ValueError('ServerInfo unsuccessful')
        info=reply['ServerInfo']; count=str(info.get('PlayerCount','')).split('/')[0]
        map_label=info.get('MapLabel')
        if not isinstance(map_label,str) or not map_label.strip() or len(map_label)>128:
            map_label=None
        players=int(count) if count.isdigit() else None
        if players is not None and players>1000: players=None
        return {'source':'rcon','gameStatus':'online','currentMap':map_label, 'players':players,'build':None}

def main():
    p=argparse.ArgumentParser(); p.add_argument('--directory',required=True);p.add_argument('--config',default='agent-config.json');p.add_argument('--enroll',action='store_true');p.add_argument('--simulator',action='store_true');p.add_argument('--rcon',action='store_true');p.add_argument('--rcon-port',type=int,default=9100);p.add_argument('--once',action='store_true');p.add_argument('--interval',type=float,default=30);a=p.parse_args()
    try: base=directory_url(a.directory)
    except ValueError as e: p.error(str(e))
    if not math.isfinite(a.interval) or a.interval<0.2: p.error('Interval must be finite and at least 0.2 seconds')
    if a.simulator and a.rcon: p.error('Choose simulator or RCON')
    if a.enroll:
        code=os.environ.get('ENROLLMENT_CODE') or input('One-time enrollment code: ').strip()
        data=request(base,'/api/enroll',{'code':code});data['directory']=base;store(a.config,data)
        print('Enrolled; credential saved locally.');return
    with open(a.config) as f: config=json.load(f)
    if config['directory']!=base: p.error('Config belongs to a different directory')
    while True:
        report={'source':'unknown','gameStatus':'unknown','currentMap':None,'players':None,'build':None}
        if a.simulator: report.update(source='simulator',gameStatus='online',currentMap='UGC1661803933',players=2,build='SIMULATOR — no game running')
        elif a.rcon:
            try: report=rcon(a.rcon_port,os.environ['RCON_PASSWORD'])
            except Exception as e: print('Local telemetry unavailable ('+type(e).__name__+'); reporting unknown.',flush=True)
        # Private relay enrollment requires an explicit current running report.
        # RCON success observes the local game; unknown/simulator is not proof.
        report['hostRunning']=report['source']=='rcon' and report['gameStatus']=='online'
        try:
            result=request(base,'/api/servers/'+config['serverId']+'/heartbeat',report,config['token'])
            if result.get('accepted') is not True: raise ValueError('Directory did not acknowledge heartbeat')
            print('Heartbeat accepted: '+report['source'],flush=True)
        except HTTPError as e:
            print('Directory rejected heartbeat: HTTP '+str(e.code),flush=True)
            if a.once or e.code in (401,403) or 300<=e.code<400: raise SystemExit(1)
        except Exception as e:
            print('Directory unavailable ('+type(e).__name__+'); '+('report failed.' if a.once else 'retrying.'),flush=True)
            if a.once: raise SystemExit(1)
        if a.once: return
        time.sleep(a.interval)

if __name__=='__main__': main()
