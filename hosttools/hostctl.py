#!/usr/bin/env python3
"""Guided Linux hosting for original Pavlov; no authentication or anti-cheat bypass."""
import argparse
import datetime
import getpass
import hashlib
import json
import os
try:
    import pwd
except ImportError:
    pwd = None
import re
import secrets
import signal
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from agent.agent import request, directory_url, store
from hosttools.workshop import item_id, check_items


def build_config():
    return json.loads((ROOT / 'config/legacy-build.json').read_text())


def atomic(path, value):
    path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    store(str(path), value)


def validate_manifest(server):
    manifest = server / 'steamapps/appmanifest_622970.acf'
    if not manifest.is_file(): raise ValueError('Missing installed server appmanifest_622970.acf')
    text = manifest.read_text()
    if not re.search(r'"appid"\s*"622970"', text) or not re.search(r'"buildid"\s*"8076883"', text):
        raise ValueError('Wrong server app/build; expected 622970 / 8076883')
    if not re.search(r'"622971"\s*\{\s*"manifest"\s*"6227886927471103421"', text):
        raise ValueError('Wrong depot manifest; expected 622971 / 6227886927471103421')
    binary = server / 'Pavlov/Binaries/Linux/PavlovServer'
    with binary.open('rb') as stream:
        if stream.read(4) != b'\x7fELF': raise ValueError('Expected the original Linux ELF server, not a Windows client')
    return binary


def load_state(folder):
    if folder.is_symlink(): raise ValueError('State directory must not be a symlink')
    return json.loads((folder / 'host.json').read_text())


def config_text(name, capacity, port, native, workshop):
    if not name.strip() or len(name) > 100 or any(c in name for c in '\r\n"\\'): raise ValueError('Server name must be 1–100 characters without quotes, backslashes or newlines')
    if not 1 <= capacity <= 24: raise ValueError('Original Update 28 capacity must be between 1 and 24')
    if not 1024 <= port <= 65135: raise ValueError('Game port must allow its +400 UDP helper port, in 1024–65135')
    if native not in ('datacenter', 'sand'): raise ValueError('Only the two live-tested native baseline maps are offered here')
    lines = ['[/Script/Pavlov.DedicatedServer]', 'bEnabled=true', 'ServerName="' + name + '"',
             'MaxPlayers=' + str(capacity), 'bSecured=true', 'bEnableBots=false']
    maps = ['UGC' + item_id(v) for v in workshop] if workshop else [native]
    lines += ['MapRotation=(MapId="' + value + '", GameMode="DM")' for value in maps]
    return '\n'.join(lines) + '\n'


def config_matches(expected, actual):
    """Unreal rewrites quoted scalar values and whitespace on startup."""
    def read(text):
        fields={}; section=None
        for raw in text.splitlines():
            line=raw.strip()
            if line.startswith('['): section=line;continue
            if section!='[/Script/Pavlov.DedicatedServer]' or '=' not in line or line.startswith((';','#')): continue
            key,value=line.split('=',1);key=key.strip();value=value.strip()
            if key=='MapRotation': value=re.sub(r'\s+','',value)
            else: value=value.strip('"')
            fields.setdefault(key,[]).append(value)
        return fields
    wanted=read(expected); observed=read(actual)
    return bool(wanted) and all(observed.get(key)==values for key,values in wanted.items())


def nft_rule(port):
    return ('table inet pavlov_commons_' + str(port) + ' {\n'
            ' comment "PavlovCommons local RCON guard"\n'
            ' chain input { type filter hook input priority -100; policy accept;\n'
            '  iifname != "lo" tcp dport ' + str(port) + ' drop\n }\n}\n')


def firewall_verified(port):
    result = subprocess.run(['nft', '-j', 'list', 'table', 'inet', 'pavlov_commons_' + str(port)], capture_output=True, text=True)
    if result.returncode != 0 and os.geteuid() != 0:
        # Optional administrator-granted READ-ONLY sudo rule; never prompts or
        # changes firewall state during unprivileged configure/start/report.
        result = subprocess.run(['sudo', '-n', 'nft', '-j', 'list', 'table', 'inet', 'pavlov_commons_' + str(port)], capture_output=True, text=True)
    if result.returncode != 0: return False
    try:
        data = json.loads(result.stdout)['nftables']
        table = next(x['table'] for x in data if 'table' in x)
        chain = next(x['chain'] for x in data if 'chain' in x)
        expressions = next(x['rule']['expr'] for x in data if 'rule' in x)
        return (table.get('comment') == 'PavlovCommons local RCON guard' and chain.get('hook') == 'input'
                and chain.get('prio') == -100 and expressions == [
                    {'match': {'op': '!=', 'left': {'meta': {'key': 'iifname'}}, 'right': 'lo'}},
                    {'match': {'op': '==', 'left': {'payload': {'protocol': 'tcp', 'field': 'dport'}}, 'right': port}},
                    {'drop': None}])
    except (ValueError, KeyError, StopIteration): return False


