#!/usr/bin/env python3
"""Read-only interoperability inventory. Does not launch or alter game files."""
import argparse
import hashlib
import json
import re
from pathlib import Path


def inventory(root):
    executable = root / 'Pavlov/Binaries/Win64/Pavlov-Win64-Shipping.exe'
    raw = executable.read_bytes()
    strings = set()
    for pattern in (rb'[\x20-\x7e]{6,512}', rb'(?:[\x20-\x7e]\x00){6,512}'):
        for match in re.finditer(pattern, raw):
            value = match.group()
            strings.add(value.decode('utf-16le' if b'\x00' in value else 'ascii'))

    routes = sorted(s for s in strings if re.match(
        r'^/(?:servers/v1/|sessions/v1/|v[12]/(?:gameserver|server|servers))', s))
    endpoints = set()
    for value in strings:
        for url in re.findall(r'https?://[^\s\"<>]+', value):
            if any(host in url.lower() for host in ('pavlov-vr.com', 'vankrupt.com', 'playfabapi.com')):
                endpoints.add(url.split('?')[0])
    properties = sorted(s for s in strings if s in (
        'MasterServerURL', 'MasterServerUrl', 'MasterServerSessionId',
        'RetrieveMasterServerSessionId', 'FindServer', 'JoinServer'))
    fingerprints = []
    for file in (root / 'Pavlov.exe', executable):
        value = file.read_bytes()
        fingerprints.append({'file': file.relative_to(root).as_posix(),
                             'bytes': len(value), 'sha256': hashlib.sha256(value).hexdigest()})
    installer = root / 'installscript.vdf'
    installer_text = installer.read_text(errors='replace') if installer.exists() else ''
    return {
        'kind': 'static inspection only',
        'completeness': 'not verified; executable presence does not establish a complete depot',
        'fingerprints': fingerprints,
        'installer_mentions_easy_anti_cheat': 'EasyAntiCheat_EOS_Setup.exe' in installer_text,
        'embedded_endpoint_candidates': sorted(endpoints),
        'embedded_route_candidates': routes,
        'embedded_property_candidates': properties,
        'limits': [
            'Strings may be unused, generic engine code or obsolete paths.',
            'No request methods, payloads, authentication requirements or responses inferred.',
            'MasterServerURL is a candidate property, not a verified configuration override.',
            'No game, anti-cheat, DNS, certificates or system trust settings changed.',
        ],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('root', type=Path, help='Local licensed depot_555161 directory')
    parser.add_argument('--output', type=Path, help='Write metadata JSON, never game content')
    args = parser.parse_args()
    report = json.dumps(inventory(args.root), indent=2) + '\n'
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(report, encoding='utf-8')
    else:
        print(report, end='')


if __name__ == '__main__':
    main()
