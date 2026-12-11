# B-sens-01 report — lcu_client.rs, live_client.rs

150 findings verified against the current code (repo-wide searches across all six
crates, `tests/`, `tools/`, `scripts/`, preview specs). Because both owned files
are security-sensitive, only the extra-rule-allowed classes were changed:
dead-code deletion, visibility narrowing, test-only gating (already present),
false-comment fixes. Counts: DONE 5, ALREADY 2, BUG 1, CROSS 17, RULE 23,
NOCHANGE 1, DUP 101, FALSE 0.

## Done

- `crates/companion-backend/src/lcu_client.rs` — visibility narrowing (finding 71,
  dups 75/77/78): `run_lcu`, `handle_phase`, `handle_lcu_event`, `emit_summoner`,
  `fetch_queue_mode`, `EnemyPos` (+ its `champion_id`/`position` fields) and
  `ChampSelectState` are now private; `lcu_get` went `pub` -> `pub(crate)`.
  Proof of zero external references: pattern
  `crate::lcu_client::(run_lcu|handle_phase|handle_lcu_event|emit_summoner|fetch_queue_mode|EnemyPos|ChampSelectState)`
  has 0 hits outside `lcu_client.rs` itself; `lcu_get` callers are only
  same-crate files (`game_watcher.rs`, `loadscreen_manager.rs`,
  `augment_overlay.rs`, `scoreboard_probe.rs`); no hits in
  companion-app/overlay/core/ipc/win, any `tests/`, `tools/` or `tests/preview`.
  The in-file `#[cfg(test)]` module can still construct `EnemyPos` (child module).
- `crates/companion-backend/src/live_client.rs` — visibility narrowing
  (finding 147, dups 148/149/150): `active_player` and `champion_id`
  `pub` -> `pub(crate)`. Proof: pattern `live_client::(active_player|champion_id)`
  hits only `jungle_tracker.rs:798,832` (same crate) besides the in-file uses/tests.
- `crates/companion-backend/src/live_client.rs` — deleted the two unread context
  writes `context["championId"] = …` and `context["role"] = …` (finding 86,
  dup 87). Proof: every consumer of that internal `context` Value was checked —
  jungle_tracker reads overlayRevision/jungleTicket/sessionKey/mode/mapId/hud/
  gamePatch; relic_tracker reads mapNumber/mapId/queueId/mapTerrain/gameId/
  sessionKey/hud; augment_overlay reads queueId/mapId/sessionKey/gameId/
  gamePatch/modeVariant; native_overlay_bridge reads gameId/sessionKey;
  scoreboard_probe reads sessionKey/contextGeneration/gamePatch/hud. None reads
  `championId` or `role`, and the context is never serialized wholesale. The Live
  payload is unchanged: it still emits the `champion_id`/`my_position` variables.
  (`rg 'context\["(championId|role)"\]'` on live_client.rs now returns nothing.)
- `crates/companion-backend/src/live_client.rs` — comment fix (finding 89):
  the `parse_barracks` doc cited the nonexistent `ui/minimap-timers.js`
  (`ls ui` fails); it now says "the former minimap timers module". Comment only.
- `crates/companion-backend/src/live_client.rs` — comment fix (finding 138):
  the poll-loop head comment now states that the stale-reply `continue` paths
  skip the pacing pause and repoll at once, bounded by the HTTP request itself.
  Comment only; no timing change (a pacing change would need live evidence).

Already-done items found (no edit needed): `ChampSelectState` no longer has the
write-only `champ`/`mode` fields (finding 7, dups 8-14), and the test-only
`live_context` wrapper is already `#[cfg(test)]` (finding 137, dup 145).

## Deleted tests

none — no test was deleted or weakened. In particular
`w2_relic_failure_never_reports_game_end` (findings 139/140) is fully subsumed by
its sister test's exact `Some(Invalidate(..))` assertions, but its body is not
token-identical to the sister test and it calls product code
(`relic_failure_reset`), so rule 6 forbids the deletion (verdict RULE). The
overlapping `mapNumber` assertion blocks (141/142/144/146) assert different
input shapes (direct helper vs. `bind_raw_map` context) and likewise stay.

## Cross

Precise changes for the owning shards (each claim verified true):

- #1/#2/#81 — `game_context.rs` is a pure forwarding shim over
  `companion_core::context`. Switch all callers (`lcu_client.rs`, `live_client.rs`,
  `match_history.rs`, `mobalytics_direct.rs`, `profile_parser.rs`) to
  `companion_core::context::{mode, mode_with_map, canonical_role}`, replace the
  `profile_parser.rs` Value roundtrip with `normalize_context(&json!{…}).role`,
  then delete `game_context.rs` and its `pub mod game_context;` in `lib.rs`.
- #6 — `AppState.game_started` is written but only test-read. Delete the field
  and its `Default` entry in `state.rs:252,337`, the stores at
  `lcu_client.rs:580` and `loadscreen_manager.rs:243,328,507` (requires defining
  `in_game`-based replacements where the doc claim at state.rs:248-249 is relied
  on), and strip the `game_started` assertions in `overlay_window.rs`
  (late_attach/champ_select tests) and `overlay_windows.rs:831`.
- #15/#16 — `lcu_get` does check the HTTP status (`error_for_status`,
  lcu_client.rs:881), so fix the four false comments in `game_watcher.rs`
  (425, 577, 606, 736) to: "lcu_get returns None on non-2xx; a miss may still
  arrive as a 2xx RPC_ERROR object, hence the participants/frames/puuid guard".
