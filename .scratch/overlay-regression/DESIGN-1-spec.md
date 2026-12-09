# DESIGN-1 — Spec: Item-Diff im Tab-Scoreboard, einstellbarer Hintergrund, League-Look

## D. Kurzfassung für Michel

- **Item-Diff wird Teil des Tab-Scoreboards.** Das schwebende Panel fällt komplett weg. Der Itemwert jedes Spielers steht klein in Gold über seiner Itemleiste. Die Differenz pro Lane-Paar steht direkt links neben der Mittelnaht, mit einem Pfeil zur reicheren Seite. Die Teamsummen hängen als schmale Lasche unter dem unteren Scoreboard-Rand.
- **Sichtbar nur, solange Tab gedrückt ist und die Scoreboard-Geometrie bekannt ist.** Ohne Geometrie wird nichts gezeichnet, es gibt keinen Ersatz.
- **Zahlenformat:** unter 1000 exakt (`350`), darüber eine Nachkommastelle und `k` (`12,4k` auf Deutsch, `12.4k` auf Englisch). Ein unbekannter Wert wird als `?` angezeigt, eine unvollständige Teamsumme als `≥62,4k`.
- **Neuer Schalter „Hintergrund: Keiner / Dezent / Voll“** (Standard „Keiner“). Er ersetzt den Deckkraft-Regler. Ohne Hintergrund bekommt Text eine dunkle 1-px-Kontur und bleibt dadurch auch auf hellem Schnee lesbar.
- **League-Look für alle Ingame-Panels:** Gold- und Teal-Rahmen, blauschwarze Flächen, warmweißer Text, Segoe UI statt JetBrains Mono. Die Hauptapp behält das Terminal-Design.
- **Bedeutung nie nur über Farbe:** Der Pfeil zeigt die Richtung, die Farbe (Blau für dein Team, Rot für die Gegner) unterstützt nur.
- **Goldens:** 9 Item-Diff-Snapshots entfallen, 89 werden neu erzeugt, 18 bleiben unverändert, 9 kommen neu hinzu (Tabelle C.5).

---

## 0. Units and coordinates (read first)

- **Scoreboard unit `s`** = mean of the five `rows[i].height` from the `scoreboard-geometry` event, divided by 101. Fixture 2560×1440 at HUD 0.55: `s = 1.00`.
- All scoreboard numbers below are **client pixels at s = 1**. Multiply each one by `s`, add it to the named anchor, then convert to egui points:
  `point = (gameClientRectPx.{x,y} + clientPx − overlayWindowOriginPx) / pixels_per_point`.
- **Free panels** (next buy, skills, wards, timers, jungler, jungle route, augment badges, loadscreen) keep their existing reference px and the existing `PanelCtx.scale`. Only colours, fonts, plate and stroke change.
- **Physical-pixel minimums:** any stroke or outline below 1 physical px is drawn at 1 physical px. Snap text origins to whole physical px.

## A. Item-Diff inside the Tab scoreboard

### A.1 Scoreboard anatomy (measured on `scoreboard-clean.png`, s = 1)

The two halves are **not mirrored**. Both have the same left-to-right order: spells/runes → portrait → CS → K/D/A → 6 items + trinket. The right half's content is the left half's content shifted by +719 px.

| Element (row 1, y 413–515) | Left half x | Right half x | Row-relative y |
|---|---|---|---|
| Summoner spells + runes | 574–639 | 1293–1360 | 14–89 |
| Portrait + level badge | 647–727 | 1365–1443 | 14–89 |
| CS (yellow `#FFF88C`) | 779–803 | 1490–1525 | 44–58 |
| K/D/A (`#CCCCCC`) | 850–909 | 1556–1635 | 44–58 |
| Bounty `◎100G` (right side only, when present) | — | 1590–1650 | 19–32 |
| Item slot 1 (43 px, pitch ≈ 45.7) | 952–994 | 1671–1713 | 35–78 |
| Trinket | 1226–1268 | 1945–1986 | 35–78 |
| Gold header chevron at the seam (row 1 only) | 1266–1291 | — | 0–16 |

The anchors are `seam_x` = 1278, `panel` = x 508–2048 with a bottom outer gold border at y 930–933, and `rows[i].y`. Seam-relative constants: left slot 1 left edge = `seam_x − 326`, left trinket right edge = `seam_x − 10`, right slot 1 left edge = `seam_x + 393`.

