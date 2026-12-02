"""Reject private/runtime content and common credential formats in public source."""
import json,re,subprocess,hashlib
from pathlib import Path
root=Path(__file__).resolve().parents[1]
files=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard'],cwd=root,text=True).splitlines()
blocked={'.exe','.dll','.so','.pak','.sqlite','.db','.acf','.vdf','.pem','.key','.pfx','.dmp'}
pattern=re.compile(r'-----BEGIN (?:RSA |OPENSSH |EC )?PRIVATE KEY-----|gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{40,}')
issues=[]
image_catalogs={root/'public'/folder:json.loads((root/'public'/folder/'files.json').read_text(encoding='utf-8')) for folder in ['brand','builds']}

for name in set(files):
    p=root/name
    if not p.is_file():continue
    if p.suffix.lower() in blocked or ('.env' in p.name and not p.name.endswith('.example')) or p.name in {'agent.json','operator.json','rcon-password','RconSettings.txt'} or any(part in {'.local','dist','data','node_modules','target','__pycache__'} for part in Path(name).parts):
        issues.append({'path':name,'reason':'private or runtime file'});continue
    catalog=image_catalogs.get(p.parent,{})
    if p.name in catalog and p.suffix.lower() in {'.png','.ico'}:
        raw=p.read_bytes()
        signature=b'\x89PNG\r\n\x1a\n' if p.suffix.lower()=='.png' else b'\x00\x00\x01\x00'
        if not raw.startswith(signature) or len(raw)>4_000_000 or hashlib.sha256(raw).hexdigest()!=catalog[p.name]:
            issues.append({'path':name,'reason':'unverified branding image'})
        continue
    try:text=p.read_text(encoding='utf-8')
    except UnicodeDecodeError:issues.append({'path':name,'reason':'unexpected binary'});continue
    if pattern.search(text):issues.append({'path':name,'reason':'credential pattern'})
print(json.dumps({'checked':len(set(files)),'issues':issues},indent=2))
raise SystemExit(bool(issues))
