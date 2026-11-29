#!/usr/bin/env python3
"""Local operator diagnostic for the isolated legacy-server pilot."""
import argparse
import hashlib
import json
import socket
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from agent.agent import rcon


def rotate(port, password, workshop=None):
    with socket.create_connection(('127.0.0.1', port), timeout=4) as sock:
        sock.settimeout(4)
        stream = sock.makefile('rb')
        if stream.read(10) != b'Password: ':
            raise ValueError('Unexpected RCON prompt')
        sock.sendall(hashlib.md5(password.encode()).hexdigest().encode())
        if stream.readline(256) != b'Authenticated=1\r\n':
            raise ValueError('RCON authentication failed')
        command=('SwitchMap UGC'+workshop+' DM\n').encode() if workshop else b'RotateMap\n'
        sock.sendall(command)
        data = b''
        while not data.endswith(b'\r\n'):
            line = stream.readline(65536)
            if not line:
                raise ValueError('RCON closed before rotation acknowledgment')
            data += line
            if len(data) > 65536:
                raise ValueError('RCON response too large')
        reply = json.loads(data)
        if reply.get('Successful') is not True:
            public_reply={key:reply[key] for key in ('Command','Successful','SwitchMap','Error') if key in reply}
            raise ValueError('Local map command rejected: '+json.dumps(public_reply))
        return {'workshopSwitchRequested':workshop} if workshop else {'rotationRequested': True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--port', type=int, default=19100)
    parser.add_argument('--secret', type=Path, default=Path('.local/rcon-password.txt'))
    parser.add_argument('--wait', type=int, default=0)
    parser.add_argument('--rotate', action='store_true')
    parser.add_argument('--switch-workshop', help='Local operator test using a positive original Steam item ID and DM')
    parser.add_argument('--expect-map', help='Wait until ServerInfo reports this map')
    parser.add_argument('--require-map', action='store_true', help='Wait past empty startup map labels')
    args = parser.parse_args()
    if args.switch_workshop and not re.fullmatch(r'[1-9][0-9]{0,19}',args.switch_workshop): parser.error('Invalid Workshop ID')
    password = args.secret.read_text().strip()
    deadline = time.monotonic() + min(max(args.wait, 0), 120)
    while True:
        try:
            result = rotate(args.port, password,args.switch_workshop) if args.rotate or args.switch_workshop else rcon(args.port, password)
            if args.expect_map and result.get('currentMap') != args.expect_map:
                raise ValueError('Expected map is not ready')
            if args.require_map and not result.get('currentMap'):
                raise ValueError('No map reported yet')
            print(json.dumps(result))
            return
        except (OSError, ValueError) as error:
            if args.rotate or args.switch_workshop or time.monotonic() >= deadline:
                raise SystemExit('Local RCON probe failed: ' + type(error).__name__ + ': ' + str(error))
            time.sleep(2)


if __name__ == '__main__':
    main()
