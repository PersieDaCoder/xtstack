#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/common.sh"
usage="linux-docker.sh test | package [x86_64|aarch64] | shell COMMAND..."
image=xtstack-linux-build
job=${1:-}
[ -n "$job" ] || { echo "$usage" >&2; exit 2; }
shift
case "$job" in
  test) run=(cargo test --workspace --locked);;
  package) run=(scripts/package-linux.sh "$@");;
  shell) run=("$@");;
  *) echo "$usage" >&2; exit 2;;
esac
docker build -q -t "$image" packaging/linux >/dev/null
docker run --rm --init \
  -v "$root:/src:ro" -v "$dist:/dist" \
  -v xtstack-linux-target:/target \
  -v xtstack-linux-registry:/usr/local/cargo/registry -v xtstack-linux-git:/usr/local/cargo/git \
  -e DIST=/dist -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-6}" -e CARGO_PROFILE_DEV_DEBUG=0 -e CARGO_PROFILE_TEST_DEBUG=0 -e CARGO_INCREMENTAL=0 -e RUNE_CREDENTIALS \
  "$image" "${run[@]}"
