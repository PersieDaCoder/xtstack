#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
bench="$root/scripts/bench"
out="${BENCH_OUT:-$root/docs/benchmark}"
app="${XT_APP:-$root/dist/XTStack.app}"
bin="$app/Contents/MacOS/xtstack-gui"
dmg="${XT_DMG:-$root/dist/xtstack-0.1.1-macos-universal.dmg}"
browser_app="${BROWSER_APP:-/Applications/Helium.app}"
profile="$HOME/.dev-browser/v1/browsers/xtbench"
userdir="$profile/profile"
xtdata="$HOME/.config/xtstack"
tsv="$out/results.tsv"
py() { /usr/bin/python3 -I "$bench/tree.py" "$@"; }
now_ms() { /usr/bin/python3 -I -c 'import time; print(int(time.time() * 1000))'; }
rec() { printf '%s\t%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4" "$5" >> "$tsv"; }
kb() { if [ -e "$1" ]; then du -sk "$1" | cut -f1; else echo 0; fi; }
top_sample() { top -l 2 -s "$1" -n 1000 -stats pid,cpu,threads,mem,command -o cpu > "$2"; }
count() { echo "$1" | wc -w | tr -d ' '; }
fp_rec() {
  local fp
  fp=$(FP_LOG="${FP_DIR:-$out}/fp-$3.tsv" py footprint "${@:4}")
  rec "$1" "$2" "$3" "${fp% *}" bytes
  rec "$1" "$2" "$3_failed" "${fp#* }" count
}
browser_pids() { py marked "$browser_app/" "$userdir"; }
xt_pids() { py marked "$bin" "$bin"; }
browser_stop() {
  dev-browser stop xtbench >/dev/null 2>&1 || true
  until [ -z "$(browser_pids)" ]; do sleep 1; done
}
browser_cache_kb() {
  for d in Cache "Code Cache" GPUCache; do kb "$userdir/Default/$d"; done | awk '{s+=$1} END {print s+0}'
}
ado_step() {
  local tries=0
  until dev-browser -b xtbench --headed -t 150 run "$1" --quiet-page > "$2" 2>&1; do
    tries=$((tries + 1))
    if [ "$tries" -ge 3 ]; then
      return 1
    fi
  done
  ado_retries=$((ado_retries + tries))
}
machine() {
  rec machine 0 chip "$(sysctl -n machdep.cpu.brand_string)" text
  rec machine 0 cores_physical "$(sysctl -n hw.physicalcpu)" count
  rec machine 0 cores_logical "$(sysctl -n hw.logicalcpu)" count
  rec machine 0 ram_bytes "$(sysctl -n hw.memsize)" bytes
  rec machine 0 macos "$(sw_vers -productVersion) $(sw_vers -buildVersion)" text
  rec machine 0 xtstack_version "$(defaults read "$app/Contents/Info" CFBundleShortVersionString)" text
  rec machine 0 browser_version "$(defaults read "$browser_app/Contents/Info" CFBundleShortVersionString)" text
  rec machine 0 browser_name "$(basename "$browser_app" .app)" text
}
disk() {
  rec disk 0 xtstack_app_disk "$(kb "$app")" kb
  rec disk 0 xtstack_app_apparent "$(du -Ask "$app" | cut -f1)" kb
  rec disk 0 xtstack_dmg_download "$(stat -f%z "$dmg")" bytes
  rec disk 0 browser_app_installed "$(kb "$browser_app")" kb
  rec disk 0 xtstack_settings_before "$(kb "$xtdata")" kb
}
baseline() {
  local r tmp used cpu th whole
  for r in $(seq "$1"); do
    tmp="$out/tmp-baseline-$r"; mkdir -p "$tmp"
    used=$(py vmused)
    top_sample 10 "$tmp/idle.txt"
    read -r cpu th whole <<< "$(py top "$tmp/idle.txt")"
    rec baseline "$r" whole_used_bytes "$used" bytes
    rec baseline "$r" whole_cpu_busy_pct "$whole" pct
  done
}
xtstack_run() {
  local r=$1 tmp="$out/tmp-xtstack-$1" t0 t1 pid pids used cpu th whole bi bo job
  mkdir -p "$tmp"
  FP_DIR="$tmp"
  if [ -n "$(xt_pids)" ]; then echo "XTStack is already running; quit it first" >&2; return 1; fi
  rec xtstack "$r" settings_before_kb "$(kb "$xtdata")" kb
  used=$(py vmused)
  t0=$(now_ms)
  open -n "$app" --args --demo
  t1=$(/usr/bin/osascript -l JavaScript "$bench/wait-window.js")
  if [ "$t1" -lt 0 ]; then echo "no XTStack window appeared" >&2; return 1; fi
  rec xtstack "$r" window_ms $((t1 - t0)) ms
  rec xtstack "$r" whole_used_before_bytes "$used" bytes
  pids=$(xt_pids)
  rec xtstack "$r" processes "$(count "$pids")" count
  fp_rec xtstack "$r" footprint_start $pids
  top_sample 10 "$tmp/idle.txt"
  pids=$(xt_pids)
  read -r cpu th whole <<< "$(py top "$tmp/idle.txt" $pids)"
  rec xtstack "$r" cpu_idle_pct "$cpu" pct
  rec xtstack "$r" threads_idle "$th" count
  rec xtstack "$r" whole_cpu_busy_idle_pct "$whole" pct
  fp_rec xtstack "$r" footprint_idle $pids
  rec xtstack "$r" whole_used_idle_bytes "$(py vmused)" bytes
  top_sample 8 "$tmp/top-use.txt" &
  job=$!
  rec xtstack "$r" flow_ms "$(/usr/bin/osascript -l JavaScript "$bench/use-xtstack.js")" ms
  wait "$job"
  pids=$(xt_pids)
  read -r cpu th whole <<< "$(py top "$tmp/top-use.txt" $pids)"
  rec xtstack "$r" cpu_use_pct "$cpu" pct
  rec xtstack "$r" threads_use "$th" count
  rec xtstack "$r" whole_cpu_busy_use_pct "$whole" pct
  fp_rec xtstack "$r" footprint_after_use $pids
  rec xtstack "$r" whole_used_after_use_bytes "$(py vmused)" bytes
  read -r bi bo <<< "$(py net $pids)"
  rec xtstack "$r" network_in_bytes "$bi" bytes
  rec xtstack "$r" network_out_bytes "$bo" bytes
  rec xtstack "$r" settings_after_kb "$(kb "$xtdata")" kb
  kill $pids
  until [ -z "$(xt_pids)" ]; do sleep 1; done
}
browser_blank_run() {
  local r=$1 tmp="$out/tmp-browser-blank-$1" t0 ready bi bo cpu th whole pids
  mkdir -p "$tmp"
  FP_DIR="$tmp"
  browser_stop
  rm -rf "$profile"
  t0=$(now_ms)
  dev-browser -b xtbench --headed -t 150 run "$bench/browser-blank.js" --quiet-page > "$tmp/blank.txt" 2>&1
  ready=$(awk '/^ready /{print $2}' "$tmp/blank.txt")
  pids=$(browser_pids)
  read -r bi bo <<< "$(py net $pids)"
  rec browser-blank "$r" blank_ready_ms $((ready - t0)) ms
  rec browser-blank "$r" processes_start "$(count "$pids")" count
  fp_rec browser-blank "$r" footprint_start $pids
  rec browser-blank "$r" network_in_bytes "$bi" bytes
  top_sample 10 "$tmp/idle.txt"
  pids=$(browser_pids)
  read -r cpu th whole <<< "$(py top "$tmp/idle.txt" $pids)"
  rec browser-blank "$r" cpu_idle_pct "$cpu" pct
  rec browser-blank "$r" threads_idle "$th" count
  rec browser-blank "$r" whole_cpu_busy_idle_pct "$whole" pct
  fp_rec browser-blank "$r" footprint_idle $pids
  rec browser-blank "$r" whole_used_idle_bytes "$(py vmused)" bytes
  rec browser-blank "$r" profile_kb "$(kb "$profile")" kb
  rec browser-blank "$r" cache_kb "$(browser_cache_kb)" kb
  browser_stop
}
browser_ado_run() {
  local r=$1 tmp="$out/tmp-browser-ado-$1" t0 ready usable rows bi bo bi2 bo2 cpu th whole pids job
  mkdir -p "$tmp"
  FP_DIR="$tmp"
  ado_retries=0
  browser_stop
  rm -rf "$profile"
  t0=$(now_ms)
  dev-browser -b xtbench --headed -t 150 run "$bench/browser-blank.js" --quiet-page > "$tmp/blank.txt" 2>&1
  ready=$(awk '/^ready /{print $2}' "$tmp/blank.txt")
  pids=$(browser_pids)
  read -r bi bo <<< "$(py net $pids)"
  rec browser-ado "$r" blank_ready_ms $((ready - t0)) ms
  ado_step "$bench/browser-list.js" "$tmp/list.txt"
  usable=$(awk '/^usable /{print $2}' "$tmp/list.txt")
  rows=$(awk '/^rows /{print $2}' "$tmp/list.txt")
  pids=$(browser_pids)
  read -r bi2 bo2 <<< "$(py net $pids)"
  rec browser-ado "$r" usable_ms $((usable - t0)) ms
  rec browser-ado "$r" list_rows "$rows" count
  rec browser-ado "$r" first_load_network_in_bytes $((bi2 - bi)) bytes
  rec browser-ado "$r" first_load_network_out_bytes $((bo2 - bo)) bytes
  rec browser-ado "$r" processes_start "$(count "$pids")" count
  fp_rec browser-ado "$r" footprint_start $pids
  top_sample 10 "$tmp/idle.txt"
  pids=$(browser_pids)
  read -r cpu th whole <<< "$(py top "$tmp/idle.txt" $pids)"
  rec browser-ado "$r" cpu_idle_pct "$cpu" pct
  rec browser-ado "$r" threads_idle "$th" count
  rec browser-ado "$r" whole_cpu_busy_idle_pct "$whole" pct
  fp_rec browser-ado "$r" footprint_idle $pids
  rec browser-ado "$r" whole_used_idle_bytes "$(py vmused)" bytes
  ado_step "$bench/browser-use.js" "$tmp/use.txt"
  fp_rec browser-ado "$r" footprint_after_use $(browser_pids)
  rec browser-ado "$r" whole_used_after_use_bytes "$(py vmused)" bytes
  ado_step "$bench/browser-scroll-prep.js" "$tmp/prep.txt"
  top_sample 6 "$tmp/top-scroll.txt" &
  job=$!
  dev-browser -b xtbench --headed -t 150 run "$bench/browser-scroll.js" --quiet-page > "$tmp/scroll.txt" 2>&1
  wait "$job"
  pids=$(browser_pids)
  read -r cpu th whole <<< "$(py top "$tmp/top-scroll.txt" $pids)"
  rec browser-ado "$r" cpu_scroll_pct "$cpu" pct
  rec browser-ado "$r" threads_scroll "$th" count
  rec browser-ado "$r" whole_cpu_busy_scroll_pct "$whole" pct
  rec browser-ado "$r" wheels "$(awk '$1=="wheels"{print $2}' "$tmp/scroll.txt")" count
  rec browser-ado "$r" scrolled_px "$(awk '$1=="scrolled_px"{print $2}' "$tmp/scroll.txt")" px
  rec browser-ado "$r" scroll_range_px "$(awk '$1=="scroll_range_px"{print $2}' "$tmp/scroll.txt")" px
  rec browser-ado "$r" frames_scroll "$(awk '$1=="frames"{print $2}' "$tmp/scroll.txt")" count
  rec browser-ado "$r" frame_median_ms "$(awk '$1=="frame_median_ms"{print $2}' "$tmp/scroll.txt")" ms
  rec browser-ado "$r" frame_p95_ms "$(awk '$1=="frame_p95_ms"{print $2}' "$tmp/scroll.txt")" ms
  rec browser-ado "$r" frames_over_33ms "$(awk '$1=="frame_over_33ms"{print $2}' "$tmp/scroll.txt")" count
  fp_rec browser-ado "$r" footprint_after_scroll $(browser_pids)
  rec browser-ado "$r" whole_used_after_scroll_bytes "$(py vmused)" bytes
  rec browser-ado "$r" profile_kb_after_use "$(kb "$profile")" kb
  rec browser-ado "$r" cache_kb_after_use "$(browser_cache_kb)" kb
  rec browser-ado "$r" page_load_retries "$ado_retries" count
  browser_stop
}
usage() { echo "usage: scripts/benchmark.sh machine|disk|baseline|xtstack|browser-blank|browser-ado|browser-ado-run N|summary|all [runs]" >&2; exit 2; }
mkdir -p "$out"
touch "$tsv"
cmd=${1:-}
runs=${2:-5}
case "$cmd" in
  machine) machine ;;
  disk) disk ;;
  baseline) baseline "$runs" ;;
  xtstack) for r in $(seq "$runs"); do xtstack_run "$r"; done ;;
  browser-blank) for r in $(seq "$runs"); do browser_blank_run "$r"; done ;;
  browser-ado) for r in $(seq "$runs"); do browser_ado_run "$r"; done ;;
  browser-ado-run) browser_ado_run "$runs" ;;
  summary) py summary "$tsv" ;;
  all)
    machine; disk; baseline "$runs"
    for r in $(seq "$runs"); do xtstack_run "$r"; done
    for r in $(seq "$runs"); do browser_blank_run "$r"; done
    for r in $(seq "$runs"); do browser_ado_run "$r"; done
    py summary "$tsv" ;;
  *) usage ;;
esac
