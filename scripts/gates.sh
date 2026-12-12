#!/usr/bin/env bash
# Local gates for the Rust app. Usage: scripts/gates.sh <rust|win|js|next|supply|all>
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CARGO_DIR="$ROOT"
# Crates that build and test natively on Linux. A new crate extends this list.
NEUTRAL_CRATES=(companion-core companion-overlay companion-ipc companion-backend)
# companion-app keeps its own workspace and lockfile (see the comment in
# Cargo.toml) and is checked from its own directory.
APP_DIR="$ROOT/crates/companion-app"

stage_rust() {
  (cd "$CARGO_DIR" && cargo fmt --all -- --check)
  if [ "${#NEUTRAL_CRATES[@]}" -gt 0 ]; then
    local pk=(); for c in "${NEUTRAL_CRATES[@]}"; do pk+=(-p "$c"); done
    (cd "$CARGO_DIR" && cargo clippy --locked "${pk[@]}" --all-targets --all-features -- -D warnings)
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
# The former JS UI and its Node/HMR suites are gone with the shell, so there
# is no `live` stage. The one browser gate is the Dioxus app build against
# the preview mock (Playwright project family "app").
stage_next() { (cd "$ROOT" && npm run next:build && npm run test:next); }
# The old check-js gate ran `node --check` over ui/ and died with it. The
# tooling and the preview specs still carry JS; a syntax error in them would
# only surface as a red Playwright run, or not at all for the standalone page.
# Whole directories by extension, so a new tool or config joins on its own.
stage_js() {
  (cd "$ROOT" && for file in *.js *.mjs scripts/*.mjs scripts/*.cjs scripts/perf/*.mjs \
      tools/*/*.js tools/*/*.mjs tests/preview/*.js tests/preview/next/*.js \
      tests/preview/fixtures/*.js .design-sync/*.mjs; do
    [ -e "$file" ] || continue
    node --check "$file" || { echo "JS syntax error: $file" >&2; exit 1; }
  done)
}
# `cargo audit` reads no repository config here (`.cargo/` is excluded from the
# checkout), so its ignore list is spelled out here. It mirrors the
# `[advisories] ignore` of `deny.toml`, which carries the reason for each entry;
# keep both lists in step when an advisory is judged.
SUPPLY_IGNORE="--ignore RUSTSEC-2026-0192 --ignore RUSTSEC-2026-0370 --ignore RUSTSEC-2026-0371 --ignore RUSTSEC-2026-0372 --ignore RUSTSEC-2025-0057 --ignore RUSTSEC-2024-0436 --ignore RUSTSEC-2024-0370"
# The app builds from its own lockfile (`crates/companion-app/Cargo.lock`), so
# the audit covers both; a finding in one of them is a finding.
stage_supply() {
  (cd "$CARGO_DIR" && cargo deny check --allow advisory-not-detected && cargo audit $SUPPLY_IGNORE)
  # The app graph has its own lockfile and its own license risk (dioxus, wry,
  # webview2); deny does not search upwards for deny.toml, so point at it.
  # The advisory ignores below only match the root graph; the app graph reports
  # them as "not encountered", which is a warning, not a finding.
  (cd "$APP_DIR" && cargo deny --config "$CARGO_DIR/deny.toml" check --allow advisory-not-detected && cargo audit $SUPPLY_IGNORE)
}

case "${1:-all}" in
  rust) stage_rust ;;
  win) stage_win ;;
  next) stage_next ;;
  js) stage_js ;;
  supply) stage_supply ;;
  all) stage_rust; stage_win; stage_js; stage_next; stage_supply ;;
  -h|--help|help) echo "usage: $0 <rust|win|js|next|supply|all>"; exit 0 ;;
  *) echo "usage: $0 <rust|win|js|next|supply|all>" >&2; exit 2 ;;
esac
