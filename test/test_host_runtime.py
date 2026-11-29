import importlib.util
from pathlib import Path
import tempfile
import threading
import unittest
from urllib.error import HTTPError
from urllib.request import urlopen

spec = importlib.util.spec_from_file_location('host_runtime', Path(__file__).resolve().parents[1] / 'agent/host_runtime.py')
runtime = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runtime)


class HostRuntimeTests(unittest.TestCase):
    def test_only_selected_original_package_can_be_read(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            package = root / 'LinuxServer.pak'
            package.write_bytes(b'original selected map')
            item = {'id': '1773275497', 'file': str(package), 'sha256': runtime.file_hash(package)}
            cache = runtime.LocalCache(('127.0.0.1', 0), runtime.cache_handler(item))
            worker = threading.Thread(target=cache.serve_forever, daemon=True)
            worker.start()
            try:
                self.assertEqual(cache.server_address[0], '127.0.0.1')
                address = 'http://127.0.0.1:' + str(cache.server_port)
                for suffix in ('1773275497', 'UGC1773275497'):
                    with urlopen(address + '/get/ugc/' + suffix, timeout=3) as response:
                        self.assertEqual(response.read(), package.read_bytes())
                for route in ('/get/ugc/123', '/LinuxServer.pak', '/../server.json', '/get/ugc/1773275497?file=other'):
                    with self.assertRaises(HTTPError) as failure:
                        urlopen(address + route, timeout=3)
                    self.assertEqual(failure.exception.code, 404)
            finally:
                cache.shutdown()
                cache.server_close()
                worker.join(3)

    def test_changed_packages_and_executables_are_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            executable = root / 'Pavlov/Binaries/Linux/PavlovServer'
            executable.parent.mkdir(parents=True)
            executable.write_bytes(b'original server fixture')
            package = root / 'LinuxServer.pak'
            package.write_bytes(b'original map fixture')
            config = {'server': str(root), 'port': 17828, 'serverHash': runtime.file_hash(executable), 'nativeCache': False, 'mode': 'CUSTOM',
                      'map': {'id': '1773275497', 'file': str(package), 'sha256': runtime.file_hash(package), 'asset': '/Game/CustomMaps/UGC1773275497/town/br_town'}}
            runtime.validate(config)
            package.write_bytes(b'wrong map')
            with self.assertRaisesRegex(ValueError, 'map download changed'):
                runtime.validate(config)
            executable.write_bytes(b'wrong executable')
            with self.assertRaisesRegex(ValueError, 'server build changed'):
                runtime.validate(config)
