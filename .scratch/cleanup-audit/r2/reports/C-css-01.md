# C-css-01 report

All 58 findings verified against the current code (cascade order is the
`SHELL_CSS` concatenation in `crates/companion-app/src/app.rs`: tokens,
style, themes, variants, settings, profile, terminal, draft, loading-view,
jungle-tracker, overlay-cards). Only owned paths were edited.

## Done

- **#1** `crates/companion-app/assets/style.css` — deleted
  `.draft-lane-role { font-size: 10.5px; color: var(--muted); letter-spacing: 0.04em; }`.
  Proof: `draft.css` `.draft-lane-role` (later file, same specificity 0,1,0)
  redeclares all three properties plus `text-transform`, so the style.css
  rule could never win. The scoped `.draft-team-cell-name .draft-lane-role`
  in draft.css is untouched.
- **#11** `profile.css` — deleted `.profile-chart-wrap canvas { … }` and its
  two-line comment. Proof: `profile/history/perf.rs` renders
  `svg.perf-svg`; no `canvas` element exists anywhere under
  `companion-app/src/profile` (repo-wide search). The wrapper div itself is
  produced (`history/mod.rs:210`), so only the canvas rule was dead.
- **#12** `profile.css` — deleted `.md-player-detail .pd-rune.sq { … }`.
  Proof: the only producer is `StripItem::Rune` in
  `profile/history/detail.rs:304` with class exactly `"pd-rune"`; no `"sq"`
  modifier is ever added (the few `"sq"` hits repo-wide are Albanian locale
  codes). The `.pd-item` rule named in the finding is already absent from
  every stylesheet.
- **#15** `profile.css` — removed declarations that a later unconditional
  rule in the same file redeclares with equal-or-higher specificity:
  `.profile-subtab` base `padding` (finishing block sets `7px 12px`),
  `.match-entry.open .match-caret` base `color: var(--accent2)` (finishing
  sets `var(--accent2-strong)`), `.perf-legend` base `margin-bottom: 4px`
  (finishing `6px`), `.teammate-avatar` base `background`/`color`
  (finishing gradient + accent2 color), and the redundant
  `.profile-matches .match-stats { display: flex }` inside
  `@media (max-width: 760px)` (the unconditional base rule already sets
  `display: flex`). No finishing-layer rule was moved or rewritten.
- **#22** `style.css` — deleted the history-cluster base rules that
  `profile.css` redeclares property-for-property
  (`.history-bar` gap/padding/radius, `.history-filter-label` font-size,
  `.history-queue` radius/font-size, `.history-sync` base block including
  padding/border/radius/font/transition, `.history-sync:disabled`,
  `.history-note` font-size) and removed `.history-sync` from the
  min-height normalization selector list (profile.css sets 32px later).
  Kept, because profile.css does **not** redeclare them:
  `.history-sync:hover:not(:disabled)` background, and the `box-shadow`
  half of both `:focus-visible` rules (only their shadowed `outline: none`
  was dropped).
- **#23** `style.css` — deleted the `.row` family (base, `:last-child`,
  `span`, `.gold strong`, plus the `.row.gold strong` entry in the
  tabular-numbers group) and all `.live-rec` rules (`.live-rec`,
  `.live-rec .rec-section`, `.live-rec .loadout-split .rec-head`,
  `.live-rec .rec-head`). Proof: no rsx, JS/eval string, fixture or test
  produces class `row` or `live-rec` (the board element has
  `id="live-rec" class="live-board"`); the `"row"` strings in
  `companion-core/tests/golden/profile_history.json` are oracle arguments,
  not classes. `.onboarding-theme` has no CSS rule left to delete (tests
  assert its absence from markup).
- **#24** `style.css` — deleted `.live-source { … }` and the whole
  `.live-source .live-src-btn…` block including its comment. Proof: the
  only producer (`live/board/cards.rs:124`) renders
  `div { id: "live-source" }` — the class is never set, so all four rules
  matched nothing. Contrary to the finding, `.live-src-btn.on` at the base
  block is **live** (it is the only `.on` rule that can match) and was kept.
- **#26** `style.css` — first `.champion-inner-tabs` block: deleted the
  container rule, the `:hover` rule and the `.active` rule (all redeclared
  by the later block), and removed the shadowed declarations from the
  first `.inner-tab` rule (`border`, `color`, `padding`, `font-weight` —
  the later block resets them via `border`, `color`, `padding` and the
  `font` shorthand). Kept `cursor`, `border-radius` and `transition`,
  which only the first block sets.
