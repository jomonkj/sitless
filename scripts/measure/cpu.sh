#!/usr/bin/env bash
# Target 9: CPU while waiting. Runs `top -l <n+1> -s 1 -stats pid,cpu`,
# drops top's first sample (it has no interval to measure), and averages
# the summed %CPU of Sitless and its WebKit helpers over the rest.
#
#   scripts/measure/cpu.sh [samples]     (default 60, one a second)
#
# Run it while the countdown is running and no Sitless window is open
# (not within 2 min of a break). Limit: 0.5% average.
set -euo pipefail
source "$(dirname "$0")/lib.sh"

samples="${1:-60}"
pids="$(sitless_pids)" || exit 2
echo "processes:"
# shellcheck disable=SC2086
describe_pids $pids

raw="$(mktemp "${TMPDIR:-/tmp}/sitless-top.XXXXXX")"
trap 'rm -f "$raw"' EXIT
top -l "$((samples + 1))" -s 1 -stats pid,cpu >"$raw"

read -r avg peak used <<<"$(awk -v pids="$pids" '
    BEGIN { n = split(pids, p, /[ \n]+/); for (i = 1; i <= n; i++) want[p[i]] = 1 }
    /^Processes:/ { s++; next }
    s >= 2 && ($1 in want) { sum[s] += $2 }
    END {
        for (i = 2; i <= s; i++) { total += sum[i]; if (sum[i] > peak) peak = sum[i]; used++ }
        printf "%.3f %.1f %d\n", (used ? total / used : 0), peak, used
    }' "$raw")"

[[ "$used" -gt 0 ]] || die "top gave no samples"
cmd="top -l $((samples + 1)) -s 1 -stats pid,cpu (first sample dropped), pids $(paste -sd, - <<<"$pids")"
measured="${avg}% average over $used s (peak ${peak}%)"
if awk -v a="$avg" 'BEGIN { exit !(a <= 0.5) }'; then
    result PASS "cpu" "$measured" "<= 0.5% average" "$cmd"
else
    result FAIL "cpu" "$measured" "<= 0.5% average" "$cmd"
    exit 1
fi
