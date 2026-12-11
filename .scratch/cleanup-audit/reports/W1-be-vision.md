# W1-be-vision report

## Done
- C-18 (owned part): `jungle_map.rs` — removed write-only `NodeInfo.is_lane` field, its doc comment and both writes (local `is_lane` variable kept for lane_indices). ~-4 lines.
- DC-be-jungle-kimi-p2:F1 = DC-be-jungle-terra:F1/F2 = DUP-cross-crate-sol-p2s3:F5 = BE-jungle-watcher-terra:F1 = Q-be-vision-terra:F6 = Q-be-vision-muse:F7 = DUP-cross-crate-sol-p2s3:F6 = DC-be-jungle-muse:F1: `jungle_vision.rs` — deleted `Template::name`, `Template::icon_size`, `Detector::icon_size` (zero callers repo-wide); `Template::variant_count` restricted to `#[cfg(test)]` (only caller is the unit test in the same file). -11/+1.
- DC-be-jungle-terra:F2 = DUP-backend-b-terra:F5 (partial) = BE-jungle-watcher-muse:F2: `jungle_map.rs` `index_by_name` restricted to `#[cfg(test)]` (only same-file test callers); `jungle_estimator.rs` `Estimator::posterior` restricted to `#[cfg(test)]` (only same-file test caller). +2 attributes.
- DC-be-jungle-kimi-p1:F1 = Q-be-vision-terra:F7 = BE-jungle-watcher-muse:F6: `jungle_capture.rs` — deleted `NO_PRIOR_SIZE_FRAC` constant and the `let _ = ...` no-op. -2 lines.
- DC-be-jungle-kimi-p1:F6: `jungle_capture.rs` — removed unused `Serialize` derive + serde attribute from `Calibration` (only copied into `CalibrationProposal` in `jungle_tracker.rs`, never serialized) and the now-unused import. -2 lines.
- DC-be-augment-kimi-p1:F1 = Q-be-vision-muse:F6 (part) = DC-be-augment-muse:F3 = BE-augment-relic-muse:F2 (part): `augment_capture.rs` — deleted dead `Ocr::lines` wrapper (product uses `lines_cancellable`); `max_dimension` narrowed `pub`→private (only used in the same impl). -5/+1.
- DUP-backend-a-terra:F5 = DC-be-augment-kimi-p1:F2 = DC-be-augment-muse:F7 = DUP-cross-crate-muse-p2s1:F10 = BE-augment-relic-muse:F7: `augment_picks.rs` — extracted `player_picks(player, ids)` helper used by both Arena and Mayhem branches of `picks_from_eog`. -26/+13.
- DC-be-augment-muse:F4 (partial): `augment_picks.rs` — `attach_names` narrowed `pub`→private (only same-file prod caller `with_catalog_names` and same-file test).
- DUP-backend-a-muse:F8 = BE-augment-relic-muse:F6 = DUP-cross-crate-muse-p2s1:F9: `augment_selection.rs` — deleted duplicate `Rect` struct + its `inside` impl; now `pub use crate::augment_vision::Rect`. `augment_vision.rs` — added `Deserialize` derive to `Rect` (same field names, JSON unchanged) and moved `inside` there as `pub(crate)`. -16/+5 across both files.
- DC-be-augment-terra:F2 = Q-be-vision-terra:F5 = BE-augment-relic-terra:F3 = DC-be-augment-muse:F2 = Q-be-vision-muse:F5 = BE-augment-relic-muse:F1 (TEST-ONLY part): `augment_vision.rs` — `packed_bgra` and `card_frames` restricted to `#[cfg(test)]` (only same-file test callers; production uses `packed_bgra_into`/`CardScanner`).
- DC-be-augment-terra:F1 = DC-be-augment-kimi-p2:F1 = Q-be-vision-terra:F4 = DC-be-augment-muse:F1 = Q-be-vision-muse:F4 = DUP-backend-a-muse:F10 = DUP-cross-crate-muse-p2s1:F3 (TEST-ONLY part): `augment_vision.rs` — `augment_in_mode` and `catalog_for_mode` restricted to `#[cfg(test)]` (zero production refs; runtime uses `catalog_from_mode_metadata`). Tests were kept, not deleted.
- BE-jungle-watcher-muse:F4: `jungle_objectives.rs` — removed dead configurability: `ObjectiveTimings` struct + `Default` + pub `derive_with` deleted (only `ObjectiveTimings::default()` was ever passed); timings are now consts (`BARON_FIRST_SPAWN_S` etc.) and `derive` contains the former `derive_with` body. -~35/+10.
- DC-be-jungle-muse:F2 (partial): `jungle_map.rs` — `nearest_index` narrowed `pub`→`pub(crate)` (only same-crate caller `jungle_estimator`).
- DUP-cross-crate-muse-p2s2:F2: `jungle_route.rs` — deleted local `JungleRouteSide` enum; now `pub use companion_ipc::JungleRouteSide` (identical lowercase serde). `side.key()` replaced by local `side_key()` match. Callers via `crate::jungle_route::JungleRouteSide` (command_args.rs) unchanged. -12/+8.
- DUP-cross-crate-sol-p2s3:F3 = DUP-cross-crate-sol-p2s5:F1 = DUP-cross-crate-muse-p2s5:F10: `jungle_tracker.rs` — the identical `read_value` body is kept once as `pub(crate)`; `relic_tracker.rs` — deleted its copy, imports `crate::jungle_tracker::read_value`, dropped now-unused `rusqlite::OptionalExtension` import. -12/+2.
- DUP-cross-crate-muse-p2s3:F8: `loadscreen_manager.rs` — extracted three-condition guard into `loading_is_current(loading, generation, queue_generation)` predicate shared by `current()` and `request_context()` (no nested locking; predicate takes the already-locked state). +~14/-7.
- DC-be-sessions-terra:F1 (partial): `loadscreen_manager.rs` — `hide_loadscreen` narrowed `pub`→private (verified: only callers are in the same file, incl. its tests).
- DC-be-augment-kimi-p3:F1: `relic_vision.rs` — deleted duplicated Map12 measured rect/anchors; measured branch now reads `companion_core::minimap::MAP12_MEASURED_PROFILE` (rect identical; heal anchors: core `at()` values (186-44, 304-42) etc. are arithmetically identical to the deleted 142/381, 262/383 fractions). `Point`/`FloatRect` now re-export `companion_core::minimap::Point`/`Rect` (identical fields) instead of local copies. -~40/+12.
- DC-be-augment-muse:F6: `relic_vision.rs` — removed `RelicGeometry.source` field and the backend-local `GeometrySource` enum (written in `resolve_geometry`, read only by two same-file test asserts; no serde/IPC form). -8 lines plus test-assert removals (see below).

