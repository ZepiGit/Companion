# Implementation Review — Companion feature wave (01, 02, 04, 05, 06, 07, 10)

Reviewer: ImplReviewer · 2026-12-12 · scope: uncommitted working tree (`git diff` + untracked files under `crates/`, `tools/`, `tests/preview/`), checked against `00`–`10`, `REVIEW-FINAL.md`, `REVIEW-FINAL-2.md` and Michel's request.
Method: read-only. I read the code and diffs and ran targeted greps, split across four slice reviewers (06 · 04+01 · 02+07 · 05+10) plus my own cross-cutting pass (storage, IPC, mocks, JS boundary, docs). I re-read every BLOCKER and HIGH finding below at the cited lines. **No build, test, clippy, Playwright or gate was run.** "Will fail" statements come from reading the code, not from running it.

## Overall verdict: CHANGES_REQUIRED

The shared contract layer is solid: 65/19/58 counts, the backend `expected` guard, the exact conflict string, the import events, the local-key protection, the six-tab rail and the network allowlist are all in place. Several features still fail their acceptance criteria. The overlay editor cannot start a pointer drag. The app writes the shared profile document without the compare-and-swap guard. The overlay never re-adopts the winning value after a conflict. One new unit test contradicts its own implementation and will turn the Rust gate red. 07 grew well beyond the "kept small" scope. New `document::eval` bridges were added despite the Rust-only rule.

| Feature | Verdict | One line |
|---|---|---|
| 01 Adaptive overlay profiles | **PARTIAL** | Parsing, inheritance, allowlists, AND-mask and resolver are right; the move-mode revision is never enforced and conflict recovery is incomplete (B1, H1, H5) |
| 02 Situational buy alternatives | **PARTIAL** | Rules, shared 2200-gold threshold, exclusions and pricing are right; the native row does not wrap, the identity check is too narrow and the real-catalog fixture is missing |
| 04 Shared overlay editor | **FAIL** | Pointer drag cannot start (B2); new eval bridges (H3); no move-mode lock or Reset conflict check; keyboard reaches only one panel; required controls missing |
| 05 Champion notebook + champ-select summary | **PARTIAL** | Schema, bounds, export/import privacy and the accepted-draft summary are right; Save reports success before the write is confirmed, and matchup drafts are silently lost |
| 06 Patch tab + one-time badge | **PARTIAL** | Badge semantics, rail, allowlist, safe rendering and D1 option B are right; a test contradicts its implementation (B3), the article waits for history, redirects are always rejected, the two-start test is not real |
| 07 Compact source comparison | **FAIL** | No extra fetch and correct compatibility logic, but it compares seven sections (runes, spells, skills, starter, boots, core, late) instead of up to three core items |
| 10 Pet long-term progression | **PARTIAL** | Milestones on existing art only, schema 1 kept, `u32::MAX` bounded; previews are lost while walking, a new eval bridge was added, and the next condition is not explicit |

Boundary check (CLAUDE.md): **no change** to `lcu_client.rs`, `live_client.rs`, `hold_keys.rs`, `game_config.rs` or `win_overlay.rs` (`git diff --name-only`). No game write, memory read, injection or input automation was added. 02 reads only the inventories the Live Client exposes. The new host is narrowly allowlisted (details under 06). **Boundary: PASS.**

---

## Findings by severity

### BLOCKER

**B1 — App writes `overlayProfiles_v1` without the `expected` guard (01/04, contract 00:33).**
- Evidence: `crates/companion-app/src/settings/overlay/editor.rs:418-419` (Save) and `:448-449` (Reset) call plain `store_set`. `crates/companion-app/src/state.rs:478-484` always serializes `expected: None` ("The main window sends no guard of its own yet").
- Impact: the overlay sends a guarded drop (`crates/companion-overlay/src/app.rs:796`), but an app save races it unguarded. The app can silently overwrite a native drop for another target that has already committed but whose event has not arrived yet. The cross-process acceptance case in `00:35` cannot pass. The app-side conflict branch at `state.rs:181-230` is dead code for this key.
- Fix: add `AppState::store_set_expected(key, value, expected: Option<String>)`. It queues the mutation with `StorageExpected { value: mutation.change.old_value }`, i.e. the decision-time value. Use it for every write to `overlayProfiles_v1` (Save, Reset, Automatik toggle). Legacy writers keep omitting the field. Add the test from `00:35` in both directions: app wins/overlay loses and overlay wins/app loses, the loser adopts the winner's value without a storage warning, and a later targeted save keeps both targets.