**Free band used by Companion:** row-relative y **12–32**, above both item blocks. Scans of all five rows and both halves show it empty: items start at y 34–35, and the chevron leaves x < 1275 free from y 12. The CS/KDA column top is not used because the bounty lives there.

### A.2 Per-player item value (1)

| Property | Value |
|---|---|
| Anchor x | Left player: `seam_x − 326`. Right player: `seam_x + 393`. Text is **left-aligned** on the item block's first slot. |
| Anchor y | Text **vertically centred** on `rows[i].y + 22` |
| Font | LeagueSans Semibold (B.4), **15 px** |
| Colour, known value | Gold 2 `#C8AA6E` (the same gold League uses for `100G` and the header gold numbers) |
| Text | Formatted per A.5, e.g. `12,4k`. No unit and no icon. |
| Unknown value (`value == None`) | `?` in `#8C887C`, same position and size |
| Missing player (short team, cell `None`) | Nothing for that cell |
| Treatment | It sits on League's opaque panel in every background step. Drop shadow at offset (0, +1) px, `#000000` alpha `0xB3`. No outline, no plate. |

### A.3 Per-pair difference (2)

| Property | Value |
|---|---|
| Position | Only in the **left** half's free band. The group is **right-aligned** at `seam_x − 10`, flush with the left trinket's right edge, and vertically centred on `rows[i].y + 22`. |
| Data | `d = left.value − right.value` from unrounded values. Shown only when both values are `Some`. |
| Left side richer (`d > 0`) | `◀ 1,1k`. A filled triangle pointing **left**, 4 px gap, then the number. |
| Right side richer (`d < 0`) | `1,1k ▶`. The number, 4 px gap, then a filled triangle pointing **right**, toward the seam and the opponent. |
| Triangle | Drawn as a convex polygon, not a font glyph. 7 px wide, 9 px tall, same colour as the number. |
| Number | `|d|` formatted per A.5. LeagueSans Semibold 15 px. |
| Colour | Bound to the **team that is richer**: own team ally blue `#51A2E6`, enemy `#F0554A`. The direction comes from the arrow, the colour only supports it. |
| Equal (`d == 0` exactly) | `=` in Grey 1 `#A09B8C`, with no triangle and no number. |
| Either value unknown | `?` in `#8C887C`, with no triangle |
| Either player missing | Nothing |
| Treatment | Same shadow as A.2. No plate. |

### A.4 Team totals: a tab under the bottom border (3)

**Choice:** a tab hanging from the bottom gold border, centred on the seam.

**Why:** the header row (y 317–406) is fully used by 2×4 objective counters and the `13 ⚔ 16` kill score. Its only free spots are the far-left and far-right corners, which would separate the totals from the difference. Above the panel are the objective bar and the game world. The bottom border has no League information on it, sits directly under the rows it sums, and centring on the seam mirrors League's own `13 ⚔ 16` layout. Kills are **not** repeated, because League's header already shows them.

| Property | Value |
|---|---|
| Rect | Width 300, height 34. Centred on `seam_x`. Top = `panel.y + panel.height − 1`, overlapping the outer border by 1 px. Fixture: x 1128–1428, y 929–963. |
| Shape | Chamfer both bottom corners by 6 px: polygon (L,T) (R,T) (R,B−6) (R−6,B) (L+6,B) (L,B−6). The top edge has no stroke so it merges with League's border. |
| Fill / frame | Follows the background step (B.2). **Voll:** fill `#0B141A` alpha `0xF2`, 2 px `#463714` on the left, right and bottom (chamfers included), and a 1 px `#06404D` line inset 3 px parallel to it. **Dezent:** fill `#010A13` alpha `0x8C`, no frame. **Keiner:** no fill and no frame. |
| Text treatment | Voll: shadow as A.2. Dezent and Keiner: outline per B.3, because the tab is over the game world. |
| Centre group | Same rules as A.3, computed from `model.delta`, **centred** on `seam_x`, vertical centre at tab top + 17. Font 17 px, triangle 8×10 px. Incomplete (`delta None`): `?` in `#8C887C`. Equal: `=` in `#A09B8C`. |
| Left total (own team) | **Right-aligned** at `seam_x − 48`. LeagueSans Semibold 17 px, ally blue `#51A2E6`. |
| Right total (enemy) | **Left-aligned** at `seam_x + 48`. Same font, `#F0554A`. |
| Incomplete total (`complete == false`) | Prefix `≥` (U+2265) directly before the known sum, e.g. `≥62,4k`, in the same team colour. The prefix is true: unknown prices only add ≥ 0. |

### A.5 Number format (4)

