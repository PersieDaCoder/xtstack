#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/common.sh"
release_build app.main "$build_dir/xtstack-gui.exe"
release_build xtcli.main "$build_dir/xtstack.exe"

# The icon and the version of the program, as Explorer and the shortcuts show them.
rcedit="$build_dir/rcedit.exe"
curl --fail --location --silent --show-error --retry 3 -o "$rcedit" https://github.com/electron/rcedit/releases/download/v2.0.0/rcedit-x64.exe
echo "3e7801db1a5edbec91b49a24a094aad776cb4515488ea5a4ca2289c400eade2a  $rcedit" | sha256sum -c - >/dev/null
chmod +x "$rcedit"
"$rcedit" "$build_dir/xtstack-gui.exe" --set-icon packaging/icon/xtstack.ico --set-file-version "$version" --set-product-version "$version" \
  --set-version-string ProductName XTStack --set-version-string FileDescription XTStack --set-version-string OriginalFilename XTStack.exe

name="xtstack-$version-windows-x86_64"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
top="$stage/XTStack"
mkdir -p "$top/fonts" "$top/licenses" "$top/cli"
cp "$build_dir/xtstack-gui.exe" "$top/XTStack.exe"
cp "$build_dir/xtstack.exe" "$top/cli/xtstack.exe"
cp packaging/windows/README.txt THIRD-PARTY.md "$top/"
cp packages/kit/fonts/*.ttf "$top/fonts/"
cp packages/kit/fonts/OFL-*.txt packaging/licenses/* "$top/licenses/"

out="$dist/$name.zip"
rm -f "$out"
if command -v zip >/dev/null; then (cd "$stage" && zip -qrX "$out" "XTStack"); else (cd "$stage" && 7z a -tzip -bso0 "$(cygpath -w "$out" 2>/dev/null || echo "$out")" "XTStack"); fi

native() { if command -v cygpath >/dev/null; then cygpath -w "$1"; else echo "$1"; fi; }
makensis=$(command -v makensis || true)
if [ -z "$makensis" ] && [ -x "/c/Program Files (x86)/NSIS/makensis.exe" ]; then makensis="/c/Program Files (x86)/NSIS/makensis.exe"; fi
[ -n "$makensis" ] || { echo "makensis is not installed: no installer" >&2; exit 1; }
if [ "${OS:-}" = "Windows_NT" ]; then flag=//; export MSYS2_ARG_CONV_EXCL="*"; flag=/; else flag=-; fi
"$makensis" "${flag}V2" \
  "${flag}DVERSION=$version" \
  "${flag}DSOURCE=$(native "$top")" \
  "${flag}DICON=$(native "$root/packaging/icon/xtstack.ico")" \
  "${flag}DOUTFILE=$(native "$dist/$name-setup.exe")" \
  "$(native "$root/packaging/windows/installer.nsi")"
ls -l "$out" "$dist/$name-setup.exe"