**B2 — Editor pointer drag can never start (04:15).**
- Evidence: `crates/companion-app/src/settings/overlay/editor.rs:51-54`: `MEASURE_SCRIPT` *returns* JSON. `:250-251` reads it with `eval.recv::<String>()`, which only receives `dioxus.send(...)` messages (compare the working pattern in `backend_web.rs:53-59`, `champs/detail/web_hooks.rs:209,270`). `stage_rect` is never set, so `onpointerdown` returns at `:603` (`let Some(rect) = *stage_rect.peek() else { return }`) before any hit test.
- Impact: the core interaction of feature 04 does nothing. SSR tests cannot catch this, and no Playwright case drives a real pointer drag.
- Fix: remove the measurement bridge (see H3). Compute stage-relative coordinates from Dioxus pointer data (`event.element_coordinates()`) and the stage size from `onmounted` → `MountedData::get_client_rect()`, both pure Dioxus/Rust. Add a Playwright case in `tests/preview/next/` that drags a panel and asserts the saved `u,v`.

**B3 — New unit test contradicts its implementation, so `cargo test` in the app workspace goes red (06).**
- Evidence: `crates/companion-app/src/patch/model.rs:35-52`: a slug mismatch falls through to the exact-title check (`title == champion.name`). `:140` asserts `!section_matches(&ahri, &change(Some("ahris"), "Ahri"))`. Slug `"ahris"` ≠ `"Ahri"` and the title `"Ahri"` equals the name, so the function returns `true` and the assertion fails.
- Fix: choose one identity rule. Recommended (06:22 "exakte IDs/Slugs … nie Teilwortsuche"): when a section carries a slug, the slug (plus the Wukong↔MonkeyKing alias) decides; title matching applies only to sections without a slug. Keep the negative test.

### HIGH

**H1 — The overlay conflict loser never adopts the winner (00:35, REVIEW-FINAL-2 B2 note 2).**
- Evidence: `crates/companion-overlay/src/cli.rs:918-933`: on `storage-conflict: <key>` it calls `write_conflict`, `settle_profile_write` and `refresh_profiles_now`. `store.rs:1178-1202` only re-resolves the rolled-back local value. Nothing calls `storage_initialize`. The winner's `app-storage-changed` was dropped while the ticket was pending (`prefs.rs` `apply_remote_change`), so the overlay keeps a stale document until restart.
- Fix: after `write_conflict`, issue `storage_initialize` on the session (as `backend_pipe.rs:43-49` does) and apply **only** the conflicted key through `apply_remote_change` (`source_id` ≠ `overlay`), not `apply_storage_snapshot` (which would replace the whole PrefStore). Then `refresh_profiles_now`. No retry. Test: the overlay loses, the winner's event is dropped, and the overlay ends on the winner's value without `write_failed`.

**H2 — Native move mode records the document revision but never enforces it, and game end does not break the freeze (04:16, 01:20).**
- Evidence: `crates/companion-overlay/src/store.rs:455-462,665-674` stores `MoveFreeze.document_raw`. Nothing compares it at drop: `app.rs:779-796` merges into the *current* `profiles_raw()`, so the backend guard compares against that newer value and passes. `crates/companion-core/src/overlay/profiles.rs:1202-1205` returns `OutOfGame` before the frozen-context check, so the drag is not discarded at game end. `refresh_profiles_now` returns early while moving (`store.rs:1179`).
- Fix: in `save_profile_drop`, refuse (discard the drag, no legacy fallback) when `profiles_raw() != freeze.document_raw`, and send `expected = freeze.document_raw`. Treat `OutOfGame` and a session change during move mode as `context_broke`. Add native tests for a foreign revision during move mode and for game end during move mode.