def process_identity(pid):
    try:
        stat = Path('/proc/' + str(pid) + '/stat').read_text()
        fields = stat[stat.rfind(')') + 2:].split()
        return fields[19] if fields[0] != 'Z' else None
    except OSError: return None


def active(folder):
    pidfile = folder / 'game-process.json'
    if not pidfile.exists(): return None
    saved = json.loads(pidfile.read_text())
    actual = process_identity(saved['pid'])
    if actual is None or actual != saved['startTicks']: return None
    return saved


def configure(args):
    folder = args.state.resolve(); server = args.server_dir.resolve()
    if args.interactive:
        args.name = input('Server name: ').strip()
        args.capacity = int(input('Capacity [10]: ') or '10')
        args.region = input('Region [unknown]: ').strip() or 'unknown'
        args.game_port = int(input('Game port [7777]: ') or '7777')
        args.visibility = input('Directory visibility listed/unlisted [unlisted]: ').strip() or 'unlisted'
        raw = input('Ordered Workshop URLs/IDs separated by commas; blank for native Datacenter: ').strip()
        args.workshop = [s.strip() for s in raw.split(',')] if raw else []
    if args.visibility not in ('listed', 'unlisted'): raise ValueError('Visibility must be listed or unlisted')
    if not args.name: raise ValueError('Provide --name or --interactive')
    if len(args.region) > 100 or any(c in args.region for c in '\r\n'): raise ValueError('Invalid region')
    if folder == server or server in folder.parents: raise ValueError('State must be outside the game server installation')
    if folder.exists() and (folder / 'host.json').exists(): raise ValueError('Host already configured; state and enrollment will not be silently replaced')
    text = config_text(args.name, args.capacity, args.game_port, args.native_map, args.workshop)
    folder.mkdir(parents=True, exist_ok=True, mode=0o700)
    metadata = {'schema': 1, 'serverDir': str(server), 'name': args.name, 'capacity': args.capacity,
                'region': args.region, 'port': args.game_port, 'visibility': args.visibility,
                'rotation': [{'id': item_id(v), 'title': 'Workshop ' + item_id(v), 'mode': 'DM'} for v in args.workshop],
                'access': 'unverified — directory privacy is not game access control', 'rconPort': args.rcon_port if args.enable_rcon else None}
    if metadata['rotation']:
        checks = check_items([m['id'] for m in metadata['rotation']])
        for entry, checked in zip(metadata['rotation'], checks):
            entry.update(title=checked.get('title', entry['title']), availability=checked['availability'], availabilityReason=checked['reason'])
        metadata['workshopChecks'] = checks
    if args.enable_rcon:
        if not 1024 <= args.rcon_port <= 65535 or args.rcon_port in (args.game_port, args.game_port+400): raise ValueError('RCON port must be distinct from game and helper ports')
        if not firewall_verified(args.rcon_port): raise ValueError('Local-only RCON firewall guard is not verified. Use secure-rcon as root or configure without --enable-rcon.')
        secret = secrets.token_hex(32)
        (folder / 'rcon-password').write_text(secret); os.chmod(folder / 'rcon-password', 0o600)
        (folder / 'RconSettings.txt').write_text('Password=' + secret + '\nPort=' + str(args.rcon_port) + '\n')
    else: (folder / 'RconSettings.txt').write_text('')
    (folder / 'Game.ini').write_text(text)
    atomic(folder / 'host.json', metadata)
    print(json.dumps({'configured': True, 'directoryVisibility': args.visibility, 'gameAccess': metadata['access'], 'gameConfigApplied': False,
                      'firewall': ['UDP '+str(args.game_port), 'UDP '+str(args.game_port+400)], 'rcon': 'guarded' if args.enable_rcon else 'disabled',
                      'next': 'Run validate/download, then apply-config, then start under an unprivileged account.'}))


