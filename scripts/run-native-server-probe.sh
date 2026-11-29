#!/bin/sh
# Local endpoint-modified Cooking server. Keep original binary unchanged.
set -eu
task_project="$(pwd)"
if [ "$(id -u)" = 0 ]; then printf 'Run the game as an unprivileged user.\n' >&2; exit 1; fi
if pgrep -x PavlovServer >/dev/null 2>&1 || pgrep -x PavlovCommunity >/dev/null 2>&1; then
  printf 'A game server already exists; refusing a duplicate.\n' >&2; exit 1
fi
cd "$task_project/.local/legacy-server"
task_actual="$(sha256sum Pavlov/Binaries/Linux/PavlovCommunityProbe | cut -d ' ' -f 1)"
if [ "$task_actual" != 9a0c543be4c64dcc99692728f20b3bbce91030af8288e8bd0f227c02e8f536a7 ]; then
  printf 'Server probe fingerprint differs.\n' >&2; exit 1
fi
chmod +x Pavlov/Binaries/Linux/PavlovCommunityProbe
exec env LD_LIBRARY_PATH="$task_project/.local/linux-runtime/root/usr/lib/x86_64-linux-gnu:$task_project/.local/legacy-server:$task_project/.local/legacy-server/linux64" \
  ./Pavlov/Binaries/Linux/PavlovCommunityProbe -log -unattended "$@"
