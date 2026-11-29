#!/usr/bin/env python3
"""Create an endpoint-modified local server copy; original binary stays intact."""
import hashlib,json,os
from pathlib import Path
import importlib.util
spec=importlib.util.spec_from_file_location('native_patch',Path(__file__).with_name('prepare-native-directory-probe.py'))
patch=importlib.util.module_from_spec(spec);spec.loader.exec_module(patch)
original=Path('.local/legacy-server/Pavlov/Binaries/Linux/PavlovServer')
raw=original.read_bytes();expected='67f625779f0459625935b9c4a85d26c964c4ea34e61537f911f349b1690f0c2e'
if hashlib.sha256(raw).hexdigest()!=expected:raise SystemExit('Original server fingerprint differs')
result=patch.changed_bytes(raw,'http://127.0.0.1:3108',expected_count=1)
output=original.with_name('PavlovCommunityProbe')
if output.exists():raise SystemExit('Server probe exists; review before replacing')
with output.open('xb') as stream:stream.write(result)
os.chmod(output,0o700)
receipt={'kind':'endpoint-modified local server diagnostic','originalSha256':expected,'probeSha256':hashlib.sha256(result).hexdigest(),'changedLiteralCount':1,'url':'http://127.0.0.1:3108','originalPreserved':True}
Path('.local/native-server-probe.json').write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