def validate_download(folder, steamcmd):
    state = load_state(folder); server = Path(state['serverDir'])
    server.mkdir(parents=True, exist_ok=True)
    destination = str(server)
    if str(steamcmd).lower().endswith('.exe'):
        destination = subprocess.check_output(['wslpath', '-w', destination], text=True).strip()
    command = [str(steamcmd), '+@sSteamCmdForcePlatformType', 'linux', '+force_install_dir', destination,
               '+login', 'anonymous', '+app_update', '622970', '-beta', 'legacy', 'validate', '+quit']
    log = folder / 'steamcmd.log'
    with log.open('w') as stream:
        result = subprocess.run(command, stdout=stream, stderr=subprocess.STDOUT)
    text = log.read_text(errors='replace')
    if result.returncode != 0 or "Success! App '622970' fully installed." not in text:
        raise ValueError('SteamCMD validation failed; inspect local steamcmd.log. No validated receipt was written.')
    binary = validate_manifest(server)
    atomic(folder / 'validated.json', {'buildId': '8076883', 'manifestId': '6227886927471103421',
           'binarySha256': hashlib.sha256(binary.read_bytes()).hexdigest(), 'validatedAtUtc': datetime.datetime.now(datetime.timezone.utc).isoformat()})
    print('Validated original server build 8076883 using official anonymous SteamCMD. No player entitlement is claimed.')


def apply_config(folder):
    state = load_state(folder)
    if active(folder): raise ValueError('Stop the managed game process before applying configuration')
    base = Path(state['serverDir']) / 'Pavlov/Saved/Config'
    if not (folder / 'validated.json').exists(): raise ValueError('Validate the exact server with SteamCMD first')
    if any(m.get('availability') in ('missing','private','removed','incompatible','unavailable') for m in state['rotation']):
        raise ValueError('Rotation contains unavailable/private/missing/incompatible items. Review the Steam metadata check before applying it.')
    if state['rconPort'] and not firewall_verified(state['rconPort']): raise ValueError('RCON firewall guard no longer verified')
    (base / 'LinuxServer').mkdir(parents=True, exist_ok=True)
    backup = folder / ('config-backup-' + str(time.time_ns())); backup.mkdir(mode=0o700)
    existed=[]
    destinations=[('Game.ini', base/'LinuxServer/Game.ini'), ('RconSettings.txt', base/'RconSettings.txt')]
    for name, destination in destinations:
        if destination.is_symlink(): raise ValueError('Refusing symlink configuration destination')
        if destination.exists(): (backup/name).write_bytes(destination.read_bytes());existed.append(name)
    atomic(backup/'backup.json', {'existed':existed})
    staged=[]
    try:
        for name, destination in destinations:
            temporary=destination.with_name(destination.name+'.commons-staging')
            if temporary.exists() or temporary.is_symlink(): raise ValueError('Existing configuration staging file requires review')
            with temporary.open('xb') as stream:
                staged.append(temporary)
                os.chmod(temporary,0o600);stream.write((folder/name).read_bytes())
            os.replace(temporary,destination)
    except Exception:
        for name,destination in destinations:
            if name in existed: destination.write_bytes((backup/name).read_bytes());os.chmod(destination,0o600)
            elif destination.exists(): destination.unlink()
        raise
    finally:
        for temporary in staged:
            if temporary.exists(): temporary.unlink()
    print('Configuration applied; previous local settings backed up. No game binaries changed.')


def restore_config(folder):
    state=load_state(folder)
    if active(folder): raise ValueError('Stop the managed server before restoring configuration')
    snapshots=sorted(folder.glob('config-backup-*'))
    if not snapshots: raise ValueError('No tool-created configuration backup exists')
    backup=snapshots[-1];base=Path(state['serverDir'])/'Pavlov/Saved/Config'
    known=json.loads((backup/'backup.json').read_text())['existed'] if (backup/'backup.json').exists() else [p.name for p in backup.iterdir() if p.name in ('Game.ini','RconSettings.txt')]
    for name,destination in [('Game.ini',base/'LinuxServer/Game.ini'),('RconSettings.txt',base/'RconSettings.txt')]:
        if destination.is_symlink(): raise ValueError('Refusing symlink configuration destination')
        if name in known:
            destination.write_bytes((backup/name).read_bytes());os.chmod(destination,0o600)
        elif (backup/'backup.json').exists() and destination.exists(): destination.unlink()
    print('Previous local configuration restored from tool backup. Reapply generated settings before starting through this tool again.')


