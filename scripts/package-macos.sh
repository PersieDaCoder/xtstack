#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/common.sh"
arch=${1:-universal}
case "$arch" in
  universal) triples=(aarch64-apple-darwin x86_64-apple-darwin);;
  arm64|aarch64) arch=arm64; triples=(aarch64-apple-darwin);;
  x86_64) triples=(x86_64-apple-darwin);;
  *) echo "unknown architecture $arch" >&2; exit 2;;
esac

hide_build_paths
export MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-13.0}
bins=()
cli_bins=()
for triple in "${triples[@]}"; do
  rustup target add "$triple" >/dev/null 2>&1 || true
  cargo build --release --locked -p xtstack-app -p xtstack-cli --target "$triple"
  bins+=("$target_dir/$triple/release/xtstack-gui")
  cli_bins+=("$target_dir/$triple/release/xtstack")
done

app="$dist/XTStack.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses"
lipo -create "${bins[@]}" -output "$app/Contents/MacOS/xtstack-gui"
lipo -create "${cli_bins[@]}" -output "$app/Contents/MacOS/xtstack"
# A toolchain without a working rust-objcopy only warns and leaves the symbols in (about 20% of the size).
strip "$app/Contents/MacOS/xtstack-gui" "$app/Contents/MacOS/xtstack"
minimum=$(otool -l "${bins[0]}" | awk '$1 == "minos" { print $2; exit }')
cp packaging/icon/xtstack.icns "$app/Contents/Resources/xtstack.icns"
install -m 755 packaging/macos/install.sh "$app/Contents/Resources/install-cli.sh"
cp assets/fonts/OFL-*.txt assets/icons/LICENSE-*.txt THIRD-PARTY.md "$app/Contents/Resources/licenses/"
sed -e "s/@VERSION@/$version/g" -e "s/@MINIMUM@/$minimum/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
plutil -lint -s "$app/Contents/Info.plist"

if [ -n "${SIGN_IDENTITY:-}" ]; then
  codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$app/Contents/MacOS/xtstack"
  codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$app/Contents/MacOS/xtstack-gui"
  codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$app"
else
  codesign --force --sign - "$app/Contents/MacOS/xtstack"
  codesign --force --sign - "$app/Contents/MacOS/xtstack-gui"
  codesign --force --sign - "$app"
fi
codesign --verify --strict --deep "$app"

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
ditto "$app" "$stage/XTStack.app"
ln -s /Applications "$stage/Applications"
dmg="$dist/xtstack-$version-macos-$arch.dmg"
rm -f "$dmg"
tries=0
until hdiutil create -size 300m -volname "XTStack" -srcfolder "$stage" -ov -format UDZO "$dmg"; do
  tries=$((tries + 1))
  [ "$tries" -lt 5 ] || exit 1
  sleep 10
done

zip="$dist/xtstack-$version-macos-$arch.zip"
rm -f "$zip"
ditto -c -k --keepParent "$app" "$zip"

cli_stage=$(mktemp -d)
trap 'rm -rf "$stage" "$cli_stage"' EXIT
mkdir -p "$cli_stage/xtstack-$version-macos-$arch"
cp "$app/Contents/MacOS/xtstack" "$cli_stage/xtstack-$version-macos-$arch/xtstack"
install -m 755 packaging/macos/install.sh "$cli_stage/xtstack-$version-macos-$arch/install.sh"
install -m 644 packaging/macos/README.txt "$cli_stage/xtstack-$version-macos-$arch/README.txt"
cli_tar="$dist/xtstack-$version-macos-$arch-cli.tar.gz"
rm -f "$cli_tar"
tar -C "$cli_stage" -czf "$cli_tar" "xtstack-$version-macos-$arch"
ls -l "$dmg" "$zip" "$cli_tar"
