#!/usr/bin/env bash
# Starts the programs in the Linux image: the window on a display without a screen, the CLI, and the credential store.
set -euo pipefail
source "$(dirname "$0")/common.sh"
bin="$build_dir/xtstack-gui"
cli="$build_dir/xtstack"
release_build app.main "$bin"
release_build xtcli.main "$cli"

"$bin" --paths
"$cli" --json paths

home=$(mktemp -d)
export XDG_RUNTIME_DIR="$home"
chmod 700 "$home"
Xvfb :9 -screen 0 1440x900x24 >"$home/xvfb.log" 2>&1 &
screen=$!
trap 'kill "$screen" 2>/dev/null || true; rm -rf "$home"' EXIT
DISPLAY=:9 "$bin" --demo >"$home/gui.log" 2>&1 &
app=$!
# The demo does not let agents move it, so this refusal is the reply of a window that works.
said=""
for _ in $(seq 1 60); do
  sleep 1
  kill -0 "$app" 2>/dev/null || { cat "$home/gui.log" >&2; echo "the app stopped" >&2; exit 1; }
  said=$("$cli" gui --demo state 2>&1 || true)
  case "$said" in *"Agents cannot move this window"*) break;; esac
done
case "$said" in *"Agents cannot move this window"*) echo "window: ok";; *) cat "$home/gui.log" >&2; echo "the window did not answer: $said" >&2; exit 1;; esac
kill "$app"

if DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent "$bin" --keychain-smoke; then
  echo "expected a failure without a Secret Service" >&2
  exit 1
fi
# A bus with a path, as systemd gives it: XTStack cannot open an abstract socket.
export HOME="$home" XDG_DATA_HOME="$home/data" DBUS_SESSION_BUS_ADDRESS="unix:path=$home/bus"
bus=$(dbus-daemon --session --address="$DBUS_SESSION_BUS_ADDRESS" --fork --print-pid)
trap 'kill "$screen" "$bus" 2>/dev/null || true; rm -rf "$home"' EXIT
printf dummy | gnome-keyring-daemon --unlock --components=secrets >/dev/null
"$bin" --keychain-smoke
