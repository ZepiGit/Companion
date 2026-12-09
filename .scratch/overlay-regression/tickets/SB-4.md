# SB-4 — Item diff setting: key only, no "always" mode

## Why
Michel decided: the item value difference appears inside League's Tab scoreboard only while the configured key is held
(default Tab). The overlay gate already does exactly that (`crates/companion-overlay/src/gate.rs` ~355: ItemDiff visible
iff not moving and the hold key is down) and ignores hold mode "always". The settings card for the item diff still offers
the mode select ("Immer sichtbar" / "Nur bei gedrückter Taste") through the shared `HoldBlock`
(`crates/companion-app/src/settings/overlay/hold.rs`, used in `card.rs:192`), so "always" is a dead choice.

## Change
- For the item diff only, show just the key select (with a label like "Anzeigen, solange gedrückt" / "Show while held" /
  "Mostrar mientras se mantiene" / "누르고 있는 동안 표시" — reuse an existing i18n key if one fits). Other panels keep both
  selects. Implement as a parameter/variant of `HoldBlock`, not a copy.
- Stored data stays compatible: `overlayHold_v1.itemdiff` keeps `{mode, key}`; whatever `mode` is stored is ignored for
  itemdiff (no migration, no rewrite of the key).
- The core card model text (`crates/companion-core/src/overlay_cards/model.rs:531` `hold_row("itemdiff")`) and the
  overlay_cards golden for itemdiff follow the same rule; update the app SSR expectations (`crates/companion-app/tests/overlay_ssr.rs`)
  and `tests/preview/interaction-manifest.js` (the itemdiff mode select disappears from the interactive elements) and any
  Playwright spec that clicks the itemdiff mode select (grep `itemdiff` under `tests/preview`). Do not regenerate
  Playwright screenshot baselines; list the ones that will change.
- CHANGELOG: one line in the current unreleased entry.

## Constraints
Repo `C:\Users\miche\Desktop\Companion - Kopie`, `CLAUDE.md` rules, i18n in en/de/es/ko. Another agent edits
`crates/companion-overlay/tests/*` — do not touch those. Git Bash: `cargo +stable-x86_64-pc-windows-gnu`, `-j 6`
(the machine ran out of paging file with parallel builds). Checks until green: from `crates/companion-app`:
`test --locked --test overlay_ssr --test overlay_chains`; root: `test --locked -p companion-core --test overlay_cards`;
`npm test`. rustfmt your changed files only. No app launch, no commits.

## Acceptance
Item diff card shows only the key select in all four languages; other cards unchanged; checks green; final answer lists
changed files and test result lines plus the Playwright baselines expected to change.
