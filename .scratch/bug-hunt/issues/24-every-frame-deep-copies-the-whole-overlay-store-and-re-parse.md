# 24 — Every frame deep-copies the whole overlay store and re-parses JSON prefs, at up to 60 fps
Status: resolved
Severity: medium
Kind: perf
Confidence: confirmed (traced)
Slice: OverlayIpcWin
Type: task

- Location: `crates/companion-overlay/src/app.rs:1153-1157`, `app.rs:783-839`, `app.rs:444-461`, `app.rs:1226-1231`, `app.rs:1170-1206`, `crates/companion-overlay/src/store.rs:156-169`, `store.rs:618-633`, `store.rs:1002-1005`
- What:
  - **Full store copy each frame.** Every frame runs `if let Ok(mut state) = shared.lock() { frame(&mut state); …; self.state = state.clone(); }` with no "did anything change" check. `OverlayState` is `#[derive(Clone)]`. It holds the whole `live` JSON tree, plus the jungle-tracker, augment, loadscreen, relic and storage payloads, the prefs map and every controller. The copy happens while the pipe thread is locked out.
  - **Each raw payload is stored twice.** `Parsed::<RawPayload>::parse` does `raw: raw.clone(), … typed: Some(RawPayload { raw })`, and `typed()` is never read in the repo. So the clone cost and resident memory for those six payloads are doubled.
  - **Prefs JSON re-parsed ~30 times per frame.** `gate_input_for` parses `overlayHold_v1` with `get_json::<OverlayHold>` and clones `down_keys` (a `BTreeSet<String>`) on every call. For relics it also parses `relicTracker_v1`. It is called about 30 times per frame:
    - 12 times from `repaint_after`
    - 2 from `timeline`
    - about 2 per movable panel
    - plus augments, jungler, the route view and the minimap gates
  - **More per-frame work:**
    - `run_jungler` → `jungler_env()` parses `overlayHold_v1` again.
    - `overlayPanelPos_v1` is parsed every frame.
    - The four panel models (next buy, item diff, skills, wards) are rebuilt from `live.raw` every frame.
    - `Theme::apply` calls `set_visuals` every frame.
    - `SystemParametersInfoW` runs twice per frame (`window::reduced_motion`, here and in the loadscreen).
    - `IconCache::icon` does `slots.remove(url)` and then `insert(url.to_owned(), …)` on every lookup, which is one String allocation and two hashes per icon per frame (`icons.rs:98-131`).
  - **Per live tick:** `observe_wards` also clones the whole live tree (`from_value(raw.clone())`).
- Trigger: during a game the frame runs at least every 250 ms (`IDLE_REPAINT`). It runs at 60 fps (`RING_FRAME`/`PULSE_FRAME` = 16.7 ms) whenever the jungle-route ring animates (`app.rs:624`; the ring loops forever while the path shows and animations are on) or the jungler card pulses (`app.rs:1437`). That is thousands of allocations per frame for the whole game, while the game is rendering.
- Fix sketch:
  1. Copy only when the shared store changed (a revision counter, or swap in an `Arc<OverlayState>`).
  2. Drop the duplicate `typed` copy for `RawPayload`.
  3. Parse the hold/panel-position/relic prefs once per frame (or cache them per pref revision) and pass `down_keys` by reference.
  4. Use `get`/`get_mut` in `IconCache::icon`.

## Comments

- 2026-12-03 — fixed: Revision-gated store copy, single RawPayload copy, PrefCache; IconCache uses get_mut.
