# Independent Plan Review — Companion Feature Wave

Reviewer: PlanReviewer · 2026-12-12 · scope: `00`, `01`, `02`, `04`, `05`, `06`, `07`, `10` in this folder.

## Overall verdict: CHANGES_REQUIRED

No plan may go to a worker as written. Two plans (02, 06) are not implementable or contradict the request; the other six need the corrections listed below. None of the plans proposes a game write, memory read, injection or input automation, and all of them stay in Rust/Dioxus/egui.

| Plan | Verdict | Blocking reason in one line |
|---|---|---|
| 00 Integration sequence | PARTIAL | Wrong badge sequence, wrong claim about the preview mock, missing contract pins, no owner for shared files |
| 01 Adaptive overlay profiles | PARTIAL | Three "switches" are backend-owned; base/default layout and write-back are undefined; conflicts with 00 |
| 02 Situational buy | **FAIL** | Both rule families depend on data that does not exist; the overlay process has no recommendation payload |
| 04 Overlay editor | PARTIAL | Panel IDs cannot come from `companion-overlay`; no viewport source; scale has no native consumer and is dropped by the native drag |
| 05 Champion notebook | PARTIAL | Notes never appear at champion select (the requested trigger); export/import behaviour undecided; no bounds |
| 06 Patch tab + badge | **FAIL** | Badge semantics contradict the request; Data Dragon ↔ patch-notes version mapping missing; article link cannot use the existing open path; scope creep to items/runes |
| 07 Source comparison | PARTIAL | The stated refusal rule makes the card show "not comparable" for the default source pair |
| 10 Pet progression | PARTIAL | Self-blocking on design gates; schema change ignores the second validator; no milestone table |

How I checked: every cited file was opened in the current tree (no graph output). I ran read-only `grep`/`sed`, fetched the official patch-notes index and one article once, and ran no build, test or gate. Citations I did not open are marked "not verified".

---

## Cross-cutting findings (apply to every plan)

**C1 — Contract pins the plans do not name.** A new command, event or storage key breaks these, and `00:41` mentions only the first:

- `crates/companion-ipc/tests/names.rs:44-51,65,76-77` — counts 63 commands / 19 events against `.scratch/rust-rewrite/contract.md`.
- `crates/companion-ipc/tests/names.rs:126-147` — the README command and event tables must list exactly `CommandName::ALL` / `EventName::ALL`.
- `tests/preview/runtime-contract.spec.js:32,40-41,82-89` — asserts 63 commands and requires a handler for each in **both** JS mocks (`tools/preview/mock-bootstrap.js`, `tools/standalone/backend.js`).
- `crates/companion-core/src/prefs.rs:122-125` and `crates/companion-core/tests/prefs.rs:227-228` — `KEYS: [&str; 55]` against `contract.md`.

Correction: each plan that adds a command or key must list these files as owned edits, with the new counts.

**C2 — "Fully Rust" needs one precise sentence.** Product code stays Rust. Two things are still JavaScript by repo design and the plans must say so, or a worker will either refuse them or add product JS:

- Page behaviour that markup cannot express runs as a named script constant inside a Rust module through `document::eval` (`crates/companion-app/src/live/board/bridges.rs:23-40`, `crates/companion-app/src/pet.rs:1459-1471`). Plans 04 and 10 need this; no new `.js` product file is allowed.
- The preview mocks and Playwright specs are test-only tooling (CLAUDE.md rule 4) and **must** be extended for new commands, tabs and controls.

**C3 — Shared hot files have no owner.** All seven features edit `crates/companion-core/src/prefs.rs` (`KEYS`), `crates/companion-core/assets/i18n.json`, `tests/preview/interaction-manifest.js`, `.scratch/rust-rewrite/contract.md`, `README.md` and `CHANGELOG.md`; 01 and 06 both edit `AppState::apply_event`/boot in `state.rs`; 02 and 07 both touch the recommendation payload. `00` must name one integration owner for these files or a strict serial order.

