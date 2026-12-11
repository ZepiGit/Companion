# B-ov-01 report

Owned paths only were edited: `crates/companion-overlay/src/app.rs`,
`crates/companion-overlay/src/backend_pipe.rs`,
`crates/companion-overlay/src/bridge_frame.rs`,
`crates/companion-overlay/src/catalog.rs` (plus the two output files).
No builds, tests, linters or formatters were run (ticket rule 10).

## Done

- **#28 — `app.rs` module doc.** Removed the stale sentence "The panels are
  empty until tickets 28-38"; the doc now just says the shell decides which
  panels may paint.
- **#4 — `app.rs`, `OverlayApp.gate` field.** `PanelGate` is a stateless unit
  struct ("Stateless; the TTL lives in EVIDENCE_TTL", gate.rs) whose methods
  take `self` by value. Deleted the field and its initializer; every
  `self.gate.…` call site (freeze/move_view, render_node, timeline_key,
  repaint_after, scoreboard/augment/jungler visibility in `ui()`) now calls
  `PanelGate::new().…`. Proof: repo search for `self.gate` in app.rs shows only
  `self.gate_input` remaining.
- **#5 — `app.rs`, `ui()` boxes.** `slots` is now moved into `self.boxes`
  after `wire_drag`/`end_drag` instead of `slots.clone()` per frame.
  `panel_boxes()` readers only run after the frame, and `wire_drag` takes
  `&slots`, so the observable boxes are identical.
- **#6 — `app.rs`, `paint_minimap`.** `ToolTexts` construction (8 owned
  `to_owned()`s) and `dragging()` moved below the `let Some(tool)` guard.
  Proof of identical behavior: `field_text`/`duration_text`/`dragging` are
  pure getters in core minimap_tool, and `texts` was only read by the tool
  paint after that guard.
- **#29 — `app.rs`, panel paint wrappers.** Deleted `paint_next_buy_at`,
  `paint_skills_at`, `paint_timers_at`, `paint_jungle_route_at`,
  `paint_jungler_at`, `paint_wards_at` and the now-unused `CardLook` struct.
  `Models::paint` builds the child Ui inline via one new `panel_child(ui,
  rect, panel)` helper with exactly the same
  `UiBuilder::new().max_rect(rect).id_salt(("panel_at", panel.hold_id()))`
  construction, then calls the same panel painters with the same arguments.
  Proof: the six wrappers were private and referenced only from
  `Models::paint` (repo search); post-edit search finds no remaining
  references.
- **#40 — `app.rs`, `name_key`.** The hand-written six-arm table is replaced
  by a lookup of `panel.hold_id()` in
  `companion_core::overlay_cards::registry::OVERLAY_PANELS`, guarded to the
  movable panels. Proof of identity: the movable panels are Items/Skills/
  Wards/Timers/Jungler/JungleRoute with hold ids `panel`, `skills`, `wards`,
  `timers`, `jungler`, `jungle-route`, whose registry `name_key`s equal the
  old table (`overlay.panel.items/skills/wards/timers`,
  `jungle.panel.title`, `jungleRoute.title`); every non-movable panel still
  returns `None` via the guard.
- **#41 — `app.rs`, `drain_snapshot_requests`.** The duplicated
  jungler-requests + snapshot-requests drain loops in `apply_event` and
  `connect_consumers` (plus their comments) merged into one private helper.
  Order preserved: route requests still drain first in `apply_event`, then
  jungler, then snapshots; `connect_consumers` still connects all three
  consumers first. The frame closure's jungler-only retry drain is unchanged.
- **#42 — `app.rs`, `OverlayApp::panel_ctx`.** The three identical
  `PanelCtx { theme: &self.theme, language, scale: ui.ctx().pixels_per_point() }`
  constructions (paint_minimap, movable-panel loop, augment section) unified
  in one helper method with identical fields.
- **#43 — `app.rs` + `bridge_frame.rs`, expiry margin.** `bridge_frame`'s own
  `EXPIRY_MARGIN` const and its inline `Duration::from_millis(left.as_millis()
  as u64)` deleted; `next_expiry` now uses `whole_ms(left) + EXPIRY_MARGIN`
  from `app.rs` (both widened to `pub(crate)`; `bridge_frame` already imports
  `gate_input_for` from `app`). Proof: `whole_ms(d)` is definitionally
  `Duration::from_millis(d.as_millis() as u64)`. The third 1-ms constant,
  `WAKE_MARGIN` in store.rs, is outside owned paths (see Cross).
- **#47 — `app.rs`, `OverlayApp::adopt_shared`.** The tripled
  `self.state = state.clone(); self.copied = Some(state.revision())` takeover
  (paint_minimap on_frame branch, paint_minimap tool-action branch, ui()
  shared branch behind its `copied != revision` guard) unified in one method;
  the ui() revision guard itself is unchanged.
