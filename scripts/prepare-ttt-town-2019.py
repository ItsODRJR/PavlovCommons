"""Prepare a pinned-map server configuration; stop the game server first.

Requires scripts/ttt-town-local-cache.py and -WORKSHOP_CACHE=1 at launch.
The exact 2019 map currently crashes the tested Update 28 server on load.
"""
from pathlib import Path
import datetime,hashlib,json,shutil
ROOT=Path(__file__).resolve().parents[1]
source=ROOT/'.local/ttt-town-2019-download'
server=ROOT/'.local/legacy-server'
expected='06384e77d7757096fc3147bca0713e5fd61112a9c9ae69762906dba65891435b'
pak=source/'LinuxServer.pak'
if hashlib.sha256(pak.read_bytes()).hexdigest()!=expected:raise ValueError('2019 server map differs from the verified Steam manifest download')
original=server/'Pavlov/Binaries/Linux/PavlovServer'
if hashlib.sha256(original.read_bytes()).hexdigest()!='67f625779f0459625935b9c4a85d26c964c4ea34e61537f911f349b1690f0c2e':raise ValueError('Original server build differs')
config=server/'Pavlov/Saved/Config/LinuxServer/Game.ini'
backup=ROOT/('.local/ttt-town-backup-'+datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%SZ'))
backup.mkdir();shutil.copy2(config,backup/'Game.ini')
shutil.copy2(ROOT/'.local/native-test-listing.json',backup/'native-test-listing.json')
config.write_text('[/Script/Pavlov.DedicatedServer]\nbEnabled=true\nServerName=Pavlov Commons - ttt_town 2019\nMaxPlayers=8\nbSecured=true\nbEnableBots=false\nMapRotation=(MapId="UGC1773275497", GameMode="TTT")\n')
shutil.copy2(config,ROOT/'.local/ttt-town-2019.Game.ini')
receipt={'itemId':'1773275497','manifestId':'5120556982375226963','sourceSha256':expected,'nativeCache':'http://127.0.0.1:6700/get/ugc/UGC1773275497','backup':backup.name,'loadStatus':'not-tested','originalServerPreserved':True}
(ROOT/'.local/ttt-town-server-setup.json').write_text(json.dumps(receipt,indent=2)+'\n')
print(json.dumps(receipt))