**C4 — Missing gates.** `00:43` omits `npm run verify` (mandatory before every commit, CLAUDE.md rule 1), `scripts/gates.sh win` (the editor, patch link and profile code have `#[cfg(windows)]` paths only the `windows-app` job compiles), the single-thread run of the overlay tests, and the rule that frozen goldens/snapshots change only with a second confirming run.

---

## 00 — Integration and sequence plan · PARTIAL

Verified correct: `00:6` (`state.rs:434-470` boot, `prefs.rs:359-523` write model), `00:7` (`shell.rs:48-91`, `router.rs:14-39,256-351`), tab order Live · Champions · Builds · Patch · Profile · Settings.

Corrections:

1. **`00:12` is wrong.** "Ensure web preview uses a Rust mock backend response" — the web build's backend forwards every command to `window.__TAURI__` supplied by `tools/preview/mock-bootstrap.js` (`crates/companion-app/src/backend_web.rs:1-12`). Replace with: "extend both JS test mocks and the fixtures; see C1".
2. **`00:20` badge sequence contradicts the request.** See 06, finding 1. Also "detect current Data Dragon patch" cannot run inline in boot: the patch arrives asynchronously with the manifest (`crates/companion-app/src/data/static_data.rs:497-507`) and may be the stale list of a failed recheck (`crates/companion-backend/src/static_data.rs:569-590`).
3. **`00:26` names "provider evidence" as a situational-buy input.** The overlay process builds the panel from `(live, items, prefs)` only (`crates/companion-core/src/overlay/next_buy.rs:88`) and never fetches recommendations. See 02.
4. **`00:29` "build/runes"** as personalisation sources: no rune preference key exists (`prefs.rs:33-103`). See 06, finding 5.
5. **`00:36` conflicts with `01:16`.** 00 says manual editor changes "win for the active profile" (implies write-back into the profile); 01 says a profile changes only on explicit "save current layout". Pick one. Recommended: explicit save only; an auto-switch never overwrites unsaved manual changes without first storing them in the base layout (see 01, finding 2).
6. **Ordering.** State that profiles (01) store the raw string values of an allowlisted key set, so the editor's later extension of `overlayPanelPos_v1` (04) needs no profile schema change. Without that sentence 04 must land before 01, not after.
7. Add C1, C3, C4. Add: the official patch-notes host is a new network destination and needs a `docs/DECISIONS.md` entry and a README mention.

---

## 01 — Adaptive overlay profiles · PARTIAL

Verified correct: `context.rs` normalisation (file ends at line 172, so the cited `120-175` overruns), key list `prefs.rs:33-103`, `registry.rs` cards, `gate.rs:26-118`, `layout.rs:58-92`, `settings/overlay/mod.rs:108-223`. Keeping selection out of `companion-overlay` (`01:18`) is right: the overlay only mirrors storage (`crates/companion-overlay/src/store.rs:1221-1228`).

Corrections:

1. **Not every switch is a storage key (Vanguard/consent relevant).** Three of the eleven cards are backend-owned: `Source::Loadscreen`, `Source::Jungler`, `Source::Relic` (`crates/companion-core/src/overlay_cards/registry.rs:23-35,241,255,286`). They change only through `SetLoadscreenEnabled`, `SetJungleTrackerConfig`, `SetRelicTrackerEnabled` (`crates/companion-app/src/settings/overlay/runtime.rs:629,642,844`). A profile that writes `jungleTracker_v1`/`relicTracker_v1` through the storage queue bypasses that ownership and would switch a capture-based tracker on without its consent step. **Fix:** define the profile key allowlist explicitly as the eight storage switches (`itemProgress_v1`, `skills_v1`, `itemdiff_v1`, `timers_v1`, `inhibitors_v1`, `mayhemTier_v1`, `wards_v1`, `jungleRoute_v1`) plus `overlayHold_v1`, `overlayOpacity_v1`, `overlayItemMode_v1`, `overlayPanelPos_v1`. Exclude the three backend-owned ones and say so in the UI.
2. **No base layout is defined.** The live keys are the runtime representation (`01:14`), so applying a profile overwrites the user's current values. The plan never says what restores them when the next context has no profile. **Fix:** when automatic profiles are first enabled, snapshot the current values as the `default` profile; a context without a match applies `default`.
3. **"Atomic" has no mechanism.** There is no batch write: `with_store` queues one write per key (`state.rs:365-380`), the overlay receives one `app-storage-changed` per key, and a failed write rolls back only its own key (`prefs.rs:496`). **Fix:** specify the write order (positions and holds first, switches last), accept per-key events, and define the failure rule: on any rolled-back key, report through the existing `flush_errors_since` path (`state.rs:303-306`) and do not mark the profile as applied.
4. **Name the race guard.** Use `contextGeneration` and `sessionKey`, which both events already carry (`crates/companion-backend/src/live_client.rs:294-295`, `lcu_client.rs:280`). Apply only when the `(mode, role)` identity changes, never per 4 Hz `live` tick (`live_client.rs:155`), and never while move mode is active.
5. **Mode/role vocabulary.** Profile keys must use `GameContext.mode` (`RIFT|ARAM|MAYHEM|ARENA`; `UNKNOWN` never selects a profile) and `GameContext.role`, which exists only for Rift (`context.rs:150-154`). The plan's example "ARAM" profile is therefore mode-only by construction; state it.
6. **Native drags.** The overlay writes `overlayPanelPos_v1` itself on drop (`crates/companion-overlay/src/app.rs:524-549`). Say whether such a change stays live-only until "save current layout" (recommended, consistent with finding 5 of 00).
7. Tests to add to `01:26`: allowlist rejects backend-owned keys; base-layout restore; partial write failure.

---

## 02 — Situational buy recommendations · FAIL

Verified correct: model and renderer locations (`overlay/next_buy.rs:1-223`, `live_board/next_buy.rs`, `build.rs:420,439`, `items/availability.rs:13-24,181-206`), the 4 Hz poll, and the "no purchase automation, no LCU write" limits.

Blocking findings:

1. **Both rule families have no data.** `02:15` allows a healing rule only "where the provider payload explicitly identifies" healing, and an armor/MR rule only "when the live payload supplies numeric scores". Neither exists: no provider payload carries a healing marker (a tree-wide search for heal/grievous terms hits only `augment_tiers.rs`), and the per-player live summary publishes level, K/D/A, ward score, spells and items, with no armor, MR or damage field (`crates/companion-backend/src/live_client.rs:775-807`). As written the feature emits zero alternatives forever, or the worker invents evidence, which violates D-04 (`docs/DECISIONS.md:36`).
2. **The overlay cannot read a recommendation payload.** `NextBuyModel::build(live, items, prefs)` (`overlay/next_buy.rs:88`) is the whole input set; the overlay process issues no `FetchRecommendations`. `02:14` ("the already loaded recommendation payload") and `02:18` therefore need a new pipe path or a network call, which the plan itself forbids.

Required redesign before implementation:

- **Evidence = enemy inventories only.** Enemy items are in the `live` payload (`players[].items`) and visible on the in-game scoreboard, so they are permitted evidence. Classify them with the Data Dragon tags `ItemDb` already carries (`crates/companion-core/src/items/db.rs:95`).
- **Write the rule table into the plan.** For each rule: signal (for example "≥ N completed enemy items tagged LifeSteal/SpellVamp"), threshold, candidate item IDs, reason key. Anti-heal items have no Data Dragon tag, so the candidate list is a small curated ID list that must pass `item_allowed(id, ctx, Purpose::Target)` for the running mode or be dropped. Requested example to cover: "much enemy healing → anti-heal".
- **Drop `02:18`** (provider extension) from this wave.
- **State the exclusions:** alternatives only with `View::Rows`; never for `Hidden`, `Note`, `emptied`, mode `UNKNOWN`; never an item already owned or already in the active build.
- **Wording:** reason text states the observed fact ("3 enemy lifesteal items"), not a judgement.
- **Tests/goldens:** `tests/golden/overlay_next_buy.json` stays byte-identical for no-signal inputs; overlay panel snapshots that change are regenerated deliberately with a second run. `aria-describedby` (`02:19`) applies to the Dioxus board only; egui shows the reason as visible text.

