# Shared helpers for the measurement scripts. Source it; do not run it.
# shellcheck shell=bash

MEASURE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck disable=SC2034  # used by size.sh
REPO_ROOT="$(cd "$MEASURE_DIR/../.." && pwd)"
HELPER_DIR="${TMPDIR:-/tmp}/sitless-measure"
RESPONSIBLE="$HELPER_DIR/responsible"

# Print the result line every script ends with.
#   result PASS|FAIL <target> <measured> <limit> <command>
result() {
    printf '%s  %s: %s (target %s)\n      command: %s\n' "$1" "$2" "$3" "$4" "$5"
}

die() {
    echo "error: $*" >&2
    exit 2
}

# The Sitless main process: $SITLESS_PID, or the running "sitless" binary.
sitless_main_pid() {
    if [[ -n "${SITLESS_PID:-}" ]]; then
        echo "$SITLESS_PID"
        return
    fi
    local pids
    pids="$(pgrep -ix sitless || true)"
    [[ -n "$pids" ]] || die "Sitless is not running (start it with scripts/measure/run-app.sh)"
    [[ "$(wc -l <<<"$pids")" -eq 1 ]] || die "more than one Sitless is running ($pids); set SITLESS_PID"
    echo "$pids"
}

build_responsible() {
    [[ -x "$RESPONSIBLE" && "$RESPONSIBLE" -nt "$MEASURE_DIR/responsible.c" ]] && return
    mkdir -p "$HELPER_DIR"
    command -v cc >/dev/null || die "cc not found; install the Command Line Tools (xcode-select --install)"
    cc -O2 -o "$RESPONSIBLE" "$MEASURE_DIR/responsible.c" || die "could not build $RESPONSIBLE"
}

# The main pid plus every WebKit helper it is responsible for, one per line.
sitless_pids() {
    local main helpers
    main="$(sitless_main_pid)" || exit 2
    echo "$main"
    build_responsible
    helpers="$(pgrep -f 'com\.apple\.WebKit\.' || true)"
    [[ -z "$helpers" ]] && return
    # shellcheck disable=SC2086
    "$RESPONSIBLE" $helpers | awk -v m="$main" '$2 == m && $1 != m { print $1 }'
}

# "pid name" for each pid, for the report.
describe_pids() {
    local pid
    for pid in "$@"; do
        printf '      %s %s\n' "$pid" "$(ps -o comm= -p "$pid" 2>/dev/null | sed 's#.*/##')"
    done
}