The input is an unrounded f64 ≥ 0 (a value or `|difference|`).

| Range (after rounding to an integer, half up) | Output | Example (de / en) |
|---|---|---|
| `< 1000` | Integer, no grouping | `350` |
| `1000 ≤ n < 100 000` | `round(n/100)/10` with **always one** decimal, then `k` | `12,4k` / `12.4k`; `1000` → `1,0k` |
| `≥ 100 000` | `round(n/1000)`, then `k` | `105k` |

- **Decimal separator by UI language:** `,` for de, es and fr. `.` for en and ko.
- Rounding happens before the range check: 999.6 → 1000 → `1,0k`.
- Differences are always computed from unrounded values and formatted afterwards. Never subtract formatted values.
- Why `k`: a value plus its difference must fit in a 316 px band next to League's own compact numbers (`100G`, `1000`). A 100-gold step is finer than any item component.

### A.6 Geometry missing or unusable (5)

Draw **nothing at all**: no floating fallback and no placeholder. This applies when any of these holds:

- no geometry has been received;
- `clientWidth` or `clientHeight` differs from the current game client size;
- a row height deviates by more than 6 % from the row mean;
- the computed rect lies outside the overlay window.

### A.7 Visibility (6)

Show the layer **iff** all of these hold:

- overlays are allowed (master switch);
- `itemdiff_v1` is on;
- the game mode is in `CLASSIC`, `ARAM` or `KIWI`, the existing `MODES`;
- the item-diff hold key (`overlayHold_v1.itemdiff`, default `Tab`) is **currently down**;
- A.6 is satisfied.

Further rules:

- **Key release:** hide in the same frame, without waiting for a new capture.
- **Hold mode "Always":** treated as hold mode for this layer, because League shows the scoreboard only while its key is held.
- **Move mode:** the layer is not drawn, gets no placeholder and is not draggable. The stored position of the old panel is ignored and left untouched.
- **Removed:** the floating panel (`panels/item_diff.rs` paint, its plate, title, kills row, portraits and slot grid).
- **Kept:** the switch, the hold config and the core model.

### A.8 Preconditions SB-2 must honour (data, not design)

1. **Side mapping.** The fixture shows the own team on the left: Michel's Neeko is in row 4 left with the self markers, the own kills `13` are blue on the left, and the old panel's own-team order Akali/Ezreal/Sion/Neeko/Anivia matches left rows 1–5 by portrait. The rule is own team = left half and colours follow the team.
   - This is **unverified for a red-side game**. SB-2 must record one red-side check before closing.
   - If League puts ORDER on the left instead, swap the halves, not the colours.
2. **Row order** = Live Client player order, matching the fixture. League allows manual drag reordering of scoreboard rows; a manual reorder is not detectable and is a documented limitation. Do not invent a lane sort.

## B. Background setting for all in-game panels

### B.1 Control and storage

- **Decision:** replace the `ov-alpha` slider (`overlayOpacity_v1`, 10–100) with **one 3-option segmented control** `ov-bg`: `Keiner / Dezent / Voll`.
- **Why not a slider:** "no background" needs different rendering (outline on, frame off). A continuous alpha would create an in-between veil with no clear outline rule. Every old slider value maps to a 0.5–0.96 plate, which is exactly the look Michel rejected.
- **New key:** `overlayBackground_v1` with values `"none" | "subtle" | "full"`. It is additive; no key is renamed. Add it to settings export/import.
- **Migration:** if the new key is absent or holds an unknown value, use `"none"`. `overlayOpacity_v1` is no longer read. It stays stored and is neither deleted nor rewritten. The new key is written only when the user picks a step.

i18n (all four languages):

| Key | en | de | es | ko |
|---|---|---|---|---|
| `settings.overlayBackground` | Background | Hintergrund | Fondo | 배경 |
| `settings.overlayBackground.none` | None | Keiner | Ninguno | 없음 |
| `settings.overlayBackground.subtle` | Subtle | Dezent | Sutil | 은은하게 |
| `settings.overlayBackground.full` | Full | Voll | Completo | 전체 |

**Main-app touch points.** These change behaviour only; the main app stays in the terminal style.

- `settings/overlay/globals.rs`: swap the slider for the segmented control.
- `runtime.rs`: `change_opacity` becomes a background setter.
- `overlay_cards/model.rs`: `opacity`, `opacity_percent` and `overlay_bg_color` become step-based. The sample background is transparent / `rgba(1,10,19,.55)` / `rgba(1,10,19,.88)`.
- Preview mocks, the interaction manifest and the preview tests get the new control. The `ov-alpha` cases are replaced, not dropped.

