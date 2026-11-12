# 17 — Core: Overlay-Modelle B (Jungle-Route, Jungler, Augment-Layout, Panels)
Status: resolved
Blocked by: 15
Phase: P1
Type: task

## Ziel
Jungle-Route, Jungler-Status mit Heatmap-Plan, Augment-Badge-Layout und Panel-Helfer liegen als pure Funktionen in `companion_core::overlay`.

## Lies zuerst
- `ui/jungle-route.js` (`admitLive` :82, `validateResponse` :119, `computePoints` :303)
- `ui/jungle-tracker.js` (`validateSnapshot` :147, `deriveJunglerStatus` :179, `unseenFactor` :206, `spreadFactor` :211, `blobSpecs` :250, `heatmapPlan` :377 und die Fade-Planung)
- `ui/augment-selection.js` (`badgeLayout`, `cardAnchor`), `ui/shared.js:910-940` (`clampPanelPos`, `holdConfigFor`)
- Tests: `jungle-route.test.mjs` (48), `jungle-tracker.test.mjs` (46), `augment-badge-layout.test.mjs` (7)
- `CHANGELOG.md` Abschnitt „Performance: Jungle Tracker ingame entlastet" (Fade-Takt: 30 Hz, 350 ms)

## Ändere/Erzeuge
- `crates/companion-core/src/overlay/{jungle_route,jungler,augments,panels}.rs`
- `tests/overlay_b.rs`, `tests/golden/overlay_{jungle_route,jungler,augments,panels}.json`, `tools/oracle/cases/overlay_*.mjs`, `CHANGELOG.md`

## Schritte
1. `jungler`: Die Blob-Spezifikationen und der Fade-Plan liefern Zeichenbefehle als Daten (`Vec<Blob { x, y, radius, alpha }>`); gezeichnet wird in Ticket 35.
2. `augments`: Skalierung `clamp(0.5*(W/3840 + H/2400), 0.4, 1.0)`, Icon `trunc(50*s)`; Fälle für 1920×1080, 2560×1440, 3840×2160.
3. `panels`: `clamp_panel_pos` und `hold_config_for` lesen die JSON-Formen von `overlayPanelPos_v1` und `overlayHold_v1`.
4. Zeit und Zufall kommen als Parameter.

## Orakel
Die vier Golden-Dateien. Mutationsprobe je Modul.

## Gates
`scripts/gates.sh rust && scripts/gates.sh js`

## Fertig, wenn
- Zuordnungstabelle für alle 101 Fälle im Answer (Golden-`id` oder Verweis auf Ticket 34/35/37).
- Commit `feat(core): port jungle route, jungler heatmap and augment layout models`.

## Grenzen
Die Sprach-Callouts gehören zu Ticket 36.

## Answer

CHANGELOG-Zeile: - **Overlay-Modelle B (`companion_core::overlay`):** Jungle-Route, Jungler-Heatmap, Augment-Badge-Layout und Panel-Helfer als pure Funktionen, gegen 265 Golden-Fälle aus dem laufenden JS geprüft (`overlay_jungle_route` 110, `overlay_jungler` 108, `overlay_augments` 21, `overlay_panels` 26). Der Controller, die DOM-Renderer und die Sprach-Callouts bleiben bei den Tickets 34, 35, 36 und 37. Gates: `scripts/gates.sh rust`, `scripts/gates.sh js`.

### Abweichungen

- `crates/companion-core/src/overlay/mod.rs` und die Zeile `pub mod overlay;` in `lib.rs` legt dieses Ticket an. Ticket 16 (Overlay-Modelle A) ist noch nicht gemergt und hat kein `overlay/`-Verzeichnis; die vier Module hängen direkt unter `overlay`, ohne eine gemeinsame Datei mit Ticket 16. Dessen `mod.rs` muss `overlay` beim Mergen erweitern, nicht ersetzen.
- `compute_points` nimmt die Schritte als `serde_json::Value`, nicht als typisierte Liste. Die typisierte Stufe (`copy_steps`) verwirft eine leere Liste, die Punktprojektion muss sie behalten.
- `place_panel` und `read_panel_pos` stehen nicht im Porting-Map. Sie bilden die reine Entscheidung von `ui/overlay.js:119-142` ab (gespeicherte Position gewinnt, Anker nur für nie bewegte Panels, alles geklemmt). Der Test `panel_placement_prefers_saved_then_anchor_then_stack` pinnt sie. Die Drag-Zustandsmaschine bleibt bei Ticket 27.
- Keine neue Dependency.

### Mutationsproben

Je eine Konstante gebrochen, `cargo test -p companion-core --test overlay_b` rot gesehen, dann zurückgesetzt:

