#!/usr/bin/env python3
"""Stage exact manifest files from a completed Steam download without altering it.

Steam's shared download_depot directory can retain files and trailing bytes from
an older manifest. Copy only manifest lengths and verify every content SHA-1.
This reads a local Steam cache manifest, not an independent signature authority;
the existing native importer must still verify the original executable SHA-256.
"""
import argparse
import hashlib
from pathlib import Path, PurePosixPath
import shutil
import struct


def varint(data, offset):
    value = 0
    for shift in range(0, 70, 7):
        byte = data[offset]
        offset += 1
        value |= (byte & 127) << shift
        if byte < 128:
            return value, offset
    raise ValueError('Invalid manifest integer')


def fields(data):
    offset = 0
    while offset < len(data):
        tag, offset = varint(data, offset)
        if tag & 7 == 0:
            value, offset = varint(data, offset)
        elif tag & 7 == 2:
            length, offset = varint(data, offset)
            if offset + length > len(data):
                raise ValueError('Truncated manifest')
            value = data[offset:offset + length]
            offset += length
        else:
            raise ValueError('Unsupported manifest field')
        yield tag >> 3, value


def stage(source, manifest, output):
    source = source.resolve(strict=True)
    if manifest.stat().st_size > 16 * 1024 * 1024:
        raise ValueError('Manifest too large')
    data = manifest.read_bytes()
    magic, length = struct.unpack_from('<II', data)
    if magic != 0x71F617D0 or length > len(data) - 8:
        raise ValueError('Invalid Steam manifest payload')
    entries = []
    names = set()
    for tag, value in fields(data[8:8 + length]):
        if tag != 1:
            continue
        entry = dict(fields(value))
        name = PurePosixPath(entry[1].decode('utf-8').replace('\\', '/'))
        if name.is_absolute() or '..' in name.parts or not name.parts or str(name) in names:
            raise ValueError('Unsafe or duplicate manifest path')
        names.add(str(name))
        flags = entry.get(3, 0)
        if flags & ~(64 | 256) or (flags & 64 and flags & 256):
            raise ValueError('Unsupported manifest file type')
        entries.append((name, entry.get(2, 0), flags, entry.get(5)))
    if not entries or output.exists():
        raise ValueError('Use a new staging directory')
    total = sum(size for _, size, flags, _ in entries if not flags & 64)
    if shutil.disk_usage(output.parent).free < total + 2 * 1024 ** 3:
        raise ValueError('Insufficient staging space')
    output.mkdir(mode=0o700)
    try:
        for name, size, flags, expected in entries:
            target = output / str(name)
            if flags & 64:
                target.mkdir(parents=True, exist_ok=True, mode=0o700)
                continue
            original = source / str(name)
            if not original.resolve(strict=True).is_relative_to(source) or original.is_symlink():
                raise ValueError('Unsafe source file')
            if not isinstance(size, int) or size < 0 or not isinstance(expected, bytes) or len(expected) != 20:
                raise ValueError('Invalid file content metadata')
            target.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
            digest = hashlib.sha1()
            with original.open('rb') as incoming, target.open('xb') as outgoing:
                remaining = size
                while remaining:
                    chunk = incoming.read(min(1024 * 1024, remaining))
                    if not chunk:
                        raise ValueError('Incomplete Steam file: ' + str(name))
                    digest.update(chunk)
                    outgoing.write(chunk)
                    remaining -= len(chunk)
            if digest.digest() != expected:
                raise ValueError('Steam content hash mismatch: ' + str(name))
            target.chmod(0o700 if flags & 256 else 0o600)
        print('Staged and verified all Steam manifest files; original download unchanged.')
    except BaseException:
        shutil.rmtree(output)
        raise


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', required=True, type=Path)
    parser.add_argument('--manifest', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    stage(args.source, args.manifest, args.output)
