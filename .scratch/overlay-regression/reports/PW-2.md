# PW-2 — Skills and Wards fixes

All four requested fixes implemented. No commit, CHANGELOG change, app/League launch, new dependency, persistence key, or i18n change. No subagents used.

## Changes and red → green evidence

1. **Next skill follows missing per-key ranks** — `crates/companion-core/src/overlay/skills.rs:160-192` walks the saved sequence, counts each key, and selects the earliest entry not satisfied by live ranks. Surplus/free R ranks cannot skip basic skills. The comment explicitly defines deviation behavior; rank caps, texts, opacity and missing-data behavior remain unchanged.
   - `crates/companion-overlay/tests/panel_skills.rs:211`: `free_ultimate_ranks_do_not_skip_missing_basic_skills` failed against the original implementation at the W assertion, then passed with the fix (R ranks 1/2/3).
   - `:229`: `a_deviation_names_the_earliest_missing_entry_even_at_eighteen_points` failed because the original sum declared maxed; now passes selecting Q.
   - `:245`: `following_the_order_keeps_the_next_skill_at_every_level` checks normal progression at all 18 levels, plus fully satisfied/maxed output.
   - Existing gap/level-up/cap assertions now follow the earliest missing entry. `companion-core/tests/overlay_skills.rs:92-110` names seven deliberate changes from the frozen JS oracle instead of changing its JSON or dropping cases.

2. **Canonical portrait spelling** — `crates/companion-core/src/overlay/item_diff/view.rs:435-454` matches ASCII case-insensitively and uses the matched canonical slug in the URL (not the caller's spelling). This is the one shared lookup used by wards and item difference; localized names still cannot invent slugs.
   - `crates/companion-overlay/tests/panel_wards.rs:235`: `fiddle_sticks_uses_the_canonical_data_dragon_portrait` failed against the original lookup because the portrait was missing; now passes with `/Fiddlesticks.png`.
   - `crates/companion-overlay/tests/panel_skills.rs:189` confirms Skills resolves `FiddleSticks` too. Its existing normalized name/id lookup already handled the casing, so it needed no production change.
   - Existing lowercase-portrait oracle expectations are explicitly updated in `companion-core/tests/overlay_wards_panel.rs` and `overlay_item_diff_view.rs`; frozen JSON remains untouched.

3. **Ward panel only on verified Rift** — `crates/companion-core/src/overlay/wards.rs:302-305` reuses `context::normalize_context(...).mode == "RIFT"`; ward observation/counter folding remains unchanged.
   - `crates/companion-overlay/tests/panel_wards.rs:258`: `ward_panel_is_visible_only_in_verified_rift_contexts` originally failed with ARAM shown (`true` versus expected `false`); now passes for ranked Rift and queue-less Practice Tool map 11 shown, ARAM/Mayhem/Arena/unknown hidden.
   - Synthetic ward panel fixtures now include ranked Rift context. The old JS display-oracle inputs omitted context entirely; `companion-core/tests/overlay_wards_panel.rs:175` supplies Rift explicitly to preserve their asset/count/text coverage, while the new regression separately proves missing context hides.

4. **Missing champion table retries during live games** — `crates/companion-overlay/src/catalog.rs:511-531` admits champion retries independently of item retries, reusing the existing pure MetaChain state machine. Its fixed 60-second failure backoff (or a longer server Retry-After) avoids a second scheduler, is measured from completion, and prevents duplicate in-flight requests for the desired key. `CatalogSync::on_live(false)` suppresses retries; loaded champions stop them; a new locale has a fresh key and is not blocked by the old locale's failure. Existing stale-answer guards remain.
   - `crates/companion-overlay/tests/panel_skills.rs:274`: `missing_champions_retry_on_live_after_failure_and_stop_after_success` originally failed at `on_live(true).expect(...)`; now proves recovery without another locale event, no retry before the deadline/outside a game, no duplicate admission, actual Skills output after recovery, and stopping after success.
   - `:307`: `missing_champions_retry_policy_uses_completion_time_and_resets_for_locale` originally failed at the first due retry. Now directly exercises the pure catalog state machine at explicit times, repeated failure/deadline cycles, single-flight admission, and immediate new-locale admission; no sleeping test.
   - `catalog.rs:827-850,981-1001` emits one structured stderr diagnostic per applied champion-load failure with attempt, next retry delay and error. The pure formatter has a focused unit test, including longer Retry-After rounding. `cli.rs:1097` no longer prints the same champion failure a second time.
   - **Authorized adjustment:** Main explicitly superseded `tracing::warn!` with the overlay's existing forwarded-stderr convention because tracing is not a dependency. No manifest/lockfile change was made.

## Scoped verification

All cargo compilation/test/lint commands below used the Windows GNU toolchain and `-j 6`.

- `cargo fmt --all -- --check` → exit 0, no output (`pw2-fmt-final.log`). Formatting was applied only to touched Rust files.
- `cargo +stable-x86_64-pc-windows-gnu clippy -p companion-core -p companion-overlay --all-targets --all-features -j 6 -- -D warnings` → successful, no warnings (`pw2-clippy-final.log`).
- `cargo +stable-x86_64-pc-windows-gnu test -p companion-core --test overlay_skills --test overlay_wards_panel --test overlay_item_diff_view --test overlay_a -j 6` → respectively **3, 12, 4, 7 passed; 0 failed** (`pw2-core-final.log`). Includes shared portrait consumers and unchanged ward-counter golden.
- `cargo +stable-x86_64-pc-windows-gnu test -p companion-overlay --test panel_skills --test panel_wards -j 6 -- --test-threads=1` → **76 passed; 0 failed** and **53 passed; 0 failed** (`pw2-panels-final.log`).
- `cargo +stable-x86_64-pc-windows-gnu test -p companion-overlay --lib -j 6 champion_failure_records -- --test-threads=1` → **1 passed; 0 failed**.
- No full suite, npm verify, release build, or live game interaction was run. LSP was unavailable: installed rust-analyzer shim reported an unknown binary in the configured toolchain. The existing graph was consulted but still describes pre-rewrite JS/Tauri paths, so current Rust sources were used.

## Snapshot

Only `crates/companion-overlay/tests/snapshots/skills_ingame-gold-short.png` was intentionally regenerated, using `UPDATE_SNAPSHOTS=1 ... --test panel_skills ... snapshot_ingame_gold_short -- --test-threads=1`. The fixture has surplus W ranks and is missing E: its next label/highlight intentionally changes W → E. Inspected the PNG: Q/R capped, W plain, E highlighted, `Next: E`. Two stable reruns without the update flag passed: the final complete panel-skills run and the subsequent focused snapshot run. No other PNG changed.

## Scope exceptions

- `companion-core/src/overlay/item_diff/view.rs` and its existing `tests/overlay_item_diff_view.rs` are outside the ticket's named model files because the portrait lookup is shared there; fixing it once avoids a ward-only duplicate.
- The snapshot and this report are explicitly required ticket artifacts. All remaining source/test files are within the ticket's permitted list (including core model tests).