**H3 — New product `document::eval` bridges (00:22, 04:15 "Keine neue Script-Bridge", 10:22; user: JS only in *existing* named constants).**
- Evidence: `crates/companion-app/src/settings/overlay/editor.rs:51` (new `MEASURE_SCRIPT`), `:941-947` (inline `setPointerCapture` script), `:952-958` (inline `focus()` script). `crates/companion-app/src/settings/appearance.rs:311-314`: an inline eval writes `window.__companionPetPreview`.
- Fix (editor): use Dioxus `onmounted` + `MountedData::set_focus(true)` for focus and `get_client_rect()` for size. For drags, capture pointer moves on an editor-bounded full overlay element while dragging (04:15 "deckende, auf den Editor begrenzte Drag-Fläche"), so no capture script is needed.
- Fix (pet): put the preview request into a Rust signal that the pet host already reads. The existing named `machine_script` (`crates/companion-app/src/pet.rs`, `page_timer`) is the only place it may cross to the page.

**H4 — 07 is far beyond the approved "small core-items" scope (07:12-14,19; user: "kept small").**
- Evidence: `crates/companion-backend/src/recommendations/sources.rs:104-136` snapshots rune pages, spells, skills, starter, boots, core and late. `crates/companion-core/src/rec_model/comparison.rs:39-47` declares `SECTION_ORDER: [SectionKey; 7]`. `crates/companion-app/src/champs/detail/comparison.rs:122-151` renders every section. Both mocks carry the full section objects (`tools/standalone/backend.js` `sources[].sections`, `tools/preview/mock-bootstrap.js` same).
- Fix: shrink the wire row to `{provider, championId, mode, modeVariant, queue, position, region, tier, patch, stale, core:[≤3 ids]}` (07:12). Drop the other six sections from `sources.rs`, `comparison.rs`, the UI, the mocks, the README and the tests.

**H5 — App saves are not locked during native move mode, and Reset skips the target-conflict check (00:31, 01:22).**
- Evidence: `crates/companion-app/src/settings/overlay/editor.rs:361` `can_write = bound && !rejected && !saving` (no move-mode term). `:440-449`: Reset calls `remove_target` on the current mirror without comparing against `opened_from`, unlike Save (`:387`).
- Fix: add `!move_mode_active` (from the existing `move-mode` state) to `can_write` and to both handlers. Do not start move mode from the editor while `saving`. Route Reset through the same opened-from conflict check as Save.

**H6 — Notebook reports success before the write is confirmed; a failed draft is lost (05:12-13).**
- Evidence: `crates/companion-app/src/champs/detail/mod.rs:827-829` calls `store_set` and immediately `save_error.set(None)`. `crates/companion-app/src/champs/detail/notes.rs:155-166` closes the form as soon as the error is `None`. `store_set` is optimistic (`state.rs:424-435`). A backend rejection rolls the mirror back after the form has already closed, so the draft is gone and no localized error appears.
- Fix: `let seq = state.write_seq(); state.store_set(...); spawn(flush_errors_since(seq))`. Close the form only when the result is free of `championNotes_v1`. On failure keep the draft and show the localized error next to the stored note (render the stored text in the editing branch too, `notes.rs:344-359`).

**H7 — Notebook drops matchup drafts on a champion switch (05:12 "nie unfertige Änderungen still verlieren").**
- Evidence: `crates/companion-app/src/champs/detail/notes.rs:117-122` stashes only the general build/strategy pair. `:137-146` clears `matchup_form`, `draft_enemy`/`draft_matchup` without stashing.
- Fix: stash matchup drafts by `(champion, enemy)` together with the open form state, or ask "discard draft?" before the switch. Restore the draft on return.

**H8 — Pet previews are consumed while the pet walks, and do nothing under reduced motion (10:22,25).**
- Evidence: `crates/companion-app/src/pet.rs:292-294` reads **and clears** `window.__companionPetPreview` on every walk tick. The preview is honoured only in the standing branch (`:1269-1278`). Reduced motion or a static drawing skips earlier with `continue` (`:1229-1230`). A click during a walk, or with reduced motion on, is lost without effect.
- Fix: keep the pending request in Rust walk state until a standing tick consumes it, or until a prohibited context (game, hidden, pet off) discards it on purpose. Under reduced motion, show the milestone's existing static frame (10:25). Add a behavioral test: click during a walk → frame plays at the next stand; reduced motion → static frame; counters unchanged.

