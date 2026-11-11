# 17 — Core: Overlay-Modelle B (Jungle-Route, Jungler, Augment-Layout, Panels)
Status: ready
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
