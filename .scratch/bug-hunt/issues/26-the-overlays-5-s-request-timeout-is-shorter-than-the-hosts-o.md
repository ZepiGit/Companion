# 26 — The overlay's 5 s request timeout is shorter than the host's own budgets; item icons that time out fail for the rest of the session, and a slow storage write is wrongly rolled back
Status: resolved
Severity: medium
Kind: contract
Confidence: confirmed for icons (traced); likely for the storage write
Slice: OverlayIpcWin
Type: task

- Location: `crates/companion-ipc/src/protocol/session.rs:25,274-282`; `crates/companion-overlay/src/icons.rs:112-115,145-151`; `crates/companion-backend/src/fetch.rs:13-24,198-250` (host side); `crates/companion-overlay/src/main.rs:618-631` + `companion-core/src/prefs.rs:404-412,457-482`
- What: `INVOKE_TIMEOUT = 5 s` for every overlay command. The host's `get_image` (`image_cache::get` → `get_with_retry`) uses a 10 s timeout per attempt, 3 attempts, 350/900 ms backoff, and honours `Retry-After` up to 10 s.
  - **Icons:** a cold CDN fetch over 5 s, or a single 503 with `Retry-After: 5`, makes the overlay's call fail. `deliver` then stores `Slot::Failed`, and `icon()` returns `Failed` for that URL forever: `Some(Slot::Failed) => { … Icon::Failed }`, with no re-request. The host still finishes and caches the image, but the overlay never asks again. Item icons stay as text fallbacks until the overlay process restarts.
  - **Storage writes:** the write chain treats a timeout as failure (`write_failed` rolls the optimistic value back). If the host commits late, its `app-storage-changed` echo carries `source_id == "overlay"`. `apply_remote_change` ignores that echo and even pops the pending-queue entry of a *later* write. The overlay then shows the old value (for example a panel position) while SQLite holds the new one, until the overlay restarts.
- Trigger: slow network or CDN throttling at game start (icons); `storage_set` delayed more than 5 s by host-side SQLite contention (writes).
- Fix sketch:
  1. Give `get_image`/catalog calls a timeout longer than the host's worst case, or let `Slot::Failed` expire and be retried.
  2. For writes, tell "timed out" apart from "refused" and do not roll back on a timeout, or re-read the key afterwards.

## Comments

- 2026-12-03 — fixed: Host-bounded commands (storage, images, catalogs, route) have no 5 s reply budget; panicking handlers still answer.