**H9 — The full patch article waits for match history (06:22 "darf … dessen Anzeige [nicht] verzögern").**
- Evidence: `crates/companion-app/src/patch/mod.rs:115-148`: `await GetPatchNotes`, then `await GetMatchHistory`, and only then `view.set(PatchView::Ready …)`.
- Fix: set `Ready { payload, top: vec![] }` as soon as the notes arrive. Load history in a second guarded task that fills `top` under the same `LoadSequence` ticket.

**H10 — The single permitted trailing-slash redirect is always rejected (06:16).**
- Evidence: `crates/companion-backend/src/patch_notes.rs:983-985`: `if !attempt.previous().is_empty() { error }`. In reqwest, `previous()` already holds the original URL on the first redirect, so every redirect is refused. `browser_url`/fetch paths are built without a trailing slash, so a canonical 301 to `/…-notes/` turns into `FetchFailed` [INFERENCE: depends on whether Riot redirects; not fetched].
- Fix: allow exactly one hop (`previous().len() > 1 → error`) and require the target to equal the previous URL with only a trailing `/` added (same scheme, host, port, path). Unit-test the policy with a local redirect fixture.

### MEDIUM

**M1 — The patch badge treats a missing `manifestStale` as fresh (06:7 "explizit `manifestStale=false`").**
- Evidence: `crates/companion-ipc/src/payloads/catalog.rs:141` `stale: self.manifest_stale.copied().unwrap_or(false)`, consumed by `crates/companion-app/src/state.rs:615-627`.
- Fix: in `evaluate_patch_start`, parse `ManifestStatus` and require `manifest_stale == Field::Value(false)`. Leave the catalog fallback untouched. Add absent and null cases.

**M2 — The hidden Patch tab loads notes and history at startup (06:16 "Nur beim Öffnen, explizitem Retry oder Sprachwechsel").**
- Evidence: `crates/companion-app/src/router.rs:278-286,323-324`: all panels are mounted and `PatchTab` renders inside the inactive panel. The effect at `crates/companion-app/src/patch/mod.rs:82-120` has no active-tab condition.
- Fix: gate the first load on `*state.active_tab.read() == TabId::Patch` (or on `patch_visited`). Keep invalidation on language, family and account changes.

**M3 — Article parser can drop text and alt text and accept truncated bodies (06:17).**
- Evidence: `crates/companion-backend/src/patch_notes.rs:542-567` walks `child_elements()` only, so mixed text nodes are lost. `:613-630` keeps `img[alt]` only when the paragraph text is empty. `:790-817` accepts any non-empty body.
- Fix: walk nodes (text + element) in order, keep inline alt text, and fail closed (`InvalidResponse`) without `patch-notes-container` or with a truncated document. Add fixtures for mixed text, an inline image, truncation, Wukong and an item heading (REVIEW-FINAL 06 note 2). The current fixture covers only Akshan/Briar.

**M4 — "Open article" fails silently after a language fallback (06).**
- Evidence: `crates/companion-app/src/patch/mod.rs:241-244,302-306` opens with the UI language. `crates/companion-backend/src/inproc.rs:822-827` requires a cache entry for that locale, but the fallback article is cached under `en-us`. The error is discarded at `patch/mod.rs:220-228`.
- Fix: open `target=article` with the release's validated locale. Show a localized error when opening fails.

**M5 — The two-start badge test seeds the expected state instead of proving persistence (06:26, 00:39).**
- Evidence: `tests/preview/next/patch.spec.js:16-26` visits Patch, then restarts with `?patchSeen=16.18` (`tools/preview/mock-bootstrap.js:331-333`). The test passes even if detection never writes.
- Fix: run two real starts over one persisted mock store, restart **without** visiting and without a seed, and assert no badge. Add cases for an early visit and a write failure. A Rust test over `evaluate_patch_start` with a fake backend is the cheaper equivalent.

