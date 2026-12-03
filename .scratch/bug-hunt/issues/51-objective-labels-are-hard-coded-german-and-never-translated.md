# 51 — Objective labels are hard-coded German and never translated
Status: resolved
Severity: low
Kind: contract (i18n)
Confidence: confirmed (traced)
Slice: CoreOverlayModels
Type: task

- Location: `crates/companion-core/src/overlay/timers.rs:262-267` (`"Elder"` / `"Drache"`), the `"Baron"` row, and `timeline.rs` `rows_of` (`label: row.lbl.to_owned()`, upper-cased into `quiets`)
- What: inhibitor rows in the same timeline go through `t(...)`, but the objective rows pass the literal `lbl` through. I found no translation of `"Drache"` anywhere in the overlay crate.
- Trigger: with the English or French UI, the timeline shows "5:00 DRACHE".
- Fix sketch: carry an i18n key in `ObjectiveRow` and translate it in `rows_of` (and wherever the minimap shows the label).

## Comments

- 2026-12-03 — fixed: Objective labels via i18n keys (minimap.elder added); overlay snapshots regenerated (DRACHE -> DRAGON in English).
