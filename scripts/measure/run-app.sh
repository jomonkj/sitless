#!/usr/bin/env bash
# Start Sitless in the background with its log going to a file, so the
# timer and sleep checks can read the `sitless:` lines.
#
#   scripts/measure/run-app.sh [--scratch] [--app /Applications/Sitless.app] [--log FILE]
#
#   --scratch  use a new empty data folder (SITLESS_DATA_DIR) with the first
#              run done, updates off and start at login off; your real
#              settings and history are not touched. Use it for privacy.sh.
#
# Start at login is never changed by a measurement run (SITLESS_NO_AUTOSTART=1).
# Prints the PID; stop it with: kill <PID>
set -euo pipefail
source "$(dirname "$0")/lib.sh"

app="/Applications/Sitless.app"
log=""
scratch=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --scratch) scratch=1 ;;
        --app) app="$2"; shift ;;
        --log) log="$2"; shift ;;
        -h|--help) sed -n '2,12p' "$0"; exit 0 ;;
        *) die "unknown option $1" ;;
    esac
    shift
done

bin="$(find "$app/Contents/MacOS" -maxdepth 1 -type f -perm +111 | head -1)"
[[ -n "$bin" ]] || die "no app binary in $app/Contents/MacOS"
if pgrep -ix sitless >/dev/null; then
    die "Sitless is already running (pid $(pgrep -ix sitless | tr '\n' ' ')); quit it first"
fi

stamp="$(date +%Y%m%d-%H%M%S)"
[[ -n "$log" ]] || log="$HOME/sitless-measure-$stamp.log"

env_args=(SITLESS_NO_AUTOSTART=1)
if [[ $scratch -eq 1 ]]; then
    data="$(mktemp -d "${TMPDIR:-/tmp}/sitless-measure-data.XXXXXX")"
    printf '{"schema_version":2,"days":{},"first_run_done":true}\n' >"$data/data.json"
    printf '[general]\ncheck_for_updates = false\nstart_at_login = false\n' >"$data/config.toml"
    env_args+=("SITLESS_DATA_DIR=$data")
fi

{
    echo "measure: started $(date +%s) $(date '+%Y-%m-%d %H:%M:%S') app=$bin scratch=$scratch"
    [[ $scratch -eq 1 ]] && echo "measure: data dir $data"
} >>"$log"

nohup env "${env_args[@]}" "$bin" >>"$log" 2>&1 &
pid=$!
echo "Sitless started: pid $pid"
echo "log: $log"
[[ $scratch -eq 1 ]] && echo "data dir: $data (delete it when done)"
echo "stop it with: kill $pid"
