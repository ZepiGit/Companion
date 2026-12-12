# Final Plan Review — Companion Feature Wave

Reviewer: PlanReviewerFinal · 2026-12-12 · scope: the corrected `00`, `01`, `02`, `04`, `05`, `06`, `07`, `10` in this folder, checked against the current Rust tree and Michel's request (turn 3 and turn 5 of the Main session).

## Overall verdict: CHANGES_REQUIRED (narrow)

Three text changes are needed in two files (`02`, `00`). Everything else passes.
The changes do not touch the first three delivery steps, so **06, 07 and 05 can go to workers now**; 04/01 wait for the two `00` fixes, 02 for its one fix.

| Plan | Verdict | One line |
|---|---|---|
| 00 Integration sequence | **PARTIAL** | Counts, owners, gates and Rust-only rule are right; two contract points that 04/01 depend on are undefined (B2, B3) |
| 01 Adaptive overlay profiles | PASS | Correct ownership and consent limits; depends on B2/B3 in 00 |
| 02 Situational buy | **PARTIAL** | Data path is now real, but the evidence definition counts starter items (B1) |
| 04 Overlay editor | PASS | `itemdiff` decided, scale has a native consumer; depends on B2/B3 in 00 |
| 05 Champion notebook | PASS | Champion-select summary, bounds and export/import rule are all specified |
| 06 Patch tab + badge | PASS | Badge semantics match the request; one product decision open (D1), not blocking |
| 07 Source comparison | PASS | Small, no extra fetch, no new command |
| 10 Pet progression | PASS | 10a is milestone-only on existing art; 10b is deferred behind Michel's gates |

How I checked: every cited file range was opened in the current tree with read-only `sed`/`grep`. I fetched, read-only, the Data Dragon version list and `16.24.1/item.json`, the four official patch-notes indexes and the en-us 26.24 article. I ran no build, test or gate and edited no production code or test. Points I could not confirm are marked "not verified".

---

## Blockers (plan text must change)

### B1 — 02: "complete item" as written includes Doran's Blade

- `02:11` defines evidence as "mindestens ein vollständiges, für den Modus gültiges Item" and `02:8` names the flag for it (`finished`; the field is `is_final`, `crates/companion-core/src/items/db.rs:92`).
- `is_final` is "builds into nothing, or boots ≥ 900 gold" (`db.rs:358`). Starter items build into nothing.
- Official catalog 16.24.1: `1055` Doran's Blade has tags `Health, Damage, LifeSteal, SpellVamp, Lane`, no `into`, purchasable, map 11. `2140` Elixir of Wrath carries `LifeSteal` too. `1120` Doran's Helm carries `Armor`.
- Result as written: two enemies with Doran's Blade, which is most games at minute one, produce "2 Gegner mit Lebensraub-Items – Heilung reduzieren" and a Mortal Reminder suggestion. The plan's own acceptance list (`02:27`) tests a component but no starter item, so nothing catches it.
- **Fix (one sentence in `02:11` and one test in `02:27`):** an evidence item is `is_final && !consumable && gold ≥ 2200`, the existing "complete item" rule (`COMPLETE_MIN_GOLD`, `crates/companion-core/src/items/import.rs:18,84`). Add test cases: two enemies with `1055` → no alternative; `2140` → no alternative. Decide explicitly whether finished armor boots (`3047`, 1200 gold, below the threshold) count; with the threshold they do not.

### B2 — 00: the conflict answer of `storage_set … expected` has no wire form

- `00:32` adds an optional `expected` to `storage_set` and requires a conflict to be told apart from a hardware failure.
- Today every `Err` of a storage write sets the storage alert and downgrades the store to `MemoryOnly` (`crates/companion-app/src/state.rs:166-181`); the overlay calls `write_failed` for any error (`crates/companion-overlay/src/cli.rs:871-873`). Commands answer `Result<Value, String>`.
- Three writers (app, overlay, backend) and both JS mocks must agree on how a conflict looks. The plan does not say whether it is a stable error prefix or an `Ok` payload.
- **Fix:** define it in `00:32`, for example `Err("storage-conflict: <key>")` with that exact prefix pinned in `companion-ipc`, plus the rule that this one prefix skips `storage_error`/`MemoryOnly`. Add the form to the README/contract rows the plan already lists.
- Also state the reload step precisely: after a conflict the loser's mirror is stale, because a foreign `app-storage-changed` that arrives while a local write is pending is dropped (`crates/companion-core/src/prefs.rs:416-425`) and the rollback restores the issue-time value (`prefs.rs:493-498`). "Aus Snapshot übernehmen" (`00:32`) is therefore mandatory, not optional, in both processes.

