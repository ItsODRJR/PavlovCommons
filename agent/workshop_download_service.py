#!/usr/bin/env python3
"""Private Steam-only exact-revision downloader. No game or directory credentials."""
import argparse
import hashlib
import hmac
import json
from pathlib import Path
import re
import shutil
import struct
import subprocess
import threading
import time
import tempfile
from urllib.request import Request, build_opener, ProxyHandler
from urllib.parse import urlencode
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

MAX_PACKAGE = 1024 * 1024 * 1024
MAX_CACHE = 8 * MAX_PACKAGE

def identity(build, item, manifest):
    if build not in ('update22', 'update28'):
        raise ValueError('Invalid build')
    for value in (item, manifest):
        if not isinstance(value, str) or not re.fullmatch(r'[1-9][0-9]{0,19}', value) or int(value) > 18446744073709551615:
            raise ValueError('Invalid original item or revision')
    return build, item, manifest

def package_hash(package, item, publication_verified=False):
    """Bind Steam manifest bytes to the requested original map's PAK mount."""
    size = package.stat().st_size
    if not 44 <= size <= MAX_PACKAGE:
        raise ValueError('Package size limit')
    with package.open('rb') as source:
        source.seek(max(0, size - 256)); tail = source.read()
        at = tail.rfind(struct.pack('<I', 0x5a6f12e1))
        if at < 0 or at + 44 > len(tail):
            raise ValueError('Not an original Unreal PAK')
        version, offset, length = struct.unpack_from('<IQQ', tail, at + 4)
        if version < 1 or length > 32 * 1024 * 1024 or offset + length > size - 44:
            raise ValueError('Unsupported or malformed original PAK')
        source.seek(offset); index = source.read(length)
        if hashlib.sha1(index).digest() != tail[at + 24:at + 44]:
            raise ValueError('PAK index integrity failure')
        mount = ('../../../Pavlov/Content/CustomMaps/UGC' + item + '/').encode() + b'\0'
        if version>8 and not publication_verified:
            raise ValueError('Newer PAK index requires Steam publication verification')
        if version<=8 and (index[:4] != struct.pack('<i', len(mount)) or index[4:4 + len(mount)] != mount or b'.umap\0' not in index):
            raise ValueError('Steam revision is not the requested original map')
        source.seek(0); digest = hashlib.sha256()
        for chunk in iter(lambda: source.read(1024 * 1024), b''): digest.update(chunk)
        return digest.hexdigest()

def metadata_receipt(folder):
    # Older publishers used this as an opaque installation marker; it is not
    # necessarily valid JSON. Preserve exact Steam bytes, never synthesize it.
    data=(folder/'metadata.json').read_bytes()
    if not 1<=len(data)<=65536:raise ValueError('Workshop metadata size limit')
    return {'sha256':hashlib.sha256(data).hexdigest(),'bytes':len(data)}

