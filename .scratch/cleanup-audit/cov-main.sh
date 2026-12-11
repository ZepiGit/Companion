#!/usr/bin/env bash
# Coverage run: root workspace (overlay on one thread) and the app workspace, JSON summaries into $1.
set -u; OUT="$1"; mkdir -p "$OUT"; export CARGO_TERM_COLOR=never
cd "$(dirname "$0")/../.."
{ cargo llvm-cov clean --workspace
  cargo llvm-cov --no-report --locked --no-fail-fast -j 6 -p companion-core -p companion-ipc -p companion-backend -p companion-win
  cargo llvm-cov --no-report --locked --no-fail-fast -j 6 -p companion-overlay -- --test-threads=1
  cargo llvm-cov report --json --summary-only --output-path "$OUT/cov-root.json"
  cargo llvm-cov report --summary-only > "$OUT/cov-root.txt"
} > "$OUT/cov-root.log" 2>&1; echo "root=$?" > "$OUT/cov-status"
( cd crates/companion-app && { cargo llvm-cov clean; cargo llvm-cov --locked -j 6 --json --summary-only --output-path "$OUT/cov-app.json"; } > "$OUT/cov-app.log" 2>&1 ); echo "app=$?" >> "$OUT/cov-status"
echo done >> "$OUT/cov-status"
