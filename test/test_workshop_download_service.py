"""Content/authentication fixtures; these do not prove Steam access or gameplay."""
import hashlib
import importlib.util
import json
from pathlib import Path
import struct
import tempfile
import threading
import time
import unittest
import urllib.request
import urllib.error

def module(name, file):
    spec=importlib.util.spec_from_file_location(name,Path(__file__).resolve().parents[1]/'agent'/file)
    value=importlib.util.module_from_spec(spec);spec.loader.exec_module(value);return value
broker=module('download_service','workshop_download_service.py')
client=module('download_client','workshop_fetch.py')

def pak(path, item='123'):
    mount=('../../../Pavlov/Content/CustomMaps/UGC'+item+'/').encode()+b'\0'
    index=struct.pack('<i',len(mount))+mount+b'Map.umap\0'
    path.write_bytes(index+struct.pack('<IIQQ',0x5a6f12e1,7,0,len(index))+hashlib.sha1(index).digest())

class Downloads(unittest.TestCase):
    def test_u22_cache_requires_matching_metadata_from_the_same_receipt(self):
        with tempfile.TemporaryDirectory() as temp:
            d=broker.Downloads({'cache':temp});key=('update22','123','456');folder=d.folder(key);folder.mkdir(parents=True)
            package=folder/'LinuxServer.pak';pak(package)
            receipt={'sha256':broker.package_hash(package,'123')};file=folder/'receipt.json';file.write_text(json.dumps(receipt))
            self.assertEqual(d.state(key)['state'],'missing')
            (folder/'metadata.json').write_bytes(b'{ test: 1 }')
            receipt['metadata']=broker.metadata_receipt(folder);file.write_text(json.dumps(receipt))
            self.assertEqual(d.state(key)['state'],'ready')
            (folder/'metadata.json').write_bytes(b'changed')
            self.assertEqual(d.state(key)['state'],'missing')
            # U28 cache availability is unaffected by U22's sidecar requirement.
            self.assertEqual(d.state(('update28','123','456'))['state'],'missing')

    def test_only_real_bounded_monotonic_byte_counters_are_kept(self):
        with tempfile.TemporaryDirectory() as temp:
            d=broker.Downloads({'cache':temp});key=('update28','123','456');d.jobs[key]={'state':'downloading'}
            for line in ['50% fake file', 'COMMONS_PROGRESS {"downloaded":true,"total":100}', 'COMMONS_PROGRESS {"downloaded":101,"total":100}', 'COMMONS_PROGRESS {"downloaded":1,"total":0}']:
                d.progress(key,line)
            self.assertNotIn('downloaded',d.jobs[key])
            d.progress(key,'COMMONS_PROGRESS {"downloaded":64,"total":100}')
            self.assertEqual(d.state(key),{'state':'downloading','downloaded':64,'total':100})
            d.progress(key,'COMMONS_PROGRESS {"downloaded":20,"total":100}')
            self.assertEqual(d.jobs[key]['downloaded'],64)
            d.jobs[key]={'state':'ready'};d.progress(key,'COMMONS_PROGRESS {"downloaded":100,"total":100}');self.assertEqual(d.jobs[key],{'state':'ready'})
    def test_ids_and_steam_map_mount_are_bound_to_exact_package(self):
        with tempfile.TemporaryDirectory() as temp:
            p=Path(temp)/'LinuxServer.pak';pak(p)
            self.assertEqual(broker.package_hash(p,'123'),hashlib.sha256(p.read_bytes()).hexdigest())
            with self.assertRaises(ValueError):broker.package_hash(p,'124')
            data=bytearray(p.read_bytes());data[5]^=1;p.write_bytes(data)
            with self.assertRaises(ValueError):broker.package_hash(p,'123')
        for key in [('other','123','456'),('update22','../123','456'),('update28','123','0'),('update28','123','18446744073709551616')]:
            with self.assertRaises(ValueError):broker.identity(*key)

    def test_newer_format_requires_independent_steam_publication_binding(self):
        with tempfile.TemporaryDirectory() as temp:
            p=Path(temp)/'LinuxServer.pak';pak(p)
            data=bytearray(p.read_bytes());at=data.rfind(struct.pack('<I',0x5a6f12e1));struct.pack_into('<I',data,at+4,11);p.write_bytes(data)
            with self.assertRaisesRegex(ValueError,'publication verification'):broker.package_hash(p,'123')
            self.assertEqual(broker.package_hash(p,'123',True),hashlib.sha256(data).hexdigest())

    def test_private_scope_exact_transfer_and_hash_mismatch(self):
        with tempfile.TemporaryDirectory() as temp:
            root=Path(temp);p=root/'LinuxServer.pak';pak(p);digest=hashlib.sha256(p.read_bytes()).hexdigest()
            class Ready:
                def state(self, key, start=False):return {'state':'ready','sha256':self.digest,'bytes':p.stat().st_size,'metadata':broker.metadata_receipt(root)}
                def folder(self,key):return root
            (root/'metadata.json').write_bytes(b'{ test: 1 }')
            ready=Ready();ready.digest=digest;keys={'update22':'a'*64,'update28':'b'*64}
            server=broker.Server(('127.0.0.1',0),broker.handler(ready,keys));threading.Thread(target=server.serve_forever,daemon=True).start()
            origin='http://127.0.0.1:'+str(server.server_port)
            try:
                for path,key,body,code in [('/v1/update22/123/456','b'*64,None,401),('/v1/update22/123/456','a'*64,b'x',400),('/v1/update22/../456','a'*64,None,404),('/v1/update22/123/456','a'*64,None,200),('/v1/update22/123/456/metadata','b'*64,None,401),('/v1/update28/123/456/metadata','b'*64,None,404),('/v1/update22/123/456/metadata','a'*64,None,200)]:
                    request=urllib.request.Request(origin+path,data=body,headers={'Authorization':'Bearer '+key})
                    try:
                        with urllib.request.urlopen(request) as r:self.assertEqual(r.status,code)
                    except urllib.error.HTTPError as e:self.assertEqual(e.code,code)
                # Worker client has a literal production loopback origin. Redirect
                # its opener to this real fixture server without changing paths.
                original=client.build_opener
                class Opener:
                    def open(self,request,timeout):
                        rewritten=urllib.request.Request(request.full_url.replace('http://127.0.0.1:6701',origin),data=request.data,headers=dict(request.header_items()))
                        return original(client.NoRedirect()).open(rewritten,timeout=timeout)
                client.build_opener=lambda *_:Opener()
                keyfile=root/'key';keyfile.write_text(keys['update22'])
                selection={'map':'UGC123','manifestId':'456'};config={'build':'update22','contentKeyFile':str(keyfile)}
                package,sha=client.fetch(config,selection,root/'worker',lambda:True,threading.Event())
                self.assertEqual(package.read_bytes(),p.read_bytes());self.assertEqual(sha,digest)
                self.assertEqual(package.with_name('metadata.json').read_bytes(),b'{ test: 1 }')
                ready.digest='f'*64
                with self.assertRaisesRegex(ValueError,'hash mismatch'):client.fetch(config,selection,root/'second-worker',lambda:True,threading.Event())
            finally:
                client.build_opener=original;server.shutdown();server.server_close()