**M6 — The mocks lack the patch failure states (00:24, 06:28).**
- Evidence: `tools/preview/mock-bootstrap.js` `patchNotesFixture` and `tools/standalone/backend.js:135-154` always return `status:"fresh"`.
- Fix: add selectable `stale` / `unavailable` (`articleNotFound`, `unsupportedSeason`) / error / offline outcomes in both mocks, with visible assertions in `patch.spec.js`.

**M7 — The editor is missing required controls, discards drafts on target change, and is invisible to settings search (04:13-15,22-23).**
- Evidence: `crates/companion-app/src/settings/overlay/editor.rs:57-62` has three fixed viewports and no custom size. There is no scene selector (Rift/ARAM-Mayhem/Arena/Loadscreen), no fixed-layer/calibration references, no scale handle (slider only) and no drag-ordering in the layer list. A target change reseeds and loses the draft. `settings/overlay/mod.rs:91-105` search does not include editor content.
- Fix: implement the missing controls, ask before discarding a dirty draft on target change, and register editor terms with the overlay search.

**M8 — Keyboard reaches only one editor panel; Escape misses mouse drags (04:15, 00:40).**
- Evidence: `editor.rs:686-708,724-735`: layer buttons are `tabindex:-1`, only the selected panel is tabbable, and arrows move rather than select. Escape is bound only on panels, but a stage pointer-down does not focus a panel.
- Fix: make the layer list a keyboard-operable listbox (arrows select, Enter focuses). Bind Escape on the editor root and return focus to the trigger.

**M9 — A global Reset brings back legacy `{x,y}` instead of factory placement (04:13).**
- Evidence: `editor.rs:440-449` removes the default layer. `crates/companion-core/src/overlay/panels.rs:417-428` then falls back to `overlayPanelPos_v1`.
- Fix: add the factory-default marker the plan describes (`defaultLayout.factory=true` or equivalent) that ignores legacy coordinates without deleting them. Consume it in native and editor resolution.

**M10 — Two movable registries and two placement types (04:12,21 "kein zweites frei gepflegtes Verzeichnis").**
- Evidence: `crates/companion-core/src/overlay/profiles.rs:230-252` (`MOVABLE_PANEL_IDS`, `Placement`, own scale constants) duplicates `crates/companion-core/src/overlay/panels.rs:143-150,321-325`.
- Fix: keep one list and one placement/scale type in `panels.rs`, and have `profiles.rs` import them.

**M11 — Targeted profile edits strip unknown fields inside known placements (01:12).**
- Evidence: `crates/companion-core/src/overlay/profiles.rs:519-543` parses placements to `{u,v,scale}`, and `:635-658` rebuilds them with only those fields.
- Fix: carry a `#[serde(flatten)] extra: Map` on the placement and write it back unchanged.

**M12 — 02 identity check counts only eligible enemy rows (02:23).**
- Evidence: `crates/companion-core/src/overlay/situational_buy.rs:296-307` filters by team and `isMe` **before** counting keys, so a key shared with an ally or self row still counts as a unique enemy.
- Fix: count keys across all `players` first, then admit only globally unique enemy rows. Add tests for a key on both teams and for a conflicting `isMe`.

**M13 — The native alternative row does not wrap and omits cost and icon (02:25).**
- Evidence: `crates/companion-overlay/src/panels/next_buy.rs:223-227,241-250` measure with `layout_no_wrap`. `:309-324` paint with `TextWrapMode::Extend`. `net_cost` and the icon from `crates/companion-core/src/overlay/next_buy.rs:78-87` are not drawn (the Dioxus row shows the price: `crates/companion-app/src/live/board/next_buy.rs:74-80`).
- Fix: measure and paint one shared wrapped galley at the panel's max width, show the net cost, and honour icon mode. Add native snapshot cases for a long German reason and for scale (second run).

**M14 — 02 acceptance uses a synthetic table instead of the real 16.24.1 slice (02:29, REVIEW-FINAL-2 B1).**
- Evidence: `crates/companion-core/tests/situational_buy.rs:4-8,75-165` hand-builds items (e.g. `3143`/`3075` at 3000 gold).
- Fix: check in a raw 16.24.1 `item.json` slice (3031, 3089, 3072, 3153, 3143, 3075, 3033, 3165, 6609, 3036, 6694, 1055, 2140, 3047 and their components). Build the `ItemDb` through the production importer, and keep synthetic items only for the isolated `!consumable` case.

