"""Loopback-only source for the native legacy WORKSHOP_CACHE interface.

Serves only the Steam-downloaded and fingerprinted 2019 Linux package to
this machine's game server. Not an internet content mirror.
"""
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from pathlib import Path
import hashlib,shutil
root=Path(__file__).resolve().parents[1]
pak=root/'.local/ttt-town-2019-download/LinuxServer.pak'
expected='06384e77d7757096fc3147bca0713e5fd61112a9c9ae69762906dba65891435b'
if hashlib.sha256(pak.read_bytes()).hexdigest()!=expected:raise ValueError('Pinned server map fingerprint differs')
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path not in ('/get/ugc/UGC1773275497','/get/ugc/1773275497'):
            self.send_error(404);return
        self.send_response(200);self.send_header('Content-Type','application/octet-stream');self.send_header('Content-Length',str(pak.stat().st_size));self.send_header('Cache-Control','no-store');self.end_headers()
        with pak.open('rb') as stream:shutil.copyfileobj(stream,self.wfile)
        print('Served pinned 2019 Linux map via native cache interface',flush=True)
    def log_message(self,fmt,*args):print(fmt%args,flush=True)
print('Native local map cache: 127.0.0.1:6700, only manifest 5120556982375226963',flush=True)
ThreadingHTTPServer(('127.0.0.1',6700),Handler).serve_forever()