### B3 — 00: the "existing" path that refreshes a running overlay after an import does not exist

- `00:25` says an import brings the running overlay process up to date "über bestehenden Snapshot-/Neustartpfad"; `01:15` and `01:26` make it an acceptance point.
- An import publishes no event by design (`crates/companion-backend/src/storage.rs:552-557`). The app reloads its own mirror (`crates/companion-app/src/settings/backup.rs:183-185`, `state.rs:492-510`); `notify_overlay_storage_changed` there feeds the settings cards, not the overlay process.
- The overlay process reads the storage snapshot once at startup (`crates/companion-overlay/src/backend_pipe.rs:43-49`; the only non-test call site `grep` finds is `cli.rs:906`). So today an imported `overlayPanelPos_v1` reaches the overlay only after a restart.
- No new event is allowed (19 stay). The worker would have to invent the mechanism, and killing the child counts toward the supervisor's quick-death limit (`crates/companion-app/src/desktop/overlay_child.rs:14-16`, `desktop/host.rs:670`).
- **Fix:** name one mechanism in `00:25`. Simplest that keeps the contract: after the import transaction commits, publish the existing `app-storage-changed` for each key whose stored value changed (additive use of an existing event; update the comment at `storage.rs:556`). State that it covers `overlayPanelPos_v1` as well.

---

## Decision for Michel / Main (not blocking)

**D1 — 06: the first new patch after shipping is very likely a new season.**
- `06:14` maps only `16.n.x → 26.n` and forbids general year arithmetic.
- Data Dragon's newest version is `16.24.1`; last season ended at `25.24` and continued with `26.1` (index slugs, fetched today). The next patch is therefore probably `17.1.x`.
- Detection still works (`06:8` compares numbers), so the badge appears. The tab then shows "Noch keine passenden Patchnotizen" plus the index link until a code release adds the mapping. The feature's first real trigger would land on the fallback.
- Option A (as planned): accept it, ship a small update when the season starts.
- Option B: allow `major + 10` as a *candidate* only, used only when exactly one index entry matches both slug and title number (the check `06:14` already requires). Nothing unverified is shown, and no update is needed.

---

## Confirmation of the points Main asked for

| Point | Result | Evidence |
|---|---|---|
| Product code fully Rust | **Confirmed** | `00:22`: no new JS product file, no JS rule engine; DOM effects only in existing named `document::eval` constants. The wasm adapter forwards to the JS **test** mocks (`crates/companion-app/src/backend_web.rs:1-12,76-100`), so mock/fixture/spec edits are test tooling. `06:28`, `10:22` repeat it. |
| Tab order Live/Champions/Builds/Patch/Profile/Settings | **Confirmed** | `06:3`, `06:23`, `00:36` (`live,recs,builds,patch,profile,settings`). Current five: `crates/companion-core/src/shell.rs:87-93`, `crates/companion-app/src/router.rs:25-42`. Settings stays last by `data-tab`, not position (`crates/companion-app/assets/style.css:347`). |
| Badge written at detection, not repeated next launch | **Confirmed** | `06:8`: on a strictly newer `(major, minor)` write `patchSeen_v1` at once and set a session-only signal; `06:9`: visiting the tab clears only the signal. Fresh/absent key is initialised silently. Hotfix, stale manifest, offline and mid-session changes do not badge. The input exists: `manifestVersion`/`manifestStale` (`crates/companion-ipc/src/payloads/catalog.rs:115-156`), manifest cache is in-memory, so each launch asks afresh (`crates/companion-backend/src/static_data.rs:713-719`). Click, arrows and digits share `switch_tab` (`state.rs:320`, `router.rs:79,128,351`). |
| Most-played champion notes above the full notes | **Confirmed** | `06:3`, `06:22`: top five over all queues via `champion_summary_from_matches` (`crates/companion-core/src/profile.rs:200-255`), full article below and never delayed or reduced by the personal block. |
| No unsupported data | **Confirmed, except B1** | 02 uses only visible enemy inventories and catalog tags (`crates/companion-backend/src/live_client.rs:770-808`); the overlay has only live + item table + prefs (`crates/companion-overlay/src/app.rs:1727-1737`). Catalog claims in `02:9` match the official file (3072/3153 `LifeSteal`; 3143/3075 `Armor`; 3033/3165/6609 name Grievous Wounds; no anti-heal tag). 07 shows only candidates the resolver already holds. 06 personalises only on a confirmed own PUUID. |
| Profile/editor ownership | **Confirmed** | 04 introduces `overlayProfiles_v1` with `defaultLayout` (57→58); 01 adds `automatic`/`byContext` with no new key (`00:15-16`, `01:20`, `04:23`). Profiles only mask output; tracker, loadscreen, hold and master values stay with their existing actions (`01:21`; `crates/companion-app/src/settings/overlay/runtime.rs:629,642,844`). |
| `itemdiff` decision | **Confirmed** | `04:21`: `itemdiff.movable = false`. Matches the native list of six (`crates/companion-overlay/src/gate.rs:72-79`); core currently says `true` (`crates/companion-core/src/overlay_cards/registry.rs:412-414`). Only two readers of the flag exist (`settings/overlay/web_hooks.rs:64`, `crates/companion-core/tests/overlay_cards.rs:142`); no JS reads it. |
| Notebook champion-select summary | **Confirmed** | `05:15`: read-only summary in `DraftBoardHost` from the accepted draft state, own pick plus exactly matching enemy sections, no focus move. The sequence gate exists (`crates/companion-core/src/draft_board/session.rs:904-913`). |
| 10a milestone-only, 10b art deferred | **Confirmed** | `10:3`, `10:31`. Thresholds match both existing stage rules (`crates/companion-core/src/pet.rs:1390-1402`, `crates/companion-app/src/pet.rs:1665`). New flags live inside `milestones`, which both validators accept and the page script preserves (`companion-core/src/pet.rs:1245-1258`, `companion-app/src/pet.rs:1620-1638`). |
| Contract counts, owners, gates | **Confirmed** | See next section. |

