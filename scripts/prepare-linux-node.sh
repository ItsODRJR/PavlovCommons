#!/bin/sh
# Optional local development runtime; the platform also accepts installed Node 22+.
set -eu
task_runtime="$(pwd)/.local/linux-node"
mkdir -p "$task_runtime"
cd "$task_runtime"
curl -fsS https://nodejs.org/dist/v22.14.0/node-v22.14.0-linux-x64.tar.xz -o node-v22.14.0-linux-x64.tar.xz
curl -fsS https://nodejs.org/dist/v22.14.0/SHASUMS256.txt -o SHASUMS256.txt
grep ' node-v22.14.0-linux-x64.tar.xz$' SHASUMS256.txt | sha256sum -c -
tar -xJf node-v22.14.0-linux-x64.tar.xz
printf 'Local Node runtime ready: %s/node-v22.14.0-linux-x64/bin/node\n' "$task_runtime"
