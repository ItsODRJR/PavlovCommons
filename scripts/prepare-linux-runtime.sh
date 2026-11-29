#!/bin/sh
# Extract Ubuntu 22.04 runtime packages locally; no root or system changes.
set -eu
task_runtime="$(pwd)/.local/linux-runtime"
mkdir -p "$task_runtime"
cd "$task_runtime"
apt-get download libc++1-14 libc++abi1-14 libunwind-14
for task_deb in libc++1-14_*.deb libc++abi1-14_*.deb libunwind-14_*.deb; do
  dpkg-deb --extract "$task_deb" "$task_runtime/root"
done
printf 'Runtime extracted to %s/root/usr/lib/x86_64-linux-gnu\n' "$task_runtime"
