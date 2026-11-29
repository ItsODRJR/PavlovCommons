#!/usr/bin/env python3
"""Package tools only: no local runtime, game binaries, Workshop content or secrets."""
import hashlib
import json
import zipfile
import argparse
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/'dist';OUT.mkdir(exist_ok=True)
VERSION=json.loads((ROOT/'config/legacy-build.json').read_text())['release']
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--player-dir',default='dist/player')
args=parser.parse_args()
allowed_tool_libraries=set()

def archive(path, entries):
    with zipfile.ZipFile(path,'w',compression=zipfile.ZIP_DEFLATED) as bundle:
        for source,name in entries:
            if source.is_symlink() or ROOT not in source.resolve().parents:
                raise ValueError('Refusing linked or out-of-project package input')
            if any(part in ('.local','__pycache__','.git') for part in source.parts):
                raise ValueError('Local data must not be packaged')
            if source.suffix.lower() in ('.pak','.dll','.so','.acf','.vdf') and source.resolve() not in allowed_tool_libraries:
                raise ValueError('Game/content/runtime inputs must not be packaged')
            info=zipfile.ZipInfo(name,(2026,11,28,0,0,0));info.compress_type=zipfile.ZIP_DEFLATED
            bundle.writestr(info,source.read_bytes())

exe=ROOT/args.player_dir/'PavlovCommonsSetup.exe'
if not exe.is_file(): raise SystemExit('Run installer/windows/build.ps1 first')
manifest=exe.parent/'WorkshopHistory-files.json'
if not manifest.is_file():raise SystemExit('Rebuild the launcher with its bundled WorkshopHistory helper')
tool_files=json.loads(manifest.read_text(encoding='utf-8-sig'))
required={'PavlovWorkshopHistory.exe','SteamKit2.dll','LGPL-2.1.txt','SteamKit2-LICENSE.txt','SteamKit2-THIRD-PARTY.txt','HISTORY-NOTICES.txt','protobuf-net-LICENSE.txt','ZstdSharp-LICENSE.txt','dotnet-LICENSE.txt','dotnet-THIRD-PARTY-NOTICES.txt','System.IO.Hashing-NOTICES.txt','Apache-2.0.txt'}
if set(tool_files)!=required:raise ValueError('Unexpected or incomplete history-helper bundle')
player=[(exe,'PavlovCommonsSetup.exe'),(manifest,manifest.name),(ROOT/'docs/community-player-guide.md','PLAYER-GUIDE.md'),(ROOT/'docs/workshop-browser.md','WORKSHOP-MAPS.md'),(ROOT/'docs/game-builds.md','GAME-BUILDS.md'),(ROOT/'installer/windows/README.md','BUILD-AND-SIGNING.md'),(ROOT/'config/legacy-build.json','verification-record.json')]
for name,digest in tool_files.items():
    source=exe.parent/'WorkshopHistory'/name
    if hashlib.sha256(source.read_bytes()).hexdigest()!=digest:raise ValueError('History helper differs from its build manifest: '+name)
    if name=='SteamKit2.dll':allowed_tool_libraries.add(source.resolve())
    player.append((source,'WorkshopHistory/'+name))
# Include rebuildable helper source alongside the replaceable LGPL library.
for source in (ROOT/'scripts/workshop-history').iterdir():
    if source.is_file():player.append((source,'WorkshopHistory-source/'+source.name))
archive(OUT/('PavlovCommons-'+VERSION+'-windows.zip'),player)
entries=[]
for folder in ['agent','config','hosttools','installer','public','scripts','test','docs']:
    for file in (ROOT/folder).rglob('*'):
        if file.is_file() and not any(part in ('__pycache__','bin','obj') for part in file.parts) and file.suffix!='.pyc':entries.append((file,file.relative_to(ROOT).as_posix()))
for name in ['package.json','server.mjs','README.md','CHANGELOG.md','.gitignore','.gitattributes']:entries.append((ROOT/name,name))
archive(OUT/('PavlovCommons-'+VERSION+'-source.zip'),entries)
checksums={p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(OUT.glob('PavlovCommons-'+VERSION+'-*.zip'))}
(OUT/'SHA256SUMS.json').write_text(json.dumps(checksums,indent=2)+'\n')
print(json.dumps({'packages':checksums,'gameContentIncluded':False,'signed':False},indent=2))
