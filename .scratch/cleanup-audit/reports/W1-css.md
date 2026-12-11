# W1-css report

Owned paths only edited: `crates/companion-app/assets/**/*.css` (6 files touched).
Total: 15 insertions, 183 deletions (`git diff --numstat` over the assets).
No builds/tests/linters were run (orchestrator gates). Post-edit re-analysis with a
throwaway cascade parser (deleted afterwards): identical-value shadow candidates 41 → 0,
brace balance intact in all 11 sheets, and none of the removed selectors remains in `assets/`.

## Done

- FE-styles-terra:F1 + FE-styles-muse:F3 (= FE-01, part of C-10) — `loading-view.css`
  (−14/+0): removed dead rules `.lv-head`, `.lv-title`, `.lv-prov`, `.lv-team-head`,
  `.lv-team-count`, `.lv-name-line`, `.lv-champion`, `.lv-rank`, `.lv-rank--prev`,
  `.lv-bot-badge`, `.lv-stat-label`, `.lv-stat-val`, `.lv-stat--bad .lv-stat-val`,
  `.lv-stats--empty`, plus `.lv-icon img` (terra:F1's `:15`; `.lv-icon` in
  `live/loading.rs:48` is an empty div, no `img` is ever rendered or injected).
  Zero hits for all of these in `companion-app/src`, `companion-core/src`, `tests/preview`,
  `tools`, `scripts`, `.design-sync` (only absence assertions exist, see below).
  Kept: `.lv-icon`, `.lv-stats`, `.lv-stat`, `.lv-stat[data-field="kda"]`, `.lv-recent`, `.lv-res`.
- C-10 jungle part (= FE-03) — `jungle-tracker.css` (−49/+3, header comment rewritten):
  removed `#jungler`, `body.moving #jungler`, `.ov-jungler__head`, `.ov-jungler__icon`,
  `.ov-jungler__none`, `.ov-jungler__note`, `.ov-jungler__note--error`,
  `.ov-jungler--safe` (+ `__chip` descendant), `.ov-jungler--info` (+ chip),
  `.ov-jungler--warning` (+ chip), `.ov-jungler--muted`, `.gank-sighting`,
  `.gank-sighting__ago`, `.gank-sighting--fresh`, `@keyframes jungle-sighting-pulse`,
  `.ov-jungler-heatmap` (+ `__canvas`, `__respawn`, `__respawn-chip`, `__tag`),
  `body.moving .ov-jungler-heatmap`, `.jungle-live-head` (+ `h2`), and the
  `.gank-sighting--fresh` entry in the reduced-motion list.
  Kept (rendered by `live/jungle_card.rs:51-98`): `.ov-jungler`, `--danger` (+ `::after`,
  chip), `__name`, `__chip`, `__detail`, `@keyframes jungle-pulse`,
  `#jungle-live-body .ov-jungler`, `.jungle-slider-row`, `.jungle-proposal`.
  The removed names survive only as egui panel-model class strings/comments
  (`companion-overlay/tests/jungler_replay`, core/overlay goldens) which read no CSS.
- FE-styles-muse:F5 (= FE-04 part, C-10) — `style.css` (−6 lines within the file total):
  removed `.onboarding-theme` and `.onboarding-theme.active`. Only hits elsewhere are
  absence assertions (`settings_ssr.rs:489` in companion-app tests,
  `tests/preview/next/settings.spec.js:419`, `tests/preview/champ-detail.spec.js:419`),
  which stay valid; no test was touched.
- C-10 (= FE-04 part) — `style.css`: removed `.state-chip--stale` and `.state-chip--live`.
  Producers are only `state-chip--warn/--ok` (`overlay_cards/preflight.rs:22-24`) and
  `state-chip--success/--danger/--heuristic` (`draft_board/session.rs:1903-1909`);
  `--stale`/`--live` are never generated. State tokens themselves kept.
- C-10 (= FE-04 part) — `profile.css` (−1): removed `.md-player-detail .pd-item`.
  `StripItem` (`profile/history/detail.rs:302-309`) renders only
  `pd-key`/`pd-rune`/`pd-shard`/`pd-sep`/`pd-missing`; `next/history.spec.js:283`
  asserts `.pd-item` does not exist.
- C-10 (= FE-04 part) — `variants.css` (−1): removed `--card-border-width: 1px;`.
  No `var(--card-border-width)` anywhere in src/tests/tools/.design-sync.
