#!/usr/bin/env bash
# Target 10: timer accuracy. Reads the break-start lines Sitless logs:
#
#   sitless: 2026-12-08 10:30:00 break-start scheduled offset=+0.300s due_ms=... at_ms=...
#
# `offset` is the wall-clock time between when the sitting countdown was due
# (fixed when that countdown started) and when the break opened. Every
# `scheduled` break must be within +-5 s. `held` breaks (a meeting or
# full-screen app was in front when due) and `on-demand` breaks (Take a
# break now) are listed but not judged.
#
#   scripts/measure/timer.sh <log from run-app.sh> [hours]   (default 8)
set -euo pipefail
source "$(dirname "$0")/lib.sh"

log="${1:-}"
hours="${2:-8}"
[[ -f "$log" ]] || die "usage: $0 <log from run-app.sh> [hours]"

started="$(sed -n 's/^measure: started \([0-9]*\) .*/\1/p' "$log" | tail -1)"
[[ -n "$started" ]] || die "$log has no 'measure: started' line; start Sitless with run-app.sh"
span=$(($(stat -f %m "$log") - started))

echo "break starts:"
grep 'sitless: .* break-start ' "$log" | sed 's/^sitless: /      /' || true

read -r scheduled bad worst held demand <<<"$(awk '
    / break-start scheduled / {
        n++
        for (i = 1; i <= NF; i++) if ($i ~ /^offset=/) { v = $i; sub(/^offset=/, "", v); sub(/s$/, "", v); v += 0 }
        a = v < 0 ? -v : v
        if (a > 5) bad++
        if (a > worst) worst = a
    }
    / break-start held / { held++ }
    / break-start on-demand / { demand++ }
    END { printf "%d %d %.3f %d %d\n", n, bad, worst, held, demand }' "$log")"

cmd="scripts/measure/timer.sh $log $hours  (grep 'break-start' in the log)"
measured="$scheduled scheduled breaks in $(printf '%.1f' "$(bc -l <<<"$span/3600")") h, worst offset ${worst} s, $bad outside +-5 s ($held held by an app, $demand on demand, not judged)"
if [[ $span -lt $((hours * 3600)) ]]; then
    result FAIL "timer accuracy" "run too short: $measured" "$hours h run, every break within +-5 s" "$cmd"
    exit 1
elif [[ $scheduled -gt 0 && $bad -eq 0 ]]; then
    result PASS "timer accuracy" "$measured" "every break within +-5 s" "$cmd"
else
    result FAIL "timer accuracy" "$measured" "every break within +-5 s" "$cmd"
    exit 1
fi