---

## 04 — Shared interactive overlay editor · PARTIAL

Verified correct: `gate.rs:26-118` (six `MOVABLE`), `overlay/panels.rs:1-133`, `drag.rs`, `app.rs:524-554`, `AppState::store_set` (`state.rs:348`), pointer-capture precedent in `bridges.rs`. Editing only preferences keeps the Vanguard boundary intact.

Corrections:

1. **The cited ID source is unreachable.** `companion-app` depends on `companion-overlay` only on Windows (`crates/companion-app/Cargo.toml:66-72`); the web build that the preview suite tests cannot import `gate::Panel`. **Fix:** the editor's panel list lives in `companion-core`.
2. **The two existing lists disagree.** Core marks seven panels movable including `itemdiff` (`overlay_cards/registry.rs:401-445`); the overlay moves six and excludes it (`gate.rs:72-79`). **Fix:** make one core list authoritative, have the overlay consume it, and decide `itemdiff` explicitly.
3. **Default placement is overlay-private.** The anchor table and stack live in `crates/companion-overlay/src/layout.rs:22-67`. "Save produces a layout … without conversion drift" (`04:23`) requires moving both to core and using them from both renderers.
4. **No viewport source.** Stored positions are absolute CSS px in the overlay window's logical space (`overlay/panels.rs:17-22`). The app has no knowledge of that viewport or of measured panel sizes (the overlay falls back to 160×60, `layout.rs:22`). **Fix:** define how the editor learns the real viewport (for example a last-known viewport the overlay reports), and what it shows before one is known.
5. **Scale is half a feature.** Scaling is in the request, but no per-panel scale exists in the overlay (no scale in `layout.rs`, `drag.rs`, `panels.rs`). The plan persists a scale and never plans the egui work to apply it to the six panels. Also, the native drag rewrites the entry as `{x, y}` only and would drop a stored scale (`app.rs:538-541`). **Fix:** add the native consumer and the preserving write as explicit steps, with bounds (state the numbers).
6. **"Replace" vs "remain".** `04:4` says replace the per-card affordances; `04:25` says they remain, and the manifest pins eleven disclosures (`tests/preview/interaction-manifest.js:35`). Make it additive.
7. **"Reorder"** (`04:4`, `04:26`) is undefined; the native order is fixed. Define it or remove it.
8. Minor: `settings/overlay/preview.rs` is the item-card preview and hotkey diagram, not a general preview host (`preview.rs:1-11`). A new settings section also shifts the search index layout (`settings/overlay/mod.rs:124-125`).

---

## 05 — Champion-specific notebook · PARTIAL

Verified correct: `storage.rs:748-794` (export redacts only the two API keys), `prefs.rs` write model, `detail/mod.rs:86-123`. `detail/mod.rs:249-423` and `detail/actions.rs` not verified line by line. Textareas do not trigger the digit shortcuts (`router.rs:329-340`).

Corrections:

1. **Requested trigger is missing.** The approved idea is that notes "appear automatically at the next matching champion selection". The plan shows them only on the Champions-tab detail page (`05:17-18`). During champion select the user is on the Live tab; the Champions tab opens only on an advisor click (`crates/companion-app/src/live/draft/mod.rs:374-385`). **Fix:** add a read-only matching-note summary to the Live tab's champion-select view for the own pick (main window only, never the overlay), with a link into the editor.
2. **Export/import is undecided and can lose data.** `05:19` is ambiguous. Fact: the export contains every `app_state` key except the two secrets (`storage.rs:753-762`) and is described as a shareable file (`storage.rs:769-770`); a replace import deletes every non-secret key (`storage.rs:583-587`). So notes are exported automatically, and excluding them from export would make a replace import delete them. **Fix:** decide one of (a) notes are exported, with a visible notice on the backup card, or (b) notes are excluded from export **and** preserved across both import modes like the secrets. State merge behaviour too (an imported notes document replaces the local one wholesale).
3. **"Bounded" has no numbers.** The backend limit is 5 MiB per value (`storage.rs:18`), and every stored key is mirrored in memory and broadcast to the overlay process. **Fix:** fix maximum notes per champion, title and body length, and total document size; or use a per-champion key family like `profile_cache_v1_<puuid>` (`prefs.rs:118-120`) so one edit rewrites one small value.
4. **Context mapping.** The detail page works with the browse context built from `mode_v1` and the selected lane (`detail/mod.rs:96-110`), not with `GameContext`. Define the mapping to the canonical `RIFT|ARAM|MAYHEM|ARENA` and role set, so a note saved in the Champions tab matches the live context.
5. Optional, from the idea text ("matchups"): an optional opposing-champion field. Decide in or out explicitly.

---

## 06 — Patch radar tab and one-time New badge · FAIL

Verified correct: tab placement and all tab citations; `static_data.rs:574-612`; `normalize.rs:131-134` (`patch_number`); `sidebar.rs:86`; the official index lists per-patch articles, and the 26.24 article is server-rendered with `h3.change-title id="patch-<champion>"` (18) and `change-detail-title` (14) inside `patch-notes-container`, about 270 KB.

Placement: **PASS**. `MAIN_TABS` order, digit and roving logic derive from `MAIN_TABS.len()` (`router.rs:77,344`), and Settings is pinned by `data-tab`, not position (`crates/companion-app/assets/style.css:347`).

Blocking findings:

1. **Badge semantics contradict the request.** Request: the marker shows *only* when the player opens Companion the first time after a new patch release. Plan (`06:15`, `06:23`, `00:20`): the marker is persisted only when the Patch tab is opened, so it reappears on every launch until then. **Required semantics:**
   - On the first fresh (non-stale) manifest answer of a session, compare `(major, minor)` of the Data Dragon patch with stored `patchSeen_v1`.
   - Strictly newer → **write `patchSeen_v1` immediately** and set a session-only `patch_new` signal. The next launch finds the patch already seen and shows nothing, whether or not the tab was opened.
   - Opening the Patch tab clears the session signal. Hook it in `AppState::switch_tab` (`state.rs:320-339`), the one path click, arrow keys and digits share.
   - Key absent (fresh install, or existing user updating to this build) → store the current patch silently, **no badge**. Otherwise every existing user gets a false "new" on first launch of the new build.
   - Compare major.minor only, so a Data Dragon hotfix (`x.y.2`) never re-triggers.
   - Stale manifest, offline, or patch known only through the meta fallback (`data/static_data.rs:499-507`) → no detection, no write.
   - A patch change noticed mid-session does not badge; the next launch does.
   - Seen-write fails (`StorageVerdict::Failed|MemoryOnly`, `state.rs:50-54`) → badge still shows this session; it may reappear next launch; log it. Replace "a failed write must not claim dismissal" with this.
   - Tests: absent key; equal; hotfix; newer; second launch without opening the tab (no badge); stale manifest; write failure; tab opened by click, arrow and digit.

   If the persist-until-opened behaviour is preferred instead, that is a product decision for Michel, not a planner default.