- **#58 — `app.rs`, `periodic_repaint` deleted.** Both call sites (route ring
  frame, jungler pulse frame) inlined to
  `if self.state.window_visible() { request_repaint_after(…) }`, which is
  exactly `visible.then_some(after)` + `if let Some`.
- **#64 — `app.rs`, origin reuse.** `ui()` computed `origin_of` once for
  itself and then recomputed it for the route view, the scoreboard paint and
  inside `paint_minimap`. The route and scoreboard now use the frame's
  `origin` variable, and `paint_minimap` takes `origin:
  Option<crate::minimap::Origin>` from its caller. The viewport inner rect
  does not change during a frame between those reads. Note the two
  `origin_of` functions themselves (minimap.rs rounds to whole pixels;
  panels/augment_badges.rs validates finiteness via `Origin::new` and does
  not round) differ in edge behavior and live outside owned paths.
- **#65 — `app.rs`, `OverlayApp::paint_finish_button` deleted.** The method
  only forwarded to the free `paint_finish_button`; `ui()` now calls the free
  function with `self.shell.as_ref()`. The method's rationale sentence moved
  into the free function's doc comment. The free function stays `pub` (tests/
  drag.rs uses it).
- **#67 — `app.rs`, `ring_animates` double negation.** Replaced
  `jungle_route::ring_animates(&self.state, !self.state.animates())` with
  `self.state.animates()`. Proof for every input: with
  `U = (uiAnim_v1 != "0")` and `S = system_reduced_motion`,
  `animates() = U && !S` and
  `ring_animates(state, !animates()) = U && animates() = U && U && !S =
  animates()`.
- **#79 — `app.rs` visibility.** Narrowed `pub` → `pub(crate)` for
  `with_loadscreen_window` (only caller cli.rs:1086, same crate),
  `opacity_percent` (only app.rs internal readers), `clear` (only the
  eframe `clear_color` impl in app.rs), the free `commit_snapshot` (only
  `commit_call` in app.rs; cli.rs uses `commit_call`, tests use
  `OverlayState::commit_snapshot` in store.rs) and `paint_move_outline`
  (only `paint_move_chrome` and the Content arm in app.rs; tests/drag.rs
  uses `paint_move_chrome`, not the outline directly). Kept `pub` despite
  the finding: `DEFAULT_OPACITY_PERCENT` re-export (tests/panel_skills.rs),
  `painted`, `panel_boxes`, `timeline`, `with_reduced_motion`,
  `report_loadscreen_view`, `repaint_after`, `wire_drag` (integration tests
  outside the crate).
- **#91 — `backend_pipe.rs`, `storage_entries`.** Deleted the `entries`
  wrapper branch (`value.get("entries").and_then(as_object).or_else(flat)`).
  Proof: the only host implementation, `storage_initialize` in
  companion-backend inproc.rs, returns a flat `BTreeMap<String,String>`; the
  desktop host dispatches to the same backend; tests/hydration.rs answers
  with a flat map. Repo-wide search for `"entries"` finds no producer. The
  flat-object behavior for every in-repo input is unchanged.
- **#124 — `bridge_frame.rs`, `live_raw`.** The twice-written
  `state.live().map(|live| live.value.raw.as_ref())` (payload, offer) unified
  in one private helper.
- **#132 — `catalog.rs` visibility.** Narrowed `pub` → `pub(crate)` for
  `Claim::install_reported`, `Claim::fail_reported`,
  `asset_versions_of_replies` and `item_db_of_reply`. Proof: repo-wide
  search shows uses only inside catalog.rs (Claim::install, CatalogSync
  load_items/load_champions, load_item_db); no test or other crate uses them.
  `ChampionClaim::finish` stays `pub` (tests/panel_skills.rs calls it);
  `Claim::install` stays `pub` (tests/catalog.rs:1431 calls it).
- **#153 — `catalog.rs`, `load_args_of`.** `item_load_args` and
  `meta_load_args` differed only in the accessor (`items()` vs `meta()` on
  the same locked `Inner`); both now delegate to one `load_args_of(locale,
  load_of(...), fallback_of(...))` helper that performs the identical
  `load_args(locale, version, cold, fallback)` call with the same
  `unwrap_or((None, false))` default.

## Deleted tests

none — no test was deleted, skipped or weakened. Every test-only item found
is used by integration tests that also assert live behavior, so they stay
(see Cross).

## Cross

- **#1 (panels::PanelModel placeholder):** delete `PanelModel` and
  `panels::paint` in `crates/companion-overlay/src/panels/mod.rs` and rewrite
  `tests/snapshot.rs` (its only caller) to paint a real panel or a bare
  label context. The app-side `paint_panel_at` branch is already gone.
