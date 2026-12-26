#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
prefix=${PREFIX:-$HOME/.local}
files="bin/xtstack-gui bin/xtstack share/applications/dev.xtstack.app.desktop share/icons/hicolor/256x256/apps/dev.xtstack.app.png share/icons/hicolor/512x512/apps/dev.xtstack.app.png share/icons/hicolor/scalable/apps/dev.xtstack.app.svg"

if [ "${1:-}" = "--uninstall" ]; then
  for file in $files; do rm -f "$prefix/$file"; done
  echo "Removed XTStack from $prefix. Your settings and saved PATs stay."
  exit 0
fi

for file in $files; do
  mkdir -p "$prefix/$(dirname "$file")"
  cp "$here/$file" "$prefix/$file"
done
chmod 755 "$prefix/bin/xtstack-gui" "$prefix/bin/xtstack"
sed -i "s|^Exec=.*|Exec=\"$prefix/bin/xtstack-gui\"|" "$prefix/share/applications/dev.xtstack.app.desktop"
if command -v update-desktop-database >/dev/null 2>&1; then update-desktop-database -q "$prefix/share/applications" || true; fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then gtk-update-icon-cache -qtf "$prefix/share/icons/hicolor" || true; fi
echo "Installed XTStack in $prefix. Start it from the app menu, run $prefix/bin/xtstack-gui, or use $prefix/bin/xtstack in a terminal"
