#!/usr/bin/env bash
# Target 12: installer size. `du -h` on the .dmg; the check uses the exact
# byte count against 15 MB, read as 15,000,000 bytes (stricter than 15 MiB).
#
#   scripts/measure/size.sh [path/to/Sitless.dmg]
#
# Without a path it uses the newest .dmg under target/release/bundle/dmg
# (from: bun tauri build --bundles dmg).
set -euo pipefail
source "$(dirname "$0")/lib.sh"

dmg="${1:-}"
if [[ -z "$dmg" ]]; then
    target="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"
    # shellcheck disable=SC2012
    dmg="$(ls -t "$target"/release/bundle/dmg/*.dmg 2>/dev/null | head -1 || true)"
fi
[[ -f "$dmg" ]] || die "no .dmg found; build one with: bun tauri build --bundles dmg"

du -h "$dmg"
bytes="$(stat -f %z "$dmg")"
measured="$(du -h "$dmg" | cut -f1) ($bytes bytes)"
if [[ $bytes -le 15000000 ]]; then
    result PASS "installer size" "$measured" "<= 15 MB" "du -h $dmg"
else
    result FAIL "installer size" "$measured" "<= 15 MB" "du -h $dmg"
    exit 1
fi