Totals across owned files (excluding a concurrent other-agent edit in augment_overlay.rs): ~115 added / ~220 removed.

## Deleted tests
- No whole tests deleted.
- `relic_vision.rs` test `relic_geometry_measured`: removed `assert_eq!(g.source, GeometrySource::Measured);` — asserted only the deleted write-only `source` field (repo-wide grep: `.source` on backend `RelicGeometry` read only here and in `relic_geometry_user_priority`).
- `relic_vision.rs` test `relic_geometry_user_priority`: removed `assert_eq!(g.source, GeometrySource::User);` — same proof as above. All other assertions in both tests unchanged.

## Skipped
- C-18 (Keyed-Lock dup in resolver.rs/season_archive.rs, `_variant` in augment_provider.rs): not in owned paths — see "Needs another area".
- Q-be-vision-muse:F6 / DC-be-augment-muse:F4 / DC-be-jungle-muse:F2 / DC-be-sessions-terra:F1 (remaining visibility candidates): collection items without concrete symbols; only the individually grep-verified narrowings above were made. Remaining candidates need a compiler run to prove.
- BE-augment-relic-muse:F2 (`slots_complete` inline suggestion): lead verdict says it has a production caller plus three test callers; inlining is a style question, skipped.
- DUP-backend-a-muse:F9 = DUP-cross-crate-muse-p2s1:F7 (augment source URL): behavior differs — `selection::source_url` with `Some(0/-n)` builds `..._champion?champion_id=0/-n`, while provider `Context::url` treats `champion_id > 0` as the champion test and otherwise emits the augments query; provider also normalizes mode strings. Provider file is not owned. See "Needs another area".
- BE-augment-relic-muse:F9 = Q-be-vision-muse:F10 (duplicated pixel setup in two augment_vision tests): [E3-TEST] test-code de-duplication only; skipped per rule 3.
- BE-jungle-watcher-muse:F8 (jungle_route test scaffolding duplication): [E3-TEST]; skipped.
- DC-be-sessions-kimi-p1:F1 (tautological payload self-comparisons in loadscreen tests at former :2442-2443/:2554): [E3-TEST]; the suggested fix is a test rewrite beyond DEAD/TEST-ONLY, skipped.
- DUP-cross-crate-sol-p2s3:F4 (jungle_tracker HUD/layout derivation :~858 vs :~934): error mapping differs per field and per caller (first caller distinguishes client parse failure from client-too-small with different messages; second combines them). Merging would change error/log strings; skipped.
- DUP-backend-b-muse:F8 (capture wait loops vs scoreboard_probe): different timeouts/cancellation; scoreboard_probe.rs is not owned. See "Needs another area".
- DUP-cross-crate-muse-p2s3:F4 (two Rect JSON parsers, jungle_tracker::parse_rect vs relic_tracker::client_rect): strictness differs (ties-even rounding + any size vs integer-only + min 640x480); skipped.
- BE-augment-relic-muse:F8 (relic_vision disk/ring pixel-unpack loops): shared part is only the 3-channel unpack + luma line inside the hot loop; the loop bodies diverge immediately after. Skipped per the lead's performance note.
- DUP-cross-crate-sol-p2s3:F2 (participant resolution 3x): shared home would be profile_parser.rs/match_history.rs, both outside owned paths. See "Needs another area".

