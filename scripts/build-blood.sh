#!/usr/bin/env bash
# Builds each program of packages/. A build leaves the test files out, so it finds what `blood check` does not:
# a program that uses something from a test file.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/blood
for entry in app.main xtcli.main shots.main; do
  blood build "$entry" -o "target/blood/$entry"
done
