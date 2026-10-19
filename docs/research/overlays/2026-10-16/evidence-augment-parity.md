# Augment Parity Evidence: Blitz 3.0.9 vs. Companion

## 1. Executive Summary

This investigation analyzes in-game augment overlay placement, scaling, and timing between **Blitz 3.0.9** (native reverse engineering evidence from `blitz-overlay.dll`, `blitz_league.dll`, `flutter/app.so`, and Electron JavaScript sources) and **Companion** (`ui/augment-selection.js`, `src-tauri/src/augment_overlay.rs`, `src-tauri/src/augment_provider.rs`, `ui/overlay.html`).

Key parity differences identified:
1. **Placement & Anchoring**: Blitz Legacy anchors to the in-game UI description box `Augment_Desc` bottom (`D.bottom - 0.2*P_h` / `D.bottom + 0.8*P_h`), placing 80% of the badge below the description text. Companion anchors to the outer card frame top (`anchor.top + 8px`). Blitz box dimensions are dynamically measured from font heights/widths; Companion uses a fixed CSS box (164×36px, compact 56×36px).
2. **Scaling**: Blitz Legacy calculates a resolution factor `clamp(0.5*(W/3840 + H/2400), 0.4, 1.0)` and multiplies by `uiScale` (default 1.0), scaling icons (`trunc(50 * rendererScale)`) and dynamic text padding. Companion maps WGC coordinates to CSS pixels via `origin.scale`, but maintains fixed-size badges (36px height, 164px width) without resolution/uiScale font scaling.
3. **Timing**: Blitz native UI uses a 1.0s UI snapshot cache and hides instantly when <3 slots are detected; network stats have 1h (Arena) / 4h (Mayhem) TTL. Companion uses 250ms WGC/OCR ticks, 2 misses (~500ms) hide hysteresis, 1.0s OCR revalidation, 500ms retry backoff, max 1200ms evidence TTL (not fixed 950ms), and 60s tier refresh. Flutter 3.0.9 animation durations remain unobserved in compiled AOT code.

---

## 2. Parity Analysis by Target Area

### Target 1: Augment Info Box Placement (Anchor, Offsets, Dimensions)
- **Blitz 3.0.9 (Legacy DX11 `blitz-overlay.dll`)**:
  - Target UI Node: Anchors specifically to `ClientStates/Gameplay/UX/LoL/{Cherry|Kiwi}/AugmentSelection/UIBase/AugmentSelection/Augment_Slot/Augment_Button/Augment_Desc` (RVA `0x301C3–0x3038F`, strings at `paddr=1374992` / `1375120`).
  - Horizontal Alignment: Centered on `Augment_Desc`: `panel.left = D.left + 0.5 * (D.right - D.left) - 0.5 * P_w` (RVA `0x3BE76–0x3BEDE` / `0x3C5CC–0x3C633`, constant `0.5` at RVA `0x150EE0`).
  - Vertical Alignment: Anchored to `Augment_Desc.bottom`: `panel.top = D.bottom - 0.2 * P_h`, `panel.bottom = D.bottom + 0.8 * P_h` (constant `0.2` at RVA `0x150EDC`). 20% of panel height sits above description bottom; 80% sits below.
  - Box Size & Padding: Dynamic, not fixed. Font measurement of 'Tier' defines padding: horizontal `0.7 * height('Tier')`, vertical `0.7 * height('Tier')`, item gap `0.5 * height('Tier')`. Cherry adds widths of `Pick Rate` and sample string `9.00%` (RVA `0x3BD95–0x3BE11`, `0x3C44D–0x3C4C5`). Panel corner radius is `10.0` (RVA `0x150EEC`, calls at `0x3BF05` / `0x3C65E`).
- **Blitz 3.0.9 (Flutter `app.so`)**:
  - Contains widgets `arena_augments_overlay.dart`, `arena_augment_card.dart`, `live_arena_augments_rect.dart` (`strings.json` `paddr=4633056`, `7039024`, `5874688`). Exact pixel margin/offset values in Flutter AOT code are **UNKNOWN** without active pixel capture.