- FE-styles-muse:F1 (= FE-02) — `style.css` + `terminal.css`: removed the dead modal
  block `.modal-content`, `@keyframes modal-fade-in`, `.modal-header`, `.modal-icon`,
  `.modal-header h3`, `.modal-body`, `.modal-body p`, `.modal-body p:last-child`,
  `.modal-highlight`, `.modal-footer` (only `.modal-backdrop` is rendered,
  `topbar.rs:242`; no `modal-*` string in any Rust/JS/test file), and removed the
  `.modal-footer button` (± `::before`/`::after`) entry from all 8 selector lists in
  `terminal.css` (other selectors in those lists untouched).
- FE-styles-terra:F2 (= FE-04 part, C-10) — `terminal.css`: removed
  `body.loading-stats-active #live-rec/#live-draft/#live-empty` (class is set nowhere
  in rs/js/html) including its now-orphan comment.
- FE-styles-terra:F3 [CHECK] — `terminal.css`: removed the
  `@container (max-width: 500px) { .champion-loadout { grid-template-columns: … } }`
  rule. Verified the only `display` for `.champion-loadout` is `flex`
  (`terminal.css`, `:root[data-theme="terminal"] .champion-loadout`), so the grid
  declaration can never take effect; no other display rule exists.
- FE-styles-muse:F4 [CHECK] — partially done, only under the C-11 limit (see C-11):
  4 identical-value declarations removed from the old inner-tabs block
  (`style.css` old `:3453-3456` vs new `:3589-3624`). The differing-value shadowing
  in the named ranges (`draft-badge` at 3067 vs 3865, inner-tabs values) was left
  untouched — that is FE-06 phase 2 / C-51, not part of this ticket.
- C-11 [EXPLICIT, phase 1] — `style.css` + `terminal.css`: removed 41 earlier
  declarations, each proven by re-parsing all 11 sheets in `SHELL_CSS` order
  (`app.rs:39-51`): a later declaration with the identical selector list coverage,
  identical media/container context, identical property and identical value exists,
  so computed styles cannot change. Grouped:
  - `style.css` `.tab:focus-visible` outline (later `style.css` `:362`);
    `.btn` cursor (later `settings.css:79` — settings block kept, see Skipped);
    `.rune-page` flex-wrap (later `style.css` end);
    `.rank-card` display/flex-direction/padding (later `profile.css:114`);
    `.history-bar` display/align-items/flex-wrap/background/border (later `profile.css:171`);
    `.history-filter-label` text-transform/letter-spacing/color (`profile.css:172`);
    `.history-queue` padding/background/border/color/font-family (`profile.css:173`);
    `.history-sync` background/color/cursor, `:hover` border-color, `:disabled` cursor
    (`profile.css:620-622`); `.history-note` margin-left/color/font-variant-numeric
    (`profile.css:174`); `.match-detail` border/border-radius/display:grid
    (`profile.css:247,256,258`); `.draft-lane-role` text-transform (`draft.css:202`);
    `.champion-inner-tabs` display/border-bottom, `.inner-tab` background,
    `.inner-tab:hover` color (later block in `style.css`).
  - `terminal.css` `.tab.active` color (later list at `:696`);
    `.comp-warning` position (later list `:306`);
    `.draft-plan-cell.spike` / `.chip.fav` / `.tier-label.tier-S` box-shadow
    (later list `:291`); `.g-head-fallback` border-radius (later list `:520`).
  Re-run after edits: 0 remaining candidates under the same definition.

Removed selectors (C-10 list for snapshot checking): `.lv-head .lv-title .lv-prov
.lv-team-head .lv-team-count .lv-name-line .lv-champion .lv-rank .lv-rank--prev
.lv-bot-badge .lv-stat-label .lv-stat-val .lv-stat--bad .lv-stats--empty .lv-icon img`
(loading-view); `#jungler body.moving .ov-jungler-heatmap .ov-jungler__head
.ov-jungler__icon .ov-jungler__none .ov-jungler__note .ov-jungler--safe .ov-jungler--info
.ov-jungler--warning .ov-jungler--muted .gank-sighting .ov-jungler-heatmap
.jungle-live-head` (jungle-tracker); `.onboarding-theme .state-chip--stale
.state-chip--live .modal-content .modal-header .modal-icon .modal-body
.modal-highlight .modal-footer` (style); `body.loading-stats-active …` and
`.modal-footer button` entries (terminal); `.md-player-detail .pd-item` (profile);
`--card-border-width` (variants).