class Downloads:
    def __init__(self, config, now=time.monotonic):
        self.config, self.now = config, now
        self.root = Path(config['cache']).resolve()
        self.root.mkdir(parents=True, exist_ok=True, mode=0o700)
        self.lock, self.jobs = threading.Lock(), {}

    def folder(self, key):
        return self.root.joinpath(*identity(*key))

    def progress(self, key, line):
        if not line.startswith('COMMONS_PROGRESS ') or len(line)>4096:return
        try:
            value=json.loads(line[len('COMMONS_PROGRESS '):]);done,total=value['downloaded'],value['total']
            if type(done) is not int or type(total) is not int or not 0<=done<=total<=MAX_PACKAGE or total==0:return
        except (ValueError,KeyError,TypeError):return
        with self.lock:
            job=self.jobs.get(key)
            if job and job['state']=='downloading' and done>=job.get('downloaded',0):job.update(downloaded=done,total=total)

    def state(self, key, start=False):
        key = identity(*key)
        with self.lock:
            job = self.jobs.get(key)
            if job:
                if job['state'] != 'failed' or self.now() - job['finished'] < 30 or not start:
                    return {k:v for k,v in job.items() if k != 'finished'}
                del self.jobs[key]
            folder = self.folder(key)
            receipt = folder / 'receipt.json'
            if receipt.is_file():
                try:
                    saved = json.loads(receipt.read_text())
                    if saved['sha256'] == package_hash(folder / 'LinuxServer.pak', key[1],saved.get('publicationVerified') is True):
                        extra={}
                        if key[0]=='update22':
                            metadata=metadata_receipt(folder)
                            if saved.get('metadata')!=metadata:raise ValueError('Metadata receipt missing or changed')
                            extra['metadata']=metadata
                        return {'state':'ready', 'sha256':saved['sha256'], 'bytes':(folder / 'LinuxServer.pak').stat().st_size,**extra}
                except (OSError, ValueError, KeyError): pass
            if not start: return {'state':'missing'}
            if sum(j['state'] == 'downloading' for j in self.jobs.values()) >= 2:
                return {'state':'busy'}
            if len(self.jobs) >= 64:
                for k in list(self.jobs):
                    if self.jobs[k]['state'] != 'downloading': del self.jobs[k]
            if shutil.disk_usage(self.root).free < 4 * MAX_PACKAGE:
                return {'state':'failed', 'error':'Insufficient content storage'}
            self.jobs[key] = {'state':'downloading'}
            threading.Thread(target=self.download, args=(key,), daemon=True).start()
            return {'state':'downloading'}

    def publication(self,key):
        # Newer index formats can be tried by the original engine, without
        # weakening the item/revision binding. Steam, not caller data, binds it.
        request=Request('https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/',data=urlencode({'itemcount':1,'publishedfileids[0]':key[1]}).encode())
        with build_opener(ProxyHandler({})).open(request,timeout=8) as response:
            raw=response.read(1024*1024+1)
        if len(raw)>1024*1024:raise ValueError('Steam metadata limit')
        details=json.loads(raw)['response']['publishedfiledetails'][0]
        if details.get('result')!=1 or str(details.get('consumer_app_id'))!='555160' or details.get('publishedfileid')!=key[1]:return False
        if details.get('hcontent_file')==key[2]:return True
        tool=self.config.get('historyTool')
        if not tool:return False
        with tempfile.TemporaryDirectory(prefix='history-',dir=self.root) as temp:
            target=Path(temp)/'history.json'
            result=subprocess.run([self.config['dotnet'],'--roll-forward','LatestMajor',tool,key[1],str(target)],cwd=self.root,env={'HOME':str(self.root),'DOTNET_CLI_TELEMETRY_OPTOUT':'1','PATH':'/usr/bin:/bin'},stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=30)
            if result.returncode or not target.is_file() or target.stat().st_size>1024*1024:return False
            history=json.loads(target.read_text())
            return history.get('itemId')==key[1] and history.get('complete') is True and any(c.get('manifestId')==key[2] for c in history.get('changes',[]))

    def download(self, key):
        folder = self.folder(key)
        process = None
        answer = {'state':'failed', 'error':'Steam content unavailable, incompatible, or download limit exceeded'}
        try:
            folder.mkdir(parents=True, exist_ok=True, mode=0o700)
            filelist=self.config['filelist']
            if key[0]=='update22':
                filelist=str(folder/'.commons-files.txt')
                Path(filelist).write_text('LinuxServer.pak\nmetadata.json\n')
            # No shell, interactive login, fallback manifest or arbitrary URL.
            args = ['/usr/bin/prlimit', '--fsize='+str(MAX_PACKAGE)+':'+str(MAX_PACKAGE), '--', self.config['dotnet'], self.config.get('progressDownloader',self.config['downloader']), '-app', '555160', '-ugc', key[2], '-loginid', str(int.from_bytes(hashlib.sha256('/'.join(key).encode()).digest()[:4], 'little') & 0x7fffffff), '-filelist', filelist, '-dir', str(folder)]
            process = subprocess.Popen(args, cwd=self.root, env={'HOME':str(self.root), 'DOTNET_CLI_TELEMETRY_OPTOUT':'1', 'COMMONS_BYTE_PROGRESS':'1', 'PATH':'/usr/bin:/bin'}, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True,encoding='utf-8',errors='replace')
            def consume():
                # Drain bounded lines, retain only validated byte counts. Never
                # retain Steam account output, arbitrary paths, or console logs.
                for line in iter(lambda:process.stdout.readline(4097),''):self.progress(key,line)
            reader=threading.Thread(target=consume,daemon=True);reader.start()
            start = self.now()
            while process.poll() is None:
                if self.now() - start > 85 or sum(p.stat().st_size for p in self.root.rglob('*') if p.is_file()) > MAX_CACHE:
                    raise ValueError('Download deadline or cache quota exceeded')
                time.sleep(.5)
            if process.returncode: raise ValueError('Steam denied or failed download')
            reader.join(timeout=1)
            verified=False
            try: digest = package_hash(folder / 'LinuxServer.pak', key[1])
            except ValueError as error:
                if 'Newer PAK index' not in str(error):raise
                verified=self.publication(key)
                if not verified:raise ValueError('Steam could not bind this revision to the requested item')
                digest=package_hash(folder / 'LinuxServer.pak',key[1],True)
            extra={'metadata':metadata_receipt(folder)} if key[0]=='update22' else {}
            (folder / 'receipt.json').write_text(json.dumps({'item':key[1], 'manifestId':key[2], 'sha256':digest,'publicationVerified':verified,**extra}))
            answer = {'state':'ready', 'sha256':digest, 'bytes':(folder / 'LinuxServer.pak').stat().st_size,**extra}
        except (OSError, ValueError, KeyError, subprocess.TimeoutExpired):
            for name in ('LinuxServer.pak', 'receipt.json', 'metadata.json'): (folder / name).unlink(missing_ok=True)
        finally:
            if process and process.poll() is None:
                process.kill(); process.wait()
            with self.lock: self.jobs[key] = {**answer, 'finished':self.now()}

