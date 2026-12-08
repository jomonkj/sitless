#!/usr/bin/env bash
# Target 8: memory. Sums `footprint` over the Sitless process and every
# WebKit helper (WebContent, Networking, GPU) it is responsible for.
#
#   scripts/measure/memory.sh
#
# Run it after Sitless has sat in the tray for 1 h (spec target 8).
# Limit: 80 MB, read as 80,000,000 bytes (stricter than 80 MiB).
set -euo pipefail
source "$(dirname "$0")/lib.sh"

limit=80000000
pids="$(sitless_pids)" || exit 2
total=0
echo "processes:"
for pid in $pids; do
    bytes="$(footprint -p "$pid" --noCategories -f bytes 2>/dev/null |
        sed -n 's/.*Footprint: \([0-9]*\) B.*/\1/p' | head -1)"
    [[ -n "$bytes" ]] || die "footprint gave no number for pid $pid"
    printf '      %-7s %-40s %8.1f MB\n' "$pid" \
        "$(ps -o comm= -p "$pid" | sed 's#.*/##')" "$(bc -l <<<"$bytes/1000000")"
    total=$((total + bytes))
done

cmd="footprint -p <pid> --noCategories -f bytes, for pids $(paste -sd, - <<<"$pids")"
mb="$(printf '%.1f MB' "$(bc -l <<<"$total/1000000")")"
if [[ $total -le $limit ]]; then
    result PASS "memory" "$mb" "<= 80 MB" "$cmd"
else
    result FAIL "memory" "$mb" "<= 80 MB" "$cmd"
    exit 1
fi
