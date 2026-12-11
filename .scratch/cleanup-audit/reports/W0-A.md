# W0-A report: scoreboard probe (item diff in the Tab scoreboard)

Owned file changed: `crates/companion-backend/src/scoreboard_probe.rs` only
(652 → 1181 lines; the three pre-existing `press`/`learn` tests keep their
assertions, adapted only to the new `Gate` return type).

## Change 1 — one diagnostic log line per blocked precondition

- `ProbeState::press` now returns a private `Gate` enum (`Start`,
  `Blocked(BlockedReason)`, `Ignore`) instead of a bare bool. The signature
  gained the two environment inputs the caller already evaluated:
  `press(down, in_game, overlays_enabled)`. Edge semantics are unchanged: the
  raw key state is recorded on every call first, so a held key and a release
  never start a capture.
- `Ignore` covers exactly the silent cases: key up, held key, panel disabled
  by the user (`enabled == false`), already confirmed, and busy. Another key
  still returns in `on_key` before `press` is called.
- Blocked reasons, checked outermost-first so each stays reachable as the
  actual cause: `NotInGame`, `NoSession`, `OverlaysDisabled`, and
  `NoCacheKey { patch, scale, client }` naming which cache-key part is
  missing (patch = no effective patch with `major.minor`, scale = no HUD
  scale, client = zero-sized client rectangle).
- `on_key` (Windows) builds one German warn line per reason, in the existing
  style, e.g.
  `Scoreboard-Erkennung übersprungen grund=kein-cache-key fehlt=Patch patch=- massstab=550 client=2560x1440 sitzung=…`,
  emitted after the state lock is dropped.
- Once-per-session memory: `blocked_logged: [bool; 4]` (one slot per reason)
  claimed via `take_blocked_log`. `reset_failure_logs()` clears it together
  with `failure_logged` at the same place that flag resets today
  (`refresh_geometry` on a changed geometry key); a new session replaces the
  whole `ProbeState`, resetting both.
- Success path is no longer silent: `finish` logs
  `tracing::info!("Scoreboard-Geometrie gespeichert schluessel={key}")` after
  a successful store, with the cache key in the line.

## Change 2 — patch fallback for the cache key

- New pure helpers: `normalized_patch` (extracted from the old `cache_key`
  body, byte-identical key format) and `effective_patch(live, fallback)`.
  The live patch wins whenever it yields a `major.minor` series; the
  fallback is used only when the live patch is missing or has no series.
  `geometry_key(client, scale, live, fallback)` is what `refresh_geometry`
  now computes the key with.
- `ProbeState` gained `fallback_patch`, `patch_request_in_flight`, and
  `patch_last_attempt`. The fallback patch is cleared with the session
  because a session change replaces the whole state (and on game end too).
- `maybe_request_patch_fallback`, called at the end of `on_live`:
  - claims at most one in-flight request (`claim_patch_fallback`), only
    while a session exists and no effective patch exists yet;
  - requires a known LCU connection (`state.current_lcu`); without one the
    claim is released without starting the retry interval;
  - spawns on `app.runtime()` (the pattern other backend modules use from
    `Handle`), so the live poll never blocks;
  - reads the read-only `/lol-patch/v1/game-version` via
    `crate::lcu_client::lcu_get` with an 800 ms `tokio::time::timeout`,
    parsed by `crate::augment_overlay::reported_game_patch` — the exact
    pattern of `startup_patch` in `augment_overlay.rs`;
  - a failed/empty answer may be retried no sooner than 30 s after the
    attempt (`PATCH_FALLBACK_RETRY`, compared with
    `saturating_duration_since`);
  - `apply_fallback_result` compares the session string captured at claim
    time: a result for a superseded session is dropped without touching the
    current state (whose in-flight flag may belong to a newer request);
  - on a usable result it calls `refresh_geometry` with
    `app.minimap_hud()` (the same source `on_live` uses for its HUD, and the
    same call `replay` makes) and then `publish`, exactly like a changed
    live context.
