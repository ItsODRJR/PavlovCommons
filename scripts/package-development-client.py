"""Package a development executable and its Rust notices; no games or tools."""
from pathlib import Path
import hashlib
import json
import shutil
import subprocess

root = Path(__file__).resolve().parents[1]
output = root / 'dist/development-client'
output.mkdir(parents=True, exist_ok=True)
source = root / 'launcher/target/release/pavlov-commons.exe'
if not source.is_file():
    raise SystemExit('Build the Windows release executable first')
shutil.copy2(source, output / 'PavlovCommons.exe')
shutil.copy2(root / 'LICENSE', output / 'LICENSE.txt')
shutil.copy2(root / 'launcher/Cargo.lock', output / 'Cargo.lock')
commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip()
digest = hashlib.sha256(source.read_bytes()).hexdigest()
(output / 'build.json').write_text(json.dumps({'commit':commit, 'sha256':digest, 'development':True, 'gameContentIncluded':False}, indent=2), encoding='utf-8')
metadata = json.loads(subprocess.check_output(['cargo', 'metadata', '--locked', '--manifest-path', str(root/'launcher/Cargo.toml'), '--format-version', '1'], cwd=root, text=True, encoding='utf-8'))
notices = []
for package in metadata['packages']:
    notices.append(f"{package['name']} {package['version']}: {package.get('license') or 'See source'}; {package.get('repository') or ''}")
    for file in Path(package['manifest_path']).parent.iterdir():
        if file.is_file() and file.name.upper().startswith(('LICENSE', 'LICENCE', 'NOTICE', 'COPYRIGHT')):
            target = output / 'Licenses' / (package['name']+'-'+package['version'])
            target.mkdir(parents=True, exist_ok=True)
            shutil.copy2(file, target / file.name)
(output / 'THIRD-PARTY.txt').write_text('\n'.join(notices), encoding='utf-8')
(output / 'START-HERE.txt').write_text('Development client, not a published release.\n\nClose the game and older loopback helper first. Replace only PavlovCommons.exe in your existing complete launcher folder, keeping Tools, WorkshopHistory and Licenses. Your saved settings and map library remain separate.\n\nPrepare the exact map revision for the selected build before launching. The community downloads its own Linux server package through Steam; your PC download does not install it on the community server. The latest lobby progress or failure appears on Play and in Settings. Original Steam ownership/authentication still applies. No game/Workshop content is included.\n', encoding='utf-8')
for file in output.rglob('*'):
    if file.is_file() and file.suffix.lower() in ('.pak', '.sqlite', '.vdf', '.acf', '.so'):
        raise ValueError('Game/private content cannot be packaged')
print('Packaged development executable with source commit, SHA256 and Rust notices.')
