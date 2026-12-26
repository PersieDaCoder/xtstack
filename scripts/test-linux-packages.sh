#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/common.sh"
arch=${1:-x86_64}
case "$arch" in x86_64) platform=linux/amd64;; aarch64) platform=linux/arm64;; *) echo "unknown architecture $arch" >&2; exit 2;; esac
base="xtstack-$version-linux-$arch"
check='xtstack-gui --paths >/dev/null && xtstack --paths >/dev/null && xtstack --help >/dev/null && ! ldd "$(command -v xtstack-gui)" | grep -q "not found" && ! ldd "$(command -v xtstack)" | grep -q "not found" && echo ok'

run() {
  local image=$1 script=$2
  printf '%-28s ' "$image"
  docker run --rm --platform "$platform" -v "$dist:/dist:ro" "$image" sh -ec "$script" 2>/tmp/xtstack-pkg.log | tail -1 || { tail -20 /tmp/xtstack-pkg.log; return 1; }
}

for image in ubuntu:22.04 ubuntu:24.04 debian:12; do
  run "$image" "apt-get update >/dev/null && DEBIAN_FRONTEND=noninteractive apt-get install -y /dist/$base.deb >/dev/null && $check"
done
run fedora:latest "dnf install -y /dist/$base.rpm >/dev/null && $check"
run opensuse/tumbleweed "zypper -n --no-gpg-checks install /dist/$base.rpm >/dev/null && $check"
if [ "$arch" = x86_64 ]; then
  run archlinux:latest "pacman -Syu --noconfirm --disable-sandbox >/dev/null && pacman -U --noconfirm --disable-sandbox /dist/$base.pkg.tar.zst >/dev/null && $check"
fi