def start(folder):
    if os.geteuid() == 0: raise ValueError('Run the game as an unprivileged account, never root')
    state = load_state(folder); server = Path(state['serverDir']); binary = validate_manifest(server)
    receipt = json.loads((folder/'validated.json').read_text())
    if hashlib.sha256(binary.read_bytes()).hexdigest() != receipt['binarySha256']: raise ValueError('Server binary changed; repeat official SteamCMD validation')
    if active(folder): raise ValueError('This managed server is already running')
    if state['rconPort'] and not firewall_verified(state['rconPort']): raise ValueError('Local-only RCON guard cannot be verified; refusing startup')
    expected = folder / 'Game.ini'; applied = server/'Pavlov/Saved/Config/LinuxServer/Game.ini'
    if not applied.exists() or not config_matches(expected.read_text(),applied.read_text()): raise ValueError('Generated config is not applied; run apply-config first')
    applied_rcon=server/'Pavlov/Saved/Config/RconSettings.txt'
    actual_rcon=applied_rcon.read_text().strip() if applied_rcon.exists() else ''
    if actual_rcon != (folder/'RconSettings.txt').read_text().strip(): raise ValueError('RCON configuration differs from the guarded/disabled plan; refusing startup')
    env = os.environ.copy()
    runtime = ROOT/'.local/linux-runtime/root/usr/lib/x86_64-linux-gnu'
    env['LD_LIBRARY_PATH'] = ':'.join([str(runtime),str(server),str(server/'linux64')])
    binary.chmod(binary.stat().st_mode | 0o100)
    with (folder/'game.log').open('a') as log:
        log.seek(0,os.SEEK_END);offset=log.tell()
        process = subprocess.Popen([str(binary), '-log', '-unattended', '-PORT='+str(state['port'])], cwd=server, env=env,
                                   stdout=log, stderr=subprocess.STDOUT, start_new_session=True)
    ticks = process_identity(process.pid)
    if ticks is None: raise ValueError('Game process exited before its identity could be recorded; inspect game.log')
    atomic(folder/'game-process.json', {'pid': process.pid, 'startTicks': ticks, 'logOffset':offset})
    (folder/'game.pid').write_text(str(process.pid)+'\n')
    print('Game process started. Verify StartPlay in logs; external reachability and player joining are not established.')
    return process


def stop(folder):
    process = active(folder)
    if not process: print('Managed game process is stopped.'); return
    os.killpg(process['pid'], signal.SIGTERM)
    deadline = time.monotonic()+10
    while active(folder) and time.monotonic()<deadline: time.sleep(0.2)
    if active(folder): os.killpg(process['pid'], signal.SIGKILL)
    deadline=time.monotonic()+2
    while active(folder) and time.monotonic()<deadline: time.sleep(0.05)
    print('Managed game process stopped; PID identity was checked before signaling.')


