#!/bin/sh
# Persistent native game process. Network reachability and joining remain separate gates.
set -eu
task_project="$(pwd)"
task_server="${PAVLOV_SERVER_DIR:-$task_project/.local/legacy-server}"
task_runtime="$task_project/.local/linux-runtime/root/usr/lib/x86_64-linux-gnu"
if ! grep -q '"buildid"[[:space:]]*"8076883"' "$task_server/steamapps/appmanifest_622970.acf"; then
  printf 'Expected validated legacy server build 8076883.\n' >&2
  exit 1
fi
if pgrep -x PavlovServer >/dev/null 2>&1; then
  printf 'PavlovServer is already running; refusing a conflicting instance.\n' >&2
  exit 1
fi
cd "$task_server"
chmod +x Pavlov/Binaries/Linux/PavlovServer
exec env LD_LIBRARY_PATH="$task_runtime:$task_server:$task_server/linux64" \
  ./Pavlov/Binaries/Linux/PavlovServer -log -unattended "$@"