2. **Version mapping is missing.** Data Dragon versions are `16.24.1`-style (`crates/companion-backend/src/fetch.rs:314`); the official notes for the same patch are "26.24" with slug `league-of-legends-patch-26-24-notes`. The plan never says how the article for the detected patch is found. **Fix:** specify the mapping, verify it against the index entry title, and show "notes not available yet" plus the index link when no entry matches. Never fall back to the newest article blindly.
3. **The article link cannot use the existing open path.** `open_release` accepts only `https://github.com/<repo>/…` with a narrow character set, because the URL reaches `cmd /C start` (`crates/companion-backend/src/updates.rs:127-158`). `06:19` offers it as an option; it is not one. **Fix:** a dedicated command with an exact `https://www.leagueoflegends.com/` prefix and the same character rule, plus C1.
4. **Parser and dependencies undecided.** The backend has no HTML parser dependency (`crates/companion-backend/Cargo.toml:21` lists `reqwest` only among the relevant crates). **Fix:** decide between a new, justified dependency (both lockfiles, `deny.toml`) and extraction without one; require recorded-fixture tests, an `#[ignore]` live test, a response size cap, a same-host redirect rule (`crates/companion-backend/src/http.rs:27-35`), and fail-closed output (typed text only; unknown structure → "unavailable" + link).
5. **Scope creep and a missing data path.** The implementation request is "patch notes for his most-played champions on top, the complete notes below". Items and runes (`06:4`, `06:17`) are extra, and no rune preference exists. **Fix:** champions only. Also, `most_played_rows` is per queue and fed from the profile tab's loaded rows (`crates/companion-app/src/profile/recap.rs:46`), which load on profile activation (`profile/mod.rs:173-177`). Define the Patch tab's own read from local history (`GetMatchHistory`/`GetProfileStats` exist, `commands.rs:55-57`), the queue rule, and the empty state when no own account is known.
6. **Cache location.** "Existing local storage/cache seam" (`06:16`) must mean a disk cache file like the static catalogs, never an `app_state` key: that would enter the settings export, the in-memory mirror and the overlay broadcast.
7. **No remote images.** The desktop CSP pins exactly the image-cache hosts (`crates/companion-app/tests/desktop_shell.rs:385-392`). Render text only; champion icons come from Data Dragon through the existing image path.
8. **Badge accessibility is unspecified.** Required: localised text (`en/de/es/ko`), not colour alone; inside the tab `button` (the tablist may hold only `role="tab"` children, `router.rs:56-59`); part of the tab's accessible name or `aria-describedby`; state token colours with contrast ≥ 4.5:1; no animation when `uiAnim_v1` is off or reduced motion is set; outside `.tab-label` so `data-i18n` does not overwrite it.
9. **Locale mapping.** Map `en/de/es/ko` to the site locales and define the fallback for the `fr` easter egg (`crates/companion-core/src/i18n.rs:43`).
10. **Name the tests that pin five tabs:** `crates/companion-core/tests/shell.rs:30,51-54`; `crates/companion-app/tests/ssr.rs:50-62`; `tests/preview/standalone.spec.js:20-57`; `tests/preview/interaction-manifest.js:11`; `tests/preview/next/shell.spec.js:12-34` (arrow order Builds → Profile changes). Also `TAB_META: [...; 5]` (`router.rs:25`) and `MAIN_TABS: [TabId; 5]` (`shell.rs:87`). Digits 4/5 move to Patch/Profile and 6 becomes Settings: a user-visible change for README and CHANGELOG. Rail snapshots are regenerated with a second run.

---

## 07 — Compact build-source comparison · PARTIAL

Verified correct: `recommendations/mod.rs:1-75`, `resolver.rs:156-222,299-361`, payload `recommendations.rs:158-216`, `detail/mod.rs:165-188`. The feature is small as requested: one disclosure, at most two differences, no new provider, no extra fetch. "No extra calls" is achievable: the resolver always asks two sources first (`resolver.rs:409-422`) and holds every candidate until `choose_candidate`.

Corrections:

