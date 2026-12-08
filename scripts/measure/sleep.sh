#!/usr/bin/env bash
# Target 11: sleep. After a sleep of at least 5 min, the countdown must
# restart from the full sitting time. Sitless logs one line per
# sleep/wake/lock/unlock with the countdown after it, for example:
#
#   sitless: 2026-12-08 10:00:00 Sleep: countdown stopped
#   sitless: 2026-12-08 10:05:40 Wake: countdown stopped      (still locked)
#   sitless: 2026-12-08 10:05:52 Unlock: next break in 30 min
#
# Steps (the owner runs these; this script never puts the Mac to sleep):
#   1. Start Sitless with scripts/measure/run-app.sh and note the log path.
#   2. Wait until the tray shows a number at least 3 below your sitting
#      time (so a restart is visible), and no break is open.
#   3. Run:  pmset sleepnow
#   4. Leave the Mac asleep for 5 min, then wake and unlock it.
#   5. Run:  scripts/measure/sleep.sh <log> [sitting minutes]   (default 30)
#
# Passes when the last Sleep line is followed, at least 300 s later, by a
# line saying "next break in <sitting minutes> min".
set -euo pipefail
source "$(dirname "$0")/lib.sh"

log="${1:-}"
sitting="${2:-30}"
[[ -f "$log" ]] || { sed -n '2,20p' "$0"; exit 2; }

read -r slept woke after gap <<<"$(awk -v want="$sitting" '
    function secs(d, t,   c) { c = "date -j -f \"%Y-%m-%d %H:%M:%S\" \"" d " " t "\" +%s"; c | getline s; close(c); return s }
    $1 == "sitless:" && $4 == "Sleep:" { sleep_at = secs($2, $3); sleep_t = $3; back = ""; next }
    sleep_at && back == "" && $1 == "sitless:" && / next break in [0-9]+ min/ {
        back = secs($2, $3); back_t = $3
        for (i = 1; i <= NF; i++) if ($i == "in") mins = $(i + 1)
    }
    END {
        if (!sleep_at) { print "none none none 0"; exit }
        if (back == "") { print sleep_t " none none 0"; exit }
        print sleep_t, back_t, mins, back - sleep_at
    }' "$log")"

echo "log lines:"
grep -E 'sitless: .* (Sleep|Wake|Lock|Unlock):' "$log" | tail -6 | sed 's/^/      /'
cmd="pmset sleepnow; 5 min; wake; scripts/measure/sleep.sh $log $sitting"
if [[ "$slept" == none ]]; then
    result FAIL "sleep" "no Sleep line in the log" "countdown restarts at $sitting min after >= 5 min sleep" "$cmd"
    exit 1
fi
measured="slept $slept, countdown back at $woke showing ${after:-?} min after ${gap} s away"
if [[ "$after" == "$sitting" && "$gap" -ge 300 ]]; then
    result PASS "sleep" "$measured" "countdown restarts at $sitting min after >= 5 min sleep" "$cmd"
else
    result FAIL "sleep" "$measured" "countdown restarts at $sitting min after >= 5 min sleep" "$cmd"
    exit 1
fi
