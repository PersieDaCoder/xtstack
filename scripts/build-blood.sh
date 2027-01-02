#!/usr/bin/env bash
# Builds the programs of packages/ that the given files are part of, or all of them without files. A build leaves the test
# files out, so it finds what `blood check` does not: a program that uses something from a test file.
set -euo pipefail
cd "$(dirname "$0")/.."

app=0 cli=0 shots=0
[ $# -gt 0 ] || set -- workspace.blood
for file in "$@"; do
  case "$file" in
    *_tests.blood | packages/checks/*) ;; # In no program, or built by the rule check.
    packages/app/*) app=1 ;;
    packages/xtcli/*) cli=1 ;;
    packages/shots/*) shots=1 ;;
    packages/gui/* | packages/kit/*) app=1 shots=1 ;;
    packages/github/* | packages/gitlab/* | packages/jira/* | packages/services/*) app=1 cli=1 ;;
    *) app=1 cli=1 shots=1 ;;
  esac
done

mkdir -p target/blood
build() { blood build "$1.main" -o "target/blood/$1.main"; }
[ $app = 0 ] || build app
[ $cli = 0 ] || build xtcli
[ $shots = 0 ] || build shots
