#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/common.sh"
usage="linux-docker.sh test | smoke | package | shell COMMAND...   (ARCH=x86_64 or aarch64; the default is that of this computer)"
case "${1:-}" in
  test) run="blood check && blood test --timeout 900";;
  smoke) run="scripts/smoke-linux.sh";;
  package) run="scripts/package-linux.sh";;
  shell) shift; run="$*";;
  *) echo "$usage" >&2; exit 2;;
esac
case "${ARCH:-$(uname -m)}" in
  x86_64) arch=x86_64 platform=linux/amd64;;
  aarch64 | arm64) arch=aarch64 platform=linux/arm64;;
  *) echo "unknown architecture $ARCH" >&2; exit 2;;
esac
image=xtstack-linux-build:$arch
docker build -q --platform "$platform" -t "$image" -f packaging/linux/Dockerfile . >/dev/null
# The user of the image writes the packages, and is not the user of this computer.
chmod a+rwx "$dist"
# The source is copied, so the build leaves nothing in it.
docker run --rm --init --platform "$platform" -v "$root:/repo:ro" -v "$dist:/dist" -v "xtstack-blood-cache-$arch:/home/build/.cache" -e DIST=/dist \
  "$image" bash -ec "(cd /repo && tar -cf - workspace.blood package.lock THIRD-PARTY.md packages scripts packaging) | tar -xf -; $run"
