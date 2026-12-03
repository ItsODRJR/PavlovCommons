#!/usr/bin/env python3
"""Check a redistributable client ZIP without running it or extracting private data."""
import argparse,fnmatch,glob,json,zipfile
from pathlib import Path,PurePosixPath
REQUIRED={'PavlovCommons.exe','Tools/DepotDownloader.exe','Tools/LICENSE','WorkshopHistory/PavlovWorkshopHistory.exe','WorkshopHistory/SteamKit2.dll','Licenses/LICENSE.txt','Licenses/THIRD-PARTY.txt','Licenses/Third-party-source/sources.json'}
def verify(path):
    with zipfile.ZipFile(path) as archive:
        names=set();total=0
        for item in archive.infolist():
            name=item.filename.replace('\\','/');p=PurePosixPath(name)
            if p.is_absolute() or '..' in p.parts or ':' in name or name in names or name!=item.filename:raise ValueError('Unsafe or duplicate package path')
            names.add(name);total+=item.file_size
            if total>1_000_000_000:raise ValueError('Client package too large')
            if p.suffix.lower() in {'.pak','.so','.sqlite','.db','.acf','.vdf','.pem','.key','.pfx','.dmp'}:raise ValueError('Private or game content in client package')
            if p.suffix.lower()=='.dll' and name!='WorkshopHistory/SteamKit2.dll':raise ValueError('Unexpected DLL')
            if p.suffix.lower()=='.exe' and name not in {'PavlovCommons.exe','Tools/DepotDownloader.exe','WorkshopHistory/PavlovWorkshopHistory.exe'}:raise ValueError('Unexpected executable')
            if name.count('/')==0 and name!='PavlovCommons.exe' and not item.is_dir():raise ValueError('Keep distribution notices under Licenses')
        if not REQUIRED<=names:raise ValueError('Incomplete Windows client package: '+', '.join(sorted(REQUIRED-names)))
        if archive.testzip() is not None:raise ValueError('Damaged client archive')
    return {'complete':True,'files':len(names),'uncompressedBytes':total,'gameContentIncluded':False}
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('archive');a=p.parse_args();paths=glob.glob(a.archive)
    if len(paths)!=1:raise SystemExit('Choose exactly one client ZIP')
    print(json.dumps(verify(Path(paths[0])),indent=2))
if __name__=='__main__':main()
