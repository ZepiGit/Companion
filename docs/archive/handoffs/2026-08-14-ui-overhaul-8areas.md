# LoLCompanion 8-area UI/UX overhaul handoff

## Scope and acceptance criteria

Integrated overhaul of the LoLCompanion desktop app (Tauri + classic JS) across
the eight areas documented by the client's screenshots in
`C:\Users\miche\Documents\CompanionBilder\*.png`:

1. **Profile RANK HISTORY → per-game performance** (Bild 1): remove the sparse
   6-month SVG rank graph; merge into the existing Chart.js "Performance Trend"
   as a single per-match chart capped at the last 20 games with win/loss colors.
2. **Settings IA + overlay gating** (Bild 2): move IN-GAME ITEM TARGET HOTKEYS
   into the Overlay card with an item-chain diagram; group all five overlay
   module toggles (incl. a new Item Progress toggle) under Overlay; fix the
   state-flow bug where the Item Progress panel rendered unconditionally.
3. **Champions page** (Bild 3): deliberate IMPORT.AUTO styling; rune shards as
   real CommunityDragon icons; compact summoner-spell stats (WR·Pick, no games);
   remove micro-meta (op.gg · patch · updated); global patch pill.
4. **Header/navigation** (Bild 4): single branding; mode control
   (Summoner's Rift / ARAM·Arena / LoL Classic disabled-coming-soon); mode-
   scoped nav; remove Compare tab; bigger tier portraits + subtle S-tier gold.
5-7. **Compare → automatic live matchup** (Bild 5/7/8): delete the standalone
   Compare page; rebuild as an automatic compact matchup in the Live top banner
   (champion fallback chain, role/phase second line never raw "None", ENEMIES
   block hides instead of a permanent "-").
8. **Live page** (Bild 8): champion/role/ENEMIES logic fixed; spells compact.
6. **Profile background** (Bild 6): the summoner's own selected LCU profile
   background (`backgroundSkinId`) as a hero splash with dark gradient + fallback.

Acceptance: every described functional/visual problem consistently resolved;
`npm test` green; no stale references to removed structures.

## Design and implementation decisions

- **Mode control** restructures navigation/persistence only (persist key
  `mode_v1`); it does not change data fetching. Live content still auto-follows
  the real game mode (existing ARAM/ARENA auto-switch untouched). Keyboard
  shortcuts/arrow-nav operate on visible tabs only (recomputed per mode).
- **Rank history fully removed** (explicit ask: merge into one chart). All
  exclusive helpers deleted (`renderRankHistory`, `rankHistoryPoints`,
  `rankSnapshotScore`, `getRankHistory`, `recordRankSnapshots`,
  `formatRankSnapshot`, `formatRankDate`, `svgNode`, `RANK_TIERS`,
  `RANK_DIVISIONS`, `SVG_NS`, `RANK_HISTORY_KEY`, `profileRankKey`). The TDZ
  regression test for those constants was removed (tested deleted code).
  `replaceTokens` was re-homed (main.js depends on it).
- **Item Progress flag** (`itemProgress_v1`, default ON) is the only missing
  overlay gate; the other four renderers already gated. Verified by reading
  `ui/overlay.js` — each of `timers`/`skills`/`itemdiff`/`mayhem`/`panel` now
  checks `LolData.get*Enabled()` live on every tick + AppStorage change event.
  No backend flag exists (settings.rs holds only overlay pos + loadscreen bool;
  all module flags are AppStorage keys via `storage_set` → SQLite →
  `app-storage-changed` cross-window event).
- **Rune shards**: new `LolData.runeShardIconUrl` (CommunityDragon
  `perk-images/statmods`). All 9 statmod URLs verified to resolve EXCEPT
  `statmodshealthicon.png` (404) — flat-HP shard 5011 maps to `healthscaling`
  (same asset as 5001), per plan D1 contingency. Text-pill fallback retained for
  any id without an icon. `raw.communitydragon.org` added to CSP `img-src`.
- **Profile background**: `backgroundSkinId` extraction is guarded
  (`as_i64().filter(|x| *x > 0)`) so it degrades cleanly if absent. **The exact
  field name and encoding (`championId*1000 + skinNum`) follow Riot's
  documented LCU API but were NOT verified against a live response — no League
  client was available in this environment and the repo has no captured
  response.** The frontend `profileBackgroundUrl` derives a ddragon splash URL
  and falls back to a neutral hero when the champion is unknown. If the live
  encoding differs, adjust the math in `profileBackgroundUrl` (ui/profile-view.js)
  and the extraction in `profile_parser.rs`.
- **Dead duplicate `#tab-settings` panel** removed; its orphaned
  `auto-start`/`minimize-tray`/`auto-borderless` checkboxes had no JS wiring
  (repo-wide grep confirmed) and were dropped as decorative. The wired
  game-config buttons (`#check-game-config`/`#apply-borderless`/`#restore-config`)
  and the About card were moved into the active General subtab.

## Changed files

- `ui/index.html` — shell/header (mode control, patch pill, single brand),
  champ-banner (`#banner-matchup`), mode-scoped nav (Compare tab removed),
  Champions header meta removed, Settings General subtab restructured (overlay
  card w/ hotkeys + diagram + module toggles), duplicate `#tab-settings`
  removed, Compare `#tab-champion` panel removed, Game config + About cards
  added.
- `ui/tab-router.js` — rewritten: mode state (`mode_v1`), `modeTabs`/
  `setMode`/`syncModeButtons`/`visibleTabs`, visible-tabs-only keyboard nav,
  startup mode restore.
- `ui/live-matchup.js` — **new**: `LiveMatchup.resolve` (pure, bot-duo aware),
  `LiveMatchup.key`, `LiveMatchup.renderBanner`.
- `ui/main.js` — banner rework (`refreshBannerChampion`/`refreshBannerMatchup`/
  `applyBannerSecondLine`/`resolveBannerChampion`, `bannerChamp`/`lastPhase`),
  patch-pill wiring (`refreshPatchPill`), `statTag` `noGames` opt +
  `renderSpellsInto` compact, shard icons in `renderRunesInto`, profile hero
  wrapper + `profileBackgroundUrl` call, perf chart (20-cap, localized title,
  win/loss points), rank-history calls removed, `item-progress-toggle` binding,
  `rec-meta`/`rec-updated`/`live-updated` writes removed, `refreshCompareI18n`
  → banner refresh.
- `ui/shared.js` — `runeShardIconUrl` + `SHARD_ICON_NAMES`,
  `getItemProgressEnabled`/`setItemProgressEnabled`.
- `ui/profile-view.js` — `profileBackgroundUrl`, `replaceTokens` re-homed,
  rank-history functions/constants deleted, shard icons in `runeNodes`.
- `ui/probuilds.js` — shard icons in rune detail.
- `ui/overlay.js` — Item Progress enable gate in `render(p)` + AppStorage
  listener.
- `ui/storage.js` — `ENTRYPOINTS.main`: `compareMockData.js`/`compare.js` →
  `live-matchup.js`.
- `ui/i18n.js` — new keys (mode.*, patch.label, banner.phase.*, settings.overlay
  .modules/.diagram.*, settings.gameConfig, profile.perf.title); removed
  `profile.rank.*` history keys.
- `ui/style.css` — mode-control/patch-pill/badge styling, mode-gated tab
  hiding, matchup-banner chips, shard-icon styles, import-btn tokenized, tier
  portraits 22→40px (legacy duplicate block removed), S-tier gold accent,
  tier focus ring, overlay subhead + hotkey-diagram, profile-hero.
- `ui/tauri.conf.json`-side: `src-tauri/tauri.conf.json` — CommunityDragon added
  to CSP `img-src`.
- `src-tauri/src/profile_parser.rs` — `backgroundSkinId` extraction in
  `insert_summoner_identity`.
- `ui/tests/live-matchup.test.mjs` — **new** (replaces compare.test.mjs): 11
  tests for `resolve`/`key` (bot-duo, solo-lane, ARAM whole-team, unknown-champ
  skip, empty-opponents).
- `ui/tests/compare.test.mjs` — **deleted**.
- `ui/compare.js`, `ui/compareMockData.js` — **deleted**.
- `ui/tests/feature-regressions.test.mjs` — updated structural assertions (new
  settings IA order, `item-progress-toggle`/`hotkey-diagram`), removed SVG_NS
  + `profile.rank.*` key assertions, removed TDZ rank-constants test, added
  overlay-gating + profile-background/perf-chart tests, removed
  `recordRankSnapshots` assertion.

## Verification

- `npm test` (check:js + all ui tests): **141/141 pass, 0 fail**.
  - Includes the new `live-matchup.test.mjs` (11 tests) and the updated
    `feature-regressions.test.mjs` (overlay gating, profile background/perf
    chart, settings IA structure).
  - `released-interactions.test.mjs` (jsdom-based) passes after installing
    `jsdom@26.1.0` (declared devDependency; was missing in the env, pre-existing
    gap — installed with `--no-save` so it does not change package-lock).
- **Browser smoke test** (headless Chromium, `file://` load): shell renders
  correctly — mode control (Summoner's Rift pressed, ARAM & Arena, LoL Classic
  disabled), nav tabs without Compare, single branding. Full Tauri-runtime
  behavior (mode persistence, live banner, overlay window) is not exercisable
  in a raw browser (no `window.__TAURI__`); covered by the unit tests instead.
- **Rust**: `cargo check`/`test`/`clippy` **could not run** — pre-existing
  environment gap: MSVC `link.exe` is unresolvable in this shell (documented in
  prior repo handoffs); the build-script link stage fails for
  `serde`/`parking_lot_core` before reaching the crate. The `profile_parser.rs`
  change is a 4-line additive guarded extraction identical in pattern to the
  existing `profileIconId` line; `rustc --emit=metadata` on the file in
  isolation reports only unresolved-dependency errors (no syntax errors). A
  reviewer with a working MSVC toolchain should run `cargo test -p lol-companion
  profile_parser` to confirm.

## Manual review / rebuild steps

1. `npm test` → expect 141 pass.
2. `cargo test` (MSVC toolchain) → confirm `profile_parser` tests still pass.
3. Launch the Tauri app against a live League client and verify (Bild-by-Bild):
   - Bild 4: single branding; mode switch hides rift/alt tabs; LoL Classic
     disabled with Coming-Soon title; patch pill shows once.
   - Bild 8/5/7: Live banner shows champion + role (never "None"); ENEMIES
     block auto-fills matchup chips or hides (no permanent "-"); bot profile
     shows `Jinx + Braum` vs `Caitlyn + Lulu`.
   - Bild 2: Settings → General Overlay card has hotkeys + diagram + module
     toggles; toggling each module off hides it in the real overlay within one
     tick (Item Progress included).
   - Bild 3: IMPORT.AUTO deliberate button; rune shards are icons; spell lines
     have no games; no op.gg/patch/updated meta on Champions header.
   - Bild 1/6: Profile shows one perf chart (≤20 games, win/loss dots); profile
     hero shows the summoner's selected splash or a clean neutral fallback.
   - Bild 4: tier portraits ~40px, S row has gold accent, chips focusable.
4. **F3 verification**: capture the raw `/lol-summoner/v1/current-summoner` JSON
   on first live run and confirm the `backgroundSkinId` field name + encoding.
   If it differs, update `profileBackgroundUrl` (ui/profile-view.js) and the
   extraction guard (src-tauri/src/profile_parser.rs).

## Limitations and non-goals

- `backgroundSkinId` field name/encoding NOT live-verified (no client available);
  implemented per Riot's documented LCU API with a safe fallback. See F3 step
  above.
- LoL Classic mode is disabled/Coming-Soon (no fake functionality), per spec.
- The mode control restructures navigation only; it does not change which data
  the app fetches (Live auto-follows the real game mode).
- `cargo` verification blocked by the pre-existing MSVC link.exe environment gap
  (not a code defect).

## Integration notes and conflict map

- Per `.agents/COORDINATION.md`: worked on branch `agent/ui-overhaul-8areas`
  (never `main`). The in-progress TASKS.md entries "Rebuild Compare page"
  (ClaudeAPI) and "Settings IA / item-cycle hotkeys" (Codex Sol) are superseded
  by this end state — if they landed on `main`, rebase onto them and let this
  task's markup/logic win (same ids, new grouping; Compare page deleted).
- `package-lock.json` unchanged (jsdom installed with `--no-save`).
- No credentials/personal data/raw logs in this handoff.

## Reviewer checklist

- [ ] `npm test` → 141 pass.
- [ ] `cargo test` (MSVC) → `profile_parser` tests pass; `backgroundSkinId`
      extraction is additive and guarded.
- [ ] Confirm no stale `compare.js`/`compareMockData.js`/`#tab-champion`
      references remain (grep clean).
- [ ] Live-run Bild-by-Bild checks above (especially F3 background field).
- [ ] CSP `img-src` includes `raw.communitydragon.org`; shard icons load (no 404
      except the mapped 5011→healthscaling).
