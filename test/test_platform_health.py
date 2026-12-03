import importlib.util,sqlite3,tempfile,time,unittest
from contextlib import closing
from pathlib import Path
spec=importlib.util.spec_from_file_location('platform_health',Path(__file__).resolve().parents[1]/'scripts/platform-health.py');health=importlib.util.module_from_spec(spec);spec.loader.exec_module(health)
class PlatformHealthTests(unittest.TestCase):
 def test_backup_is_restored_into_isolated_memory_without_changing_source(self):
  with tempfile.TemporaryDirectory() as folder:
   path=Path(folder)/'backup.sqlite'
   with closing(sqlite3.connect(path)) as db,db:db.execute('create table private(value text)');db.execute("insert into private values('credential-do-not-print')")
   original=path.read_bytes();self.assertTrue(health.restore_check(path));self.assertEqual(original,path.read_bytes())
   state=health.backup_state(Path(folder));self.assertTrue(state['healthy']);self.assertNotIn('credential',str(state))
   self.assertFalse(health.backup_state(Path(folder),now=lambda:time.time()+40*3600)['healthy'])
 def test_missing_or_broken_backup_is_unhealthy(self):
  with tempfile.TemporaryDirectory() as folder:
   self.assertFalse(health.backup_state(Path(folder))['healthy']);(Path(folder)/'bad.sqlite').write_text('not sqlite')
   self.assertFalse(health.backup_state(Path(folder))['healthy'])
