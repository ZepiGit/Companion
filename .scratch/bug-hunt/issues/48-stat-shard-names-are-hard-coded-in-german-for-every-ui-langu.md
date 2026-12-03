# 48 — Stat shard names are hard-coded in German for every UI language
Status: resolved
Severity: low
Kind: bug (i18n)
Confidence: confirmed (traced)
Slice: CoreDomain
Type: task

- Location: `crates/companion-core/src/profile_history/mod.rs:77-99` (`shard_name` / `shard_label`). Used in `profile_history/runes.rs:154, 379-395, 415, 470` and `rec_model/runes.rs:274`.
- What: the labels are German literals ("Rüstung", "Fähigkeits-Tempo", "Adaptive Kraft", "Zähigkeit", …) that never go through `i18n::t`, and `assets/i18n.json` has no shard keys. They end up in the rune preview title, the rune board `aria` text, and the shard `img` titles. When a shard icon URL is missing, the label is also the visible dot text.
- Trigger: with the UI in English, Spanish or Korean, the match-detail and recommendation rune boards show German shard names in tooltips, screen-reader text, and the fallback dots.
- Fix sketch: add `rune.shard.<id>` keys to `i18n.json` and resolve them with `t(key, lang)`, keeping `Shard <id>` as the fallback.

## Comments

- 2026-12-03 — fixed: Shard names via rune.shard.* keys in en/de/es/ko.
