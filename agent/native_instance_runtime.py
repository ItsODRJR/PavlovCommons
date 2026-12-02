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
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse
from urllib.request import Request, build_opener, HTTPRedirectHandler, ProxyHandler

class NoRuntimeRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None

def runtime_control(worker, action, payload=None):
    if action not in ('start', 'stop', 'check', 'fail', 'content-ready', 'content-staged', 'content-progress', 'startup-progress', 'steam-ready'):
        raise ValueError('Invalid runtime control')
    request = Request(worker['origin'].rstrip('/') + '/_commons/runtime/' + action,
                      data=json.dumps(payload or {}).encode(), headers={'Content-Type': 'application/json', 'ServerKey': worker['key']})
    with build_opener(ProxyHandler({}), NoRuntimeRedirect()).open(request, timeout=2) as response:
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

def startup_stage(line):
    if 'Steam Servers Connected' in line: return 'dispatching'
    if 'LoadMap:' in line:
        return 'steam' if '/ServerIdle' in line else 'loading'
    if 'LogInit: Engine Version:' in line: return 'initializing'
    return None

def prepare_content(config,selection,state,worker,stopped,alive=lambda:True):
    from workshop_fetch import fetch
    def still_owned():
        return alive() and not stopped.is_set() and runtime_control(worker,'check').get('selection')==selection
    last=[None,0.0]
    def progress(stage,done,total):
        stamp=time.monotonic()
        if stage==last[0] and stamp-last[1]<.5 and (done!=total or done is None):return
        last[:]=[stage,stamp]
        try:runtime_control(worker,'content-progress',{**selection,'stage':stage,'downloaded':done,'total':total})
        except Exception:pass
    package,digest=fetch(config,selection,state,still_owned,stopped,progress=progress)
    if not still_owned():raise ValueError('Allocation ended during preparation')
    return package,digest

def warm_prepare(config,selection,state,worker,stopped,dynamic,context,lock,alive):
    try:runtime_control(worker,'startup-progress',{'id':selection['id'],'stage':'checking'})
    except Exception:pass
    package,digest=prepare_content(config,selection,state,worker,stopped,alive)
    if not alive():raise ValueError('Idle worker exited during preparation')
    # Publish exact bytes and the log-proof context before releasing native
    # dispatch. This is staging, never a claim that the game loaded the map.
    if config.get('onDemandWorkshop') and config.get('build')=='update22':
        from u22_content_patch import stage
        stage(package,digest)
    if dynamic is not None:
        dynamic.clear();dynamic[selection['map']]=package
    with lock:context.update(selection=selection,allocation={'id':selection['id'],'map':selection['map']},digest=digest)
    proof={**selection,'sha256':digest}
    for attempt in range(2):
        try:
            if runtime_control(worker,'content-staged',proof).get('accepted') is not True:raise ValueError('Staged content rejected')
            return
        except Exception:
            if attempt:raise
            if stopped.wait(.25) or not alive():raise ValueError('Worker stopped during handoff')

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
        'failed to download workshop', 'workshop download failed', "couldn't download workshop item", 'custom map download failed',
        'failed to download map', 'map download failed', 'has no metadata, skip',
        'failed to load map', 'travel failure', 'failed to mount pak',
        'could not find map definition', 'failed to find map definition',
    )) or ('downloading map ' in text and 'failed' in text) or (('failed to load package' in text or "couldn't find file for package" in text)
           and ('ugc' in text or '/maps/' in text))

def pinned_cache_handler(packages):
    """Serve only operator-verified Steam bytes to the original U28 SDK."""
    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            item = self.path.removeprefix('/get/ugc/')
            if not self.path.startswith('/get/ugc/') or item not in packages:
                self.send_error(404, 'Pinned content unavailable')
                return
            try:
                with packages[item].open('rb') as source:
                    self.send_response(200)
                    self.send_header('Content-Type', 'application/octet-stream')
                    self.send_header('Content-Length', str(os.fstat(source.fileno()).st_size))
                    self.send_header('Cache-Control', 'no-store')
                    self.end_headers()
                    shutil.copyfileobj(source, self.wfile)
            except (BrokenPipeError, ConnectionResetError):
                pass
        def log_message(self, *_):
            pass
    return Handler

