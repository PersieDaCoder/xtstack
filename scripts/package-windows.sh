#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/common.sh"
if [ "${OS:-}" = "Windows_NT" ]; then default=x86_64-pc-windows-msvc; else default=x86_64-pc-windows-gnu; fi
triple=${1:-$default}

hide_build_paths
case "$triple" in *-msvc) export RUSTFLAGS="$RUSTFLAGS -C target-feature=+crt-static";; esac
cargo build --release --locked -p xtstack-app -p xtstack-cli --target "$triple"

name="xtstack-$version-windows-x86_64"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
top="$stage/XTStack"
mkdir -p "$top/licenses" "$top/cli"
cp "$target_dir/$triple/release/xtstack-gui.exe" "$top/XTStack.exe"
cp "$target_dir/$triple/release/xtstack.exe" "$top/cli/xtstack.exe"
cp packaging/windows/README.txt THIRD-PARTY.md "$top/"
cp assets/fonts/OFL-*.txt assets/icons/LICENSE-*.txt "$top/licenses/"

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
