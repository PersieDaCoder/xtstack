#!/usr/bin/env bash
# Runs the tests next to the given files of packages/, or all tests without files. The tests of other packages that also
# reach these files run in CI.
set -euo pipefail
cd "$(dirname "$0")/.."

targets=()
for file in "$@"; do
  case "$file" in
    workspace.blood | package.lock) exec blood test --timeout 500 ;; # Each package depends on these.
    packages/*/package.blood) targets+=("$(dirname "$file")") ;;
    *.blood) targets+=("$file") ;;
    packages/*) rest=${file#packages/}; targets+=("packages/${rest%%/*}") ;; # A font or C code: the tests of its package.
  esac
done

said=$(mktemp)
trap 'rm -f "$said"' EXIT
blood test --timeout 500 ${targets[@]+"${targets[@]}"} 2>&1 | tee "$said" || {
  # Blood ends with an error when a file has no test near it.
  grep -q '^refused : no matching tests' "$said" || exit 1
}