**M15 — `sources` is not a declared IPC payload field (07:12, 00:24).**
- Evidence: `crates/companion-ipc/src/payloads/recommendations.rs:162-216` has no `sources`; it lands in `extra`. The backend emits it (`crates/companion-backend/src/recommendations/resolver.rs:504-506`).
- Fix: after H4, add `sources: Field<Vec<SourceRow>>` with round-trip tests for the absent field (old cache) and the populated field.

**M16 — The "next condition" in the pet progress card is a bare number (10:25).**
- Evidence: `crates/companion-app/src/settings/appearance.rs:63-70` renders "<milestone label>: 2". The labels describe effects, not conditions (`i18n.json` `pet.progress.*`).
- Fix: add localized condition strings in all four languages ("2 more accepted meals", "… and a first touch").

**M17 — Coverage claims exceed the tests (00:40, 05:25, 10:29-30).**
- Evidence: `tests/preview/interaction-manifest.js:58-61,64` mark notebook cancel/delete and pet preview as automated. `tests/preview/next/notebook.spec.js:21-100` covers only the happy paths, and no spec touches `.pet-progress`. The hook tests in `crates/companion-app/src/pet.rs:3525-3572,3697-3760` assert script substrings, the "source-text" style the brief rules out.
- Fix: add behavioral cases (notebook rejection with the draft kept, switch retention, cancel/delete, textarea digits, offline create; pet preview via keyboard, during a walk, under reduced motion, counters unchanged). Correct the manifest until they exist.

**M18 — App write queue counts a conflict as a failure (contract 00:34).**
- Evidence: `crates/companion-app/src/write_queue.rs:245-250` calls `record_failure` for every `Err`, so `flush_errors_since` reports a conflict as a failed key. Once B1 is fixed, the editor would show "save failed" instead of the conflict notice.
- Fix: skip `record_failure` when the error equals `STORAGE_CONFLICT_PREFIX + ticket.key()`. Surface it as a separate conflict result that the editor maps to `overlay.editor.conflict` while keeping the draft.

### LOW

- **L1** — `README.md:135-137` promises the digit shortcuts 1–6 without a qualifier. They are installed for wasm only (`crates/companion-app/src/app.rs:134-137`; REVIEW-FINAL 00 note 2). Mark them as web/preview only, or verify the desktop build.
- **L2** — `crates/companion-core/src/overlay/situational_buy.rs:33` sets `MAX_ALTERNATIVES = 3`; the contract is "höchstens zwei" (02:3). Set it to 2.
- **L3** — Build output `crates/companion-app/target/` (~3,800 untracked files) is not ignored; `.gitignore:2` covers only the root `/target/`. Something built the app without the `.cargo/config.toml` redirect. Delete the folder and add `crates/companion-app/target/` (or `target/`) to `.gitignore` so nobody commits it.
- **L4** — The `crates/companion-app/Cargo.lock` diff also rebases several `windows-sys` versions (0.45/0.52/0.59/0.60 → 0.61.2) and removes `getrandom 0.3.4` from one entry. This is incidental lockfile churn from re-resolution. Confirm it with `scripts/gates.sh supply` and `scripts/gates.sh win`.

---

## Verified OK (coverage map for the integrator)

