## Findings

**BLOCKER: `crates/companion-overlay/src/cli.rs:554-568`. When the write chain is gone, the overlay locks the store twice on the same thread and hangs** (part of fix(overlay) 9048656, "a write pushed to a dropped chain is settled as failed").

New code in `PipeShell::save_panel_pos`:
```rust
if let Err(write) = self.writes.push(QueuedWrite { … }) {
    eprintln!("storage write chain ended; rolling back the {} write", write.command);
    let mut state = self.shared.lock().unwrap_or_else(|p| p.into_inner());
    state.prefs_mut().write_failed(&write.ticket);
}
```
Every caller of `Shell::save_panel_pos`/`save_pref` already holds that same `shared` lock:
- `app.rs:533-547` (`OverlayApp::save_panel_pos`) holds the `state` guard and calls `shell.save_panel_pos(mutation)`.
- `app.rs:912-914` (`apply_event`) works on the locked store; its doc says "call this under the lock that guards `state`". The pipe loop calls it inside `shared.lock()`.
- `minimap.rs:219-220` (`apply_tool_action`) is called from `paint_minimap` with the guard held (`app.rs:684-690`).
- `bridge_frame.rs:39-41` (`after_event`/`on_frame`) runs on the locked store (`app.rs:611-617`).

A `std::sync::Mutex` locked again on the thread that holds it deadlocks or panics. In practice the push fails only once the pipe runtime is dropped. On host EOF the async block returns, `runtime` (`cli.rs:806-813`) is dropped, the `WriteChain::run` task is cancelled and the receiver goes with it. So there is a race: a frame passes its EOF check at the top of `update`, then saves later in the same frame (a drag release, a tool action, a calibration removal). That frame thread then hangs and never sends `ViewportCommand::Close`. The old code dropped the write silently at shutdown, which was harmless.

The new test (`tests/writes.rs: a_push_to_a_dropped_chain_returns_the_write_for_settlement`) locks the `PrefStore` in a separate scope, so it does not model the shell's real situation. The `cfg(windows)` `PipeShell` path is not tested.

Smallest fix: do not lock inside the shell. Let the failure flow back to the caller, which already holds `&mut OverlayState`. For example, have `Shell::save_panel_pos` return the failed `WriteTicket` (`Result<(), WriteTicket>`), and in the four call sites above call `state.prefs_mut().write_failed(&ticket)` on `Err`. Alternatively keep only the `eprintln!` and drop the rollback.

**MINOR: `crates/companion-overlay/src/panels/item_diff_scoreboard.rs` (old lines 335-381) and `app.rs:1278`. The `overlayBackground_v1` setting is no longer read; this change is not on the decided list.**
- Old: `paint(…, background: &str)` read `.prefs().get("overlayBackground_v1").unwrap_or("none")`. `"subtle"` or `"full"` drew the tab polygon, and `"full"` also added its two strokes and turned off the text outline (`!full`).
- New: `paint(…, gold: Color32)`; the background and stroke code is deleted and `outline` is always `true`.

No build has ever written the key (`git log -S overlayBackground` shows only its introduction, 5d12682, and this removal). It is still reachable through `import_settings`, which accepts any key apart from the two secrets (`storage.rs:771-776`). It also contradicts a recorded decision: `.scratch/overlay-regression/tickets/FIN-1.md` item 6 says "do NOT remove its read — the background setting UI is the next ticket". For the default `"none"` the output is identical (old `GOLD` `#C8AA6E` = `theme.gold` `#c8aa6e`; outline `true`).

Smallest fix: get the owner's confirmation, or restore the read and paint branch.

**MINOR: `crates/companion-overlay/tests/callouts.rs:339, 353`. A test assertion got weaker.**
- Old: `speech` used `content.as_ref().expect("card")`, so `assert_eq!(speech(..), None)` also proved that a card exists.
- New: `note_of` returns `None` both when there is no card and for `Body::State`, so both `None` assertions pass even when the card is missing.

The `Some(...)` assertions are unaffected. Fix: assert `shell.state.jungler().node().content.is_some()` next to the two `None` checks.

## Checked and fine
- **Snapshot PNGs:** `git diff --stat … | grep -i png` is empty. No other snapshot or golden file under the overlay changed.
- **`app.rs` frame path:**
  - `origin` is computed once from `ctx.input` and passed to `paint_minimap`, `jungle_route::view` and the scoreboard; the value is the same as before.
  - `animates = state.animates()` equals the old `ring_animates(state, !state.animates())`.
  - `self.boxes = slots` now comes after `wire_drag`; `PanelGesture` reads its own `slots` copy, not `self.boxes`.
  - `PanelGate::new()` per call is fine: the gate has no state.
  - The `periodic_repaint` removal keeps the same condition and evaluation order (`moves(...)` is still evaluated before `window_visible`).
  - `panel_child` uses the same `("panel_at", hold_id)` salt as the six removed wrappers.
  - `name_key` via `OVERLAY_PANELS` gives the same six keys (`panel`/`skills`/`wards`/`timers`/`jungler`/`jungle-route`).
  - `language_lang()` ≡ `lang_of(&language())`, since `from_code`/`code` round-trip for all five languages.
