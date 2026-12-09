#!/usr/bin/env bash
# Throwaway: runs companion-overlay tests on Linux (WSL, lavapipe) where the reference snapshot PNGs live.
# Usage: wsl-overlay-snap.sh sync|run|update|back
set -u
SRC="/mnt/c/Users/miche/Desktop/Companion - Kopie"
DST="$HOME/companion-snap"
source "$HOME/.cargo/env" 2>/dev/null || true
export WGPU_BACKEND=vulkan
case "${1:-}" in
  sync)
    mkdir -p "$DST"
    rsync -a --delete --exclude target --exclude node_modules --exclude '%OUT%' --exclude dist-next \
      --exclude .scratch --exclude '.git' "$SRC/" "$DST/" && echo synced ;;
  run)
    cd "$DST" && cargo test --locked -p companion-overlay -- --test-threads=1 2>&1 | grep -E '^test result|FAILED|panicked|failures:|snapshot' | head -60 ;;
  update)
    cd "$DST" && UPDATE_SNAPSHOTS=1 cargo test --locked -p companion-overlay -- --test-threads=1 2>&1 | grep -E '^test result|FAILED|panicked' | head -40 ;;
  back)
    cd "$DST" && for f in $(cd "$DST" && git -C "$SRC" ls-files -o -m --exclude-standard -- crates/companion-overlay/tests 2>/dev/null); do :; done
    rsync -a --checksum --include '*/' --include '*.png' --exclude '*' "$DST/crates/companion-overlay/tests/" "$SRC/crates/companion-overlay/tests/" && echo copied-back ;;
  *) echo "usage: $0 sync|run|update|back"; exit 2 ;;
esac
