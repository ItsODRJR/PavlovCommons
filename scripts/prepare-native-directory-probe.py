#!/usr/bin/env python3
"""Make a separately named local executable with only its master URL changed.

Never overwrite the original client or redistribute generated game content.
This is an endpoint-modified experimental client, not the original-build gate.
"""
import argparse,hashlib,json
from pathlib import Path
from urllib.parse import urlsplit
ORIGINAL='46c115f1b065f34e11a3edbc9b966fe4a3092d60ed6bd04afc48389dd51e8b9c'
OLD='https://pavlov-ms.vankrupt.com'
def changed_bytes(raw,url,expected_count=2):
    parsed=urlsplit(url)
    if parsed.scheme!='http' or parsed.hostname!='127.0.0.1' or not parsed.port or parsed.path or parsed.query or parsed.fragment or parsed.username or parsed.password:
        raise ValueError('Diagnostic URL must be plain http://127.0.0.1:<port> without a path or credentials')
    before=OLD.encode('utf-16-le');after=url.encode('utf-16-le')
    if len(after)>len(before):raise ValueError('Endpoint does not fit existing literal')
    if raw.count(before)!=expected_count:raise ValueError('Unexpected original URL literal count; refusing an unknown binary')
    # Preserve the literal's original character length: FString may use a
    # compiled length. NUL padding truncated appended routes in a live test.
    after=(url+'/'*(len(OLD)-len(url))).encode('utf-16-le')
    return raw.replace(before,after)
def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('client',type=Path);parser.add_argument('--url',default='http://127.0.0.1:3107');args=parser.parse_args()
    original=args.client/'Pavlov/Binaries/Win64/Pavlov-Win64-Shipping.exe';raw=original.read_bytes()
    if hashlib.sha256(raw).hexdigest()!=ORIGINAL:raise ValueError('Not the exact completed original client fingerprint')
    result=changed_bytes(raw,args.url);output=original.with_name('Pavlov-Community-Probe-'+hashlib.sha256(result).hexdigest()[:8]+'.exe')
    if output.exists():raise ValueError('Probe copy already exists; review before replacing it')
    with output.open('xb') as stream:stream.write(result)
    assert original.read_bytes()==raw
    receipt={'kind':'endpoint-modified local diagnostic','originalSha256':ORIGINAL,'probeSha256':hashlib.sha256(result).hexdigest(),'masterUrl':args.url,'changedLiteralCount':2,'originalPreserved':True,'shippingRelease':False,'gameAuthentication':'unchanged; not verified','outputName':output.name}
    Path('.local').mkdir(exist_ok=True);Path('.local/native-client-probe.json').write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
if __name__=='__main__':main()
