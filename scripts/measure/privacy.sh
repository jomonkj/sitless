#!/usr/bin/env bash
# Target 14: privacy. With updates off, Sitless and its WebKit helpers open
# no network connection. Runs `nettop -n -L <seconds> -s 1` over all
# processes, keeps every flow (tcp/udp socket) that belongs to Sitless or a
# WebKit helper it is responsible for (the helper list is refreshed every
# 2 s, so windows opened during the run count), and expects none.
#
#   scripts/measure/privacy.sh [seconds]    (default 3600)
#
# Start Sitless with updates off first: scripts/measure/run-app.sh --scratch
set -euo pipefail
source "$(dirname "$0")/lib.sh"

secs="${1:-3600}"
main="$(sitless_main_pid)" || exit 2

# Is the update check off? Read the config the running app uses.
data="$(ps eww -o command= -p "$main" | tr ' ' '\n' | sed -n 's/^SITLESS_DATA_DIR=//p' | head -1)"
[[ -n "$data" ]] || data="$HOME/Library/Application Support/app.sitless.desktop"
updates="$(sed -n 's/^check_for_updates *= *\([a-z]*\).*/\1/p' "$data/config.toml" 2>/dev/null | head -1)"
echo "config: $data/config.toml check_for_updates=${updates:-true (default)}"
[[ "$updates" == false ]] || echo "warning: updates are on; the target needs them off (run-app.sh --scratch)"

work="$(mktemp -d "${TMPDIR:-/tmp}/sitless-nettop.XXXXXX")"
trap 'kill "$watcher" 2>/dev/null || true; rm -rf "$work"' EXIT

# Keep a list of every pid that was Sitless or one of its helpers.
( while kill -0 "$main" 2>/dev/null; do sitless_pids >>"$work/pids" 2>/dev/null || true; sleep 2; done ) &
watcher=$!
disown "$watcher"

echo "watching for $secs s..."
# Process lines look like "time,name.pid,..."; flow lines like
# "time,tcp4 a:p<->b:p,iface,state,...". Tag each flow with its process pid.
nettop -n -L "$secs" -s 1 2>/dev/null | awk -F, '
    $2 ~ /^(tcp|udp)[46] / { if (pid != "") print pid "," $2; next }
    $2 ~ /\.[0-9]+$/ { n = split($2, a, "."); pid = a[n] }' >"$work/flows"
kill "$watcher" 2>/dev/null || true
sitless_pids >>"$work/pids" 2>/dev/null || true

sort -u "$work/pids" >"$work/pids.sorted"
awk -F, 'NR == FNR { want[$1] = 1; next } ($1 in want) { print }' \
    "$work/pids.sorted" "$work/flows" | sort -u >"$work/ours"
count="$(wc -l <"$work/ours" | tr -d ' ')"

echo "pids watched: $(tr '\n' ' ' <"$work/pids.sorted")"
[[ "$count" -eq 0 ]] || { echo "connections:"; sed 's/^/      /' "$work/ours"; }
cmd="nettop -n -L $secs -s 1, flows of pids $(tr '\n' ',' <"$work/pids.sorted" | sed 's/,$//')"
if [[ "$count" -eq 0 ]]; then
    result PASS "privacy" "0 connections in $secs s" "0 connections" "$cmd"
else
    result FAIL "privacy" "$count connections in $secs s" "0 connections" "$cmd"
    exit 1
fi
