#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/common.sh"
arch=${1:-$(uname -m)}
case "$arch" in x86_64|aarch64) triple=$arch-unknown-linux-gnu;; *) echo "unknown architecture $arch" >&2; exit 2;; esac

hide_build_paths
cargo build --release --locked -p xtstack-app -p xtstack-cli --target "$triple"

name="xtstack-$version-linux-$arch"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
top="$stage/$name"
icons="$top/share/icons/hicolor"
mkdir -p "$top/bin" "$top/share/applications" "$top/share/licenses/xtstack" "$icons/256x256/apps" "$icons/512x512/apps" "$icons/scalable/apps"
install -m 755 "$target_dir/$triple/release/xtstack-gui" "$top/bin/xtstack-gui"
install -m 755 "$target_dir/$triple/release/xtstack" "$top/bin/xtstack"
install -m 755 packaging/linux/install.sh "$top/install.sh"
install -m 644 packaging/linux/README.txt "$top/README.txt"
install -m 644 packaging/linux/dev.xtstack.app.desktop "$top/share/applications/dev.xtstack.app.desktop"
install -m 644 packaging/icon/xtstack-256.png "$icons/256x256/apps/dev.xtstack.app.png"
install -m 644 packaging/icon/xtstack-512.png "$icons/512x512/apps/dev.xtstack.app.png"
install -m 644 packaging/icon/xtstack.svg "$icons/scalable/apps/dev.xtstack.app.svg"
install -m 644 assets/fonts/OFL-*.txt assets/icons/LICENSE-*.txt THIRD-PARTY.md "$top/share/licenses/xtstack/"
if command -v desktop-file-validate >/dev/null; then desktop-file-validate "$top/share/applications/dev.xtstack.app.desktop"; fi

out="$dist/$name.tar.gz"
tar -C "$stage" --owner=0 --group=0 -czf "$out" "$name"

case "$arch" in x86_64) nfpm_arch=amd64;; aarch64) nfpm_arch=arm64;; esac
sed -e "s|\${TOP}|$top|g" -e "s|\${VERSION}|$version|g" -e "s|\${NFPM_ARCH}|$nfpm_arch|g" packaging/linux/nfpm.yaml > "$stage/nfpm.yaml"
for format in deb rpm archlinux; do
  case "$format" in archlinux) ext=pkg.tar.zst;; *) ext=$format;; esac
  nfpm package --config "$stage/nfpm.yaml" --packager "$format" --target "$dist/$name.$ext"
done

appdir="$stage/AppDir"
mkdir -p "$appdir/usr"
cp -R "$top/bin" "$top/share" "$appdir/usr/"
cp "$top/share/applications/dev.xtstack.app.desktop" "$appdir/"
cp packaging/icon/xtstack-256.png "$appdir/dev.xtstack.app.png"
ln -s usr/bin/xtstack-gui "$appdir/AppRun"
ARCH="$arch" appimagetool --appimage-extract-and-run --no-appstream --runtime-file "/opt/appimage/runtime-$arch" "$appdir" "$dist/$name.AppImage"
ls -l "$dist/$name".*
