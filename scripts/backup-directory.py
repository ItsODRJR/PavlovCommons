from contextlib import closing
"""Consistent SQLite online backup; run as directory service user. Output contains secrets."""
import argparse, os, sqlite3
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--database',required=True);p.add_argument('--output',required=True);a=p.parse_args()
source=Path(a.database).resolve();destination=Path(a.output).resolve()
if destination.exists():raise SystemExit('Choose a new backup filename; existing backups are not overwritten.')
os.umask(0o077)
with closing(sqlite3.connect(source.as_uri()+'?mode=ro',uri=True)) as src,closing(sqlite3.connect(destination)) as dst, dst:
    src.backup(dst)
    if dst.execute('PRAGMA integrity_check').fetchone()[0]!='ok':raise RuntimeError('Backup integrity check failed')
print('Private database backup completed. Store an encrypted copy off this VPS.')