### B.2 Values per step (free panels and the A.4 tab)

| | **Keiner** (default) | **Dezent** | **Voll** |
|---|---|---|---|
| Plate fill | none | `#010A13`, alpha `0x8C` (55 %) | `#010A13`, alpha `0xE0` (88 %) |
| Plate frame | none | none | 1 px inside border, Gold 4 `#785A28` |
| Corner radius | — | 2 px | 0 px |
| Text treatment | Outline (B.3) | Outline (B.3) | Shadow (0, +1) px, `#000000` alpha `0x99` |
| Images (items, portraits, icons) | 1 px outside border, `#010A13` alpha `0xCC` | same | Their B.4 frame colour |
| Rules and dividers inside panels | Not drawn | `#F0E6D2` alpha `0x1F` | `#1E282D` |
| Progress-bar track | `#010A13` alpha `0x99` | `#010A13` alpha `0x99` | `#1E2328` |
| Non-text strokes (timer axis, rings) | Halo: the same path 2 px wider, underneath, in `#010A13` alpha `0x99` | same | No halo |
| Empty item-slot boxes | 1 px outline `#A09B8C` alpha `0x66` | same | 1 px `#3C3C41` on `#010A13` |

**State colours:** a meaning carried by a panel's border (jungler card level, augment tier edge) is kept in every step as a **3 px left edge bar** in that colour. The full border is drawn only in Voll.

**Always Voll, whatever the step:** interactive surfaces, meaning the minimap calibration tool, move-mode dialogs and move-mode label chips. Their controls need visible edges.

**Unaffected:** marks drawn **on League's minimap** (minimap layer, heatmap, jungle-route path). The minimap is opaque and these marks keep their current colours.

**Preview window:** the clear colour of the opaque preview window is the step's plate fill (`#010A13` alpha 0 / `0x8C` / `0xE0`).

### B.3 Legibility without a plate (Keiner, Dezent)

The contrast check uses a snow worst case of `#E4ECF2`. Plates alone fail on it: a 55 % plate gives `#F0E6D2` only 4.1:1, and gold only 2.3:1. The outline is therefore mandatory in these two steps.

| Rule | Value |
|---|---|
| Outline | Draw the galley 8 times, at (±d, 0), (0, ±d) and (±d, ±d), then the text on top |
| Offset `d` | 1 physical px for physical font size < 20 px. 2 physical px for ≥ 20 px. |
| Colour | Hextech black `#010A13`, alpha `0xD9` (85 %) |
| Resulting contrast | Every text colour in C.1 against `#010A13` is ≥ 4.5:1 (checked below). The lowest is enemy red `#F0554A` at 5.79:1. |

### B.4 Fonts

League's fonts (Beaufort, Spiegel) cannot be shipped. Two new families are added beside the existing ones; the main app is untouched.

| Family | Fallback chain | Use |
|---|---|---|
| `LeagueSans` | `%WINDIR%\Fonts\seguisb.ttf` (Segoe UI Semibold) → `arialbd.ttf` → `malgunbd.ttf` (Hangul) → bundled JetBrains Mono Bold | Numbers, titles, names |
| `LeagueSansRegular` | `segoeui.ttf` → `arial.ttf` → `malgun.ttf` → bundled JetBrains Mono Regular | Body, hints |

- Segoe UI's default digits are tabular, so right-aligned columns stay aligned.
- On Linux (snapshot CI) the chain ends in JetBrains Mono, the same pattern as today's Consolas stand-in.

**Type scale for free panels:**

| Role | Font |
|---|---|
| Title | LeagueSans 11 px, **UPPERCASE**, extra letter spacing 0.6 px, Gold 2 `#C8AA6E` |
| Body | LeagueSansRegular at the panel's current size + 1 px (12 → 13). This compensates Segoe UI's smaller x-height. |
| Numbers / gold amounts | LeagueSans at the same size as body |
| Hint / meta | LeagueSansRegular 11 px, `#A09B8C` |

Fixed panel widths stay. Proportional text is narrower than monospace, so nothing overflows.

## C. League-native look

### C.1 Palette (based on Riot's League palette; measured values marked "meas.")