- `jungle_route`: Map-Gate `11` auf `12` (`admit-lee-blue` rot).
- `jungler`: `HEAT_FADE_MS` 350 auf 500 (`fade-milestones` rot).
- `augments`: `ICON_RATIO` 50 auf 40 (`layout-1920x1080` rot).
- `panels`: Modus `"always"` auf `"hold"` (`hold-always` rot).

### Zuordnung der 101 Fälle

Die reinen Entscheidungen stehen in den Golden-Dateien (`tests/golden/overlay_*.json`, aufgezeichnet mit `node tools/oracle/run.mjs`). Gezählt sind die `test()`-Aufrufe: `jungle-route.test.mjs` 46, `jungle-tracker.test.mjs` 46, `augment-badge-layout.test.mjs` 7, dazu die beiden Panel-Helfer-Gruppen aus `shared.test.mjs`.

Jungle-Route (`jungle-route.test.mjs`, 46):

| # | Test | Golden-`id` oder Ticket |
|---|---|---|
| 1 | loading the script has no side effects | Ticket 34 (Ladesicherheit, DOM) |
| 2 | create requires an injected provider | Ticket 34 (Controller) |
| 3 | all twelve camp locators | `camp-locators` |
| 4 | Lee Sin requests the matching side | `admit-lee-blue`, `admit-red-side`, `validate-ok` |
| 5 | six step Diana route | `validate-six-steps` |
| 6 | get returns an independent copy | Ticket 34 (Controller-Kopie) |
| 7 | admission accepts any own SummonerSmite | `admit-smite-first-slot`, `admit-smite-avatar`, `admit-smite-ganker`, `admit-top-position`, `admit-empty-position`, `admit-no-position` |
| 8 | admission rejects a non-proven identity | `admit-reject-smite-on-enemy-only`, `admit-reject-lowercase-smite`, `admit-reject-display-name`, `admit-reject-numeric-spell`, `admit-reject-spells-string`, `admit-reject-three-spells`, `admit-reject-one-spell`, `admit-reject-null-spells`, `admit-reject-no-isme`, `admit-reject-isme-string`, `admit-reject-two-isme`, `admit-reject-empty-player-key`, `admit-reject-missing-player-key`, `admit-reject-empty-champion`, `admit-reject-null-champion`, `admit-reject-spaced-champion`, `admit-reject-apostrophe-champion`, `admit-reject-long-champion`, `admit-reject-number-champion`, `admit-reject-empty-team`, `admit-reject-neutral-team`, `admit-reject-lowercase-team`, `admit-reject-players-object`, `admit-reject-not-ingame`, `admit-reject-empty-session`, `admit-reject-number-session`, `admit-reject-negative-game-time`, `admit-reject-string-game-time`, `admit-reject-nan-game-time`, `admit-reject-game-end`, `admit-reject-no-observed` |
| 9 | only Map 11 | `admit-mode-aram-still-map11`, `admit-reject-map-number-null`, `admit-reject-map-number-string`, `admit-reject-map-id-string`, `admit-reject-map-12`, `admit-reject-map-mismatch`, `admit-reject-mode-stands-in` |
| 10 | both gates exactly true | Ticket 34 (Controller, Gates) |
| 11 | empty snapshots with a constant source | Ticket 34 (Controller) |
| 12 | one request per tuple | Ticket 34 (Controller) |
| 13 | a new session invalidates the route | Ticket 34 (Controller) |
| 14 | a late answer for session A | Ticket 34 (Controller) |
| 15 | a late answer after Off then On | Ticket 34 (Controller) |
| 16 | turning the preference on again | Ticket 34 (Controller, Frische) |
| 17 | Off to On replay | Ticket 34 (Controller, Ledger) |
| 18 | a replay does not renew arrival | Ticket 34 (Controller, Ledger) |
| 19 | stale live evidence | Ticket 34 (Controller, TTL) |
| 20 | freshness gating keeps the session | Ticket 34 (Controller) |
| 21 | an answer after the evidence expired | Ticket 34 (Controller) |
| 22 | an answer dropped when the gates turned off | Ticket 34 (Controller) |
| 23 | reset clears everything | Ticket 34 (Controller) |
| 24 | dispose | Ticket 34 (Controller) |
| 25 | onChange fires synchronously | Ticket 34 (Controller) |
| 26 | provider failures and invalid answers | `validate-unavailable-keeps-time`, `validate-empty-steps`, `validate-null-steps`, `validate-unknown-camp`, `validate-string-camp`, `validate-fractional-camp`, `validate-negative-time`, `validate-missing-time`, `validate-one-bad-step`, `validate-no-fetch-time`, `validate-fractional-fetch-time`, `validate-unrepresentable-fetch-time`, `validate-foreign-source`, `validate-unknown-status`, `validate-null`, `validate-string`, `validate-array` |
| 27 | an old route never survives a failure | Ticket 34 (Controller) |
| 28 | timeout against the highest expected time | Ticket 34 (Controller, Timeout) |
| 29 | a late answer past its timeout | Ticket 34 (Controller) |
| 30 | a ready route renders numbered steps | Ticket 34 (DOM); Uhr `clock-ceil`, `clock-pad` |
| 31 | expected times use ceil seconds | `clock-zero`, `clock-exact-minute`, `clock-ceil`, `clock-exact-second`, `clock-over-hour` |
| 32 | the display never claims progress | Ticket 34 (DOM) |
| 33 | without geometry the list stays | `points-null-geometry`, `points-no-physical`, `points-no-hud` |
| 34 | every global gate clears both hosts | Ticket 34 (DOM) |
| 35 | a timeout boundary is still shown | Ticket 34 (DOM, Controller) |
| 36 | a stale snapshot leaves no markers | Ticket 34 (DOM) |
| 37 | move mode keeps the placeholder | Ticket 34 (DOM) |
| 38 | rendering twice keeps the DOM | Ticket 34 (DOM) |
| 39 | the enemy jungler hosts are never touched | Ticket 34 (DOM) |
| 40 | all twelve camps land on the transformed position | `points-world-formula`, `points-dpi-and-negative-origin` |
| 41 | a stored profile anchor wins | `points-anchor-wins`, `points-anchor-boundary` |
| 42 | invalid anchors empty the whole layer | `points-anchor-outside`, `points-anchor-nan`, `points-anchor-not-object`, `points-overflow`, `points-zero-width`, `points-nan-physical`, `points-no-client` |
| 43 | marker size follows 13*S | `markers-large`, `markers-small-clamps` |
| 44 | colors, ordering and shapes | `markers-large` (Farben, Radien); DOM-Reihenfolge Ticket 34 |
| 45 | a single step route draws no connection | `markers-single-step` |
| 46 | the stylesheet keeps hidden hosts hidden | Ticket 34 (CSS) |

