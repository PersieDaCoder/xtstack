#!/usr/bin/env bash
# Installs the Blood version of workspace.blood in the folder DEST and prints the folder with the program. For CI and the
# Linux image; on your own computer, use the installer of Blood.
# usage: install-blood.sh DEST [VERSION]
set -euo pipefail
dest=${1:?usage: install-blood.sh DEST [VERSION]}
version=${2:-$(sed -n 's/^ *toolchain: "\(.*\)"/\1/p' "$(dirname "$0")/../workspace.blood")}

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) file=linux-x86_64.tar.gz;;
  Linux-aarch64) file=linux-arm64.tar.gz;;
  Darwin-arm64) file=macos-arm64.tar.gz;;
  MINGW*-x86_64 | MSYS*-x86_64) file=windows-x86_64.zip;;
  *) echo "no Blood for $(uname -s) $(uname -m)" >&2; exit 2;;
esac
# The checksums are here, so a changed download stops the build. Change them with the toolchain version.
case "$version-$file" in
  0.0.30-linux-x86_64.tar.gz) sum=634709a5df3dcea0b6922ad6d48c426cfe92987f1457c4a13e678ab4915cf1ab;;
  0.0.30-linux-arm64.tar.gz) sum=db755c912a1de54152ba1cb7bebcc0cf7266356416df4f29e650df3bae96a387;;
  0.0.30-macos-arm64.tar.gz) sum=302e8fa1c7cdf15822870f8c4577eb7fd1f4796f06beedba6f545f2ac55007ed;;
  0.0.30-windows-x86_64.zip) sum=cd2afe5aeeb4a63d72cf7800b27bb349a99b069ddbae7592852778dbf9fddbec;;
  *) echo "no checksum for Blood $version ($file) in $0" >&2; exit 2;;
esac

mkdir -p "$dest"
name="blood-$version-$file"
curl --fail --location --silent --show-error --retry 3 -o "$dest/$name" "https://github.com/anomalyco/blood/releases/download/v$version/$name"
if command -v sha256sum >/dev/null; then got=$(sha256sum "$dest/$name"); else got=$(shasum -a 256 "$dest/$name"); fi
[ "${got%% *}" = "$sum" ] || { echo "wrong checksum of $name: ${got%% *}" >&2; exit 1; }
case "$file" in
  # Git Bash can have no unzip, and its own tar does not read zip files. The tar of Windows does.
  *.zip) "$(cygpath -u "$SYSTEMROOT")/System32/tar.exe" -xf "$(cygpath -w "$dest/$name")" -C "$(cygpath -w "$dest")";;
  *) tar -xzf "$dest/$name" -C "$dest";;
esac
rm "$dest/$name"
if [ -d "$dest/bin" ]; then echo "$dest/bin"; else echo "$dest"; fi