| Token (new) | Hex | Measured from | Contrast on `#010A13` |
|---|---|---|---|
| `lol.black` | `#010A13` | Hextech black | — |
| `lol.panel` | `#0B141A` | Scoreboard row fill `#0C1319`–`#0D1418` (meas.) | — |
| `lol.header` | `#10222B` | Scoreboard header fill (meas.) | — |
| `lol.grey3` | `#1E2328` | Tracks, fills | — |
| `lol.line` | `#1E282D` | Dividers | — |
| `lol.grey2` | `#3C3C41` | Slot / icon edges | — |
| `lol.gold5` | `#463714` | Outer frame (meas. `#463613`) | — |
| `lol.gold4` | `#785A28` | Panel frame | — |
| `lol.teal.line` | `#06404D` | Inner frame line (meas.) | — |
| `lol.gold3` | `#C89B3C` | Warning / heuristic | 7.79 |
| `lol.gold2` | `#C8AA6E` | Gold values, titles (meas. border and bounty) | 8.95 |
| `lol.text` | `#F0E6D2` | Primary text (Gold 1) | 16.08 |
| `lol.text2` | `#A09B8C` | Secondary (Grey 1) | 7.17 |
| `lol.text3` | `#8C887C` | Tertiary, unknown `?` | 5.62 |
| `lol.ally` | `#51A2E6` | Own team (meas. header `13`) | 7.27 |
| `lol.enemy` | `#F0554A` | Enemy, urgent. Lifted from meas. `#E83D32`, which is only 4.56:1 on the panel. | 5.79 |
| `lol.teal` | `#0AC8B9` | Accent, focus, move-mode dashes | 9.46 |
| `lol.teal.light` | `#CDFAFA` | Accent 2 | — |
| `lol.success` | `#4CC38A` | Safe / ok | ≥ 7 |

### C.2 `Theme` field mapping (`crates/companion-overlay/src/theme.rs`, `Theme::overlay()`)

| Field | Old | New |
|---|---|---|
| `bg` | `#08080c` | `#010A13` |
| `bg2` | `#0f0f16` | `#0B141A` |
| `card` | `#16161f` | `#1E2328` |
| `text` | `#ededf2` | `#F0E6D2` |
| `muted` | `#a0a0b0` | `#A09B8C` |
| `off` | `#868695` | `#8C887C` |
| `accent` | `#6e7bff` | `#0AC8B9` |
| `accent2` | `#cfc0ff` | `#CDFAFA` |
| `ok` | `#52e39c` | `#4CC38A` |
| `warn` | `#f5c451` | `#C89B3C` |
| `danger` | `#ffb3b3` | `#F0554A` |
| `gold` | `#c8aa6e` | `#C8AA6E` (unchanged) |
| `line` | `#25252f` | `#1E282D` |
| `line_strong` | `#34343f` | `#463714` |
| `plate_rgb` | `[2,3,5]` | `[1,10,19]` |
| `plate_text` | `#e6e6e6` | `#F0E6D2` |
| `radius_sm` | 6 | 2 |
| `plate_font_px` | 12 | 13 (LeagueSansRegular) |
| `tier`, `tier_mayhem` | — | **Unchanged** (game semantics) |
| New: `ally`, `enemy`, `frame` (`#785A28`), `frame_dark` (`#463714`), `teal_line` (`#06404D`), `outline` (`#010A13D9`) | — | As listed |

- `plate_alpha(percent)` and `plate(percent)` are replaced by a step-based plate (B.2).
- `apply()`: `panel_fill` and `noninteractive.bg_fill` take the step fill. `window_stroke` and `bg_stroke` become 1 px `#785A28`.

### C.3 Panel-local literals: replace by role

Applies to `next_buy`, `skills`, `timers`, `wards`, `jungler` (card part), `jungle_route` (list part), `augment_badges`, `loadscreen` consts and `minimap_tool`.

