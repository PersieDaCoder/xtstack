#!/bin/bash
# Compares the Rust xtstack with the Blood xtcli on the commands that need no server.
# usage: compare_with_rust.sh RUST_BIN BLOOD_BIN
# Every run gets its own --config-dir and --data-dir in a new temporary folder, so no real account is read.
# Stdout, stderr and the exit code must match byte for byte. Exit 1 when any case differs.
set -u
RUST="${1:?usage: compare_with_rust.sh RUST_BIN BLOOD_BIN}"
BLOOD="${2:?usage: compare_with_rust.sh RUST_BIN BLOOD_BIN}"
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
CFG="$T/config"
DATA="$T/data"
mkdir -p "$CFG" "$DATA"
fails=0
same=0

run_case() {
  local name="$1"; shift
  (cd "$T" && "$RUST" --config-dir "$CFG" --data-dir "$DATA" "$@" >"$T/r.out" 2>"$T/r.err"; echo $? >"$T/r.code")
  (cd "$T" && "$BLOOD" --config-dir "$CFG" --data-dir "$DATA" "$@" >"$T/b.out" 2>"$T/b.err"; echo $? >"$T/b.code")
  if cmp -s "$T/r.out" "$T/b.out" && cmp -s "$T/r.err" "$T/b.err" && cmp -s "$T/r.code" "$T/b.code"; then
    same=$((same+1)); echo "same  $name"
  else
    fails=$((fails+1)); echo "DIFF  $name (exit rust $(cat "$T/r.code") blood $(cat "$T/b.code"))"
  fi
}

run_case "help"                 --help
run_case "version"              --version
run_case "paths"                paths
run_case "paths json"           --json paths
run_case "config show"          config show
run_case "config show json"     --json config show
run_case "auth list"            auth list
run_case "auth list json"       --json auth list
run_case "log"                  log
run_case "log json"             --json log
run_case "log count 5"          log --count 5
run_case "auth help"            auth --help
run_case "item help"            item --help
run_case "pr list help"         pr list --help
run_case "home help"            home --help
run_case "api help"             api --help
run_case "no command"
run_case "unknown command"      bogus
run_case "unknown option"       --bogus paths
run_case "pr list bad status"   pr list --status bogus
run_case "pr list bad status json" --json pr list --status bogus
run_case "completions bash"     completions bash
run_case "completions zsh"      completions zsh
run_case "completions fish"     completions fish
run_case "completions bad"      completions nosuch

echo "same: $same  differ: $fails"
[ "$fails" -eq 0 ]
