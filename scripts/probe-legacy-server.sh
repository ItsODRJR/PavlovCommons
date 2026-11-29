#!/bin/sh
# Short WSL startup probe. No game executable patches.
# This build was observed binding UDP to 0.0.0.0 despite -MULTIHOME.
# Run only in a host/network environment intended for game-server testing.
set -eu
task_project="$(pwd)"
task_server="$task_project/.local/legacy-server"
task_runtime="$task_project/.local/linux-runtime/root/usr/lib/x86_64-linux-gnu"
task_seconds="${1:-60}"
case "$task_seconds" in ''|*[!0-9]*) printf 'Duration must be an integer.\n' >&2; exit 1;; esac
if [ "$task_seconds" -lt 20 ] || [ "$task_seconds" -gt 300 ]; then
  printf 'Duration must be between 20 and 300 seconds.\n' >&2
  exit 1
fi
if pgrep -x PavlovServer >/dev/null 2>&1; then
  printf 'An existing PavlovServer is running; refusing to start a second probe.\n' >&2
  exit 1
fi
if ! grep -q '"buildid"[[:space:]]*"8076883"' "$task_server/steamapps/appmanifest_622970.acf"; then
  printf 'Expected installed legacy build 8076883; refusing probe.\n' >&2
  exit 1
fi
cd "$task_server"
chmod +x Pavlov/Binaries/Linux/PavlovServer
set +e
timeout --foreground --kill-after=5s "${task_seconds}s" env LD_LIBRARY_PATH="$task_runtime:$task_server:$task_server/linux64" \
  ./Pavlov/Binaries/Linux/PavlovServer -log -unattended -MULTIHOME=127.0.0.1 \
  > "$task_project/.local/legacy-server-probe.log" 2>&1
task_status=$?
set -e
printf '%s\n' "$task_status" > "$task_project/.local/legacy-server-probe.exit"
printf 'Probe exit: %s (124 = timeout; 137 = timeout followed by forced kill).\n' "$task_status"
tail -n 45 "$task_project/.local/legacy-server-probe.log"