- No patch is ever derived from Data Dragon or a constant; with neither
  source the key stays `None` and change 1 reports it. Cache-key format and
  storage key `scoreboardGeometry_v1` are unchanged.

## Change 3 — do not wipe stored placements after a read error

- New pure `merge_geometry(Result&lt;Option&lt;String&gt;, String&gt;, key, geometry)`
  returning `Result&lt;(String, bool), String&gt;` (text to store plus a
  "replaced unreadable text" flag):
  - storage read error → propagated as `Err`; `finish` writes nothing, logs
    one `tracing::warn!` (`… nicht gespeichert schluessel={key} grund={error}`),
    keeps the in-memory confirmed geometry, and still publishes;
  - no stored row → starts from an empty map (previous behaviour);
  - stored text that does not parse → replaced by the single new entry,
    flag set, and `finish` warns
    `Scoreboard-Geometrie ersetzt schluessel={key} grund=gespeicherter-text-nicht-lesbar`;
  - parseable text → merged, all other entries survive.
- The old `.ok().flatten()…unwrap_or_default()` write-back is gone.

## New tests (same file, deterministic, no capture; no `Handle` needed)

- `gate_blocks_each_missing_precondition_with_its_reason`
- `gate_counts_invalid_live_patch_as_missing_but_accepts_the_fallback`
- `gate_ignores_presses_that_must_stay_silent`
- `blocked_reason_is_reported_once_per_session_until_the_logs_reset`
- `live_patch_wins_over_the_fallback_for_the_geometry_key`
- `fallback_patch_is_used_when_the_live_patch_is_missing_or_not_major_minor`
- `no_geometry_key_without_a_patch_with_major_and_minor`
- `patch_fallback_claim_is_single_flight_and_cools_down_for_thirty_seconds`
- `patch_fallback_is_not_claimed_when_a_patch_already_yields_a_key`
- `stale_patch_fallback_result_is_dropped_without_touching_the_current_session`
- `patch_fallback_result_applies_to_the_matching_session`
- `merge_geometry_starts_from_an_empty_map_without_a_stored_row`
- `merge_geometry_keeps_existing_other_entries`
- `merge_geometry_fails_on_a_storage_read_error`
- `merge_geometry_replaces_unreadable_stored_text_with_only_the_new_entry`

Adapted (assertions unchanged in meaning): `scoreboard_confirmation_cannot_reuse_a_held_key_or_busy_press`
now asserts `Gate::Start`/`Gate::Ignore` instead of booleans.

## Could not do / deviations

- Nothing skipped. Two judgement calls worth knowing about:
  1. Blocked-reason precedence is outermost-first (`NotInGame` before
     `NoSession` before `OverlaysDisabled` before `NoCacheKey`), because
     checking the session first would make `NotInGame` unreachable in
     practice (a session exists exactly while the live poll runs).
  2. `merge_geometry` returns `(text, replaced_unreadable)` rather than a
     bare text, so the unreadable-text warning stays in `finish` and the
     merge itself stays pure. The storage-read error case is the `Err`
     channel.
- No builds, tests, formatters, or git commands were run (per ticket), so
  formatting and compilation are unverified by the worker.

## Checks for the orchestrator

- `cargo fmt` on the root workspace, then `cargo fmt --all -- --check`
  (new code was hand-formatted but not machine-formatted).
- `cargo clippy --all-targets --all-features -- -D warnings` (root
  workspace; note the Windows-only `on_key` log path is only compiled on
  Windows targets — also run the GNU-triple clippy from `scripts/gates.sh win`).
- `scripts/gates.sh rust` (fmt check, clippy, tests of both workspaces),
  in particular the `scoreboard_probe` unit tests and the unchanged
  `scoreboard_cache_is_bound_to_size_scale_and_major_minor_patch` test.
- Manual live check in a practice/custom game on the Rift: hold Tab with
  the scoreboard open and confirm either a capture starts or exactly one
  `Scoreboard-Erkennung übersprungen …` line per reason appears in the log.
