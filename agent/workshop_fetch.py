"""Private worker client for the isolated, Steam-only content service."""
import hashlib
import json
from pathlib import Path
import re
import time
from urllib.request import Request, build_opener, HTTPRedirectHandler, ProxyHandler
from urllib.error import URLError, HTTPError

class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs): return None

def fetch(config, selection, state, still_owned, stopped, now=time.monotonic, progress=None):
    build, item, manifest = config['build'], selection['map'], selection['manifestId']
    if build not in ('update22','update28') or not re.fullmatch(r'UGC[1-9][0-9]{0,19}', item) or not re.fullmatch(r'[1-9][0-9]{0,19}', manifest):
        raise ValueError('Invalid exact Steam content selection')
    for value in (item[3:], manifest):
        if int(value) > 18446744073709551615: raise ValueError('Invalid original content identity')
    key = Path(config['contentKeyFile']).read_text().strip()
    if not re.fullmatch('[a-f0-9]{64}', key): raise ValueError('Invalid private content credential')
    base = 'http://127.0.0.1:6701/v1/' + build + '/' + item[3:] + '/' + manifest
    opener = build_opener(ProxyHandler({}), NoRedirect())
    def request(url, start=False):
        while True:
            try:
                return opener.open(Request(url, data=b'' if start else None, headers={'Authorization':'Bearer '+key}), timeout=5)
            except HTTPError:
                raise
            except URLError:
                if now()-started > 95 or stopped.wait(.5) or not still_owned(): raise
    started = now()
    start = started
    with request(base, True) as response: result = json.loads(response.read(4096))
    if progress and result['state']=='downloading':progress('downloading',None,None)
    while result['state'] != 'ready':
        if progress and type(result.get('downloaded')) is int and type(result.get('total')) is int and 0<=result['downloaded']<=result['total']<=1024**3 and result['total']>0:
            progress('downloading',result['downloaded'],result['total'])
        if result['state'] == 'failed' or now() - start > 95 or stopped.wait(1) or not still_owned():
            raise ValueError('Exact Steam content preparation failed, cancelled, or timed out')
        with request(base) as response: result = json.loads(response.read(4096))
        if result['state'] in ('busy','missing'):
            with request(base, True) as response: result = json.loads(response.read(4096))
    digest = result.get('sha256','')
    if not re.fullmatch('[a-f0-9]{64}', digest) or type(result.get('bytes')) is not int or not 44 <= result['bytes'] <= 1024**3:
        raise ValueError('Invalid Steam content receipt')
    if progress:progress('verifying',result['bytes'],result['bytes'])
    folder = state / 'workshop' / item / manifest
    folder.mkdir(parents=True, exist_ok=True, mode=0o700)
    package, temporary = folder / 'LinuxServer.pak', folder / 'download.tmp'
    if build=='update22':
        receipt=result.get('metadata',{})
        if not re.fullmatch('[a-f0-9]{64}',receipt.get('sha256','')) or type(receipt.get('bytes')) is not int or not 1<=receipt['bytes']<=65536:
            raise ValueError('Exact Steam metadata receipt missing')
        metadata=folder/'metadata.json'
        if not metadata.is_file() or hashlib.sha256(metadata.read_bytes()).hexdigest()!=receipt['sha256']:
            with request(base+'/metadata') as response:data=response.read(65537)
            if len(data)!=receipt['bytes'] or hashlib.sha256(data).hexdigest()!=receipt['sha256'] or not still_owned():raise ValueError('Exact Steam metadata hash mismatch or cancelled')
            staging=folder/'metadata.tmp'
            try:
                staging.write_bytes(data);staging.chmod(0o400);staging.replace(metadata)
            finally:staging.unlink(missing_ok=True)

    if package.exists():
        check=hashlib.sha256()
        with package.open('rb') as source:
            for chunk in iter(lambda:source.read(1024*1024),b''):check.update(chunk)
        if check.hexdigest()==digest:return package,digest
    try:
        with request(base+'/file') as response, temporary.open('wb') as target:
            total = 0; check = hashlib.sha256()
            while chunk := response.read(1024*1024):
                total += len(chunk)
                if total > result['bytes'] or now() - start > 100 or stopped.is_set() or not still_owned(): raise ValueError('Content transfer limit')
                check.update(chunk); target.write(chunk)
                if progress:progress('staging',total,result['bytes'])
        if total != result['bytes'] or check.hexdigest() != digest: raise ValueError('Exact Steam content hash mismatch')
        temporary.chmod(0o400); temporary.replace(package)
    finally:
        temporary.unlink(missing_ok=True)
    return package, digest
