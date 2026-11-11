# 15 — Core: Minimap-Geometrie
Status: ready
Blocked by: 10
Phase: P1
Type: task

## Ziel
`companion_core::minimap` projiziert Weltkoordinaten und 280×280-Anker auf das Minimap-Rechteck wie `MinimapGeometry`.

## Lies zuerst
- `ui/minimap-geometry.js` (ganz, 211 Zeilen)
- `ui/tests/minimap-geometry.test.mjs` (18 Fälle)

## Ändere/Erzeuge
- `crates/companion-core/src/minimap.rs`, `tests/minimap.rs`, `tests/golden/minimap.json`, `tools/oracle/cases/minimap.mjs`, `CHANGELOG.md`

## Schritte
1. Fälle: `minimapRect`, `projectWorld`, `resolveGeometry` für Map 11 und 12, mit und ohne Kalibrierung (`minimapCalibration_v1`), bei DPI-Faktor 1, 1.25, 1.5, 2 und den Viewports 1920×1080, 2560×1440, 3840×2160.
2. Typen: `Rect`, `Point`, `Calibration` (serde, camelCase, Form wie der Storage-Wert), `Geometry`.
3. Rechne in `f64` in derselben Reihenfolge wie das JS, damit die Golden-Zahlen exakt treffen.

## Orakel
`tests/golden/minimap.json`. Mutationsprobe wie in Regel 3.

## Gates
`scripts/gates.sh rust && scripts/gates.sh js`

## Fertig, wenn
- Zuordnungstabelle für alle 18 Fälle im Answer.
- Commit `feat(core): port minimap geometry`.

## Grenzen
Die JSON-Form von `minimapCalibration_v1` bleibt unverändert.

## Answer