1. **The refusal rule empties the feature.** `07:16` refuses comparison when "contexts/populations/patches differ". The default pair is op.gg with the requested region and Lolalytics, which is always `GLOBAL` (`normalize.rs:148-151`); strict population equality includes region and tier (`normalize.rs:330-344`). The card would read "not comparable" for almost every Rift request. **Fix:** refuse only when champion, mode, queue or position differ (`candidate_compatible`, `normalize.rs:202-216`). Differences in region, tier or patch are shown as labels on each source chip. Comparing recommended IDs across labelled populations is legitimate; merging or ranking rates is not, and stays forbidden.
2. **Define the wire shape.** Add a typed, bounded `sources` field: per source the provider, its context label, stale flag and ID lists per section, with no rates. State the bound (at most five sources, the resolver's maximum, `resolver.rs:409-441`). IDs only also keeps the Arena/Mayhem outcome restrictions intact.
3. **Cache and fixtures.** The summary is part of the cached resolved value (`resolver.rs:499-501`); say so. The preview fixture needs one scenario with two sources and one with a single source.
4. Sections to compare should match what exists: `runePages`, `spells`, `skills`, `starter`, `boots`, `core`, `late` (`recommendations.rs:191-206`).

---

## 10 — Pixel-pet long-term progression · PARTIAL

Verified correct: bond state and hook locations, the invitation/meal/touch boundaries (`crates/companion-app/src/pet.rs:1808-1873`), main-window-only and in-game pause limits, no daily gating, no payment. The cited core range is off: `Settings` is at `companion-core/src/pet.rs:1155`, `Bond` at `:1210`, `bond_stage` at `:1390`.

Corrections:

1. **The plan blocks itself.** `10:14` requires the full design-gate sequence and "explicit user selection" before any implementation, so no worker can start. The roadmap lists progression as a separately elected hypothesis and requires Michel's authorisation; his instruction to implement feature 10 elects the behaviour, not new art. **Fix:** split the plan.
   - **10a, implementable now:** milestone rules, persistence, a stage/milestone disclosure on the existing pet card in Settings › Appearance (`crates/companion-app/src/settings/appearance.rs:49,121`), localisation, and unlocks that only gate **existing** effects.
   - **10b, blocked:** new sprites, palettes, cosmetics or animations, until Michel passes the visual and IP gates. Main should put that question to Michel rather than let a worker choose.
2. **Two validators, and both drop unknown fields.** Rust accepts only `schemaVersion == 1` with an all-boolean `milestones` object (`companion-core/src/pet.rs:1245-1258`). The page script repeats the check and rewrites the record with exactly four known fields plus `lastMealAt` (`companion-app/src/pet.rs:1620-1638`), so a new top-level field is lost on the next save. **Fix:** keep schema 1 and store milestones and unlocks as additional boolean keys inside `milestones`; that passes both validators and survives a downgrade. If a schema bump is chosen instead, the plan must update both validators and accept that older builds treat the record as read-only.
3. **One rule source.** Stage logic already exists twice (`companion-core/src/pet.rs:1390-1402` and the script's `stage()` at `companion-app/src/pet.rs:1665`). New thresholds must be core constants interpolated into the generated script, not retyped; the script-pinning tests (`pet.rs:3039-3051,3269,3360-3369`) are extended.
4. **No milestone table.** The plan names no milestone IDs or thresholds. A worker would invent them. Add the table (ID, condition from existing counters, unlock, announcement key).
5. **Accessibility placement.** The pet subtree is `aria-hidden` (`pet.rs:1370-1399`), so the progression disclosure must live outside it and use the existing announce channel. The pet settings controls are pinned at 11 (`tests/preview/interaction-manifest.js:31`); `tests/preview/pet-bond.spec.js` is extended.
6. Cover both store variants (`hook_script` web, `hook_script_native` desktop, `pet.rs:1459-1471`).

---

## Suggested order after the corrections

1. 06 tab shell and badge (largest test fallout; do it alone).
2. 07 and 05 (independent surfaces).
3. 04 core panel list, anchors and scale; then 01 on top of it.
4. 02 after its rule table is written.
5. 10a; 10b waits for Michel.

## Decisions for Michel / Main before implementation

- Badge: confirm the one-session semantics in 06, finding 1 (the literal reading of the request).
- Notes in the settings export: included with notice, or excluded and preserved (05, finding 2).
- Pet: go for 10a only now; who runs the visual gate for 10b.
- `itemdiff` movable or not (04, finding 2).
