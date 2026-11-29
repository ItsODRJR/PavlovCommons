#!/usr/bin/env python3
"""Supervise one owned original Linux native-lobby worker. No remote administration."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import shutil
import socket
import subprocess
import tempfile
import threading
import time
from urllib.parse import urlparse

BUILDS = {
    'update22': '6f4a36d6d9571d61905710d0ec577c84268e6f3031fdb5e5cbc423c90fdc995d',
    'update28': '67f625779f0459625935b9c4a85d26c964c4ea34e61537f911f349b1690f0c2e',
}

def load(path):
    if path.stat().st_size > 8192:
        raise ValueError('Runtime configuration is too large')
    return json.loads(path.read_text(encoding='utf-8'))

def validate(config):
    build = config.get('build')
    if build not in BUILDS:
        raise ValueError('Select an explicitly supported original server build')
    game = Path(config['game']).resolve(strict=True)
    exe = game / 'Pavlov/Binaries/Linux/PavlovServer'
    if hashlib.sha256(exe.read_bytes()).hexdigest() != BUILDS[build]:
        raise ValueError('Original server does not match the selected build')
    worker = load(Path(config['worker']).resolve(strict=True))
    if worker.get('build') != build or not re.fullmatch(r'[A-Za-z0-9_-]{1,64}', worker.get('id', '')):
        raise ValueError('Worker configuration belongs to another game build')
    if not re.fullmatch(r'[a-f0-9]{64}', worker.get('key', '')):
        raise ValueError('Invalid worker credential')
    url = urlparse(worker['origin'])
    if url.scheme != 'http' or url.hostname != '127.0.0.1' or url.username or url.password or url.path not in ['', '/'] or url.query or url.fragment or not url.port or not 1024 <= url.port <= 65535:
        raise ValueError('The isolated native worker requires its local coordinator')
    if type(worker['port']) is not int or not 1024 <= worker['port'] <= 65135 or not re.fullmatch(r'[A-Za-z ]{1,32}', worker['region']):
        raise ValueError('Invalid worker port or region')
    library = Path(config['libraryPath']).resolve(strict=True) if config.get('libraryPath') else None
    return game, exe, worker, library

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--config', required=True)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    config_file = Path(args.config).resolve(strict=True)
    config = load(config_file)
    game, exe, worker, library = validate(config)
    if args.check:
        print('Validated original ' + config['build'] + ' worker ' + worker['id'])
        return
    if os.name != 'posix' or os.getuid() == 0:
        raise ValueError('Run the Linux worker as a normal user')
    state = Path(config.get('state', config_file.parent / ('runtime-' + worker['id']))).resolve()
    state.mkdir(parents=True, exist_ok=True, mode=0o700)
    stopped = threading.Event()
    for sig in [signal.SIGINT, signal.SIGTERM]:
        signal.signal(sig, lambda *_: stopped.set())
    child = None
    userdir = None
    def cleanup(directory):
        if directory and not directory.is_symlink() and directory.resolve().parent == Path(tempfile.gettempdir()).resolve() and directory.name.startswith('commons-' + worker['id'][:12] + '-'):
            shutil.rmtree(directory)
    try:
        crashes = 0
        while not stopped.is_set():
            game, exe, worker, library = validate(config)
            for port in [worker['port'], worker['port'] + 400]:
                with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as bound:
                    bound.bind(('0.0.0.0', port))
            userdir = Path(tempfile.mkdtemp(prefix='commons-' + worker['id'][:12] + '-'))
            for directory in [userdir / 'Saved/Config/LinuxServer', userdir / 'Pavlov/Saved/Config/LinuxServer']:
                directory.mkdir(parents=True)
                (directory / 'Game.ini').write_text('[/Script/Pavlov.DedicatedServer]\nbEnabled=false\nbSecured=true\nbEnableBots=false\n')
                (directory / 'Engine.ini').write_text('[URL]\nPort=' + str(worker['port']) + '\n')
                (directory / 'RconSettings.txt').write_text('')
            env = os.environ.copy()
            env.update(SteamAppId='555160', SteamGameId='555160')
            env['LD_LIBRARY_PATH'] = ':'.join(str(p) for p in [library, game, game / 'linux64'] if p)
            command = [str(exe), '-port=' + str(worker['port']), '-log', '-unattended', '-userdir=' + str(userdir) + '/', '-SERVERKEY=' + worker['key'], '-MSURL=' + worker['origin'].rstrip('/'), '-REGION=' + worker['region'], '-MAXTRIES=28800']
            child = subprocess.Popen(command, cwd=game, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            (state / 'process.json').write_text(json.dumps({'pid': child.pid, 'build': config['build'], 'instance': worker['id'], 'port': worker['port']}))
            def capture(process, secret):
                with (state / 'server.log').open('a', encoding='utf-8') as log:
                    os.chmod(state / 'server.log', 0o600)
                    for raw in process.stdout:
                        line = raw.decode('utf-8', errors='replace').replace(secret, '[worker-key]')
                        log.write(re.sub(r'\b[a-fA-F0-9]{64}\b', '[private-key]', line))
                        log.flush()
            logger = threading.Thread(target=capture, args=(child,worker['key']), daemon=True)
            logger.start()
            print(json.dumps({'instance': worker['id'], 'build': config['build'], 'state': 'worker-started'}), flush=True)
            while child.poll() is None and not stopped.wait(.25):
                pass
            if stopped.is_set():
                break
            logger.join(timeout=2)
            cleanup(userdir)
            userdir = None
            crashes = 0 if child.returncode == 0 else min(crashes + 1, 5)
            print(json.dumps({'instance': worker['id'], 'state': 'worker-exited', 'code': child.returncode}), flush=True)
            stopped.wait(min(2 ** (crashes + 1), 30))
    finally:
        if child is not None and child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=8)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
        cleanup(userdir)

if __name__ == '__main__':
    main()
