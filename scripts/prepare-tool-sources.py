"""Fetch pinned source archives for the separately distributed Steam tools."""
from pathlib import Path
import hashlib, json, urllib.request

root=Path(__file__).resolve().parents[1]
destination=root/'.local/third-party-source'
destination.mkdir(parents=True,exist_ok=True)
manifest=json.loads((root/'config/tool-sources.json').read_text(encoding='utf-8'))
for name,entry in manifest.items():
    target=destination/name
    if target.is_file() and hashlib.sha256(target.read_bytes()).hexdigest()==entry['sha256']:
        continue
    if not entry['source'].startswith('https://codeload.github.com/SteamRE/'):
        raise ValueError('Unexpected tool source')
    with urllib.request.urlopen(entry['source'],timeout=60) as response:
        raw=response.read(50_000_001)
    if len(raw)>50_000_000 or hashlib.sha256(raw).hexdigest()!=entry['sha256']:
        raise ValueError('Tool source verification failed')
    target.write_bytes(raw)
(destination/'sources.json').write_text(json.dumps(manifest,indent=2),encoding='utf-8')
print('Verified corresponding source archives are ready.')