Jungler (`jungle-tracker.test.mjs`, 46):

| # | Test | Golden-`id` oder Ticket |
|---|---|---|
| 47 | the native bridge hydrates | Ticket 35 (Transport) |
| 48 | wrong schema, status, revision or config | `validate-wrong-schema`, `validate-unknown-status`, `validate-negative-revision`, `validate-bad-config` |
| 49 | disabled or waiting carries nothing | `validate-disabled-drops-carry`, `validate-waiting-drops-carry` |
| 50 | malformed frame cells are dropped | `validate-drops-bad-cells`, `validate-frame-without-cells` |
| 51 | status precedence | `status-none`, `status-dead-beats-spotted`, `status-dead-unknown-respawn`, `status-spotted-beats-mia`, `status-mia-without-evidence`, `status-never-seen`, `status-mia-warning`, `status-mia-danger`, `status-fading` |
| 52 | spread and unseen factors | `spread-zero`, `spread-full`, `spread-above`, `spread-mid`, `unseen-zero`, `unseen-full`, `unseen-above`, `unseen-mid` |
| 53 | blob alpha and colour | `blobs-two-cells`, `blobs-zero-probability`, `color-low`, `color-high`, `color-mid` |
| 54 | heatmap plan around 1:15 and 3.5 s | `plan-before-115`, `plan-at-115`, `plan-null-game-time`, `plan-fresh-3499`, `plan-expired-3500`, `plan-no-cells`, `plan-clock-step-back`, `plan-clock-step-back-too-far`, `plan-no-receipt` |
| 55 | dead shows a respawn chip | `plan-dead-respawn`, `plan-dead-unknown` |
| 56 | heatmap gated by config and status | `plan-heatmap-off`, `plan-tracker-off`, `plan-needs-calibration`, `plan-no-geometry`, `plan-stale-game`, `plan-moving`, `plan-not-allowed` |
| 57 | minimap geometry through origin and scale | `css-rect`, `css-rect-zero-scale`, `css-rect-null` |
| 58 | first frame paints, crossfade 350 ms | `fade-milestones`; Zeichnen Ticket 35 |
| 59 | identical cells with a new spread | Ticket 35 (Renderer-Zustand) |
| 60 | repainting mid-fade does not restart | Ticket 35 (Renderer-Zustand) |
| 61 | no cells clears a running fade | Ticket 35 (Renderer-Zustand) |
| 62 | fade draw commands equal the reference | `blobs-two-cells`, `frame-factor`; Canvas-Befehle Ticket 35 |
| 63 | fade draws at phase-stable 30 Hz | `fade-30hz` |
| 64 | first rAF draws, throttled callbacks skip | `fade-milestones` |
| 65 | older revisions never replace | Ticket 35 (Controller) |
| 66 | a failed config command | Ticket 35 (Controller) |
| 67 | a successful config command | Ticket 35 (Controller) |
| 68 | overlapping config changes | Ticket 35 (Controller) |
| 69 | config values outside the range | `build-out-of-range`, `build-too-high`, `build-patch` |
| 70 | the game counts as live for 15 s | `deadline-both`; Controller Ticket 35 |
| 71 | the sighting strip | `strip-fresh`, `strip-stale`, `strip-expired`, `strip-boundary`, `strip-no-receipt` |
| 72 | a late sighting gets a full lifetime | Ticket 35 (Controller, Receipt) |
| 73 | a live event gets its receipt | Ticket 35 (Controller) |
| 74 | an alert older than the strip lifetime | Ticket 35 (Controller) |
| 75 | a new session gets its own receipt | Ticket 35 (Controller) |
| 76 | a frame 1 s old stays visible 3.5 s | `plan-fresh-3499`, `fresh-ok` |
| 77 | the heatmap view keeps that frame | Ticket 35 (View) |
| 78 | only a new frame renews the receipt | Ticket 35 (Controller) |
| 79 | a hydrated frame older than 3.5 s | Ticket 35 (Controller) |
| 80 | only an appeared event speaks | Ticket 36 (Callouts) |
| 81 | hydrated alerts are never spoken | Ticket 36 (Callouts) |
| 82 | callouts follow config and freshness | Ticket 36 (Callouts) |
| 83 | every spoken place in three languages | Ticket 36 (Callouts) |
| 84 | missing speech support | Ticket 36 (Callouts) |
| 85 | a detected frame is validated and merged | Ticket 35 (Kalibrierung) |
| 86 | detection never saves until confirmation | Ticket 35 (Kalibrierung) |
| 87 | a HUD change discards the proposal | Ticket 35 (Kalibrierung) |
| 88 | hidden settings skip DOM work | Ticket 35 (DOM) |
| 89 | a hidden context change cannot revive a proposal | Ticket 35 (DOM) |
| 90 | the hidden status card builds no DOM | Ticket 35 (DOM) |
| 91 | the overlay explains missing calibration | Ticket 35 (DOM) |
| 92 | the display model separates the states | `describe-none`, `describe-dead`, `describe-mia`, `describe-fading`; DOM Ticket 35 |

