import hashlib
import importlib.util
from pathlib import Path
import struct
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('stage_depot', Path(__file__).resolve().parents[1] / 'scripts/stage-steam-depot.py')
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


def integer(value):
    result = bytearray()
    while value > 127:
        result.append((value & 127) | 128)
        value >>= 7
    result.append(value)
    return bytes(result)


def blob(field, value):
    return integer(field << 3 | 2) + integer(len(value)) + value


def manifest(path, name, content):
    entry = blob(1, name.encode()) + integer(2 << 3) + integer(len(content)) + blob(5, hashlib.sha1(content).digest())
    payload = blob(1, entry)
    path.write_bytes(struct.pack('<II', 0x71F617D0, len(payload)) + payload)


class DepotStagingTests(unittest.TestCase):
    def test_old_tails_and_extra_files_do_not_enter_new_build(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / 'download'
            source.mkdir()
            (source / 'server').write_bytes(b'new-build' + b'old trailing data')
            (source / 'old-map').write_bytes(b'stale')
            manifest(root / 'depot.manifest', 'server', b'new-build')
            module.stage(source, root / 'depot.manifest', root / 'stage')
            self.assertEqual((root / 'stage/server').read_bytes(), b'new-build')
            self.assertFalse((root / 'stage/old-map').exists())
            self.assertEqual((source / 'server').read_bytes(), b'new-buildold trailing data')

    def test_corrupt_or_unsafe_content_fails_without_changing_source(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / 'download'
            source.mkdir()
            (source / 'server').write_bytes(b'corrupt')
            manifest(root / 'depot.manifest', 'server', b'correct')
            with self.assertRaisesRegex(ValueError, 'hash mismatch'):
                module.stage(source, root / 'depot.manifest', root / 'stage')
            self.assertFalse((root / 'stage').exists())
            self.assertEqual((source / 'server').read_bytes(), b'corrupt')
            manifest(root / 'depot.manifest', '../escape', b'correct')
            with self.assertRaisesRegex(ValueError, 'Unsafe'):
                module.stage(source, root / 'depot.manifest', root / 'stage')


if __name__ == '__main__':
    unittest.main()