- **#27** `style.css` — removed `.dashboard-grid > #live-card` from the
  width rule, keeping `.dashboard-grid > #live-rec`. Proof: `#live-rec` is
  a direct child of `#tab-live.dashboard-grid` (`router.rs`, `cards.rs:96`);
  `#live-card` is rendered by the `Card` component inside `.live-column`,
  never as a grid child, so that selector never matched.
- **#31** `style.css` — merged the second `.match-row` block: its
  `transition` declaration moved into the first `.match-row` block and the
  second block line deleted. Proof: no other `.match-row` rule in
  style.css/profile.css/terminal.css sets `transition`, so the computed
  value is unchanged.
- **#37** `terminal.css` — deleted the two red rune rules
  (`.rune-page.blitz .rune-icon.on` box-shadow/border-color accent and the
  shard-icon box-shadow accent). Proof: the later "Active" block redeclares
  `border-color` and `box-shadow` with `!important` for every selector in
  both deleted rules, so they could never win.
- **#38** `terminal.css` — removed `border-color: var(--accent)` from the
  early active-state group and deleted the standalone `.tab.active` rule.
  Proof: the later grey-frame block redeclares `border-color:
  var(--line-strong)` for every selector in the group (same specificity,
  later), and the refined block redeclares `background` for `.tab.active`.
  The group's `background: transparent` and `color: var(--text)` were kept
  (they still serve `.badge.on` / `.build-live-btn.is-active`).
- **#42** `style.css` — deleted the three `.champs-right .loadout-split`
  lines (container template + two child placements) inside
  `@container (max-width: 619px)`. Proof: the only producer
  (`champs/detail/mod.rs:670`) renders `class="loadout-split
  champion-loadout"`, and terminal.css forces `.champion-loadout` to
  `display: flex`, where `grid-template-columns`/`grid-column`/`grid-row`
  are inert; its direct children are the left/right divs, not
  `.rec-section` anyway. The `.loadout-skill` lines in the same container
  block are live and untouched.
- **#45** `terminal.css` — deleted the bare `.t-IRON…t-CHALLENGER` block
  (3 rules) and its comment claiming season chips use it. Proof: the only
  producers of metal-rank classes are `rank-tier t-{code}`
  (`companion-core/src/profile_overview/ranks.rs:104`); season badges carry
  `season-badge`/`season-tier` only. `.rank-tier.t-*` rules with identical
  values remain.
- **#46** `terminal.css` — extracted the byte-identical 8-gradient corner
  background (`--c` + `background`) shared by the rune/shard option
  markers and the live-buy-target/topbar-champ markers into one combined
  rule placed at the first block; both original blocks keep only their
  positioning declarations. No other rule sets `background` on these
  pseudo-elements between the two sites (repo-wide search), so computed
  styles are unchanged.
- **#50** `themes.css` — removed `.card` from the
  `:root[data-theme="terminal"]` background selector list (and adjusted
  the comment). Proof: terminal.css `.card { background: transparent }`
  has higher specificity (extra `[data-tight]` attribute) and loads later;
  `data-tight="1"` is unconditional in both shells (`index.html`,
  `desktop/index.rs`) and pinned by preview tests.
- **#51** `tokens.css` — deleted the `--tier-mS…--tier-mD` token lines and
  the five `body[data-mode="mayhem"] .tier-badge.t-*` rules (comment
  trimmed accordingly). Proof: terminal.css redefines `--tier-m*` under
  `:root[data-theme][data-tight]` (higher specificity), and its
  `.tier-badge` (background transparent) / `.tier-badge.t-*` (color
  `var(--tier-*)`) rules outrank the mayhem rules for both properties, so
  neither the tokens nor the rules could ever take effect. The
  definitions in terminal.css are untouched.
- **#55** `variants.css` — deleted `image-rendering: pixelated` from the
  rune/shard/path-icon rule. Proof: terminal.css sets
  `image-rendering: auto` for the same selectors with higher specificity
  and later cascade position. The rule's other declarations stay.
- **#57** `index.html` — deleted the
  `<meta content="text/html;charset=utf-8" http-equiv="Content-Type">` line.
  Proof: the next-but-one line already declares `<meta charset="UTF-8">`;
  both name the same encoding, so the computed encoding is unchanged.