## Contract counts, owners, gates

- **Baseline 63 / 19 / 55** is correct: `crates/companion-ipc/src/commands.rs:88`, `crates/companion-ipc/src/events.rs:37`, `crates/companion-core/src/prefs.rs:125`.
- **Per step** (`00:11-18`): 06 → 65 / 19 / 56; 07 → unchanged; 05 → 57; 04 → 58; 01, 02, 10 → unchanged. Every feature plan states the same numbers (`06:28`, `07:19`, `05:20`, `04:23`, `01:20`, `02:28`, `10:24`). "55 constants + 3 families = 58" (`00:25`) is right: today it is 52 + 3 (`prefs.rs:122-124`).
- **Pins named** (`00:24-25`) and present: `crates/companion-ipc/tests/names.rs:51,65,76-77,126-147`; `crates/companion-backend/tests/contract.rs:21,28,41,102`; `tests/preview/runtime-contract.spec.js:32,36-42,82-89`; `crates/companion-core/tests/prefs.rs:168-232`; `.scratch/rust-rewrite/contract.md:9,125,161`.
- **Six-tab pins named** (`00:36`) and present: `crates/companion-core/tests/shell.rs:29-54`, `crates/companion-app/tests/ssr.rs:50-62`, `tests/preview/interaction-manifest.js:11`, `tests/preview/next/shell.spec.js:12-34`, `tests/preview/standalone.spec.js:20-57`, `tests/preview/next/native-smoke.spec.js:7,29-35`. A tree-wide search found no further five-tab count.
- **Owner:** one integration owner for all shared files, merged serially per step (`00:7`).
- **Gates** (`00:38`): `scripts/gates.sh rust` in both workspaces, overlay tests single-threaded, `scripts/gates.sh win`, `scripts/gates.sh supply` for the new parser dependency, `npm run verify` before commit, goldens only with a second run.

---

## Per plan: corrections to fold into the tickets (no re-plan needed)

### 00 — PARTIAL

Blockers B2 and B3 above. Further:

1. `00:23` gives the 5 s IPC deadline as the reason for a 4 s network budget. That deadline belongs to the pipe session (`crates/companion-ipc/src/protocol/session.rs:27,57-70`); the main window calls the backend in-process with no deadline (`crates/companion-app/src/desktop/backend.rs:54-58`). The budget is a free choice. 4 s for index (about 440 KB) plus article (about 255 KB) plus a possible language fallback is tight; pick the number on its own merits.
2. The digit shortcuts are compiled for the web target only (`crates/companion-app/src/app.rs:136-138`). Do not document digits 4/5/6 for the desktop build in README without checking that build (not verified).
3. `CLAUDE.md` names five tabs and 408 suite cases; add it to the owner's doc list in `00:7`.