def handler(downloads, keys):
    class Handler(BaseHTTPRequestHandler):
        def do_POST(self): self.answer(True)
        def do_GET(self): self.answer(False)
        def answer(self, start):
            try:
                match = re.fullmatch(r'/v1/(update22|update28)/([1-9][0-9]{0,19})/([1-9][0-9]{0,19})(/file|/metadata)?', self.path)
                if not match: self.send_error(404); return
                build, item, manifest, file = match.groups(); key = identity(build, item, manifest)
                if self.client_address[0] != '127.0.0.1' or self.headers.get('Origin') or not re.fullmatch(r'Bearer [a-f0-9]{64}',self.headers.get('Authorization','')) or not hmac.compare_digest(self.headers.get('Authorization', ''), 'Bearer ' + keys[build]):
                    self.send_error(401); return
                if self.headers.get('Transfer-Encoding') or int(self.headers.get('Content-Length', '0')) != 0 or (start and file):
                    self.send_error(400); return
                state = downloads.state(key, start)
                if file:
                    if state['state'] != 'ready': self.send_error(409); return
                    if file=='/metadata' and (build!='update22' or 'metadata' not in state):self.send_error(404);return
                    name='metadata.json' if file=='/metadata' else 'LinuxServer.pak'
                    length=state['metadata']['bytes'] if file=='/metadata' else state['bytes']
                    with (downloads.folder(key) / name).open('rb') as stream:
                        self.send_response(200); self.send_header('Content-Length', str(length)); self.end_headers(); shutil.copyfileobj(stream, self.wfile)
                else:
                    body = json.dumps(state).encode(); self.send_response(200); self.send_header('Content-Type','application/json'); self.send_header('Content-Length',str(len(body))); self.end_headers(); self.wfile.write(body)
            except (ValueError, OSError):
                self.send_error(400)
        def log_message(self, *_): pass
    return Handler

class Server(ThreadingHTTPServer):
    daemon_threads = True
    slots = threading.BoundedSemaphore(8)
    def process_request(self, request, address):
        if not self.slots.acquire(blocking=False): self.shutdown_request(request); return
        try: super().process_request(request, address)
        except Exception: self.slots.release(); raise
    def process_request_thread(self, request, address):
        try: super().process_request_thread(request, address)
        finally: self.slots.release()
    def get_request(self):
        sock, address = super().get_request(); sock.settimeout(5); return sock, address

if __name__ == '__main__':
    parser = argparse.ArgumentParser(); parser.add_argument('--config', required=True); args = parser.parse_args()
    config = json.loads(Path(args.config).read_text())
    keys = {build:Path(config['keys'][build]).read_text().strip() for build in ('update22','update28')}
    if any(not re.fullmatch('[a-f0-9]{64}', key) for key in keys.values()) or keys['update22'] == keys['update28']: raise ValueError('Distinct private content credentials required')
    Server(('127.0.0.1', 6701), handler(Downloads(config), keys)).serve_forever()