- #17 (+20,21,23,24,26,27,28,30,31,32,36,49) — `DetailFetch` is defined twice
  (`lcu_client.rs:890`, `match_history.rs:35`) with a 1:1 mapping match in
  `game_watcher.rs:189-231`. Keep `match_history::DetailFetch` (the `LcuReader`
  trait owns it), delete the lcu_client enum, make `lcu_client::lcu_detail_fetch`
  return `match_history::DetailFetch` directly, and delete the mapping in
  `WatcherLcu::fetch_detail` and the `game_watcher::lcu_detail_fetch` wrapper
  re-pack. `detail_status_is_permanent` stays in lcu_client.
- #25 (+50,52,53,63,91,92,98,106,108,112,113,114,116,120) — the port+token
  transport-currency check is hand-written at ~10 sites. Add
  `impl Lcu { fn same_transport(&self, other: &Lcu) -> bool }` (exact port+token
  equality) in `state.rs` and switch the sites; keep live_client's
  `(None, None) => true` Option wrapper locally in live_client.rs.
- #33 (+45,46,62) — `positive_game_id` in `loadscreen_manager.rs:603` is
  byte-identical to `queue_context_for_owner`'s gameId extraction. Add
  `pub(crate) fn session_game_id/session_map_id` in `lcu_client.rs` and switch
  `positive_game_id`, `merge_roster` and `queue_context_for_owner` to them
  (identical fallback chain `gameId` -> `game.gameId`; mapId `game.mapId` ->
  `queue.mapId`, both `> 0` filtered).
- #42/#54 — the own-player draft search exists in `lcu_client.rs`
  (`observe_draft_champion`) and twice in `loadscreen_manager.rs`
  (`arm_loading_draft`, `collect_roster`). Add `fn draft_own_player(draft) ->
  Option<&Value>` (plus puuid extraction) in `lcu_client.rs`, keeping
  `own_puuid` priority at the call sites.
- #60/#123 — add `role_for_mode(mode, raw) -> Option<&'static str>` to
  `companion-core/src/context.rs` and switch `normalize_context` plus the five
  RIFT-gated sites (lcu_client.rs:266,299 and live_client.rs equivalents).
- #64 — add `AppState::{next_queue_generation, next_loadscreen_generation,
  next_champ_select_seq}` in `state.rs`, each preserving its counter's current
  Ordering (`fetch_add(1, …) + 1`), and switch the 7 call sites.
- #76 — `local_http.rs:14` re-export and over-wide `pub` in `local_http.rs` /
  `lock_ext.rs`: drop the re-export, import `crate::url::url_encode` directly in
  `loadscreen_manager.rs` and `game_watcher.rs`, narrow the rest to `pub(crate)`.
- #79 — `native_overlay_bridge.rs` has no delivered consumer, but it is
  rule-5 never-touch and its fate is the D-65 product decision; orchestrator/
  Michel to decide, then start/producer can be feature-gated or removed centrally.
- #80/#84 — `host.rs:310-318`: `jungle_on_game_end`/`jungle_on_live` silently
  also drive `scoreboard_probe`. Split there (explicit scoreboard calls or
  neutral renames) and update the live_client.rs call sites.
- #82 — Live payload fields `inventory`/`role` have no productive Rust reader in
  the overlay model found, but they are seam shape (rule 5) with preview/test
  readers (`panel_next_buy` test sets `live["inventory"]`, fixtures); removal
  needs a central contract decision with Michel.
- #83 — move `live_poll_backoff` (+ its test) from `game_watcher.rs:862` to
  `live_client.rs`; game_watcher imports it through its existing glob. Breaks the
  module cycle without behavior change.
- #88 — `docs/research/overlays/2026-10-16/ist-ult-timers.md` (not owned): move
  to `docs/archive/` or add a header note that its ticket sketches are suspended
  by D-69 (proposed); timing is the orchestrator's call.
- #115 — TTL constants in `relic_tracker.rs` are ms-`u64` and duplicate the
  tracker clock TTL: convert to `Duration` constants (jungle_tracker pattern)
  and share one `TRACKER_CLOCK_TTL` defined in `live_client.rs`.

## Bugs

- #4 — `run_lcu` reads the gameflow phase without a status check
  (lcu_client.rs:437-446: `.send().await?.json().await?`, no `error_for_status`).
  Trigger: the LCU answers the phase GET with a non-2xx status and a JSON error
  body. Effect: the error body parses successfully and is emitted as
  `{"phase": <error object>}` — a shape breach versus the string phase every
  consumer expects (`payload["phase"].as_str()`) — and `handle_phase` receives
  `""` instead of the real phase. (With a non-JSON error body the `?` path ends
  `run_lcu` before `current_lcu` is set, which matches a status check in effect
  but with a different error text.) Fixing this changes the error path, which
  the sensitive-file rules forbid here; recorded as BUG for the orchestrator.

## Checks for the orchestrator

- `scripts/gates.sh rust` (fmt --check, clippy -D warnings, tests in both
  workspaces) — the visibility narrowing is the main compile risk; clippy's
  dead_code/`redundant_pub_crate` will confirm no narrowed item is referenced
  from outside its file/crate. Specifically re-check: `EnemyPos` construction in
  lcu_client's own tests, `lcu_get` callers in game_watcher/loadscreen_manager/
  augment_overlay/scoreboard_probe (all same-crate), and `active_player`/
  `champion_id` callers in jungle_tracker (same crate, incl. the non-Windows
  paths).
- Backend unit tests for both files (`cargo test -p companion-backend
  lcu_client live_client` equivalent in the root workspace) — the two deleted
  context writes and the comment edits are behavior-invisible, but the tests
  pin the surrounding payload/context shapes.
- If #4 is fixed centrally, add a test that a non-2xx JSON phase reply does not
  emit a non-string `phase`.
