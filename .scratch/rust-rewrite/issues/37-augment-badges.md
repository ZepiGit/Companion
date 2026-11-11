# 37 — Augment-Badges über den Auswahlkarten
Status: ready
Blocked by: 28, 17
Phase: P3
Type: task

## Ziel
`#augment-badges` legt Tier-Platten an die drei Augment-Karten in Arena und Mayhem wie das Webview-Overlay.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/augment-selection.js` (Controller und Renderer), `ui/overlay.js` (`:885-920`), `ui/overlay.html` (`#augment-badges`)
- `CHANGELOG.md` Abschnitt „Build 34" (Plattenanker, Skalierung, Ausblenden beim ersten Frame mit weniger als drei Karten)
- Tests: `augment-selection.test.mjs` (36), `augment-badge-layout.test.mjs`, Augment-Fälle in `tests/preview/preview.spec.js`

## Ändere/Erzeuge
- `crates/companion-core/src/overlay/augments.rs` (Controller-Zustand ergänzen), `crates/companion-overlay/src/panels/augment_badges.rs`, `tests/panel_augment_badges.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Zustand in core (pur): aus der Folge der `augment-selection`-Snapshots die anzuzeigenden Badges; Ausblenden beim ersten Frame mit weniger als drei gültigen Karten; Karten-Identität wie im JS.
2. Geometrie: `badge_layout` und `card_anchor` aus Ticket 17.
3. Unbewertete Angebote bekommen kein Badge; die Arena-Pickrate ist optional und zeigt zwei Dezimalstellen.

## Orakel
Golden-Fälle für den Controller; kittest für drei Karten, zwei Karten (nichts), unbewertete Karte, 1080p und 4K. Mutationsprobe an der Drei-Karten-Regel.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für alle 36 Fälle aus `augment-selection.test.mjs`.
- Commit `feat(overlay): add augment tier badges`.

## Grenzen
Keine neuen Datenquellen. Arena-PR bleibt nullable (DECISIONS D-67).

## Answer
