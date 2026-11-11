# 35 — Panel: Gegner-Jungler und Heatmap
Status: ready
Blocked by: 33, 17
Phase: P3
Type: task

## Ziel
`#jungler` zeigt den Jungler-Status, `#jungler-heatmap` die Wahrscheinlichkeitszellen mit Fade auf der Minimap wie das Webview-Overlay.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/jungle-tracker.js` (Render-Teile: Statuskarte, Heatmap-Canvas, Respawn-Chip), `ui/jungle-tracker.css`
- `CHANGELOG.md` Abschnitt „Performance: Jungle Tracker ingame entlastet"
- Tests: `jungle-tracker.test.mjs` (DOM-Fälle), `tests/preview/jungle-pulse.spec.js`

## Ändere/Erzeuge
- `crates/companion-overlay/src/panels/{jungler,heatmap}.rs`, `tests/{panel_jungler,heatmap}.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Status aus `companion_core::overlay::jungler::derive_jungler_status`; MIA-Puls als Animation, die bei `uiAnim_v1 = "0"` stillsteht.
2. Heatmap: Blobs aus `blob_specs` und `heatmap_plan`, gezeichnet mit dem egui-Painter; Fade 350 ms, Zwischenbilder höchstens mit 30 Hz, erstes und letztes Bild immer.
3. Zeichne nur Wahrscheinlichkeitszellen, keinen Positionspunkt.

## Orakel
kittest für die Zustände gesichtet, MIA, tot, Tracker aus; ein Test zählt die Repaint-Anforderungen während eines Fades (höchstens 30 je Sekunde). Mutationsprobe am Fade-Ende.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Zuordnung für die DOM-Fälle aus `jungle-tracker.test.mjs` und den Overlay-Teil von `jungle-pulse.spec.js`.
- Commit `feat(overlay): add the enemy jungler panel and heatmap`.

## Grenzen
Nur Schätzflächen; keine Information, die das Spiel nicht zeigt.

## Answer
