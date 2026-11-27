# augment-badge-layout.test.mjs

| Alter Fall | Neuer Test oder Grund |
|---|---|
| `resolution scaling produces the exact Blitz metrics at all four client sizes` | `crates/companion-core/tests/overlay_b.rs:45::overlay_augments_reproduces_the_js_golden` — Golden `layout-1280x720`, `layout-1920x1080`, `layout-2560x1440`, `layout-3840x2160` (resolutionScale, icon, tierFont, padding, gap, context/source font und line, minWidth, compactThreshold, height, maxWidth exakt) |
| `the plate hangs on the description bottom edge at 1920x1080` | `crates/companion-core/tests/overlay_b.rs:45::overlay_augments_reproduces_the_js_golden` — Golden `layout-1920x1080` (`top` 430.49, `height` 47.54 = Unterkante 478.03 in der Karte) |
| `all four client sizes keep the plate inside its card` | `crates/companion-core/tests/overlay_b.rs:45::overlay_augments_reproduces_the_js_golden` — Golden `layout-1920x1080` (`maxWidth` 184 = Karte 200 − 2×8) und die drei weiteren `layout-*`-Fälle (left/top/maxWidth je Größe) |
| `DPI 2 halves only the physical metrics once` | `crates/companion-core/tests/overlay_b.rs:45::overlay_augments_reproduces_the_js_golden` — Golden `layout-dpi-2` (icon 23.5, padding 11.51, gap 8.23, textHeight 16.45) |
| `horizontal and vertical clamping never leave the client viewport` | `crates/companion-core/tests/overlay_b.rs:45::overlay_augments_reproduces_the_js_golden` — Golden `layout-flat-viewport` (top 344.46), `layout-card-near-edge` (left 210), `layout-client-shifted` (left 180) |
| `a card inside the viewport keeps the plate between its own 8-px margins` | `crates/companion-core/tests/overlay_b.rs:45::overlay_augments_reproduces_the_js_golden` — Golden `layout-1920x1080` (`maxWidth` 184) und `layout-card-near-edge` (`maxWidth` 384 bei Karte 400) |
| `invalid geometry, missing space and too narrow cards return null without guessing` | `crates/companion-core/tests/overlay_b.rs:45::overlay_augments_reproduces_the_js_golden` — Golden `layout-no-geometry`, `layout-nan-viewport`, `layout-zero-scale`, `layout-card-too-narrow`, `layout-no-vertical-room` (jeweils `null`) |
