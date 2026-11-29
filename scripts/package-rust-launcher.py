"""Package the Rust desktop app and redistributable tools, never games or maps."""
from pathlib import Path
import argparse, hashlib, json, shutil, subprocess, zipfile

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--history-dir', default='dist/player-update22-directory-test')
parser.add_argument('--downloader-dir', required=True)
parser.add_argument('--third-party-sources', default='.local/third-party-source')
args = parser.parse_args()
out = ROOT / 'dist' / 'PavlovCommons-0.5.0-windows'
out.mkdir(parents=True, exist_ok=True)
exe = ROOT / 'launcher/target/release/pavlov-commons.exe'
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
(out / 'Third-party-source').mkdir(exist_ok=True)
for name,entry in source_manifest.items():
    source=sources/name
    if source.name!=name or hashlib.sha256(source.read_bytes()).hexdigest()!=entry['sha256']:
        raise ValueError('Third-party source verification failed')
    with zipfile.ZipFile(source) as z:
        if any(p.lower().endswith('.pak') for p in z.namelist()):
            raise ValueError('Game packages cannot be included as source')
    shutil.copy2(source,out/'Third-party-source'/name)
shutil.copy2(sources/'sources.json',out/'Third-party-source/sources.json')
(out/'Third-party-source/README.txt').write_text('Unmodified corresponding source for the independent Steam download tool and both versions of SteamKit used by the tools. Their licenses are included in these archives. Restore the pinned NuGet dependencies and use the included project build files to rebuild. The launcher invokes these separate tools; no game content is included. The WorkshopHistory-source folder contains the application-specific version lookup helper. .NET source and runtime notices: https://github.com/dotnet/runtime\n',encoding='utf-8')
for path in ['Program.cs', 'WorkshopHistory.csproj']:
    (out / 'WorkshopHistory-source').mkdir(exist_ok=True)
    shutil.copy2(ROOT / 'scripts/workshop-history' / path, out / 'WorkshopHistory-source' / path)
(out / 'START-HERE.md').write_text((ROOT / 'docs/rust-launcher.md').read_text(encoding='utf-8').replace('](vps-deployment.md)', '](https://github.com/ItsODRJR/PavlovCommons/blob/master/docs/vps-deployment.md)'), encoding='utf-8')
shutil.copy2(ROOT / 'docs/VPS-CODEX-PROMPT.md', out / 'VPS-CODEX-PROMPT.md')
shutil.copy2(ROOT / 'SECURITY.md', out / 'SECURITY.md')
shutil.copy2(ROOT / 'LICENSE', out / 'LICENSE.txt')

metadata = json.loads(subprocess.check_output(['cargo', 'metadata', '--manifest-path', str(ROOT / 'launcher/Cargo.toml'), '--format-version', '1'], cwd=ROOT, text=True, encoding='utf-8'))
notices = ['Rust dependencies (see Cargo.lock in source bundle):\n']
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
(out / 'THIRD-PARTY.txt').write_text(''.join(notices), encoding='utf-8')

files = sorted(p for p in out.rglob('*') if p.is_file() and p.name != 'bundle-files.json')
for p in files:
    if p.suffix.lower() in {'.pak', '.so', '.acf', '.vdf', '.sqlite'}:
        raise ValueError('Game or private content must not be included.')
    if p.suffix.lower() == '.dll' and p.name != 'SteamKit2.dll':
        raise ValueError('Unexpected DLL.')
(out / 'bundle-files.json').write_text(json.dumps({str(p.relative_to(out)): hashlib.sha256(p.read_bytes()).hexdigest() for p in files}, indent=2), encoding='utf-8')
archive = ROOT / 'dist/PavlovCommons-0.5.0-rust-windows.zip'
with zipfile.ZipFile(archive, 'w', compression=zipfile.ZIP_DEFLATED, strict_timestamps=False) as z:
    for p in sorted(out.rglob('*')):
        if p.is_file():
            z.write(p, str(p.relative_to(out)))
source_archive = ROOT / 'dist/PavlovCommons-0.5.0-rust-source.zip'
with zipfile.ZipFile(source_archive, 'w', compression=zipfile.ZIP_DEFLATED, strict_timestamps=False) as z:
    for folder in ['launcher', 'lib', 'deploy', '.github', 'config', 'scripts', 'agent', 'hosttools', 'docs', 'test', 'public', 'installer']:
        for p in (ROOT / folder).rglob('*'):
            if p.is_file() and not any(v in p.relative_to(ROOT).parts for v in ['target', 'bin', 'obj', '__pycache__']):
                z.write(p, str(p.relative_to(ROOT)))
    for name in ['server.mjs', 'package.json', 'README.md', 'CHANGELOG.md', '.gitignore', 'LICENSE', 'SECURITY.md']:
        z.write(ROOT / name, name)
print(json.dumps({'launcher': str(out / 'PavlovCommons.exe'), 'zip': str(archive), 'source': str(source_archive), 'gameContentIncluded': False, 'signed': False}, indent=2))
