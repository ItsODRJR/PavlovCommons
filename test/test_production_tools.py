from contextlib import closing
import importlib.util,sqlite3,tempfile,unittest,hashlib,subprocess,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('operator_tool',ROOT/'scripts/create-operator.py')
tool=importlib.util.module_from_spec(spec);spec.loader.exec_module(tool)
class ProductionTools(unittest.TestCase):
 def test_operator_hash_and_live_database_backup(self):
  with tempfile.TemporaryDirectory() as root:
   db=Path(root)/'directory.sqlite';backup=Path(root)/'backup.sqlite'
   with closing(sqlite3.connect(db)) as c, c:c.execute('CREATE TABLE users(id TEXT PRIMARY KEY,email TEXT UNIQUE,password TEXT,salt TEXT)');c.execute('PRAGMA journal_mode=WAL')
   tool.create(db,'Operator@EXAMPLE.TEST','a long test-only password')
   with closing(sqlite3.connect(db)) as c, c:
    password,salt=c.execute('SELECT password,salt FROM users WHERE email=?',('operator@example.test',)).fetchone()
    self.assertEqual(password,hashlib.scrypt(b'a long test-only password',salt=salt.encode(),n=16384,r=8,p=1,dklen=64).hex())
    c.execute('INSERT INTO users VALUES(?,?,?,?)',('another','second@example.test','hash','salt'));c.commit()
    subprocess.run([sys.executable,str(ROOT/'scripts/backup-directory.py'),'--database',str(db),'--output',str(backup)],check=True,capture_output=True)
   with closing(sqlite3.connect(backup)) as c:self.assertEqual(c.execute('SELECT count(*) FROM users').fetchone()[0],2)
   with self.assertRaises(sqlite3.IntegrityError):tool.create(db,'operator@example.test','a different long password')
   with self.assertRaises(ValueError):tool.create(db,'invalid','short')