**Contract / storage / IPC**
- `STORAGE_CONFLICT_PREFIX = "storage-conflict: "` is pinned and exported: `crates/companion-ipc/src/commands.rs:323-329`, `lib.rs:29`. `expected` is skipped when absent and has a wire test: `commands.rs:345-351,396-415`.
- The backend compares `expected` under the same connection lock before the upsert, with no change and no event on mismatch: `crates/companion-backend/src/storage.rs:431-448`. Unit test `the_expected_guard_conflicts_without_writing`. Contract test: `crates/companion-backend/tests/contract.rs:499-527`. Dispatch: `inproc.rs:611-622`.
- The overlay unwraps `SessionError::Command` before comparing: `crates/companion-overlay/src/cli.rs:506-517`. `PrefStore::write_conflict` rolls back without recording: `crates/companion-core/src/prefs.rs:523-533`, test `crates/companion-core/tests/prefs.rs:350-380`.
- The app conflict branch rolls back, then fetches a fresh snapshot and adopts only that key: `crates/companion-app/src/state.rs:181-230`. It is unreachable for profiles until B1 is fixed.
- Import: local keys are skipped before the upsert even without a local value, rescued and restored in the same replace transaction, and removed from export (`storage.rs:636-648,666-670,694-704,863-865`). One `app-storage-changed` per changed key after the commit, under the lock, source `settings-import`, `null` on deletion (`storage.rs:707-730`). Tests: `imports_never_touch_the_local_keys_and_the_export_excludes_them`, `an_import_publishes_one_event_per_changed_key`. API-key handling is unchanged.
- Both mocks mirror `expected`, the exact conflict text, local-key export/import and import events: `tools/preview/mock-bootstrap.js` `storage_set`/`import_settings`; `tools/standalone/backend.js:288-325`.
- Running overlay: foreign `app-storage-changed` (including `null`) is applied, and the legacy position cache is keyed by stored value: `crates/companion-overlay/src/store.rs:1258-1264,1381-1433`.
- Counts: `CommandName::ALL` 65 (`commands.rs:91-92`), 19 events unchanged, `PrefKeys::KEYS: [&str; 58]` (`crates/companion-core/src/prefs.rs:136,192-194`). `contract.md` §1 (65) and §4 (58), and README rows for `storage_set expected`, `settings-import`, `get_patch_notes` (`README.md:328,482,488`).
- The overlay host allowlist did **not** gain patch commands (`crates/companion-app/src/desktop/host.rs:902-919`), so the overlay cannot fetch or open patch URLs.

**06**
- Detection: one start task (`state.rs:548-554,603-608`). Non-stale `manifestVersion` only, never `latest_patch()`. Silent initialise, persisted immediately with `write_seq → store_set → flush_errors_since` (`state.rs:632-655`). Session-only signal, cleared on visit (`state.rs:388-398`). The numeric family rules (`16.9 < 16.10`, hotfix equal, regression, corrupt value) are in `crates/companion-core/src/patch.rs:187-219` and `tests/patch.rs:55-112`.
- Network: exact host, HTTPS, no credentials, query or fragment, narrow path parser (`patch_notes.rs:164-211,230-270`). 2 MiB decompressed cap checked per chunk while streaming (`:1048-1057`). 4 s budget (`:47`), request coalescing (`:1091`). No caller-supplied URL. `open_patch_notes` rebuilds the URL from validated family/locale/target and requires a cached article (`inproc.rs:809-832`). `updates.rs` stays GitHub-only. Host documented in `docs/DECISIONS.md:606-625`, `README.md:139-142`.
- D1 option B (candidate `major+10`, accepted only when slug and title number match exactly): `crates/companion-core/src/patch.rs:111-119`, `patch_notes.rs:375-410,777-792`.
- Rendering: typed text blocks through RSX, no `dangerous_inner_html`, no body links, images as alt text only (`crates/companion-app/src/patch/mod.rs:347-407`).
- Personal block: stored `own_account` PUUID, all queues, row PUUID filter, `champion_summary_from_matches`, top five, Wukong alias (`patch/mod.rs:92,128-129,204-213`; `model.rs:41-47,65-70`).
- Rail: order `live,recs,builds,patch,profile,settings`. Badge inside the button outside `.tab-label`, in the accessible name, semantic token, no animation (`router.rs:25-47,124-149`; `assets/style.css:346-357`). Shell, standalone and native-smoke specs extended. `scraper 0.23` is backend-only (`crates/companion-backend/Cargo.toml:52`).

