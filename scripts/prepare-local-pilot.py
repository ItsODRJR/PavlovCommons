#!/usr/bin/env python3
"""Prepare a native-map-only local pilot without replacing operator configuration."""
import os
import re
import secrets
from pathlib import Path

os.umask(0o077)
root = Path('.local/legacy-server')
manifest = root / 'steamapps/appmanifest_622970.acf'
if not manifest.exists() or not re.search(r'"buildid"\s*"8076883"', manifest.read_text()):
    raise SystemExit('Install and validate legacy build 8076883 first')
config = root / 'Pavlov/Saved/Config'
(config / 'LinuxServer').mkdir(parents=True, exist_ok=True)
game = config / 'LinuxServer/Game.ini'
existing = game.read_text() if game.exists() else ''
if existing.strip() and 'Pavlov Commons Local Probe' not in existing:
    raise SystemExit('Existing operator Game.ini; refusing to replace it')
if not existing.strip():
    game.write_text('''[/Script/Pavlov.DedicatedServer]
bEnabled=true
ServerName="Pavlov Commons Local Probe"
MaxPlayers=2
bSecured=true
bEnableBots=false
MapRotation=(MapId="datacenter", GameMode="DM")
MapRotation=(MapId="sand", GameMode="DM")
''', encoding='utf-8')
secret = Path('.local/rcon-password.txt')
rcon = config / 'RconSettings.txt'
if rcon.exists() and rcon.read_text().strip():
    if not secret.exists() or ('Password=' + secret.read_text().strip()) not in rcon.read_text():
        raise SystemExit('Existing operator RCON settings; refusing to replace them')
    if 'Port=19100' not in rcon.read_text():
        raise SystemExit('Existing RCON port differs from the local pilot')
else:
    password = secrets.token_hex(32)
    secret.write_text(password, encoding='utf-8')
    os.chmod(secret, 0o600)
    rcon.write_text('Password=' + password + '\nPort=19100\n', encoding='utf-8')
    os.chmod(rcon, 0o600)
print('Native pilot prepared; existing credentials preserved. RCON port: 19100.')