| Old literal(s) | New | Role |
|---|---|---|
| `#ffffff` `#fff` `#e6e6e6` `#ededf2` | `#F0E6D2` | Primary text, names, values, key letters |
| `#d0d0d0` `#c8c8c8` `#b4b4b4` `#a9a9a9` `#a8a8a8` | `#A09B8C` | Secondary text |
| `#8c8c8c` `#868695` (as text) | `#8C887C` | Tertiary text, titles of minor rows |
| `#8c8c8c` `#727a80` `#6a6a6a` (as stroke) | `#5B5A56` | Axis, now-line, control borders |
| `#5a5a5a` `#4a4a4a` | `#3C3C41` | Grid, rules (Voll); rules follow B.2 in other steps |
| `#3a3a3a` `#34343f` `#2A2A2A` (icon / key borders) | `#463714` | Icon and key frames (League item-slot look) |
| `#262626` `#25252f` (panel border) | `#785A28` in Voll, else none | Panel frame |
| `#1c1c1c` `#181818` (title rule) | `#1E282D` | Title underline (Voll only) |
| `#1a1a1a` `#14181b` `#16161f` | `#1E2328` | Tracks, control fills |
| `#0f0f16` `#0a0b0d` `#08080c` `#07090b` `#050607` | `#010A13` / `#0B141A` | Plates (via step), deep fills |
| `#FF4444` (timers `urgent`, loadscreen `HOT`) | `#F0554A` | Urgent |
| Next-buy bar fill `#e6e6e6` | `#C8AA6E` | Gold progress |
| Timers `mark_ally` `#b4b4b4` | `#51A2E6` | Ally marks |
| Timers `mark` `#6a6a6a` | `#8C887C` | Other marks |
| Jungler level `warning` / `danger` / `info` / `safe` | `#C89B3C` / `#F0554A` / `#0AC8B9` / `#4CC38A` | Same alpha rules for the top tint in Voll; edge bar per B.2 |
| Move-mode dashed outline (`#6e7bff`) | `#0AC8B9`, 1 px, dash 4 / gap 3 | Placeholders |

**Not changed:**

- `MinimapPalette`
- jungler `heat_*`
- jungle-route path colours (`first`, `other`, `digit*`)
- inhibitor and heal labels

These are drawn on League's minimap, not on plates.

### C.4 Scope guard

Only `crates/companion-overlay` (theme, panels, fonts) and the settings control from B.1 change. `crates/companion-app/assets/tokens.css`, `themes.css`, `terminal.css` and every main-window view stay byte-identical.

- **Theme oracle tests:** the oracle tests that pin `Theme` and the panel `Colors` to the Chromium-recorded `tests/golden/overlay_theme.json` become obsolete by design. The test files are `theme.rs`, `panel_*.rs`, `heatmap.rs` and `minimap_tool.rs`. Replace the pinned values with the C.2/C.3 table, as a new golden or as in-test constants. The minimap and heat entries stay as they are.
- **Docs:** add a `docs/DECISIONS.md` entry: "In-game overlay uses League-native look; terminal design stays main-window-only".

### C.5 Frozen snapshot goldens (`crates/companion-overlay/tests/snapshots/`, 116 files)

| Fate | Files | Count |
|---|---|---|
| **Deleted** (floating panel removed) | `item_diff_{behind,big-delta,fewer-than-five,icons-loaded,incomplete-team,tie,w2-base,w2-german,w2-unknown-enemy}.png` | 9 |
| **New** | `item_diff_scoreboard_{base,unknown-player,tie,incomplete-team,german}.png`, rendered over the SB-1 fixture `scoreboard-2560x1440-hud055.png`, plus `item_diff_scoreboard_base_1920x1080.png` over its downscale. Also three free-panel step proofs: `next_buy_ingame-mid_{none,subtle,full}.png`. | 9 |
| **Change** (palette, font, plate, and every in-game scenario loses the floating panel at 62,168) | `augment_badges_*` (6), `empty_panel` (1), `jungle_route_panel*` (5), `jungler_card*` (10), `loadscreen_loading*` (2), `minimap_tool_*` (2), `move_mode_*` (2), `next_buy_*` (8), `skills_*` (4), `timers_*` (4), `wards_*` (5), `scenario_ingame-*` (22), `scenario_loading-live_*` (2), `scenario_overlay-{visible,w2-inhib-aram,w2-inhib-sr,w2-items,w2-relic,w2-relic-stale,w2-relic-unknown,w2-wards}_*` (16) | **89** |
| **Unchanged** | `minimap_*` (5), `heatmap_*` (4), `jungle_route_path*` (3), `scenario_loading-ended_*` (2), `scenario_loading-roster_*` (2), `scenario_overlay-hidden_*` (2): the last three pairs are blank | **18** |

Check: 89 changed + 18 unchanged + 9 deleted = 116 existing files. The 9 new files come on top.

Regenerate deliberately and prove stability with a second run (CLAUDE.md rule 3).

### C.6 Acceptance numbers on the fixture (s = 1, seam 1278)

| Element | Expected |
|---|---|
| Left value, row 1 | Left edge x 952, centre y 435 |
| Pair chip, row 1 | Right edge x 1268 |
| Right value, row 1 | Left edge x 1671 |
| Tab | x 1128–1428, y 929–963 |
| League pixels | Untouched: CS, K/D/A, items, bounty, chevron, header |
