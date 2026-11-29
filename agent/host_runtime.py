#!/usr/bin/env python3
"""Run an original server with a build-specific pinned-map startup path.

Only a previously downloaded, fingerprinted LinuxServer.pak is served. No
administration, Steam credentials, public listener, or arbitrary file routes.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


def file_hash(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(chunk)
    return value.hexdigest()


def validate(config):
    if not isinstance(config, dict):
        raise ValueError('Invalid host runtime configuration')
    server = Path(config['server']).resolve(strict=True)
    executable = server / 'Pavlov/Binaries/Linux/PavlovServer'
    if file_hash(executable) != config['serverHash']:
        raise ValueError('The original server build changed')
    port = config['port']
    if type(port) is not int or not 1024 <= port <= 65135:
        raise ValueError('Invalid game port')
    item = config.get('map')
    if item is not None:
        if not re.fullmatch(r'\d{1,20}', item['id']):
            raise ValueError('Invalid Workshop item')
        package = Path(item['file']).resolve(strict=True)
        if package.name != 'LinuxServer.pak' or file_hash(package) != item['sha256']:
            raise ValueError('The selected Steam map download changed')
        asset = item.get('asset', '')
        if not re.fullmatch(r'/Game/CustomMaps/UGC' + re.escape(item['id']) + r'/[A-Za-z0-9_/-]+', asset) or '..' in asset:
            raise ValueError('Invalid map startup level')
        if not re.fullmatch(r'[A-Za-z0-9_]{1,32}', config.get('mode', '')):
            raise ValueError('Invalid game mode')
    if type(config.get('nativeCache')) is not bool:
        raise ValueError('Select the build-specific startup path')
    return server, executable, item


def cache_handler(item):
    package = Path(item['file']).resolve(strict=True)
    routes = {'/get/ugc/' + item['id'], '/get/ugc/UGC' + item['id']}

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path not in routes:
                self.send_error(404, 'Map not selected for this server')
                return
            try:
                with package.open('rb') as stream:
                    self.send_response(200)
                    self.send_header('Content-Type', 'application/octet-stream')
                    self.send_header('Content-Length', str(os.fstat(stream.fileno()).st_size))
                    self.send_header('Cache-Control', 'no-store')
                    self.end_headers()
                    shutil.copyfileobj(stream, self.wfile)
                print('Commons: served the selected pinned Workshop map locally.', flush=True)
            except (BrokenPipeError, ConnectionResetError):
                pass

        def log_message(self, *_):
            pass

    return Handler


class LocalCache(ThreadingHTTPServer):
    daemon_threads = True

    def get_request(self):
        sock, address = super().get_request()
        sock.settimeout(5)
        return sock, address


def run(config):
    server, executable, item = validate(config)
    cache = None
    if item and config['nativeCache']:
        try:
            cache = LocalCache(('127.0.0.1', 6700), cache_handler(item))
        except OSError as error:
            raise RuntimeError('Local Workshop cache port 6700 is in use. Stop the other pinned-map host before starting this one; no other process was changed.') from error
        threading.Thread(target=cache.serve_forever, daemon=True).start()
    child = None
    try:
        executable.chmod(executable.stat().st_mode | 0o100)
        env = os.environ.copy()
        env.update(LD_LIBRARY_PATH=str(server / 'linux64') + ':' + str(server), SteamAppId='555160', SteamGameId='555160')
        args = [str(executable), '-port=' + str(config['port']), '-log', '-unattended']
        if item:
            if config['nativeCache']:
                args.append('-WORKSHOP_CACHE=1')
            else:
                args.insert(1, item['asset'] + '?game=' + config['mode'])
        # U28 uses the native loopback cache. U22 lacks that interface and uses
        # a preinstalled map directly with native automatic rotation disabled.
        child = subprocess.Popen(args, cwd=server, env=env)
        (server.parent / 'game.pid').write_text(str(child.pid), encoding='utf-8')
        stat = Path('/proc/' + str(child.pid) + '/stat').read_text()
        (server.parent / 'game.start').write_text(stat.rsplit(')', 1)[1].split()[19], encoding='utf-8')
        return child.wait()
    finally:
        if child is not None and child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=8)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
        if cache:
            cache.shutdown()
            cache.server_close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--config', required=True)
    args = parser.parse_args()
    config = json.loads(Path(args.config).read_text(encoding='utf-8'))
    return run(config)


if __name__ == '__main__':
    raise SystemExit(main())