- **Companion (`ui/augment-selection.js:39-69`)**:
  - Card Anchor: `anchor.top = (client.y + r.y * client.height / g.captureHeightPx - origin.y) / origin.scale` where `r` is the whole card frame (`cardRectPx`).
  - Vertical Placement: `top = Math.max(8, anchor.top + 8)` (lines 55, 68). The badge is placed 8 CSS px below the *top* of the outer card frame.
  - Dimensions: Fixed `height: 36px`, `width: Math.min(compact ? 56 : 164, last - first)` (lines 66-68). Compact mode triggered when horizontal space < 112px. Border-radius is 8px (`ui/overlay.html:270`).

### Target 2: Scaling (Resolution, UI Scale, DPI)
- **Blitz 3.0.9 (Legacy DX11 `blitz-overlay.dll`)**:
  - Resolution Scaling: `resolutionScale = clamp(0.5 * (W / 3840.0 + H / 2400.0), 0.4, 1.0)` (RVA `0xA4DB0–0xA4E33`; float constants at RVA `0x1580E4` = 3840, `0x1580E0` = 2400; clamp min 0.4 at RVA `0x152040`, clamp max 1.0 at RVA `0x150EE8`).
  - UI Scale: `rendererScale = resolutionScale * uiScale`. `uiScale` read from FlatBuffer config VTable 20 (RVA `0x550C1–0x550F3`), default `1.0` in JS (`overlaySettings.js:153`).
  - Scaled Asset Metrics: Tier icon side = `trunc(50 * rendererScale)`; Champion logo side = `trunc(40 * rendererScale)` (constants 50 at RVA `0x3AFA5–0x3B063`, 40 at RVA `0x3AF87–0x3AF9B`; truncated at RVA `0x3BC43–0x3BCF7` / `0x3C287–0x3C34B`).
  - DPI: Hook renders directly into DirectX backbuffer in game pixel coordinates; no secondary OS DPI virtualization.
- **Companion (`ui/augment-selection.js:40-68`, `src-tauri/src/augment_vision.rs:23-42`)**:
  - Maps physical WGC capture pixels to CSS overlay pixels using `client.width / captureWidthPx / origin.scale`.
  - Does not implement Blitz resolutionScale clamp formula `0.5*(W/3840 + H/2400)`.
  - Badge width/height remain fixed at 164×36 CSS px (or 56×36 CSS px), Tier badge fixed at 24×24px (`ui/overlay.html:283`).

### Target 3: Timing (Pick, Reroll, Hide, Debounce, TTLs)
- **Blitz 3.0.9**:
  - Native Snapshot & Cache TTL: 1.0s cache. In `blitz_league.dll` (RVA `0x3A2D6–0x3A328`, float 1.0 at RVA `0x144B44`) and `blitz-overlay.dll` (update RVA `0x3B1D3–0x3B21C`, float 1.0 at RVA `0x150EE8`). If >= 3 cached slots exist and elapsed time < 1.0s, Blitz reserializes cached slots (preserving rects/names, omitting hash).
  - Slot Validity & Hide: Requires >= 3 valid resolved slots (`blitz_league.dll` RVA `0x3AA11–0x3AA2C`). If < 3 slots, snapshot is marked invalid, overlay disappears immediately (`blitz-overlay.dll` RVA `0x3A242–0x3A294`).
  - Reroll: Detected on native UI scan tick. When a slot is rerolled, fresh scan updates name and hash. If lookup in statistics fails, legacy slot is not drawn (RVA `0x3BE30–0x3BE5F`).
  - Animation Durations: Fade/slide durations in Flutter 3.0.9 are **UNKNOWN** (no duration constants in code; 1s is the cache interval, not an animation).
  - Network Cache TTL: Arena Champion stats = 1h (`spec-augments.md:105, 166`, B-W2 offset 21820); Mayhem Champion stats = 4h (`spec-augments.md:107, 166`, B-W2 offset 15060); General lists = 4h (`spec-augments.md:109, 167`, B-W2 offset 21133 / 14648); Fetch timeout = 8s (`spec-augments.md:168`, B-W4). (Note: 30s timeout in `overlaySettings.js:254-266` is an internal Bravery settings resolver timeout, not a pick window timer).
