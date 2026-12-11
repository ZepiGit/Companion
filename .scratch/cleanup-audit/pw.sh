#!/usr/bin/env bash
# Browser gate of `npm run verify` without the design step, results into $1.
set -u; OUT="$1"; mkdir -p "$OUT"; cd "$(dirname "$0")"; : > "$OUT/pw-status"
run() { local n="$1"; shift; "$@" > "$OUT/pw-$n.log" 2>&1; echo "$n=$?" >> "$OUT/pw-status"; }
[ -d node_modules ] || run npm-ci npm ci
run next-build npm run next:build
run standalone npm run standalone
run test-next npm run test:next
run test-standalone npm run test:standalone
echo done >> "$OUT/pw-status"
