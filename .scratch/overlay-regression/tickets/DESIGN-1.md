# DESIGN-1 — In-game overlay look: League-native, transparent by default, adjustable; Item-Diff inside the Tab scoreboard

## Ask (Michel, verbatim intent)
1. "Die Item Difference soll sich wie ein Overlay in das bestehende Tab-Spielermenü einfügen und kein extra Panel sein."
2. "Die Overlays sollen generell transparente/keine/weniger Hintergründe haben (am besten einstellbar) und sich mehr
   ins Game einfügen."

## Your job
Write a precise, implementable visual spec (no code) to `.scratch/overlay-regression/DESIGN-1-spec.md`. Two
implementers (no design sense assumed) will build it in egui (`crates/companion-overlay`, Rust). Every number must be
concrete (px at the reference resolution with a scaling rule, colours as hex with alpha, font sizes, stroke widths,
alignment, text formats). Read only; do not edit code. Read `CLAUDE.md` first.

## Material
- `.scratch/overlay-regression/scoreboard-clean.png` — League's Tab scoreboard, 2560x1440, HUD scale 0.55, no
  Companion overlay. Measured geometry: panel gold border x 508-2048, top y 314; header row (towers/dragons/kills
  "13 vs 16") above a gold separator at y 406-409; five row pairs, boundaries y ≈ 413/515/615/716/817/918
  (~101 px); centre seam x ≈ 1278; left half blue team, right half red team, row i = lane opponents. Per row (left
  half, mirrored on the right): summoner spells + runes, portrait+level, CS (yellow number), K/D/A, 6 item slots +
  trinket ending just left of the seam. The overlay receives this geometry at runtime (rows, seam, header line,
  panel rect) and must place everything relative to it, scaled by `row_height / 101`.
- `.scratch/overlay-regression/scoreboard-full.png` — the same scoreboard WITH today's separate Item-Diff panel at
  the top left (what must disappear), and `.scratch/overlay-regression/g5-last-small.png`, `b45-move-small.png`,
  `cmp-item.png` — today's panels in game (dark plates, terminal look, JetBrains Mono).
- Item-Diff data available per player: carried item value in gold (`None` = unknown price → show "?"), team totals
  (incomplete when any player unknown), kills per team. Model: `crates/companion-core/src/overlay/item_diff.rs` and
  `.../item_diff/view.rs`. Current panel code: `crates/companion-overlay/src/panels/item_diff.rs`.
- Current overlay theme: `crates/companion-overlay/src/theme.rs` (`plate_alpha` clamps 0.5..0.96 — backgrounds can
  never be transparent today; the settings slider `overlayOpacity_v1` 0-100, default in `app.rs`
  `DEFAULT_OPACITY_PERCENT`). Panels: `crates/companion-overlay/src/panels/*.rs`. Settings UI for the slider:
  `crates/companion-app/src/settings/overlay/globals.rs` (`ov-alpha`).
- Spec research: `docs/research/overlays/2026-10-16/spec-item-diff.md` §7 (Blitz-like composition: team totals
  left | arrow + |difference| | right; per row pair gold left / arrow / gold right).
- Constraints: overlay is click-through; League fonts are proprietary (cannot ship) — pick from what the overlay
  already bundles (check `crates/companion-overlay/src/theme.rs` / font install) or system fonts available on
  Windows; contrast must stay readable over bright snowy map areas without a plate (outline/shadow rules);
  no invented data; colours for "ahead/behind" must not rely on colour alone (arrow direction carries meaning).

## Deliver in the spec
A. **Item-Diff in the scoreboard**: exact placement of (1) each player's item value inside his row (where in the
   row, alignment, size, colour; unknown/incomplete markers), (2) the per-pair difference (arrow pointing to the
   richer side + absolute difference; equal state), (3) team totals and their difference attached to the
   scoreboard (e.g. a tab under the bottom border or inside the header row — choose by what fits without covering
   League's own information; justify), (4) number format (e.g. 12.4k vs 12 350), (5) what happens when the
   geometry is unknown (render nothing), (6) only while the scoreboard is open (hold key).
B. **Background setting for all panels**: semantics of one control (recommend reusing the existing slider with a new
   mapping where 0 = no background at all, or a small choice "Keiner / Dezent / Voll" — decide, with the exact
   alpha/border/outline values per step and the default; state migration of the stored value), and the legibility
   treatment for text and icons when there is no plate (text outline/shadow: colour, width, offsets).
C. **League-native look**: a palette and stroke style that blends with League's HUD (gold/teal frames, dark blue-black
   fills, off-white text) to replace the terminal look of the in-game panels — as a token table the theme can adopt,
   with which existing token each replaces. Keep the main app's terminal design untouched (only the in-game overlay
   changes). Note which frozen snapshot goldens under `crates/companion-overlay/tests/*-snapshots/` will change.
D. A short German summary at the top for Michel.
Keep it tight: tables and numbers, no prose padding.
