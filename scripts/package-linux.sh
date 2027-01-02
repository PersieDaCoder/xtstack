#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/common.sh"
arch=$(uname -m)
case "$arch" in x86_64) nfpm_arch=amd64;; aarch64) nfpm_arch=arm64;; *) echo "unknown architecture $arch" >&2; exit 2;; esac

release_build app.main "$build_dir/xtstack-gui"
release_build xtcli.main "$build_dir/xtstack"
strip "$build_dir/xtstack-gui" "$build_dir/xtstack"

name="xtstack-$version-linux-$arch"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
top="$stage/$name"
icons="$top/share/icons/hicolor"
mkdir -p "$top/bin" "$top/lib/xtstack/fonts" "$top/share/applications" "$top/share/licenses/xtstack" "$icons/256x256/apps" "$icons/512x512/apps" "$icons/scalable/apps"
# The app finds its fonts next to the program that the link names.
install -m 755 "$build_dir/xtstack-gui" "$top/lib/xtstack/xtstack-gui"
install -m 644 packages/kit/fonts/*.ttf "$top/lib/xtstack/fonts/"
ln -s ../lib/xtstack/xtstack-gui "$top/bin/xtstack-gui"
install -m 755 "$build_dir/xtstack" "$top/bin/xtstack"
install -m 755 packaging/linux/install.sh "$top/install.sh"
install -m 644 packaging/linux/README.txt "$top/README.txt"
install -m 644 packaging/linux/dev.xtstack.app.desktop "$top/share/applications/dev.xtstack.app.desktop"
install -m 644 packaging/icon/xtstack-256.png "$icons/256x256/apps/dev.xtstack.app.png"
install -m 644 packaging/icon/xtstack-512.png "$icons/512x512/apps/dev.xtstack.app.png"
install -m 644 packaging/icon/xtstack.svg "$icons/scalable/apps/dev.xtstack.app.svg"
install -m 644 packages/kit/fonts/OFL-*.txt packaging/licenses/* THIRD-PARTY.md "$top/share/licenses/xtstack/"
if command -v desktop-file-validate >/dev/null; then desktop-file-validate "$top/share/applications/dev.xtstack.app.desktop"; fi

out="$dist/$name.tar.gz"
tar -C "$stage" --owner=0 --group=0 -czf "$out" "$name"

sed -e "s|\${TOP}|$top|g" -e "s|\${VERSION}|$version|g" -e "s|\${NFPM_ARCH}|$nfpm_arch|g" packaging/linux/nfpm.yaml > "$stage/nfpm.yaml"
for format in deb rpm archlinux; do
  case "$format" in archlinux) ext=pkg.tar.zst;; *) ext=$format;; esac
  nfpm package --config "$stage/nfpm.yaml" --packager "$format" --target "$dist/$name.$ext"
done

appdir="$stage/AppDir"
mkdir -p "$appdir/usr"
cp -R "$top/bin" "$top/lib" "$top/share" "$appdir/usr/"
cp "$top/share/applications/dev.xtstack.app.desktop" "$appdir/"
cp packaging/icon/xtstack-256.png "$appdir/dev.xtstack.app.png"
ln -s usr/lib/xtstack/xtstack-gui "$appdir/AppRun"
ARCH="$arch" appimagetool --appimage-extract-and-run --no-appstream --runtime-file "/opt/appimage/runtime-$arch" "$appdir" "$dist/$name.AppImage"
ls -l "$dist/$name".*
