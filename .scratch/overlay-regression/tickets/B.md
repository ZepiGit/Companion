# Context
Repo `C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust + Dioxus, Windows 11, Git Bash). Read `CLAUDE.md` at the repo root first (crate map, conventions: English comments explaining why, stable persistence keys, i18n in four languages en/de/es/ko, preview suite rules).

Bug: Settings → Overlay still ships the switch "Natives Overlay (Beta)" (`crates/companion-app/src/settings/overlay/globals.rs` ~251-281, handler `change_native` in `settings/overlay/runtime.rs` ~832-846, model `NativeSwitch`/`is_native`/`value`/`KEY` in `crates/companion-core/src/overlay_cards/native.rs`, texts `settings.overlay.native*` in `crates/companion-core/src/settings_model.rs` ~601-619). Since the Rust rewrite there is only ONE overlay renderer (the native overlay process). The switch's off position writes `overlayRenderer_v1 = "webview"`, which now means "no overlay at all", and users upgrading from the Tauri build already have that value stored. The decision is made: the overlay process always starts (another change makes the app shell ignore the pref); this ticket removes the switch as a clean cutover.

Evidence to read: `.scratch/overlay-regression/findings-rewrite-regressions.md` (R1 and its fix proposal), `.scratch/overlay-regression/findings-process-topology.md` (D1, fix step 4).

# Rules
- Edit ONLY the Target files. If another file must change, do not edit it; report it.
- Do NOT run cargo, npm, builds, tests, formatters or gates; do NOT launch anything; do NOT touch `CHANGELOG.md`/`README.md`; do NOT regenerate Playwright snapshots; do NOT commit. The orchestrator compiles, formats, tests and regenerates snapshots afterwards.
- You cannot compile: after deleting an item, search the whole repo (`rg`) for every remaining reference (`NativeSwitch`, `is_native`, `change_native`, `overlay_cards::native`, `native::`, `settings.overlay.native`, `overlay-renderer-native`, `overlayRenderer`, `OVERLAY_RENDERER`) and resolve each one that lies in your Target files; list the ones outside.
- You may spawn agent `m4` as a read-only scout.

# Target
- `crates/companion-app/src/settings/overlay/globals.rs` — delete the switch block and anything only it used.
- `crates/companion-app/src/settings/overlay/runtime.rs` — delete `change_native` and its plumbing.
- `crates/companion-core/src/overlay_cards/native.rs` — delete the file; remove its `mod`/`pub use` lines in `crates/companion-core/src/overlay_cards.rs` (or `overlay_cards/mod.rs`, whichever declares it) and the `native: NativeSwitch` field plus its uses in `crates/companion-core/src/overlay_cards/model.rs` (line ~30, ~67).
- `crates/companion-core/src/settings_model.rs` — delete the `settings.overlay.native*` text entries (all four languages); if the same keys also exist in `crates/companion-core/assets/i18n.json`, delete them there too.
- `crates/companion-core/src/prefs.rs` — `OVERLAY_RENDERER_V1` (line ~55, registry ~139): persistence keys are never renamed. Find out what the registry list at ~139 drives (export/import, known-key validation, storage mirror). Keep the key registered if dropping it would make an existing store or an imported settings file with that key fail or warn; in that case rewrite its doc comment to say the key is retired, its value is ignored and it is kept so old stores and backups still load. Only delete it if you can show nothing consumes the registry entry that way.
- Tests pinning the switch — update or delete, never re-pin the removed behaviour: `crates/companion-app/tests/overlay_chains.rs` (~1160-1180), `crates/companion-app/tests/overlay_ssr.rs` (~658, ~691), `crates/companion-core/tests/overlay_cards.rs` (~1725-1770), `crates/companion-core/tests/prefs.rs`.
- Preview suite: `tests/preview/interaction-manifest.js` (line ~7, `desktop-switches` count 3 → 2 and any `overlay-renderer-native` entry), `tests/preview/next/overlay.spec.js` (~29-41, the `overlay-renderer-native` control).

# Acceptance
- No switch, no handler, no model, no texts for the renderer choice remain; `rg -n "NativeSwitch|change_native|overlay_cards::native|settings\.overlay\.native|overlay-renderer-native"` over `crates/` and `tests/` finds nothing (except possibly `crates/companion-app/src/desktop/host.rs`, which another change handles — do not touch it).
- The neighbouring switches in `globals.rs` keep their order, ids and behaviour; layout/markup of the remaining rows is unchanged.
- A stored `overlayRenderer_v1` value of any kind causes no error, warning or UI.
- Final answer: changed/deleted files with one line each; your decision on `OVERLAY_RENDERER_V1` with the evidence; every remaining reference outside your Target files (path:line); which Playwright snapshot specs (`*.spec.js-snapshots`) will change because the settings overlay page lost a row.