- **#2/#161 (test seams/test-only surface):** add/extend an overlay
  `test-support` feature (Cargo.toml, not owned here) and gate
  `OverlayApp::painted`, `panel_boxes`, `timeline`, `with_reduced_motion`
  (app.rs) and `LoadTicket::waits_for_the_manifest`, `ItemCatalog::status`,
  `manifest_told`, `note_asset_versions`, `CatalogSync::follow` and
  `ItemCatalog::finish_load` (catalog.rs) behind
  `#[cfg(any(test, feature = "test-support"))]`, enabling it from the
  dev-dependency self-reference the way companion-core does. Integration
  tests in tests/ are outside the crate and were not edited here.
- **#8 (scoreboard rect reparse):** in `store.rs`, parse
  `hud.gameClientRectPx` once when the live/jungle payloads are committed
  (`scoreboard_client_rect`, store.rs:1322) and store the `RectPx` next to
  the payload, instead of `serde_json::from_value(...clone())` per call.
- **#9 (down_keys clone):** change `GateInput.down_keys` in gate.rs from an
  owned `BTreeSet<String>` to a borrowed/`Cow` set (or pass the set
  separately at the `gate_input_for` call sites in app.rs/bridge_frame.rs),
  then drop the `.clone()` in `gate_input_for`. GateInput is constructed in
  gate.rs tests too, so that file must change with it — not owned here.
- **#10 (overlayBackground_v1):** add
  `pub const OVERLAY_BACKGROUND_V1: &str = "overlayBackground_v1";` to
  `companion_core::prefs::keys` (prefs.rs), add it to the `KEYS` catalog
  (55 → 56 keys; the count test in prefs tests must move with it), and
  replace the literal in app.rs (`item_diff_scoreboard::paint` argument,
  default `"none"`). No writer exists in the repo today, so the key is
  currently always `"none"` unless a host snapshot carries it.
- **#38 (NoShell test copies):** either move one no-op `Shell` double into
  `crates/companion-overlay/tests/common/` and replace the copies in the
  test files, or (would widen visibility — not done here) make app.rs's
  `NoShell` public. Tests are outside owned paths.
- **#43 rest (WAKE_MARGIN):** store.rs's `WAKE_MARGIN` (1 ms, same role in
  `jungler_retry_wake`/`jungler_wake`) could reuse
  `crate::app::EXPIRY_MARGIN` now that it is `pub(crate)`; store.rs is
  outside owned paths.
- **#48 (opacity percent):** make
  `companion_core::overlay::next_buy::opacity_percent` `pub` and call it
  from `OverlayApp::opacity_percent`. Do not unify with
  `overlay_cards::model::opacity_percent`: it trims/parses and filters
  zero/non-finite to 55, while the app/next_buy path (`PrefStore::get_number`)
  returns `Some(0.0)` for `"0"` and whitespace-only strings — different
  behavior for those inputs.
- **#53 (language roundtrip):** add `OverlayState::language_lang() -> Lang`
  in store.rs (returning `companion_core::i18n::ui_lang(&self.prefs)`) and
  migrate `lang_of(&state.language())` call sites (app.rs, minimap.rs,
  store.rs internals) to it; `lang_of` can then be deleted or kept for the
  `&str` callers in panels (paint_move_chrome takes `&str` by public API).
- **#111 (storage wire parsing):** move the string-map extraction from
  `backend_pipe::storage_entries` into
  `OverlayState::apply_storage_snapshot` in store.rs (accept the snapshot
  `Value` there), leaving backend_pipe with transport only. Not owned here.