## Needs another area
- C-18a: `crates/companion-backend/src/resolver.rs` and `season_archive.rs` — extract the duplicated keyed-lock utility (both owners decide the shared home).
- C-18b: `crates/companion-backend/src/augment_provider.rs:25` `Context::new(..., _variant: Option<&str>)` — dead parameter; removing it also requires updating its call sites in the same file (provider owner).
- DUP-backend-a-muse:F9 / DUP-cross-crate-muse-p2s1:F7: `crates/companion-backend/src/augment_provider.rs` `Context::url/query` (lines ~46-65) — point the provider at `augment_selection::source_url` (or move the URL builder to a shared spot) after reconciling the `champion_id <= 0` edge: provider emits the augments query, selection with `Some(0)` emits `_champion?champion_id=0`.
- DUP-cross-crate-sol-p2s3:F2: `crates/companion-backend/src/profile_parser.rs:28,334` and `match_history.rs:105,247` — extract the PUUID→participantId→participant lookup into one shared helper; `loadscreen_manager.rs:1174-1183` (owned, done not touched) then calls it.
- DUP-backend-b-muse:F8: `crates/companion-backend/src/scoreboard_probe.rs` (other ticket) — capture-wait-loop unification with jungle calibration needs its owner; timeouts/cancellation differ.
- DUP-cross-crate-sol-p2s3:F3 / DUP-cross-crate-sol-p2s5:F1 (ideal home): the surviving `read_value` now lives in `jungle_tracker.rs` (pub(crate)) because `storage.rs` is not owned; moving it onto `Storage` in `storage.rs` and updating the two callers + relic tests is the cleaner long-term home.

## Needs test-support feature
- None. All `#[cfg(test)]`-restricted items (`packed_bgra`, `card_frames`, `augment_in_mode`, `catalog_for_mode`, `Template::variant_count`, `Estimator::posterior`, `index_by_name`) are used only by unit tests inside their own file in companion-backend; no integration tests (`tests/` dirs) or other crates reference them (repo-wide grep).

## Checks for the orchestrator
- `scripts/gates.sh rust` (fmt --check, clippy -D warnings, tests in both workspaces) — most likely to catch unused imports (`serde` in jungle_capture/jungle_route, `OptionalExtension` in relic_tracker), visibility mistakes, and the `pub use` re-exports.
- `scripts/gates.sh win` — `augment_capture.rs` Ocr changes are inside `#[cfg(windows)]` code.
- Targeted backend tests: `augment_vision` (packed_bgra/card_frames/catalog tests), `augment_picks`, `augment_selection` snapshot/Choice serde shape, `jungle_map`, `jungle_vision`, `jungle_estimator`, `jungle_objectives`, `jungle_route`, `jungle_tracker` calibration proposal, `relic_vision` geometry tests (measured profile values), `relic_tracker` storage decode contract, `loadscreen_manager` snapshot/window tests.
- `cargo test -p companion-backend --test contract` and the ipc `names`/`augment_picks_roundtrip` tests for the wire shapes (selection Rect JSON, jungle route side "blue"/"red").