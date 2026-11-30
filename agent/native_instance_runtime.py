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
from urllib.request import Request, build_opener, HTTPRedirectHandler

class NoRuntimeRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None

def runtime_control(worker, action, payload=None):
    if action not in ('start', 'stop', 'check', 'fail'):
        raise ValueError('Invalid runtime control')
    request = Request(worker['origin'].rstrip('/') + '/_commons/runtime/' + action,
                      data=json.dumps(payload or {}).encode(), headers={'Content-Type': 'application/json', 'ServerKey': worker['key']})
    with build_opener(NoRuntimeRedirect()).open(request, timeout=2) as response:
        raw = response.read(4097)
        if len(raw) > 4096:
            raise ValueError('Runtime response too large')
        answer = json.loads(raw)
        if not isinstance(answer, dict):
            raise ValueError('Invalid runtime response')
        return answer

BUILDS = {
    'update22': '6f4a36d6d9571d61905710d0ec577c84268e6f3031fdb5e5cbc423c90fdc995d',
    'update28': '67f625779f0459625935b9c4a85d26c964c4ea34e61537f911f349b1690f0c2e',
}

def original_hash(path):
    digest = hashlib.sha256()
    with path.open('rb') as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b''):
            digest.update(chunk)
    return digest.hexdigest()

def safe_log_lines(stream, secret):
    dropping = False
    while True:
        raw = stream.readline(65536)
        if not raw:
            break
        if dropping:
            dropping = not raw.endswith(b'\n')
            continue
        if len(raw) == 65536 and not raw.endswith(b'\n'):
            dropping = True
            yield '[oversized native log line omitted]\n'
            continue
        line = raw.decode('utf-8', errors='replace').replace(secret, '[worker-key]')
        yield re.sub(r'\b[a-fA-F0-9]{64}\b', '[private-key]', line)


def content_failed(line):
    text = line.lower()
    return any(marker in text for marker in (
        'failed to download workshop', 'workshop download failed',
        'failed to download map', 'map download failed',
        'failed to load map', 'travel failure',
    )) or (('failed to load package' in text or "couldn't find file for package" in text)
           and ('ugc' in text or '/maps/' in text))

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
    if original_hash(exe) != BUILDS[build]:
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
            if config.get('production'):
                # Never launch a replacement process while an old ready response is cached.
                if runtime_control(worker, 'start').get('accepted') is not True:
                    raise ValueError('Private coordinator did not reset worker readiness')
            for port in [worker['port'], worker['port'] + 400]:
                with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as bound:
                    bound.bind(('0.0.0.0', port))
            userdir = Path(tempfile.mkdtemp(prefix='commons-' + worker['id'][:12] + '-'))
            for directory in [userdir / 'Saved/Config/LinuxServer', userdir / 'Pavlov/Saved/Config/LinuxServer']:
                directory.mkdir(parents=True)
                (directory / 'Game.ini').write_text('[/Script/Pavlov.DedicatedServer]\nbEnabled=false\nMaxPlayers=10\nbSecured=true\nbEnableBots=false\n')
                (directory / 'Engine.ini').write_text('[URL]\nPort=' + str(worker['port']) + '\n')
                (directory / 'RconSettings.txt').write_text('')
            env = os.environ.copy()
            env.update(SteamAppId='555160', SteamGameId='555160')
            env['LD_LIBRARY_PATH'] = ':'.join(str(p) for p in [library, game, game / 'linux64'] if p)
            # The original MAXTRIES FString parser matches the bare token, unlike
            # SERVERKEY=/MSURL=. An equals sign becomes part of the integer and
            # parses as zero, causing immediate idle shutdown in Update 22.
            command = [str(exe), '-port=' + str(worker['port']), '-log', '-unattended', '-userdir=' + str(userdir) + '/', '-SERVERKEY=' + worker['key'], '-MSURL=' + worker['origin'].rstrip('/'), '-REGION=' + worker['region'], '-MAXTRIES28800']
            child = subprocess.Popen(command, cwd=game, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            content_error = threading.Event()
            (state / 'process.json').write_text(json.dumps({'pid': child.pid, 'build': config['build'], 'instance': worker['id'], 'port': worker['port']}))
            def capture(process, secret):
                path = state / 'server.log'
                log = path.open('a', encoding='utf-8')
                os.chmod(path, 0o600)
                try:
                    for line in safe_log_lines(process.stdout, secret):
                        if content_failed(line):
                            content_error.set()
                        if log.tell() > 8 * 1024 * 1024:
                            log.close()
                            oldest = state / 'server.log.2'
                            oldest.unlink(missing_ok=True)
                            previous = state / 'server.log.1'
                            if previous.exists(): previous.replace(oldest)
                            path.replace(previous)
                            log = path.open('a', encoding='utf-8')
                            os.chmod(path, 0o600)
                        log.write(line)
                        log.flush()
                finally:
                    log.close()
            logger = threading.Thread(target=capture, args=(child,worker['key']), daemon=True)
            logger.start()
            print(json.dumps({'instance': worker['id'], 'build': config['build'], 'state': 'worker-started'}), flush=True)
            last_check = time.monotonic()
            recycled = False
            while child.poll() is None and not stopped.wait(.25):
                if config.get('production') and content_error.is_set():
                    child.terminate()
                    try: child.wait(timeout=8)
                    except subprocess.TimeoutExpired:
                        child.kill(); child.wait()
                    break
                if config.get('production') and time.monotonic() - last_check >= 5:
                    last_check = time.monotonic()
                    try:
                        if runtime_control(worker, 'check').get('restart') is True:
                            # Only the process this supervisor created is stopped.
                            recycled = True
                            child.terminate()
                            try: child.wait(timeout=8)
                            except subprocess.TimeoutExpired:
                                child.kill(); child.wait()
                    except Exception:
                        # A short coordinator restart must not kill a running match.
                        pass
            if config.get('production'):
                if not stopped.is_set() and not recycled:
                    try: runtime_control(worker, 'fail', {'code': 'content_unavailable' if content_error.is_set() else 'worker_crash'})
                    except Exception: pass # The coordinator's bounded timeout remains authoritative.
                try: runtime_control(worker, 'stop')
                except Exception: pass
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