**01 / 04**
- Context keys limited to `RIFT|ARAM|MAYHEM|ARENA|RIFT:<role>`. Fieldwise inheritance, explicit empty `hidden` resets (`profiles.rs:381-396,830-888`). The profile mask is ANDed with master, window, hold and freshness (`profiles.rs:968-969`; `crates/companion-overlay/src/gate.rs:400-430`). No profile path calls the loadscreen or tracker setters.
- Geometry `free = max(0, viewport − size×scale)` with no division at zero (`panels.rs:361-402`). Native per-panel visual transform, scaled frame and hitbox, reverse hit order (`crates/companion-overlay/src/app.rs:978-983,1633-1662,2095-2117`).
- `itemdiff.movable = false` changes the golden in exactly that field (`registry.rs:411-417`; `golden/overlay_cards.json:235`). The overlay waits for its in-flight profile ticket before the next drop (`app.rs:785-787`).

**02**
- Shared threshold `is_final && !consumable && gold >= COMPLETE_MIN_GOLD` with no copy (`items/import.rs:18`, `items.rs:24`, `situational_buy.rs:266-273`). The five rule rows, wounds before armour, never `3033` + `3036` together (`:135-199`). Exclusions and independent `net_cost` (`:157-163,216-250`). Called after normal target resolution, and the board uses the same helper with the live snapshot (`overlay/next_buy.rs:219-242`; `live_board/next_buy.rs:302-328`). `aria-describedby` in Dioxus. Wording describes observed items in four languages. `overlay_next_buy.json` golden unchanged. Negative tests for 1055/2140/3047 are present (on synthetic data, see M14).

**05**
- Positive IDs, 2,000-character fields counted in Unicode, ≤32 matchups, ≤1 MiB, fail-closed parse, unknown fields preserved (`crates/companion-core/src/notes.rs:120-155,302-335,495-521`). Editor outside the recommendation container, so it works offline (`champs/detail/mod.rs:676-679`). Save merges with the current document (`mod.rs:743-768,825-826`).
- Summary only from the accepted, sequence-checked draft in champ select (`draft_board/session.rs:904-919`; `live/draft/mod.rs:611-617`). Exact enemy match, disclosure, no placeholder (`live/draft/note_summary.rs:48-57,76-98`). The textarea digit guard (`router.rs:350-362`).

**07**
- Snapshot taken from candidates the resolver already holds, before consumption. Attached before `cache_put_resolved`. `choose_candidate` unchanged. No extra fetch (`resolver.rs:411-445,477-510`).
- `candidate_compatible` semantics: AUTO compares only the same resolved lane, region/tier/patch are labels only, stale or partial rows are excluded (`rec_model/comparison.rs:379-411,475-495`). Reuses the page's `last_rec`/sequence (`champs/detail/comparison.rs:179-209`).

**10**
- Milestone table with the plan's IDs and thresholds and existing frames/gestures only. No new assets (`crates/companion-core/src/pet.rs:1424-1475`). Schema 1, extra boolean flags inside `milestones`, unknown flags kept (`:1315-1356`). Derived flags without a write storm (`:1369-1377`). `u32::MAX` saturation and the named core test (`crates/companion-app/src/pet.rs:1957-1963`; core `pet.rs:2169`). Invitation-precedence assertion kept (`app pet.rs:3417-3419`). The eleven pet settings and two interactions are unchanged (`interaction-manifest.js:31-32`).

**i18n**: 91 new keys in `crates/companion-core/assets/i18n.json`, all with non-empty `en/de/es/ko` (checked by a script against `HEAD`). The keys with identical en/de/es text are legitimate (viewport sizes, "Build").

---

## Suggested fix order

1. **Gate unblockers:** B3 (test vs. implementation). Then B1 + M18 + H1 + H2 + H5 together: they are one conflict and move-mode change set across `state.rs`, `write_queue.rs`, `editor.rs`, `cli.rs`, `store.rs`, `app.rs`, with the two-direction test from `00:35`.
2. **04 editor:** B2 + H3 (Dioxus-only pointer and focus), then M7–M11.
3. **07 shrink** (H4, M15): small, isolated, mostly deletion.
4. **06:** H9, H10, M1–M6, L1.
5. **05:** H6, H7. **10:** H8, the H3 pet part, M16. Then M17 for both.
6. **02:** M12–M14, L2.
7. Hygiene: L3, L4. Then the gates `00:41` names: `scripts/gates.sh rust` (overlay `--test-threads=1`), `win`, `supply`, then `npm run verify` with a second snapshot run.