## Deleted tests

none — no CSS item had unit tests, and no test file was edited. Absence assertions
(`onboarding-theme`, `.pd-item`) remain and still hold since the markup never
rendered those classes.

## Skipped

- FE-styles-muse:F2 (`settings.css:75-102` shadow `.btn` block) — contradicted by code,
  zero edits to `settings.css`. (1) `.btn` is not dead: used in `onboarding.rs:262,269`,
  `settings/app.rs:332,342,352`, `settings/backup.rs:215,229`, `topbar.rs:248`,
  `champs/detail/actions.rs:41`, `champs/trends/cards.rs:66`. (2) `--primary` /
  `--primary-hover` are defined (`terminal.css:22`, in the fixed terminal root block),
  contrary to the finding. (3) Several settings declarations win the cascade over
  `style.css:1420` `.btn` (same specificity, settings later in `SHELL_CSS`):
  padding, font-weight, font-size, transition, border:none. (4) The undefined-token
  declarations (`--surface`, `--text-primary`, `--border`, `--radius`) are invalid at
  computed-value time, i.e. they act as `unset` and override the `style.css` values for
  `.btn.secondary`; deleting the block would expose `style.css` background/border/color
  and change the computed style, violating the no-behavior-change rule. This matches
  FE-05's own warning in the source audit. Coupling note: the C-11 removal of
  `style.css` `.btn` cursor relies on `settings.css:79` cursor:pointer staying; if F2
  is ever revisited, re-check that pair.
- C-11 remainder (auditor count 56 vs 41 removed) — the difference is per-selector
  fragments of multi-selector rules where a later rule covers only some selectors of
  the earlier list; removing the whole declaration would change styles for the other
  selectors, so those were skipped under the ticket's identical-selector limit.
  Differing-value shadowing (FE-06 phase 2) likewise untouched.

## Needs another area

- C-10 (jungle part): repoint provenance comments that cite the deleted
  `jungle-tracker.css` rules to the egui goldens. Exact spots (comments only, values
  already frozen in `companion-overlay/tests/golden/overlay_theme.json`):
  `crates/companion-overlay/src/theme.rs:108,120,127,129,146,154`,
  `crates/companion-overlay/src/gate.rs:69-70,382`,
  `crates/companion-overlay/src/panels/jungler.rs:4,39,41,54,501,624,626,634`,
  `crates/companion-overlay/src/panels/heatmap.rs:4,21,23,29`,
  `crates/companion-overlay/src/move_mode.rs:3`,
  `crates/companion-overlay/src/app.rs:659`, and
  `crates/companion-core/src/overlay/jungler_page.rs:137,149,154,180,187,203,301`.
  Suggested edit per spot: replace "ui/jungle-tracker.css …" provenance with
  "the overlay theme golden (overlay_theme.json)" / jungler panel golden wording.
  No behavior change; overlay goldens/snapshots must stay byte-identical.

## Needs test-support feature

none.

## Checks for the orchestrator

- `cd crates/companion-app && cargo test --test theme_tokens` (token/state assertions
  over the sheets, incl. jungle-tracker.css still included).
- `cargo test -p companion-overlay` — theme golden, `panel_jungler`, jungler snapshots
  must be unchanged (CSS removal must not affect the egui process).
- `npm run verify` (Playwright `app` + `standalone`, second run for snapshot stability),
  watching: loading view (`?preview=loading-live`, `next/live.spec.js` lv rows),
  fullscreen-warning modal (`fullscreen-card` spec / topbar SSR), jungle card pulse
  (`next/live.spec.js`), settings/onboarding absence (`next/settings.spec.js:419`),
  history `.pd-item` absence (`next/history.spec.js:283`), state chips
  (`next/draft.spec.js`, champ-detail favored chip), profile overview/history layout
  (rank-card/history-bar/match-detail — C-11 removals), champion trends inner tabs,
  rune-page wrap, settings buttons (`.btn` untouched, sanity), axe contrast scans.
- Pixel-diff the profile/history and trends baselines: C-11 claims zero computed-style
  change, so any diff there indicates a cascade misread (most delicate: `.match-detail`
  display — the kept `display:flex` in `style.css` relies on `profile.css` grid coming
  later in `SHELL_CSS`).