- **Companion**:
  - Tick / Observation Rate: 250ms (4 Hz) (`src-tauri/src/augment_overlay.rs:32`).
  - Hide Hysteresis: `MISSES_BEFORE_HIDE = 2` (`augment_overlay.rs:40, 1301-1304`). Hide occurs after 2 missed frames (~500ms under ideal tick).
  - OCR Revalidation & Backoff: Revalidation interval `REVALIDATE = Duration::from_secs(1)` (`augment_overlay.rs:1380, 1391`); retry backoff after error/null `RETRY_NAME = Duration::from_millis(500)` (`augment_overlay.rs:1381, 1404-1411`).
  - Reroll Handling: 16×4 cell title signature diff > 10 invalidates `card.identity` and `card.last_verified` immediately, resetting retry timer and awaiting stable fresh OCR (`augment_overlay.rs:1385-1415`).
  - Evidence TTL: Maximum 1200ms (`evidenceTtlMs ?? 1200`, `ui/augment-selection.js:88`). Transport and freshness age are deducted (`ui/augment-selection.js:104-106`). **No fixed 950ms production literal exists**.
  - Data Cache TTL: Memory cache `TTL = Duration::from_secs(3600)` (1h) (`augment_provider.rs:14`); `SOURCE_MAX_AGE = 48 * 3600` (48h) (`augment_provider.rs:15`); in-game refresh interval `TIER_REFRESH_INTERVAL = Duration::from_secs(60)` (`augment_overlay.rs:38`).

---

## 3. Detailed Parity Evidence Table

The table covers all target topics as well as open items **AUG-02, AUG-03, AUG-06, AUG-07, AUG-08, AUG-10** from `docs/research/overlays/2026-10-16/spec-augments.md` (Section 8, lines 290–305).