def enroll_host(folder, url, credentials=None):
    state = load_state(folder); url = directory_url(url)
    email = credentials['email'] if credentials else input('Directory operator email: ').strip()
    password = credentials['password'] if credentials else getpass.getpass('Directory operator password (not stored): ')
    # Reuse existing account/session and server registration API, not a second identity system.
    import http.cookiejar
    from urllib.request import HTTPCookieProcessor
    from agent.agent import NoRedirect
    from urllib.request import Request, build_opener
    jar = http.cookiejar.CookieJar(); opener = build_opener(NoRedirect(), HTTPCookieProcessor(jar))
    def api(path, body=None):
        req = Request(url+'/api'+path, data=None if body is None else json.dumps(body).encode(), headers={'Content-Type':'application/json'})
        with opener.open(req, timeout=12) as response: return json.load(response)
    api('/login', {'email':email,'password':password})
    if 'directoryId' not in state:
        address=credentials['address'] if credentials else input('Player-facing game address (not RCON): ').strip()
        listing = api('/servers', {'name':state['name'],'address':address, 'region':state['region'],'capacity':state['capacity']})
        state['directoryId'] = listing['id']; state['directory'] = url; atomic(folder/'host.json',state)
    elif state.get('directory') != url: raise ValueError('This host is enrolled with another directory; do not silently change its identity')
    # Publishing remains a deliberate separate step in the existing operator UI.
    req = Request(url+'/api/servers/'+state['directoryId'], data=json.dumps({'rotation':state['rotation']}).encode(), method='PATCH',headers={'Content-Type':'application/json'})
    with opener.open(req,timeout=12) as response: response.read()
    agent_file = folder/'agent.json'
    if not agent_file.exists():
        enrollment = api('/servers/'+state['directoryId']+'/enrollment', {})
        credential = request(url,'/api/enroll',{'code':enrollment['code']}); credential['directory']=url; atomic(agent_file,credential)
    print('Enrolled using the existing operator account and stable listing. Preview/publish in /operator. An unlisted listing does not enforce game privacy.')


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--state',type=Path,default=ROOT/'.local/host-setup')
    sub=parser.add_subparsers(dest='command',required=True)
    c=sub.add_parser('configure');c.add_argument('--server-dir',type=Path,required=True);c.add_argument('--name');c.add_argument('--capacity',type=int,default=10);c.add_argument('--region',default='unknown');c.add_argument('--game-port',type=int,default=7777);c.add_argument('--visibility',choices=['listed','unlisted'],default='unlisted');c.add_argument('--workshop',action='append',default=[]);c.add_argument('--native-map',default='datacenter');c.add_argument('--interactive',action='store_true');c.add_argument('--enable-rcon',action='store_true');c.add_argument('--rcon-port',type=int,default=19100)
    for cmd in ('download','validate'):
        p=sub.add_parser(cmd);p.add_argument('--steamcmd',type=Path,required=True)
    for cmd in ('apply-config','restore-config','start','stop','restart','status','logs','report','service','friends'): sub.add_parser(cmd)
    p=sub.add_parser('run');p.add_argument('--duration',type=int,default=0,help='0 keeps a foreground process; positive seconds are a finite diagnostic')
    p=sub.add_parser('enroll');p.add_argument('--directory',required=True);p.add_argument('--credentials-stdin',action='store_true',help='Read directory credentials JSON from a secure pipe; never Steam credentials')
    p=sub.add_parser('workshop');p.add_argument('items',nargs='+')
    p=sub.add_parser('secure-rcon');p.add_argument('--port',type=int,default=19100);p.add_argument('--apply',action='store_true')
    args=parser.parse_args();folder=args.state.resolve()
    if args.command=='workshop': print(json.dumps(check_items(args.items),indent=2));return
    if args.command=='friends': print(json.dumps(build_config()['capabilities']['friendsSession'],indent=2));return
    if not sys.platform.startswith('linux'): raise ValueError('Dedicated hosting tools require Linux; use WSL on Windows for the local diagnostic pilot')
    if args.command=='configure': configure(args)
    elif args.command in ('download','validate'): validate_download(folder,args.steamcmd.resolve())
    elif args.command=='apply-config': apply_config(folder)
    elif args.command=='restore-config': restore_config(folder)
    elif args.command=='start': start(folder)
    elif args.command=='run':
        if not 0<=args.duration<=3600: raise ValueError('Duration must be 0–3600 seconds')
        process=start(folder)
        signal.signal(signal.SIGTERM,lambda *_:sys.exit(143))
        try:
            try:
                result=process.wait(timeout=args.duration or None)
                if result: raise ValueError('Game exited with '+str(result)+'; inspect private game.log')
            except subprocess.TimeoutExpired: pass
        finally:
            if active(folder): stop(folder)
    elif args.command=='stop': stop(folder)
    elif args.command=='restart': stop(folder);start(folder)
    elif args.command=='status':
        state=load_state(folder); running=active(folder);started=False
        if running and (folder/'game.log').exists():
            with (folder/'game.log').open('rb') as log:
                log.seek(running.get('logOffset',0));started=b'StartPlay was called' in log.read(2000000)
        print(json.dumps({'process':'running' if running else 'stopped','engineStartup':'StartPlay observed' if running and started else 'not observed in active run','build': '8076883' if (folder/'validated.json').exists() else 'unverified','externalReachability':'unknown','playerJoin':'blocked','directoryVisibility':state['visibility']},indent=2))
    elif args.command=='logs':
        text=(folder/'game.log').read_text(errors='replace') if (folder/'game.log').exists() else 'No game log yet.'
        print('\n'.join(text.splitlines()[-80:]))
    elif args.command=='enroll': enroll_host(folder,args.directory,json.load(sys.stdin) if args.credentials_stdin else None)
    elif args.command=='report':
        state=load_state(folder); agent=json.loads((folder/'agent.json').read_text()); env=os.environ.copy(); extra=[]
        if state['rconPort']:
            if not firewall_verified(state['rconPort']): raise ValueError('RCON guard not verified')
            env['RCON_PASSWORD']=(folder/'rcon-password').read_text().strip();extra=['--rcon','--rcon-port',str(state['rconPort'])]
        result=subprocess.run([sys.executable,str(ROOT/'agent/agent.py'),'--directory',agent['directory'],'--config',str(folder/'agent.json'),'--once']+extra,env=env)
        if result.returncode: raise ValueError('Agent report failed; credentials were not automatically replaced')
    elif args.command=='service':
        load_state(folder)
        if any(c in str(folder)+str(ROOT) for c in '\r\n%"'): raise ValueError('Unsupported systemd path characters')
        command='"'+sys.executable+'" "'+str(Path(__file__).resolve())+'" --state "'+str(folder)+'"'
        unit='[Unit]\nDescription=Pavlov Commons original server\nAfter=network-online.target\n[Service]\nType=forking\nUser='+pwd.getpwuid(os.geteuid()).pw_name+'\nWorkingDirectory='+str(ROOT)+'\nPIDFile='+str(folder/'game.pid')+'\nExecStart='+command+' start\nExecStop='+command+' stop\nRestart=on-failure\nRestartSec=10\nKillMode=control-group\nTimeoutStopSec=20\nUMask=0077\n[Install]\nWantedBy=multi-user.target\n'
        if os.geteuid()==0: raise ValueError('Generate the service under its unprivileged hosting account')
        (folder/'pavlov-legacy.service').write_text(unit)
        state=load_state(folder)
        if state.get('directory') and (folder/'agent.json').exists():
            url=directory_url(state['directory'])
            if any(c in url for c in '\r\n"\\%'): raise ValueError('Unsupported service directory URL characters')
            agent_command='"'+sys.executable+'" "'+str(ROOT/'agent/agent.py')+'" --directory "'+url+'" --config "'+str(folder/'agent.json')+'"'
            env_line=''
            if state['rconPort']:
                agent_command+=' --rcon --rcon-port '+str(state['rconPort'])
                env_file=folder/'agent.env';env_file.write_text('RCON_PASSWORD='+(folder/'rcon-password').read_text().strip()+'\n');os.chmod(env_file,0o600)
                env_line='EnvironmentFile="'+str(env_file)+'"\n'
            agent_unit='[Unit]\nDescription=Pavlov Commons outbound host agent\nAfter=network-online.target\n[Service]\nType=simple\nUser='+pwd.getpwuid(os.geteuid()).pw_name+'\nWorkingDirectory='+str(ROOT)+'\n'+env_line+'ExecStart='+agent_command+'\nRestart=on-failure\nRestartSec=30\nUMask=0077\nNoNewPrivileges=true\n[Install]\nWantedBy=multi-user.target\n'
            (folder/'pavlov-agent.service').write_text(agent_unit)
        print('Service template(s) generated. Enroll first to include the agent unit. Administrator installation is a separate explicit action; no system service changed.')
    elif args.command=='secure-rcon':
        if not 1024<=args.port<=65535: raise ValueError('Invalid RCON port')
        rules=nft_rule(args.port)
        if not args.apply: print(rules);return
        if os.geteuid()!=0: raise ValueError('Applying the dedicated RCON firewall guard requires an explicit root invocation')
        if not firewall_verified(args.port):
            existing=subprocess.run(['nft','list','table','inet','pavlov_commons_'+str(args.port)],capture_output=True)
            if existing.returncode==0: raise ValueError('A different existing firewall table has this name; refusing to replace it')
            subprocess.run(['nft','-f','-'],input=rules,text=True,check=True)
        if not firewall_verified(args.port): raise ValueError('Firewall guard verification failed')
        print('Verified non-loopback TCP RCON traffic is dropped. Other firewall rules were not flushed or replaced.')


if __name__=='__main__':
    try: main()
    except (ValueError,OSError,KeyError,subprocess.SubprocessError) as error:
        print('Host setup: '+str(error),file=sys.stderr);sys.exit(1)
