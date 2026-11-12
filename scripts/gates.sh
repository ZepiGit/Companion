#!/usr/bin/env bash
# Local gates for the Rust rewrite. Usage: scripts/gates.sh <rust|win|js|live|supply|all>
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# Cargo runs from the workspace root once it exists, from src-tauri before that.
if [ -f "$ROOT/Cargo.toml" ]; then CARGO_DIR="$ROOT"; else CARGO_DIR="$ROOT/src-tauri"; fi
# Crates that build and test natively on Linux. Each ticket that adds one extends this list.
NEUTRAL_CRATES=(companion-core companion-overlay companion-ipc companion-backend)

stage_rust() {
  (cd "$CARGO_DIR" && cargo fmt --all -- --check)
  if [ "${#NEUTRAL_CRATES[@]}" -gt 0 ]; then
    local pk=(); for c in "${NEUTRAL_CRATES[@]}"; do pk+=(-p "$c"); done
    (cd "$CARGO_DIR" && cargo clippy --locked "${pk[@]}" --all-targets -- -D warnings)
    (cd "$CARGO_DIR" && cargo test --locked "${pk[@]}")
  fi
}
stage_win() {
  (cd "$CARGO_DIR" && cargo clippy --locked --workspace --target x86_64-pc-windows-gnu --all-targets --all-features -- -D warnings)
}
stage_js() { (cd "$ROOT" && npm test && npm run oracle:check); }
stage_live() { (cd "$ROOT" && npm run test:hmr && npm run test:ui); }
stage_supply() { (cd "$CARGO_DIR" && cargo deny check && cargo audit --ignore RUSTSEC-2026-0459); }

case "${1:-all}" in
  rust) stage_rust ;;
  win) stage_win ;;
  js) stage_js ;;
  live) stage_live ;;
  supply) stage_supply ;;
  all) stage_rust; stage_win; stage_js; stage_live; stage_supply ;;
  *) echo "usage: $0 <rust|win|js|live|supply|all>" >&2; exit 2 ;;
esac