- **Opacity fix:** `Frozen.opacity_percent` is set at freeze from `opacity_percent()` and updated in `set_opacity`. This matches `applyOpacity` having no move-mode guard. The test is meaningful.
- **Poisoned-lock recovery** in all four frame sites and its test are fine. `LateShell` dropping its `save_pref` override changes nothing, since the default routes to `save_panel_pos` → `inner.save_panel_pos`.
- **`store.rs`:**
  - The shared `PrefCache` slot is keyed on the exact stored text.
  - Each cache has exactly one parse function, and that function only re-reads `self.prefs` for the same text.
  - The lock order is always shared → slot, never the reverse.
  - So a clone cannot see a stale or foreign parse; at worst, diverging clones re-parse more often.
  - `Parsed<T>` without `typed`: `typed` was derived from `raw`, so the derived `PartialEq` is unchanged. `OverlayState` does not derive `PartialEq`.
  - The removed `overlay_control`/`global_key`/`loading_screen`/`app_storage_changed` fields were only read by the deleted getters and tests.
  - `RouteClocks` is a re-export of the same `Clocks` type. `wake_after` uses the same margin (1 ms) and the same `millis(now)`.
- **`writes.rs`:** `WriteHost::invoke` already returns `Result<_, String>`, so dropping `.map_err(to_string)` is an identity change.
- **`backend_pipe.rs`:** the `entries` wrapper removal is safe. The backend answers `storage_initialize` with a flat `BTreeMap`, and no code anywhere emits `"entries"`.
- **`hydration.rs`:** `json!({})` equals the serialized empty `Get*SnapshotArgs {}` structs.
- **`gate.rs`:** `switch_on` via `read_switch` keeps the same truth table; the test now also covers Minimap, Live, Jungler and Relics.
- **`layout.rs` → core `js_round`:** NaN and infinity pass through, finite halves go to +∞, and zero results are +0. This is the decided change (b), and only removes the `x+0.5` precision artefacts.
- **Panels laid out once per frame:** same text, font and colour, so the same galleys and sizes. Galley size does not depend on colour (marker, inhibitor, heal). This holds for augment `lines_of`, the item-diff `paint_galley` reuse, jungler `wanted_width` (same terms, same addition order), `centered_box` (same expressions; pad/border 0 for heal), and the timers/skills `LazyLock` colours. `has_bold`/`mono_bold` are hoisted per frame, and the loadscreen `+`/`.` galleys are cloned.
- **Theme constants:** `CSS_PLATE_BORDER` `#262626`, `CSS_MUTED_TEXT` `#8c8c8c` and `CSS_BRIGHT_TEXT` `#ffffff` equal the retyped literals; `LEAGUE_SANS_FAMILY` = `"LeagueSans"`.
- **Font helpers:** `windows_fonts_dir`, `env_windir`, `read_usable`, `register_font` and `skrifa_coords` keep the same paths, fallbacks and filters.
- **`window.rs`:** `apply` reads in the same order (ex-style, rect, visibility). `ex_style`/`window_rect` are byte-equal extractions; no window messages or their order changed.
- **`selftest.rs`:** `hwnd_by_title` is `FindWindowW` with a null check. `hardened_click_through` checks the same four bits as the old inline `window_hardened`. `apply_pending_loadscreen` is equivalent to the removed `apply_pending_window`. The capture rect conversion round-trips.
- **`speech.rs`:** the "listed in part" log text is unchanged, the total failure is now logged (a listed fix), and the voice build order is unchanged.
- **`cli.rs`:** `preview_window_size` now uses the `--fixtures` dir (a listed fix, real test). CLI flags are unchanged.
- **Deleted or rewritten tests:**
  - `demo_panel`, `timers_visible` and `ring_animates` were removed with their code; `ring_animates` is replaced by `state.animates()` assertions, including reduced motion.
  - The frozen-CSS literal checks called no product code.
  - The jungle-route `check:false` skip was dead: the golden has no such op.
  - The drag rig, `storage_of`, `portraits_at`/`ward_at` and `ROUTE_ROWS` refactors are equivalent.
  - `jungler_replay`/`minimap_replay` only had visibility changes or case caching.

## Could not verify
- I did not run or reproduce the deadlock: the review was read-only and the path is `cfg(windows)`. The conclusion comes from reading the code (all four callers hold the guard; `std::sync::Mutex` cannot be re-entered).
- I did not check whether any `jungle_route` replay case sets `reducedMotion`. The switch from `ring_animates(state, false)` to `state.animates()` affects only that test rig; the orchestrator reports those tests as green.

## Verdict
CHANGES_REQUIRED:
1. Remove the second lock in `PipeShell::save_panel_pos` (`cli.rs:554-568`): roll back at the caller that holds the guard, or log only.
2. Get a decision on the `overlayBackground_v1` removal, or restore it.
3. Optionally put the card-presence check back into `callouts.rs`.