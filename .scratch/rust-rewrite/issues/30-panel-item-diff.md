# 30 — Panel: Item-Wert-Differenz 5v5
Status: ready
Blocked by: 28, 16
Phase: P3
Type: task

## Ziel
Das Panel `#itemdiff` zeigt je Spielerpaar die Inventarwerte, Team-Summen und die Differenz wie das Webview-Overlay.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/item-diff.js` (Render-Teil), `ui/item-diff.css`
- `ui/tests/item-diff.test.mjs` (DOM-Fälle), `tests/preview/overlay-w2.spec.js`

## Ändere/Erzeuge
- `crates/companion-overlay/src/panels/item_diff.rs`, `tests/panel_item_diff.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Model: `companion_core::overlay::item_diff::compute`.
2. Panel nach dem Muster; eigene Seite links; Kennzeichen für unbekannte oder unvollständige Inventare wie im JS; Schalter-Key `itemdiff_v1`.

## Orakel
kittest für Szenarien mit zehn Spielern, mit unbekanntem Inventar, mit Gleichstand. Mutationsprobe am Vorzeichen der Differenz.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Zuordnung für die DOM-Fälle aus `item-diff.test.mjs` und die Item-Diff-Fälle aus `overlay-w2.spec.js`.
- Commit `feat(overlay): add the item value difference panel`.

## Grenzen
Inventarwert, nicht Teamgold (DECISIONS D-66).

## Answer