- **#113 (startup_into):** gate `PipeBackend::startup_into` behind the
  overlay test-support feature (see #161) or rewrite tests/hydration.rs and
  tests/integration.rs to call `startup_snapshots().apply(&mut state)`.
  Product code in cli.rs already uses `startup_snapshots` directly.
- **#115 (spawn_sender first poll):** add a "poll once, then await" invoke
  helper to `ClientSession` in companion-ipc's session module and use it in
  `bridge_frame::spawn_sender`; the ordering guarantee (request id taken and
  request written on first poll) belongs to the session itself. Not owned.
- **#116 (bridge_frame::payload):** the function peeks
  (`minimap::peek_frame`, no controller advance) instead of going through
  `after_event`/`offer`, so it is not the production publish path. Gate it
  behind test-support (see #161) or rewrite tests/panel_jungle_route.rs
  (lines 672/695) to assert on the Recorder's published frames, which is
  what the surrounding assertions already compare against.
- **#126 (Call::command/OpenCalls::len):** these live in companion-ipc's
  session module (outside owned paths); narrow them there if no product
  caller exists.
- **#130 (load_item_db/Loaded):** the test-only parallel loader in
  catalog.rs. Either delete it and rewrite tests/catalog.rs to drive
  `CatalogSync::request`+`load` (which is also the only production caller
  shape of `item_db_of_reply`, with `meta=None`), or gate `load_item_db`/
  `Loaded` behind test-support. Note the loader is the only caller passing
  a non-`None` meta reply to `item_db_of_reply`.
- **#142/#144 (follow and test-only wrappers):** same treatment as #161:
  `CatalogSync::follow` and the wrappers `finish_load`/`Claim::install`,
  `waits_for_the_manifest`, `note_asset_versions`, `manifest_told` are used
  only by integration tests that assert live claim/catalog behavior, so
  they stay until the test-support gating lands. (`fail_load`/`Claim::fail`
  are already gone, #135.)
- **#143 (catalog orchestration duplication):** the overlay `CatalogSync`/
  `ItemCatalog` orchestration (catalog.rs) parallels companion-app's
  `data/static_data.rs`; unifying needs an app-side migration outside owned
  paths.
- **#151 (item reply parsing):** overlay `item_db_of_reply` vs app
  `item_reply_of` read the same envelope but take evidence/metadata from
  different sources; unify in companion-core or companion-ipc with both
  callers migrated — outside owned paths.
- **#152 (AssetVersions projection):** move `merged_patches`,
  `asset_versions_of` and `asset_versions_of_replies` next to the
  `AssetVersions` type in companion-core (`overlay/item_diff/view.rs`),
  keeping catalog.rs's `note_patches` manifest override there as a caller.
  Not owned here.

## Bugs

- **#68 — jungler card ignores the opacity slider in move mode.**
  Trigger: move mode is on, the enemy jungler card is frozen as Content,
  and the opacity slider is not 55. `Frozen::models()` hardcodes
  `opacity_percent: DEFAULT_OPACITY_PERCENT`, and `Frozen::set_opacity`
  only rewrites the next_buy/skills model fields — the jungler card's
  opacity comes from `Models.opacity_percent` via `CardLook`, so the card
  paints at 55% regardless of the slider, contradicting the stated intent
  next to `set_opacity` ("the plates are drawn with it, whatever the state
  they stand frozen in"). Not fixed here: rule 4 (runtime behavior never
  changes in this ticket); the fix is to carry the current percent into
  `Frozen` (e.g. store it in `set_opacity` and use it in `Frozen::models`)
  in a behavior-change ticket.
- **#71 — poisoned shared-store lock is silently skipped forever in the
  frame path.** Trigger: any thread panics while holding the shared
  `Arc<Mutex<OverlayState>>` lock. The five lock sites in app.rs
  (`report_loadscreen_view`, `save_panel_pos`, both `paint_minimap` sites,
  the `ui()` shared branch) use `if let Ok(…)` / `let Ok(…) else return`,
  so after poisoning every frame silently stops adopting shared state and
  drops panel-position saves — while catalog.rs, cli.rs, icons.rs and
  preview.rs all recover the guard via `into_inner()`. Verified by reading
  the five sites against the recovery pattern used elsewhere in the crate.
  Not fixed here: recovering changes behavior on poison (rule 4); the fix
  is to recover (`unwrap_or_else(|p| p.into_inner())`) at those five sites
  in a behavior-change ticket.

## Checks for the orchestrator

No builds/tests were run by me (ticket rule 10). Suggested gates, scoped to
the touched crate first:

1. `cargo fmt --all -- --check` (root workspace) — watch the new
   `load_args_of` signature lines and the scoreboard if-let reformatting in
   app.rs.
2. `cargo clippy -p companion-overlay --all-targets --all-features -- -D warnings`
   — unused-import risk areas: app.rs (`RouteView`, `NextBuyModel` etc. are
   still used via Models fields), bridge_frame.rs (`Duration` still used in
   signatures), catalog.rs, backend_pipe.rs.
3. `cargo test -p companion-overlay` (the crate's tests are run
   single-threaded per project memory). Most relevant suites for these
   edits: `drag` (paint_finish_button/paint_move_chrome), `hydration` and
   `integration` (startup_into/flat storage snapshot),
   `panel_jungle_route` (bridge_frame::payload via live_raw),
   `panel_skills` (DEFAULT_OPACITY_PERCENT, Claim finish),
   `move_mode_shell` (panel_boxes after the slots move, name_key hints),
   `catalog` (load_args_of, claim paths), `evidence_clock`/`bridge_frame`
   (next_expiry arithmetic), and the snapshot suite (panel_child id salts
   must not change).
4. Full gates per CLAUDE.md before commit: `scripts/gates.sh rust` (both
   workspaces) and, since app.rs is product code in the app's dependency
   tree, the companion-app workspace clippy/test run. `npm run verify` is
   not implicated by these Rust-only changes (no markup/CSS/i18n/keys
   touched; the `overlayBackground_v1` literal was deliberately left for
   the CROSS item #10).