| Item / Topic | Blitz Value + Evidence | Companion Value + File:Line | Status |
|---|---|---|---|
| **AUG-02: Box Anchor & Vertical Offset** | Anchored to in-game UI node `Augment_Desc` bottom. Vertical formula: `panel.top = D.bottom - 0.2*P_h`, `panel.bottom = D.bottom + 0.8*P_h` (20% above Desc bottom, 80% below). Evidence: `blitz-overlay.dll` Kiwi RVA `0x3BE76–0x3BEDE`, Cherry RVA `0x3C5CC–0x3C633`, constants `0.5` at RVA `0x150EE0`, `0.2` at RVA `0x150EDC`. Flutter AOT offset is UNKNOWN. | Anchored to full card frame `cardRectPx` top: `top = Math.max(8, anchor.top + 8)`. Card anchor computed from WGC capture coordinates in `cardAnchor`. Evidence: `ui/augment-selection.js:40-44, 55, 68`; `ui/overlay.js:755-771`. | **OBSERVED** (Legacy DLL) / **UNKNOWN** (Flutter) |
| **AUG-02 (cont.): Horizontal Placement & Gap** | Centered on `Augment_Desc`: `panel.left = D.left + 0.5*(D.right-D.left) - 0.5*P_w`. Gap between items is `0.5 * height('Tier')`. Evidence: `blitz-overlay.dll` RVA `0x3BE76–0x3BEDE`, `0x150EE0`. | Centered on card frame: `anchor.left = (client.x + (r.x + r.width/2)*client.width/g.captureWidthPx - origin.x)/origin.scale`. Clamped within card bounds: `Math.min(last - width/2, Math.max(first + width/2, anchor.left))`. Evidence: `ui/augment-selection.js:42, 67`. | **OBSERVED** |
| **AUG-03: Box Dimensions & Padding** | Dynamic box dimensions computed from font metrics: horizontal padding = `0.7 * height('Tier')`, vertical padding = `0.7 * height('Tier')`. Width = max of champion row and tier row (Kiwi) or adds `Pick Rate` + `9.00%` (Cherry). Panel corner radius = `10.0`. Evidence: `blitz-overlay.dll` RVA `0x3BD95–0x3BE11`, `0x3C44D–0x3C4C5`, `0x150EEC`. | Fixed box size: `height: 36px`, `width: Math.min(compact ? 56 : 164, last - first)`. Compact mode when width < 112px. Corner radius: `8px`. Evidence: `ui/augment-selection.js:65-68`; `ui/overlay.html:270`. | **OBSERVED** |
| **AUG-03 (cont.): Resolution Scaling** | Dynamic resolution scaling formula: `resolutionScale = clamp(0.5*(W/3840 + H/2400), 0.4, 1.0)`. Multiplied by `uiScale`: `rendererScale = resolutionScale * uiScale`. Tier icon side = `trunc(50 * rendererScale)`. Champion logo side = `trunc(40 * rendererScale)`. Evidence: `blitz-overlay.dll` RVA `0xA4DB0–0xA4E33`, RVA `0x1580E4` (3840), `0x1580E0` (2400), `0x152040` (0.4), `0x150EE8` (1.0). | No resolutionScale formula. Scales WGC coordinates to CSS overlay pixels via `origin.scale`, but badge dimensions remain fixed at 164×36 CSS px and Tier icon at 24×24px. Evidence: `ui/augment-selection.js:40-68`; `ui/overlay.html:283`. | **OBSERVED** |
| **AUG-03 (cont.): League UI Scale & DPI** | `uiScale` read from FlatBuffer config VTable 20 (RVA `0x550C1–0x550F3`), default `1.0` in JS config (`overlaySettings.js:153`). DirectX DX11 backbuffer rendering coordinates match game backbuffer pixels. | Overlay DPI scaling handled by Tauri WebView window scaling and `origin.scale`. Does not read in-game League UI scale setting. Evidence: `ui/overlay.js:735-752`; `src-tauri/src/augment_capture.rs:143-189`. | **OBSERVED** |
| **Pick / Hide Timing & Debounce** | Native UI scan interval: 1.0s UI cache interval. Overlay disappears immediately when < 3 valid slots are detected. Evidence: `blitz_league.dll` RVA `0x3A2D6–0x3A328` (1.0s at RVA `0x144B44`), RVA `0x3AA11–0x3AA2C`; `blitz-overlay.dll` RVA `0x3A242–0x3A294`. Flutter hide delay/focus rule is UNKNOWN. | WGC capture tick = 250ms (4 Hz). Hide hysteresis = 2 missed frames (`MISSES_BEFORE_HIDE = 2`), resulting in ~500ms hide delay. Evidence: `src-tauri/src/augment_overlay.rs:32, 40, 1301-1304`. | **OBSERVED** (Legacy DLL) / **UNKNOWN** (Flutter) |
| **Reroll Detection & Update Timing** | In native UI scan, reroll is recognized on scan tick. Fresh scan updates name & hash; cached 1.0s scan preserves rects/names but omits hash. Slot without stat lookup is skipped. Evidence: `blitz_league.dll` RVA `0x3AA01–0x3AB03`; `blitz-overlay.dll` RVA `0x3BE30–0x3BE5F`. | Signature change (16×4 luminance diff > 10) triggers immediate invalidation of `card.identity` and `card.last_verified`, clearing previous rating and awaiting stable fresh OCR before re-rating. Evidence: `src-tauri/src/augment_overlay.rs:1385-1415`. | **OBSERVED** |
| **Animation Durations (Fade/Slide)** | No fade/slide millisecond animation constants observed in binary analysis. (30s in `overlaySettings.js:254-266` is an internal Bravery settings resolver timeout, not a pick animation). | No fade animation in Companion augment selection state machine. Evidence: `ui/augment-selection.js:84-115`; `src-tauri/src/augment_overlay.rs:1360-1440`. | **UNKNOWN** (Blitz) / **OBSERVED** (Companion) |
| **AUG-06: Champion vs. General Fallback** | Champion-only. Producer requires champion object `data.augments`; if missing, no stats event is sent. No general mode-wide fallback. Evidence: `spec-augments.md:298`, B-W1 / `augment-blitz-deep-dive.md:95-103`. | Dual-source indexing with general fallback: `self.champion.get(&id).or_else(|| self.general.get(&id))`. If champion row is missing, displays general rating with scope "Allgemein" / "General". Evidence: `src-tauri/src/augment_overlay.rs:114-240`; `src-tauri/src/augment_provider.rs:545-555`; `ui/augment-selection.js:73-82`. | **OBSERVED** |
| **AUG-07: Data Cache TTL & Freshness** | Arena Champion stats cache = 1h (offset 21820); Mayhem Champion stats cache = 4h (offset 15060); General lists = 4h (offset 21133 / 14648); HTTP fetch timeout = 8s. Stale data served on failure without age check in payload. Evidence: `spec-augments.md:105-110, 166-168`, B-W2/W4. | Provider memory cache TTL = 3600s (1h) (`TTL = 3600s`), max source age = 48h (`SOURCE_MAX_AGE = 48 * 3600`), in-game refresh interval = 60s (`TIER_REFRESH_INTERVAL = 60s`), frontend TTL validation (`ttlSeconds <= 3600`, `sourceMaxAgeSeconds <= 172800`). Evidence: `src-tauri/src/augment_provider.rs:14-15`; `src-tauri/src/augment_overlay.rs:38`; `ui/augment-selection.js:28-34`. | **OBSERVED** |
| **AUG-08: Detection Frequency, Revalidation & Evidence TTL** | Native UI hook: 1.0s cache interval, instant hide when <3 slots detected. Evidence: `blitz_league.dll` RVA `0x3A2D6–0x3A328`, `0x3AA11–0x3AA2C`. | WGC/OCR tick = 250ms (4 Hz), 2 misses hide hysteresis (~500ms), name revalidation = 1s (`REVALIDATE = Duration::from_secs(1)`), OCR retry backoff = 500ms (`RETRY_NAME = Duration::from_millis(500)`), evidence TTL = max 1200ms minus elapsed freshness/transport age (no fixed 950ms literal). Evidence: `src-tauri/src/augment_overlay.rs:32, 40, 1380-1411`; `ui/augment-selection.js:88, 104-115`. | **OBSERVED** |
| **AUG-10: Queue IDs & Modes Whitelist** | Whitelist includes: Arena (1700, 1704, 1710, 1740, 1750, CHERRY), ARAM Mayhem (2400, 3270), and Classic Mayhem (2450, 3280). Evidence: `augment-blitz-deep-dive.md:78-83`; `spec-augments.md:304`. | Whitelist restricted to: Arena (1700, 1710, 1740) and Mayhem (2400, 3270). Evidence: `src-tauri/src/augment_overlay.rs:739-743`. | **OBSERVED** |

---

## 4. Key Takeaways for Downstream Implementation

1. **Card Anchor Parity (AUG-02)**: Blitz Legacy anchors to `Augment_Desc.bottom` with 20% panel height overlapping the description and 80% below it. Companion's `card.top + 8` placement is a known divergence. As documented in `spec-augments.md:294`, any change to Flutter parity requires passive gameplay capture proof; if adopting Legacy placement, it must anchor to the description lower edge rather than an invented card-height percentage.
2. **Scaling Parity (AUG-03)**: Companion does not currently scale badge typography or padding with client resolution (`clamp(0.5*(W/3840 + H/2400), 0.4, 1.0)`). If full scaling parity is implemented, a unified scaling contract between WebView and native overlay must be defined.
3. **Evidence TTL (AUG-08)**: Production code uses `max 1200ms` evidence TTL minus freshness/transport age (`ui/augment-selection.js:88, 104-115`). The 950ms number was an inferred rest-TTL under 250ms ticks, not a hardcoded constant in the runtime codebase.
4. **Queue IDs (AUG-10)**: Companion intentionally omits queue variants like Classic Mayhem (2450, 3280) and Arena variants (1704, 1750) until their statistical populations are validated.