Augment-Badges (`augment-badge-layout.test.mjs`, 7):

| # | Test | Golden-`id` |
|---|---|---|
| 93 | resolution scaling at all four client sizes | `layout-1280x720`, `layout-1920x1080`, `layout-2560x1440`, `layout-3840x2160` |
| 94 | the plate hangs on the description edge | `layout-1920x1080` |
| 95 | all four sizes keep the plate inside its card | `layout-1280x720`, `layout-1920x1080`, `layout-2560x1440`, `layout-3840x2160` |
| 96 | DPI 2 halves the physical metrics once | `layout-dpi-2` |
| 97 | clamping never leaves the viewport | `layout-client-shifted`, `layout-flat-viewport` |
| 98 | a card near the edge keeps its margins | `layout-card-near-edge` |
| 99 | invalid geometry returns null | `layout-no-vertical-room`, `layout-nan-viewport`, `layout-zero-scale`, `layout-no-geometry`, `layout-card-too-narrow`, `layout-compact` |

Panel-Helfer (`shared.test.mjs`, die beiden Gruppen, die `clampPanelPos` und `holdConfigFor` prüfen):

| # | Test | Golden-`id` |
|---|---|---|
| 100 | clampPanelPos (vier Fälle: innen, über dem Rand, negativ, Panel größer als Viewport) | `clamp-inside`, `clamp-past-edges`, `clamp-negative`, `clamp-panel-larger-than-view` |
| 101 | holdConfigFor und panelHoldVisible (Default, gespeichert, kaputt, always, hold) | `hold-missing`, `hold-null-store`, `hold-always`, `hold-custom-key`, `hold-broken-mode`, `visible-always`, `visible-hold-up`, `visible-hold-down`, `visible-other-key` |

### Offen bis Push

Keine. Die vier Module sind plattformneutral und laufen in den nativen Tests. Ein Windows-Laufzeitpunkt entsteht hier nicht.
