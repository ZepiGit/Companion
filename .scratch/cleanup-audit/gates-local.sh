#!/usr/bin/env bash
# Local Windows gate runner for the cleanup work: same stages as scripts/gates.sh rust
# plus companion-win, with the overlay tests on one thread (parallel runs crash sporadically).
# Usage: gates-local.sh <outdir> [stage...]   stages: fmt clippy test-root test-overlay app node list
set -u
OUT="$1"; shift; mkdir -p "$OUT"; : > "$OUT/status"
export CARGO_TERM_COLOR=never
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"; cd "$ROOT"
STAGES=("$@"); [ ${#STAGES[@]} -eq 0 ] && STAGES=(fmt clippy test-root test-overlay app node list)
run() { local name="$1"; shift; local t0=$SECONDS; "$@" > "$OUT/$name.log" 2>&1; echo "$name=$? ($((SECONDS-t0))s)" >> "$OUT/status"; }
for s in "${STAGES[@]}"; do case "$s" in
  fmt) run fmt cargo fmt --all -- --check ;;
  clippy) run clippy-root cargo clippy --locked --workspace --all-targets --all-features -- -D warnings ;;
  test-root) run test-root cargo test --locked -p companion-core -p companion-ipc -p companion-backend -p companion-win ;;
  test-overlay) run test-overlay cargo test --locked -p companion-overlay -- --test-threads=1 ;;
  app) run app-fmt "$BASH" -c 'cd crates/companion-app && cargo fmt --check'
       run app-clippy "$BASH" -c 'cd crates/companion-app && cargo clippy --locked --all-targets -- -D warnings'
       run app-test "$BASH" -c 'cd crates/companion-app && cargo test --locked' ;;
  node) run node npm test ;;
  list) run list-root "$BASH" -c 'cargo test --locked --workspace -- --list 2>/dev/null | grep -c ": test$"'
        run list-app "$BASH" -c 'cd crates/companion-app && cargo test --locked -- --list 2>/dev/null | grep -c ": test$"' ;;
esac; done
echo done >> "$OUT/status"