def start_pinned_cache(config, game, dynamic=None):
    entries = config.get('workshopContent', {})
    if not isinstance(entries, dict) or len(entries) > 100:
        raise ValueError('Invalid pinned Workshop catalog')
    if not entries and dynamic is None:
        return None
    if config['build'] != 'update28':
        raise ValueError('Update 22 native revision pinning is not verified')
    packages = {}
    root = (game / 'Pavlov/Content/Paks').resolve(strict=True)
    for item, receipt in entries.items():
        if not re.fullmatch(r'UGC[1-9][0-9]{0,19}', item) or int(item[3:]) > 18446744073709551615:
            raise ValueError('Invalid original Workshop ID')
        package = Path(receipt['file']).resolve(strict=True)
        info = package.stat()
        if root not in package.parents or package.suffix != '.pak' or not package.is_file() or info.st_uid != 0 or info.st_mode & 0o022:
            raise ValueError('Workshop package must be root-owned and immutable to workers')
        if not re.fullmatch(r'[a-f0-9]{64}', receipt.get('sha256', '')) or original_hash(package) != receipt['sha256']:
            raise ValueError('Pinned Workshop package changed')
        if not re.fullmatch(r'[1-9][0-9]{0,19}', receipt.get('manifestId', '')):
            raise ValueError('Exact Steam revision required')
        packages[item] = package
    if dynamic is not None: packages = dynamic
    class Cache(ThreadingHTTPServer):
        daemon_threads = True
        slots = threading.BoundedSemaphore(4)
        def process_request(self, request, address):
            if not self.slots.acquire(blocking=False):
                self.shutdown_request(request)
                return
            try:
                super().process_request(request, address)
            except Exception:
                self.slots.release()
                raise
        def process_request_thread(self, request, address):
            try:
                super().process_request_thread(request, address)
            finally:
                self.slots.release()
        def get_request(self):
            sock, address = super().get_request()
            sock.settimeout(5)
            return sock, address
    cache = Cache(('127.0.0.1', 6700), pinned_cache_handler(packages))
    threading.Thread(target=cache.serve_forever, daemon=True).start()
    return cache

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
    dynamic = {} if config.get('onDemandWorkshop') and config['build']=='update28' else None
    cache = start_pinned_cache(config, game, dynamic)
    def cleanup(directory):
        if directory and not directory.is_symlink() and directory.resolve().parent == Path(tempfile.gettempdir()).resolve() and directory.name.startswith('commons-' + worker['id'][:12] + '-'):
            shutil.rmtree(directory)
    try:
        crashes = 0
        while not stopped.is_set():
            game, exe, worker, library = validate(config)
            if config.get('onDemandWorkshop') and config['build']=='update22':
                from u22_content_patch import prepare
                exe=prepare(exe,exe.parent)
            selection = None
            allocation = None
            content_digest = None
            if config.get('production') and config.get('onDemandWorkshop'):
                observed = runtime_control(worker, 'check')
                selection = observed.get('selection')
                allocation = observed.get('allocation')
                if allocation:
                    try: runtime_control(worker,'startup-progress',{'id':allocation['id'],'stage':'checking' if selection else 'starting'})
                    except Exception: pass
                if selection:
                    try:
                        package, content_digest = prepare_content(config,selection,state,worker,stopped)
                        if config['build']=='update22':
                            from u22_content_patch import stage
                            stage(package,content_digest)
                        if dynamic is not None:
                            dynamic.clear(); dynamic[selection['map']] = package
                    except Exception:
                        print(json.dumps({'instance':worker['id'],'state':'exact-steam-content-unavailable'}),flush=True)
                        try: runtime_control(worker, 'fail', {'code':'content_unavailable','id':selection['id']})
                        except Exception: pass
                        stopped.wait(2)
                        continue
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
            if config.get('onDemandWorkshop') and config['build']=='update22':
                # Valve's original server Workshop initialization needs an
                # existing writable per-port directory inside PrivateTmp.
                Path('/tmp/workshop',str(worker['port'])).mkdir(parents=True,exist_ok=True,mode=0o700)
            env = os.environ.copy()
            env.update(SteamAppId='555160', SteamGameId='555160')
            env['LD_LIBRARY_PATH'] = ':'.join(str(p) for p in [library, game, game / 'linux64'] if p)
            # The original MAXTRIES FString parser matches the bare token, unlike
            # SERVERKEY=/MSURL=. An equals sign becomes part of the integer and
            # parses as zero, causing immediate idle shutdown in Update 22.
            command = [str(exe), '-port=' + str(worker['port']), '-log', '-unattended', '-userdir=' + str(userdir) + '/', '-SERVERKEY=' + worker['key'], '-MSURL=' + worker['origin'].rstrip('/'), '-REGION=' + worker['region'], '-MAXTRIES28800']
            if cache is not None:
                command.append('-WORKSHOP_CACHE=1')
            child = subprocess.Popen(command, cwd=game, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            content_error = threading.Event()
            match_context={'allocation':allocation,'selection':selection,'digest':content_digest,'verified':False}
            match_lock=threading.Lock()
            (state / 'process.json').write_text(json.dumps({'pid': child.pid, 'build': config['build'], 'instance': worker['id'], 'port': worker['port']}))
            def capture(process, secret, context, lock):
                path = state / 'server.log'
                log = path.open('a', encoding='utf-8')
                os.chmod(path, 0o600)
                try:
                    for line in safe_log_lines(process.stdout, secret):
                        with lock:
                            allocation,selection,content_digest=context['allocation'],context['selection'],context['digest']
                        stage=startup_stage(line)
                        if config.get('production') and allocation and stage:
                            try: runtime_control(worker,'startup-progress',{'id':allocation['id'],'stage':stage})
                            except Exception: pass
                        if config.get('production') and config.get('onDemandWorkshop'):
                            if 'Steam Servers Connected' in line or 'Steam Servers Disconnected' in line:
                                try: runtime_control(worker,'steam-ready',{'connected':'Steam Servers Connected' in line})
                                except Exception: pass
                        if content_failed(line):
                            content_error.set()
                        if selection and 'Bringing World /Game/CustomMaps/'+selection['map']+'/' in line and 'up for play' in line:
                            try:
                                mounted = Path('/tmp/workshop') / (('cache/'+selection['map']) if config['build']=='update28' else (str(worker['port'])+'/content/555160/'+selection['map'][3:])) / 'LinuxServer.pak'
                                if config['build']=='update22' and config.get('onDemandWorkshop'):
                                    from u22_content_patch import PINNED
                                    mounted=PINNED
                                if content_error.is_set() or original_hash(mounted)!=content_digest:
                                    raise ValueError('Native Steam downloaded a different revision')
                                proof={**selection,'sha256':content_digest}
                                if runtime_control(worker,'content-ready',proof).get('accepted') is not True: raise ValueError('Content proof rejected')
                                with lock:context['verified']=True
                            except Exception:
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
            logger = threading.Thread(target=capture, args=(child,worker['key'],match_context,match_lock), daemon=True)
            logger.start()
            print(json.dumps({'instance': worker['id'], 'build': config['build'], 'state': 'worker-started'}), flush=True)
            last_check = time.monotonic()
            recycled = False
            warm_attempted = False
            while child.poll() is None and not stopped.wait(.25):
                if config.get('production') and content_error.is_set():
                    with match_lock: fallback=warm_attempted and not match_context['verified']
                    if fallback:
                        recycled=True
                        try:runtime_control(worker,'startup-progress',{'id':match_context['allocation']['id'],'stage':'restarting'})
                        except Exception:pass
                    child.terminate()
                    try: child.wait(timeout=2 if recycled else 8)
                    except subprocess.TimeoutExpired:
                        child.kill(); child.wait()
                    break
                if config.get('production') and time.monotonic() - last_check >= (1 if config.get('warmPreparation') else 5):
                    last_check = time.monotonic()
                    try:
                        observed=runtime_control(worker, 'check',{'warmPreparation':config.get('warmPreparation') is True})
                        if observed.get('prepareInPlace'):
                            pending=observed['prepareInPlace']
                            try:
                                warm_prepare(config,pending,state,worker,stopped,dynamic,match_context,match_lock,lambda:child.poll() is None)
                                warm_attempted=True
                                print(json.dumps({'instance':worker['id'],'state':'warm-handoff-staged'}),flush=True)
                            except Exception:
                                try:runtime_control(worker,'fail',{'code':'content_unavailable','id':pending['id']})
                                except Exception:pass
                                content_error.set()
                            continue
                        if observed.get('restart') is True:
                            if observed.get('allocation'):
                                try:runtime_control(worker,'startup-progress',{'id':observed['allocation']['id'],'stage':'restarting'})
                                except Exception:pass
                            # Only the process this supervisor created is stopped.
                            recycled = True
                            child.terminate()
                            try: child.wait(timeout=2)
                            except subprocess.TimeoutExpired:
                                child.kill(); child.wait()
                    except Exception:
                        # A short coordinator restart must not kill a running match.
                        pass
            if config.get('production'):
                with match_lock: fallback=warm_attempted and not match_context['verified']
                if fallback and not stopped.is_set():recycled=True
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
            crashes = 0 if recycled or child.returncode == 0 else min(crashes + 1, 5)
            print(json.dumps({'instance': worker['id'], 'state': 'worker-exited', 'code': child.returncode}), flush=True)
            stopped.wait(.25 if recycled else min(2 ** (crashes + 1), 30))
    finally:
        if child is not None and child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=8)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
        cleanup(userdir)
        if cache is not None:
            cache.shutdown()
            cache.server_close()

if __name__ == '__main__':
    main()
