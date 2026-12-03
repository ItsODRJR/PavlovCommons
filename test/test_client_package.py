import importlib.util,io,tempfile,unittest,zipfile
from pathlib import Path
spec=importlib.util.spec_from_file_location('client_package',Path(__file__).resolve().parents[1]/'scripts/verify-client-package.py');package=importlib.util.module_from_spec(spec);spec.loader.exec_module(package)
class ClientPackageTests(unittest.TestCase):
 def archive(self,folder,extra=None,omit=None):
  path=Path(folder)/'client.zip'
  with zipfile.ZipFile(path,'w') as z:
   for name in package.REQUIRED-{omit}:z.writestr(name,b'fixture')
   if extra:z.writestr(extra,b'fixture')
  return path
 def test_complete_bundle_and_missing_helper(self):
  with tempfile.TemporaryDirectory() as folder:
   self.assertTrue(package.verify(self.archive(folder))['complete'])
   with self.assertRaisesRegex(ValueError,'Incomplete'):package.verify(self.archive(folder,omit='WorkshopHistory/SteamKit2.dll'))
 def test_private_content_and_path_escape_rejected(self):
  with tempfile.TemporaryDirectory() as folder:
   for name in ['../leak.txt','Steam/secret.vdf','game.pak','private.key','Tools/unknown.exe','extra.dll']:
    with self.subTest(name=name),self.assertRaises(ValueError):package.verify(self.archive(folder,extra=name))