### 01 — PASS

All cited ranges check out (`live_client.rs:284-308`, `context.rs:120-164`, `gate.rs:26-114`, `app.rs:823-870`, `store.rs:1076-1105`).

1. The document mixes two ID vocabularies: `hidden` uses card IDs (`items`, `augments`, `aram-heal`; `01:21`), `placements` uses panel IDs (`panel`, …; `04:21`). `01:8` warns about it but the mapping is not written. Put the table in core: `items`→Items; `timers`→Timers + Minimap; `inhibitors`→Inhibitors; `augments`→Augments; `aram-heal`→Relics; the rest one to one (`gate.rs:82-112`, `registry.rs:147-290`).

### 02 — PARTIAL

Blocker B1 above. Further:

1. `3143` and `3036` are in no fixture of the repo, and `crates/companion-core/tests/fixtures/items-16.18.1.json` is not a raw catalog. The "echte Katalogfixture" (`02:27`) is a new slice of 16.24.1; say so.
2. `02:8` calls the flag `finished`; it is `is_final` (serde name `final`).

### 04 — PASS

1. Per-panel scale is feasible without touching `pixels_per_point`: egui 0.37 has `Ui::with_visual_transform` and `Context::set_transform_layer` (neither is used in the overlay yet). Require a control test that scale 1.0 leaves every existing overlay snapshot byte-identical.
2. `04:21` flips `movable` for `itemdiff`; the golden `tests/golden/overlay_cards.json` changes in exactly that field. The plan says so; keep the second run.

### 05 — PASS

1. One 1 MiB document is mirrored to the overlay process on every save (every key is broadcast). It works within the 5 MiB limit (`storage.rs:18`); note it as a known cost.
2. The mock export currently dumps every key (`tools/preview/mock-bootstrap.js:475-476`, `tools/standalone/backend.js:179-183`); both need the exclusion, as `05:19` says.

### 06 — PASS

Decision D1 above. Further:

1. Name the source of the "confirmed own PUUID" (`06:21`): the stored own account (`own_account`, `crates/companion-core/src/profile_overview/accounts.rs:107-112`, written only by own-profile loads at `crates/companion-app/src/profile/state.rs:380,531`). Otherwise a worker may require a live client and the personal block stays empty whenever League is closed. History rows carry `puuid` for the filter (`crates/companion-backend/src/match_history.rs:639`).
2. Champion matching by section id fails for some champions: the 26.24 article has `id="patch-wukong"`, the catalog key is `MonkeyKing`. The same heading class is used for items (`id="patch-Iceborn-Gauntlet"`). `06:22` already demands exact title matching; add Wukong and one item heading to the fixtures. Section ids on the non-English pages: not verified.
3. `scraper` brings `html5ever`/`selectors` into the root lockfile for the first time (they are only in the app lockfile today). MPL-2.0 is already allowed (`deny.toml:54`).
4. Fresh installs get no badge (`06:8`). That follows the clarified request ("nur … das erste Mal nach einem neuen Patchrelease"); stated here so it is a known choice.

### 07 — PASS

Verified: all candidates are held until `choose_candidate` (`crates/companion-backend/src/recommendations/resolver.rs:406-444,490`), the result is cached at `:499-501`, and the comparison rule follows `candidate_compatible` (`normalize.rs:202-236`) with region/tier/patch as labels only. No correction.

### 10 — PASS

1. The page script accepts any safe integer for `mealsAccepted`, core only up to `u32::MAX` (`companion-app/src/pet.rs:1626`, `companion-core/src/pet.rs:1247`). `10:23` asks for equal bounds; make it a named test.
2. `tameMeals` (6 meals) coincides with the existing invitation notice; `10:24` gives the invitation precedence. Keep the existing assertion at `companion-app/src/pet.rs:3269`.

---

## Suggested next step

1. Planner patches `02:11`/`02:27` (B1) and `00:25`/`00:32` (B2, B3). No other file needs to change.
2. Main starts 06 → 07 → 05 with workers now; none of them depends on B1–B3.
3. Main puts D1 to Michel before or during 06.
4. 04 → 01 → 02 → 10 follow once the three fixes are in.
