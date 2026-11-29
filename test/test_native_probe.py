import importlib.util
import unittest
from pathlib import Path

spec=importlib.util.spec_from_file_location('native_probe',Path(__file__).resolve().parents[1]/'scripts/prepare-native-directory-probe.py')
probe=importlib.util.module_from_spec(spec);spec.loader.exec_module(probe)

class NativeEndpointTests(unittest.TestCase):
    def test_only_two_literals_change_without_embedded_null_padding(self):
        original=probe.OLD.encode('utf-16-le');raw=b'prefix'+original+b'middle'+original+b'suffix'
        result=probe.changed_bytes(raw,'http://127.0.0.1:3107')
        replacement=('http://127.0.0.1:3107'+'/'*(len(probe.OLD)-len('http://127.0.0.1:3107'))).encode('utf-16-le')
        self.assertEqual(len(result),len(raw))
        self.assertEqual(result,b'prefix'+replacement+b'middle'+replacement+b'suffix')
        self.assertEqual(raw,b'prefix'+original+b'middle'+original+b'suffix')
    def test_unknown_binary_shape_and_nonlocal_redirect_refused(self):
        for url in ['https://127.0.0.1:3107','http://evil.example:3107','http://user:pass@127.0.0.1:3107','http://127.0.0.1:3107/path']:
            with self.subTest(url=url),self.assertRaises(ValueError):probe.changed_bytes(probe.OLD.encode('utf-16-le')*2,url)
        with self.assertRaises(ValueError):probe.changed_bytes(b'unknown binary','http://127.0.0.1:3107')

if __name__=='__main__':unittest.main()
