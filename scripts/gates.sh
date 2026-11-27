#!/usr/bin/env bash
# Local gates for the Rust app. Usage: scripts/gates.sh <rust|win|next|supply|all>
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CARGO_DIR="$ROOT"
# Crates that build and test natively on Linux. Each ticket that adds one extends this list.
NEUTRAL_CRATES=(companion-core companion-overlay companion-ipc companion-backend)
# companion-app keeps its own workspace and lockfile (see the comment in
# Cargo.toml) and is checked from its own directory.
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
# Ticket 63: the JS UI, its Node suite and its HMR/live Playwright suite are
# gone with the shell, so the former `js` and `live` stages have no code left.
# The one browser gate is the Dioxus app build against the preview mock
# (Playwright project family "app").
stage_next() { (cd "$ROOT" && npm run next:build && npm run test:next); }
# `cargo audit` reads no repository config here (`.cargo/` is excluded from the
# checkout), so its ignore list is spelled out here. It mirrors the
# `[advisories] ignore` of `deny.toml`, which carries the reason for each entry;
# keep both lists in step when an advisory is judged.
SUPPLY_IGNORE="--ignore RUSTSEC-2026-0192 --ignore RUSTSEC-2026-0370 --ignore RUSTSEC-2026-0371 --ignore RUSTSEC-2026-0372"
# The app builds from its own lockfile (`crates/companion-app/Cargo.lock`), so
# the audit covers both; a finding in one of them is a finding.
stage_supply() {
  (cd "$CARGO_DIR" && cargo deny check && cargo audit $SUPPLY_IGNORE)
  (cd "$APP_DIR" && cargo audit $SUPPLY_IGNORE)
}

case "${1:-all}" in
  rust) stage_rust ;;
  win) stage_win ;;
  next) stage_next ;;
  supply) stage_supply ;;
  all) stage_rust; stage_win; stage_next; stage_supply ;;
  *) echo "usage: $0 <rust|win|next|supply|all>" >&2; exit 2 ;;
esac
