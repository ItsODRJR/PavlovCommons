import copy
import hashlib
import importlib.util
import json
import io
from pathlib import Path
import tempfile
import unittest
import threading
import urllib.request
import urllib.error
from http.server import ThreadingHTTPServer
from unittest.mock import patch

spec = importlib.util.spec_from_file_location('native_runtime', Path(__file__).resolve().parents[1] / 'agent/native_instance_runtime.py')
runtime = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runtime)

class NativeRuntimeValidation(unittest.TestCase):
    def test_u22_stages_verified_bytes_before_releasing_native_dispatch(self):
        spec=importlib.util.spec_from_file_location('u22_content_patch',Path(__file__).resolve().parents[1]/'agent/u22_content_patch.py')
        module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module)
        import sys
        with tempfile.TemporaryDirectory() as directory,patch.dict(sys.modules,{'u22_content_patch':module}):
            root=Path(directory);source=root/'source.pak';source.write_bytes(b'exact revision')
            source.with_name('metadata.json').write_bytes(b'{ test: 1 }')
            digest=hashlib.sha256(source.read_bytes()).hexdigest();target=root/'private/active/LinuxServer.pak'
            selection={'id':'session','map':'UGC123','manifestId':'456'};context={}
            def control(worker,action,body):
                if action=='content-staged':
                    self.assertEqual(target.read_bytes(),source.read_bytes())
                    self.assertEqual(target.with_name('metadata.json').read_bytes(),b'{ test: 1 }')
                    self.assertEqual(context['selection'],selection)
                return {'accepted':True}
            with patch.object(module,'PINNED',target),patch.object(runtime,'prepare_content',return_value=(source,digest)),patch.object(runtime,'runtime_control',side_effect=control):
                runtime.warm_prepare({'onDemandWorkshop':True,'build':'update22'},selection,root,{},threading.Event(),None,context,threading.Lock(),lambda:True)
                source.write_bytes(b'wrong revision')
                with self.assertRaisesRegex(ValueError,'changed'):module.stage(source,digest)
                self.assertEqual(target.read_bytes(),b'exact revision')
                self.assertFalse(target.with_suffix('.tmp').exists())
                with self.assertRaisesRegex(ValueError,'Unsupported'):module.prepare(source,root)
    def test_warm_handoff_exposes_exact_cache_bytes_before_releasing_native_dispatch(self):
        with tempfile.TemporaryDirectory() as directory:
            package=Path(directory)/'LinuxServer.pak';package.write_bytes(b'verified exact revision')
            dynamic={};context={'allocation':None,'selection':None,'digest':None,'verified':False};selection={'id':'session','map':'UGC123','manifestId':'456'}
            calls=[]
            def control(worker,action,body):
                calls.append(action)
                if action=='startup-progress':return {'accepted':True}
                self.assertEqual(action,'content-staged')
                self.assertEqual(dynamic['UGC123'].read_bytes(),package.read_bytes())
                self.assertEqual(context['selection'],selection)
                self.assertEqual(body['manifestId'],'456')
                return {'accepted':True}
            with patch.object(runtime,'prepare_content',return_value=(package,'f'*64)),patch.object(runtime,'runtime_control',side_effect=control):
                runtime.warm_prepare({},selection,Path(directory),{},threading.Event(),dynamic,context,threading.Lock(),lambda:True)
            self.assertEqual(calls,['startup-progress','content-staged']);self.assertFalse(context['verified'])
            dynamic.clear();context['selection']=None
            with patch.object(runtime,'prepare_content',return_value=(package,'f'*64)),patch.object(runtime,'runtime_control') as control:
                with self.assertRaisesRegex(ValueError,'exited'):runtime.warm_prepare({},selection,Path(directory),{},threading.Event(),dynamic,context,threading.Lock(),lambda:False)
                self.assertEqual([c.args[1] for c in control.call_args_list],['startup-progress']);self.assertEqual(dynamic,{})
    def test_private_progress_updates_reach_the_coordinator(self):
        worker={'origin':'http://127.0.0.1:4131','key':'a'*64}
        class Response:
            def __enter__(self):return self
            def __exit__(self,*args):pass
            def read(self,limit):return b'{"accepted":true}'
        class Opener:
            def open(self,request,timeout):
                self.request=request
                return Response()
        opener=Opener()
        with patch.object(runtime,'build_opener',return_value=opener):
            for action in ['content-progress','startup-progress']:
                self.assertTrue(runtime.runtime_control(worker,action,{'stage':'loading'})['accepted'])
                self.assertEqual(opener.request.full_url,'http://127.0.0.1:4131/_commons/runtime/'+action)
                self.assertEqual(json.loads(opener.request.data),{'stage':'loading'})
        with self.assertRaises(ValueError):runtime.runtime_control(worker,'run-command')
    def test_native_boot_messages_report_stages_without_claiming_readiness(self):
        self.assertEqual(runtime.startup_stage('LogInit: Engine Version: 4.21'),'initializing')
        self.assertEqual(runtime.startup_stage('LogLoad: LoadMap: /Game/Maps/ServerIdle'),'steam')
        self.assertEqual(runtime.startup_stage('LogTemp: Steam Servers Connected'),'dispatching')
        self.assertEqual(runtime.startup_stage('LogLoad: LoadMap: /Game/CustomMaps/UGC123/Map'),'loading')
        self.assertIsNone(runtime.startup_stage('Join succeeded'))
    def test_pinned_cache_serves_exact_bytes_and_never_fetches_unknown_or_arbitrary_paths(self):
        with tempfile.TemporaryDirectory() as directory:
            package = Path(directory) / 'pinned.pak'
            package.write_bytes(b'exact Steam revision fixture')
            server = ThreadingHTTPServer(('127.0.0.1', 0), runtime.pinned_cache_handler({'UGC123': package}))
            threading.Thread(target=server.serve_forever, daemon=True).start()
            origin = 'http://127.0.0.1:' + str(server.server_port)
            try:
                with urllib.request.urlopen(origin + '/get/ugc/UGC123') as response:
                    self.assertEqual(response.read(), package.read_bytes())
                for path in ['/get/ugc/UGC124', '/get/ugc/UGC123?latest=1', '/get/ugc/../pinned.pak', '/etc/passwd']:
                    with self.assertRaises(urllib.error.HTTPError) as error:
                        urllib.request.urlopen(origin + path)
                    self.assertEqual(error.exception.code, 404)
            finally:
                server.shutdown()
                server.server_close()
            with self.assertRaisesRegex(ValueError, 'Update 22'):
                runtime.start_pinned_cache({'build':'update22', 'workshopContent':{'UGC123':{}}}, Path(directory))

    def test_content_failure_detection_ignores_normal_download_progress(self):
        for line in ["Couldn't download workshop item 123",'Custom map download failed, opening default game','Downloading map UGC123 failed','Could not find map definition UGC123','Failed to mount pak /tmp/workshop/cache/UGC123/LinuxServer.pak','Workshop download failed','Workshop 123 has no metadata, skiping','Failed to load map /Game/Maps/missing',"Couldn't find file for package /Game/CustomMaps/UGC123/level"]:
            self.assertTrue(runtime.content_failed(line))
        for line in ['Downloading Workshop content','Map download complete','Failed to load optional UI texture','LogGameState: InProgress']:
            self.assertFalse(runtime.content_failed(line))
    def test_native_logs_redact_both_credentials_and_bound_oversized_lines(self):
        worker = 'a' * 64
        assignment = 'b' * 64
        lines = list(runtime.safe_log_lines(io.BytesIO(('worker=' + worker + ' match=' + assignment + '\n' + 'x' * 100000 + '\nnormal\n').encode()), worker))
        output = ''.join(lines)
        self.assertNotIn(worker, output)
        self.assertNotIn(assignment, output)
        self.assertIn('oversized native log line omitted', output)
        self.assertTrue(output.endswith('normal\n'))
    def test_build_hash_worker_identity_and_local_origin_are_bound_before_process_start(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            game = root / 'Game'
            exe = game / 'Pavlov/Binaries/Linux/PavlovServer'
            exe.parent.mkdir(parents=True)
            exe.write_bytes(b'non-executable test fixture')
            worker = {'id':'test-host','build':'update22','key':'a'*64,'origin':'http://127.0.0.1:3141','port':19320,'region':'America'}
            file = root / 'worker.json'
            file.write_text(json.dumps(worker))
            config = {'build':'update22','game':str(game),'worker':str(file)}
            with patch.dict(runtime.BUILDS, {'update22':hashlib.sha256(exe.read_bytes()).hexdigest()}):
                self.assertEqual(runtime.validate(config)[1], exe.resolve())
                for changes in [{'build':'update28'},{'origin':'http://remote.example:3141'},{'origin':'http://user:secret@127.0.0.1:3141'},{'port':'19320;quit'},{'key':'invalid'}]:
                    bad = copy.deepcopy(worker)
                    bad.update(changes)
                    file.write_text(json.dumps(bad))
                    with self.assertRaises(ValueError):
                        runtime.validate(config)
                file.write_text(json.dumps(worker))
                exe.write_bytes(b'changed server build')
                with self.assertRaisesRegex(ValueError, 'does not match'):
                    runtime.validate(config)

if __name__ == '__main__':
    unittest.main()
