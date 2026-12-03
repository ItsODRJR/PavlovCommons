#!/usr/bin/env python3
"""Prepare the pinned upstream Windows Steam tool for a complete client ZIP."""
import argparse,hashlib,io,json,zipfile
from pathlib import Path
from urllib.request import Request,urlopen
EXE_SHA256='6281279efce8f1e20db9532a58e42382f81afb9e3827a8b965ffcb43fbe4531f'
URL='https://github.com/SteamRE/DepotDownloader/releases/download/DepotDownloader_3.4.0/DepotDownloader-windows-x64.zip'
def extract(raw,destination):
    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
        files={}
        for name,limit in [('DepotDownloader.exe',120_000_000),('LICENSE',1_000_000)]:
            entries=[v for v in archive.infolist() if v.filename==name]
            if len(entries)!=1 or entries[0].file_size>limit:raise ValueError('Unexpected or oversized Windows helper member')
            data=archive.read(entries[0]);files[name]=data
        if hashlib.sha256(files['DepotDownloader.exe']).hexdigest()!=EXE_SHA256:raise ValueError('Pinned Windows helper verification failed')
        destination.mkdir(parents=True,exist_ok=True)
        for name,data in files.items():
            pending=destination/(name+'.pending');pending.write_bytes(data);pending.replace(destination/name)
    return destination

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,default=Path('dist/windows-tools'));a=p.parse_args()
    if (a.output/'DepotDownloader.exe').is_file() and hashlib.sha256((a.output/'DepotDownloader.exe').read_bytes()).hexdigest()==EXE_SHA256 and (a.output/'LICENSE').is_file():print('Verified Windows helper already prepared.');return
    with urlopen(Request(URL,headers={'User-Agent':'PavlovCommons-build'}),timeout=120) as response:raw=response.read(120_000_001)
    if len(raw)>120_000_000:raise ValueError('Windows helper download exceeded its limit')
    extract(raw,a.output);print('Prepared verified upstream Windows helper. No game or account content included.')
if __name__=='__main__':main()