- **#58** `index.html` — comment fix: "Root attributes mirror
  ui/index.html" became "Root attributes carry the fixed terminal
  markers". Proof: `ui/index.html` no longer exists in the repo; the
  attributes themselves (`data-theme`, `data-variant`, `data-tight`) are
  unchanged.

Files changed (owned paths only): `crates/companion-app/assets/style.css`,
`crates/companion-app/assets/profile.css`,
`crates/companion-app/assets/terminal.css`,
`crates/companion-app/assets/tokens.css`,
`crates/companion-app/assets/themes.css`,
`crates/companion-app/assets/variants.css`,
`crates/companion-app/index.html`. No file outside the owned paths was
edited; `draft.css`, `jungle-tracker.css`, `loading-view.css`,
`overlay-cards.css` and `settings.css` needed no change.

## Deleted tests

none

## Cross

- **#57 mirror (optional, outside owned paths):**
  `crates/companion-app/src/desktop/index.rs` `index_html()` carries the
  same redundant
  `<meta content="text/html;charset=utf-8" http-equiv="Content-Type">`
  line next to its `<meta charset="UTF-8">`. Delete it there too for
  consistency (same proof). Owner of that file decides; the desktop shell
  was not touched here.
- **#33 alternative fix location:** if the orchestrator prefers fixing the
  producer instead of adding a CSS rule, change
  `companion_core::draft_board::session` (`"FAVORED" => "success"`) to
  `"ok"`. Not done here (outside owned paths; see Bugs for the CSS-side
  fix).

## Bugs

- **#9 — `preview-muted` lines are invisible.**
  Trigger: the ItemDiff settings illustration
  (`companion-core/src/overlay_cards/illustration.rs`, `item_diff()`)
  emits two `b.line(…, "preview-muted")` dividers.
  Effect: the SVG renderer (`companion-app/src/settings/overlay/illustration.rs`)
  emits a bare `<line class="preview-muted">` with no stroke attribute and
  overlay-cards.css defines no `.preview-muted` rule (unlike its
  `preview-guide`/`preview-outline` siblings), so both dividers render
  with the SVG default `stroke: none`. Fix when behavior changes are
  allowed: add
  `#overlay-card-grid .overlay-card-illustration .preview-muted { fill: none; stroke: var(--muted); stroke-width: 1; }`
  to overlay-cards.css.
- **#32 — undefined custom properties `--bg3` / `--bg-card`.**
  Trigger: a disabled hotkey chip (`.hotkey-diagram .hk-chip:disabled`,
  style.css) and `.mayhem-champ-summary` (style.css).
  Effect: neither `--bg3` nor `--bg-card` is defined in any stylesheet
  (the defined names are `--bg-3` and `--card`), so both `background`
  declarations are invalid at computed-value time and fall back to
  transparent. The third cited reference (`--text-muted`) is harmless: it
  carries a `#9ca3af` fallback. Fix: rename to `var(--bg-3)` /
  `var(--card)` — a rendering change, therefore not done here.
- **#33 — generated `state-chip--success` has no rule.**
  Trigger: a FAVORED draft heuristic chip
  (`companion-core/src/draft_board/session.rs` maps FAVORED → `"success"`
  and formats `state-chip state-chip--{kind}`).
  Effect: style.css defines `.state-chip--ok`, not `--success`, so the
  favored chip gets only the base `.state-chip` styling (no success
  color/tint) while UNFAVORED (`--danger`) is styled. Fix: add a
  `.state-chip--success` rule mirroring `--ok`, or rename the producer
  value to `"ok"` (see Cross).

## Checks for the orchestrator

- `npm run verify` (design sync reads tokens.css/themes.css; preview
  suite covers history sync buttons, draft lane roles, jungle card,
  champion inner tabs, rune boards, match rows, tier badges, settings
  buttons).
- Rust gates: `scripts/gates.sh rust` — in particular
  `crates/companion-app/tests/theme_tokens.rs` (reads tokens.css/themes.css
  textually; the deleted `--tier-m*` tokens and the themes `.card`
  selector are not pinned there, but let the gate prove it) and the SSR
  suites (`history`, `live_board`, `champs_detail`, `overlay`).
- Watch specifically: history sync button focus ring (box-shadow kept,
  outline now solely from profile.css), `.history-sync:hover` background
  (kept from style.css), champion detail loadout at narrow container
  widths (#42 deletions), mayhem tier badges in mayhem mode (#51), and
  rank tier colors in the profile (#45).
- No compile-affecting change was made (CSS/HTML text only); brace balance
  was verified per edited file.
