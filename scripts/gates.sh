#!/usr/bin/env bash
# Local gates for the Rust rewrite. Usage: scripts/gates.sh <rust|win|js|live|next|supply|all>
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
# Cargo runs from the workspace root once it exists, from src-tauri before that.
if [ -f "$ROOT/Cargo.toml" ]; then CARGO_DIR="$ROOT"; else CARGO_DIR="$ROOT/src-tauri"; fi
# Crates that build and test natively on Linux. Each ticket that adds one extends this list.
NEUTRAL_CRATES=(companion-core companion-overlay companion-ipc companion-backend)
# D3 (Ticket 09): companion-app is excluded from the workspace and checked from
# its own directory (see the comment in Cargo.toml).
APP_DIR="$ROOT/crates/companion-app"

stage_rust() {
  (cd "$CARGO_DIR" && cargo fmt --all -- --check)
  if [ "${#NEUTRAL_CRATES[@]}" -gt 0 ]; then
    local pk=(); for c in "${NEUTRAL_CRATES[@]}"; do pk+=(-p "$c"); done
    (cd "$CARGO_DIR" && cargo clippy --locked "${pk[@]}" --all-targets -- -D warnings)
    (cd "$CARGO_DIR" && cargo test --locked "${pk[@]}")
  fi
  (cd "$APP_DIR" && cargo fmt --check \
    && cargo clippy --locked --all-targets -- -D warnings \
    && cargo test --locked)
}
stage_win() {
  (cd "$CARGO_DIR" && cargo clippy --locked --workspace --target x86_64-pc-windows-gnu --all-targets --all-features -- -D warnings)
  # --all-features is safe for companion-app: web/desktop are target-scoped
  # dependencies, not package features, so they can never be enabled together.
  (cd "$APP_DIR" && cargo clippy --locked --target x86_64-pc-windows-gnu --all-targets -- -D warnings)
}
stage_js() { (cd "$ROOT" && npm test && npm run oracle:check); }
stage_live() { (cd "$ROOT" && npm run test:hmr && npm run test:ui); }
# Ticket 09: builds the Dioxus web shell and runs its Playwright suite (project "next").
stage_next() { (cd "$ROOT" && npm run next:build && npm run test:next); }
# `cargo audit` reads no repository config here (`.cargo/` is excluded from the
# checkout), so its ignore list is spelled out here. It mirrors the
# `[advisories] ignore` of `deny.toml`, which carries the reason for each entry;
# keep both lists in step when an advisory is judged.
SUPPLY_IGNORE="--ignore RUSTSEC-2024-0370 --ignore RUSTSEC-2025-0075 --ignore RUSTSEC-2025-0080 --ignore RUSTSEC-2025-0081 --ignore RUSTSEC-2025-0098 --ignore RUSTSEC-2025-0100 --ignore RUSTSEC-2026-0192 --ignore RUSTSEC-2026-0370 --ignore RUSTSEC-2026-0371 --ignore RUSTSEC-2026-0372"
# The app builds from its own lockfile (`crates/companion-app/Cargo.lock`), so
# the audit covers both; a finding in one of them is a finding.
stage_supply() {
  (cd "$CARGO_DIR" && cargo deny check && cargo audit $SUPPLY_IGNORE)
  (cd "$APP_DIR" && cargo audit $SUPPLY_IGNORE)
}

case "${1:-all}" in
  rust) stage_rust ;;
  win) stage_win ;;
  js) stage_js ;;
  live) stage_live ;;
  next) stage_next ;;
  supply) stage_supply ;;
  all) stage_rust; stage_win; stage_js; stage_next; stage_live; stage_supply ;;
  *) echo "usage: $0 <rust|win|js|live|next|supply|all>" >&2; exit 2 ;;
esac
