#!/usr/bin/env python3
"""Reproducible, opt-in byte-progress build of GPL-2.0 DepotDownloader.

Source: https://github.com/SteamRE/DepotDownloader/archive/refs/tags/DepotDownloader_3.4.0.zip
Only progress reporting is changed; Steam authentication and content verification
remain upstream. Requires .NET 9 SDK or newer; the portable DLL rolls forward.
"""
import argparse
import hashlib
from pathlib import Path
import subprocess
import tempfile
import zipfile

SOURCE_SHA256 = '3bd1259ce6a26bcf0e61450e48ffd8bd5e455eae904cc4e2340a6d7773e7a5d0'
NEEDLE = '                depotDownloadCounter.depotBytesUncompressed += chunk.UncompressedLength;'
ADDED = '''
                if (Environment.GetEnvironmentVariable("COMMONS_BYTE_PROGRESS") == "1")
                {
                    Console.WriteLine("COMMONS_PROGRESS {\\"downloaded\\":" + depotDownloadCounter.sizeDownloaded
                        + ",\\"total\\":" + depotDownloadCounter.completeDownloadSize + "}");
                }'''

def patch_source(source):
    if source.count(NEEDLE) != 1:
        raise ValueError('Upstream byte counter changed; review before rebuilding')
    return '// Modified by Pavlov Commons, 2026-11-30: opt-in byte-progress output only.\n' + source.replace(NEEDLE, NEEDLE + ADDED)

def main():
    p=argparse.ArgumentParser();p.add_argument('--source-zip',type=Path,required=True);p.add_argument('--output',type=Path,required=True);p.add_argument('--dotnet',default='dotnet');a=p.parse_args()
    if hashlib.sha256(a.source_zip.read_bytes()).hexdigest()!=SOURCE_SHA256:raise ValueError('Official source archive does not match the pinned revision')
    output=a.output.resolve();output.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='commons-progress-build-') as tmp:
        root=Path(tmp).resolve()
        with zipfile.ZipFile(a.source_zip) as archive:
            for name in archive.namelist():
                if not (root/name).resolve().is_relative_to(root):raise ValueError('Invalid source archive path')
            archive.extractall(root)
        project=next(root.rglob('DepotDownloader.csproj'));source=project.parent/'ContentDownloader.cs'
        source.write_text(patch_source(source.read_text(encoding='utf-8-sig')),encoding='utf-8')
        # Retain corresponding modified source and upstream license alongside the
        # separate GPL tool. It is not linked into the MIT launcher or shipped
        # in its client ZIP. Keep these files if redistributing this tool.
        with zipfile.ZipFile(output/'DepotDownloader-commons-progress-source.zip','w',zipfile.ZIP_DEFLATED) as archive:
            for file in root.rglob('*'):
                if file.is_file():archive.write(file,file.relative_to(root))
        subprocess.run([a.dotnet,'publish',str(project),'-c','Release','--nologo','-p:EnforceCodeStyleInBuild=false','-p:VersionSuffix=commons-progress1','-o',str(output)],check=True)
    if not (output/'LICENSE').is_file():raise ValueError('Upstream distribution license missing')
    (output/'COMMONS-PROGRESS.txt').write_text('DepotDownloader 3.4.0, GPL-2.0, SteamRE.\nModified 2026-11-30: opt-in per-chunk byte counters; no authentication/content-selection changes.\nCorresponding modified source: DepotDownloader-commons-progress-source.zip. Retain it and LICENSE if redistributing.\nRebuild using scripts/prepare-progress-downloader.py and the pinned official source ZIP.\n',encoding='utf-8')
    print('Prepared optional progress downloader:',output/'DepotDownloader.dll')

if __name__=='__main__':main()
