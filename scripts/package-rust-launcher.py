"""Package the Rust desktop app and redistributable tools, never games or maps."""
from pathlib import Path
import argparse, hashlib, json, shutil, subprocess, zipfile, re

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--history-dir', default='dist/player-update22-directory-test')
parser.add_argument('--downloader-dir', required=True)
parser.add_argument('--third-party-sources', default='.local/third-party-source')
parser.add_argument('--launcher-exe', default='launcher/target/release/pavlov-commons.exe')
parser.add_argument('--output-dir', default='dist')
args = parser.parse_args()
version = re.search(r'^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"', (ROOT/'launcher/Cargo.toml').read_text(encoding='utf-8'), re.M).group(1)
output_root = (ROOT / args.output_dir).resolve()
out = output_root / f'PavlovCommons-{version}-windows'
out.mkdir(parents=True, exist_ok=True)
exe = (ROOT / args.launcher_exe).resolve()
if not exe.is_file():
    raise SystemExit('Build the Rust launcher in release mode first.')
target = out / 'PavlovCommons.exe'
if not target.is_file() or hashlib.sha256(exe.read_bytes()).digest() != hashlib.sha256(target.read_bytes()).digest():
    shutil.copy2(exe, target)

history_root = (ROOT / args.history_dir).resolve()
manifest = json.loads((history_root / 'WorkshopHistory-files.json').read_text(encoding='utf-8-sig'))
required = {'PavlovWorkshopHistory.exe', 'SteamKit2.dll', 'LGPL-2.1.txt', 'SteamKit2-LICENSE.txt', 'SteamKit2-THIRD-PARTY.txt', 'HISTORY-NOTICES.txt', 'protobuf-net-LICENSE.txt', 'ZstdSharp-LICENSE.txt', 'dotnet-LICENSE.txt', 'dotnet-THIRD-PARTY-NOTICES.txt', 'System.IO.Hashing-NOTICES.txt', 'Apache-2.0.txt'}
if set(manifest) != required:
    raise ValueError('Unexpected Workshop history bundle.')
(out / 'WorkshopHistory').mkdir(exist_ok=True)
for name, expected in manifest.items():
    source = history_root / 'WorkshopHistory' / name
    if hashlib.sha256(source.read_bytes()).hexdigest() != expected:
        raise ValueError('Workshop helper differs: ' + name)
    shutil.copy2(source, out / 'WorkshopHistory' / name)

downloader = (ROOT / args.downloader_dir).resolve()
expected = '6281279efce8f1e20db9532a58e42382f81afb9e3827a8b965ffcb43fbe4531f'
if hashlib.sha256((downloader / 'DepotDownloader.exe').read_bytes()).hexdigest() != expected:
    raise ValueError('Unexpected Steam download helper.')
(out / 'Tools').mkdir(exist_ok=True)
for name in ['DepotDownloader.exe', 'LICENSE']:
    shutil.copy2(downloader / name, out / 'Tools' / name)
sources=(ROOT / args.third_party_sources).resolve()
source_manifest=json.loads((sources / 'sources.json').read_text(encoding='utf-8'))
(out / 'Licenses' / 'Third-party-source').mkdir(parents=True, exist_ok=True)
for name,entry in source_manifest.items():
    source=sources/name
    if source.name!=name or hashlib.sha256(source.read_bytes()).hexdigest()!=entry['sha256']:
        raise ValueError('Third-party source verification failed')
    with zipfile.ZipFile(source) as z:
        if any(p.lower().endswith('.pak') for p in z.namelist()):
            raise ValueError('Game packages cannot be included as source')
    shutil.copy2(source,out/'Licenses'/'Third-party-source'/name)
shutil.copy2(sources/'sources.json',out/'Licenses/Third-party-source/sources.json')
(out/'Licenses/Third-party-source/README.txt').write_text('Unmodified corresponding source for the independent Steam download tool and both versions of SteamKit used by the tools. Their licenses are included in these archives. Restore the pinned NuGet dependencies and use the included project build files to rebuild. The launcher invokes these separate tools; no game content is included. The WorkshopHistory-source folder contains the application-specific version lookup helper. .NET source and runtime notices: https://github.com/dotnet/runtime\n',encoding='utf-8')
for path in ['Program.cs', 'WorkshopHistory.csproj']:
    (out / 'Licenses' / 'WorkshopHistory-source').mkdir(exist_ok=True)
    shutil.copy2(ROOT / 'scripts/workshop-history' / path, out / 'Licenses' / 'WorkshopHistory-source' / path)
shutil.copy2(ROOT / 'LICENSE', out / 'Licenses' / 'LICENSE.txt')

metadata = json.loads(subprocess.check_output(['cargo', 'metadata', '--manifest-path', str(ROOT / 'launcher/Cargo.toml'), '--format-version', '1'], cwd=ROOT, text=True, encoding='utf-8'))
notices = ['Rust dependencies (see launcher/Cargo.lock in GitHub source):\n']
for package in metadata['packages']:
    if package['name'] == 'pavlov-commons':
        continue
    notices.append(f"{package['name']} {package['version']}: {package.get('license') or 'See bundled source notice'}; {package.get('repository') or ''}\n")
    folder = Path(package['manifest_path']).parent
    dest = out / 'Licenses' / (package['name'] + '-' + package['version'])
    for file in folder.iterdir():
        if file.is_file() and file.name.upper().startswith(('LICENSE', 'LICENCE', 'NOTICE', 'COPYRIGHT')):
            dest.mkdir(parents=True, exist_ok=True)
            shutil.copy2(file, dest / file.name)
(out / 'Licenses' / 'THIRD-PARTY.txt').write_text(''.join(notices), encoding='utf-8')

# Remove only known obsolete generated files, including when repackaging an older folder.
for name in ['Third-party-source', 'WorkshopHistory-source', 'bundle-files.json', 'START-HERE.md', 'SECURITY.md', 'LICENSE.txt', 'THIRD-PARTY.txt']:
    obsolete = out / name
    resolved = obsolete.resolve()
    if resolved.parent != out.resolve():
        raise ValueError('Unexpected obsolete package path')
    if obsolete.is_symlink():
        raise ValueError('Refusing an unexpected package symlink')
    if obsolete.is_dir():
        shutil.rmtree(obsolete)
    elif obsolete.exists():
        obsolete.unlink()
files = sorted(p for p in out.rglob('*') if p.is_file())
for p in files:
    if p.suffix.lower() in {'.pak', '.so', '.acf', '.vdf', '.sqlite'}:
        raise ValueError('Game or private content must not be included.')
    if p.suffix.lower() == '.dll' and p.name != 'SteamKit2.dll':
        raise ValueError('Unexpected DLL.')
archive = output_root / f'PavlovCommons-{version}-windows.zip'
with zipfile.ZipFile(archive, 'w', compression=zipfile.ZIP_DEFLATED, strict_timestamps=False) as z:
    for p in sorted(out.rglob('*')):
        if p.is_file():
            z.write(p, str(p.relative_to(out)))
print(json.dumps({'launcher': str(out / 'PavlovCommons.exe'), 'zip': str(archive), 'gameContentIncluded': False, 'signed': False}, indent=2))
