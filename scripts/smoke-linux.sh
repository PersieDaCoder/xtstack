#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/common.sh"
cargo build --locked -p xtstack-app -p xtstack-cli
bin="$target_dir/debug/xtstack-gui"
cli="$target_dir/debug/xtstack"

"$bin" --paths
"$cli" --json paths
"$bin" --scene work --theme dark --settle --size 1440x900 --snap "$dist/smoke-linux.png"
echo "snapshot: ok"

if DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent "$bin" --keychain-smoke; then
  echo "expected a failure without a Secret Service" >&2
  exit 1
fi

home=$(mktemp -d)
HOME="$home" XDG_DATA_HOME="$home/data" XDG_RUNTIME_DIR="$home" dbus-run-session -- bash -c '
  printf dummy | gnome-keyring-daemon --unlock --components=secrets >/dev/null
  "$0" --keychain-smoke
' "$bin"
rm -rf "$home"
