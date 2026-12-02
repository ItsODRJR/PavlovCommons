"""Prepare a separate, hash-pinned U22 server copy using staged Steam content.

Only Workshop acquisition changes. Native mounting, map parsing, session auth,
networking and game rules remain original. Never edits the Steam executable.
"""
import hashlib
import os
from pathlib import Path
import struct

ORIGINAL = '6f4a36d6d9571d61905710d0ec577c84268e6f3031fdb5e5cbc423c90fdc995d'
PINNED = Path('/tmp/commons-u22-pinned/active/LinuxServer.pak')

def prepare(original, state):
    image = bytearray(original.read_bytes())
    if hashlib.sha256(image).hexdigest() != ORIGINAL:
        raise ValueError('Unsupported U22 server image')
    if image[:6] != b'\x7fELF\x02\x01':
        raise ValueError('Unsupported server layout')
    phoff = struct.unpack_from('<Q', image, 32)[0]
    size, count = struct.unpack_from('<HH', image, 54)
    def offset(address):
        for n in range(count):
            kind, _, raw, virtual, _, length = struct.unpack_from('<IIQQQQ', image, phoff+n*size)
            if kind == 1 and virtual <= address < virtual+length:
                return raw+address-virtual
        raise ValueError('U22 content address unavailable')
    def replace(start, end, code):
        first, last = offset(start), offset(end)
        if len(code) > last-first:
            raise ValueError('U22 content preparation does not fit')
        image[first:last] = code+b'\x90'*(last-first-len(code))
    # Original GetItemInstallInfo's output is a bounded ASCII directory buffer.
    # Populate it with the private staged location; retain the original parser.
    directory = PINNED.parent.as_posix().encode()+b'\0'
    directory += b'\0'*(-len(directory)%8)
    code = bytearray.fromhex('4c 8d a4 24 d0 01 00 00')
    for n in range(0, len(directory), 8):
        code += b'\x48\xb8'+directory[n:n+8]
        code += b'\x49\x89\x44\x24'+bytes([n])
    code += b'\xb8\x01\x00\x00\x00'
    replace(0x55d326f, 0x55d32c9, code)
    # After native ID parsing, use native OnAfterMount directly instead of
    # asking Steam to update the item to its newest revision a second time.
    code = bytearray.fromhex('49 89 86 80 02 00 00 4c 89 f7')
    at = 0x55d42d6+len(code)
    code += b'\xe8'+struct.pack('<i', 0x55d4690-at-5)
    at = 0x55d42d6+len(code)
    code += b'\xe9'+struct.pack('<i', 0x55d466b-at-5)
    replace(0x55d42d6, 0x55d4315, code)
    digest = hashlib.sha256(image).hexdigest()
    target = state/('PavlovServer-U22Content-'+digest[:12])
    if not target.is_file() or hashlib.sha256(target.read_bytes()).hexdigest() != digest:
        temporary = target.with_suffix('.tmp')
        temporary.write_bytes(image)
        if getattr(os,'getuid',lambda:1)()==0:
            info=original.stat();os.chown(temporary,info.st_uid,info.st_gid)
        temporary.chmod(0o550)
        temporary.replace(target)
    return target

def stage(package, digest):
    """Atomic publication before dispatch; never replace a live match's files."""
    import shutil
    metadata=package.with_name('metadata.json').read_bytes()
    if not 1<=len(metadata)<=65536:raise ValueError('U22 selected map metadata missing or too large')
    PINNED.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    temporary = PINNED.with_suffix('.tmp')
    try:
        with package.open('rb') as source, temporary.open('wb') as target:
            shutil.copyfileobj(source, target)
        if hashlib.sha256(temporary.read_bytes()).hexdigest() != digest:
            raise ValueError('U22 staged content changed')
        metadata_tmp=PINNED.with_name('metadata.tmp')
        metadata_tmp.write_bytes(metadata);metadata_tmp.chmod(0o400)
        os.replace(metadata_tmp,PINNED.with_name('metadata.json'))
        temporary.chmod(0o400)
        os.replace(temporary, PINNED)
    finally:
        temporary.unlink(missing_ok=True)
