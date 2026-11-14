# 69 — Overlay: Move-Mode zeigt den Panelinhalt
Status: ready
Blocked by: 29, 30, 31, 32
Phase: P3
Type: bug

## Ziel
Im Move-Mode bleibt der Inhalt eines gefüllten Panels sichtbar; Rahmen, Umriss und Name liegen darüber. Nur ein leeres Panel zeigt den Namen als Platzhalter, wie im Webview-Overlay.

## Herkunft
Review von Ticket 29 (Befund „Move-Mode ersetzt auch ein gefülltes Skill-Panel durch Rahmen und Namen"), vom Orchestrator als Shell-Thema eingeordnet: `crates/companion-overlay/src/app.rs` zeichnet seit Ticket 27/28 im Move-Mode für jedes Panel entweder den Move-Rahmen oder den Inhalt. Betroffen sind alle Panels (Next Buy, Skills, Item-Diff, Wards, Timer und folgende).

## Lies zuerst
- `ui/overlay.js:245–260` (Name nur bei `!el.childElementCount`), `:636`, `ui/overlay.html:74–80` (Sichtbarkeit und Umriss im Move-Mode)
- `crates/companion-overlay/src/app.rs` (`paint_move_chrome`, Paint-Schleife), Answers der Tickets 27 und 28

## Schritte
1. Paint-Schleife: Inhalt zeichnen, wenn das Panel Inhalt hat (unabhängig vom Move-Mode), danach den Move-Rahmen darüber; ohne Inhalt den Namen als Platzhalter wie das JS.
2. Sichtbarkeit im Move-Mode wie `overlay.html:74–80` (auch gegatete oder ausgeschaltete Panels? exakt nach CSS).
3. Gemessene Größe: im Move-Mode die Größe des sichtbaren Inhalts, beim Platzhalter die des Platzhalters.
4. Drag in einem Frame (Fund aus Ticket 33, Runde 3): `wire_drag` in `crates/companion-overlay/src/app.rs` stützt sich auf `drag_started()`/`dragged()`. egui prüft Treffer einmal je Frame an der letzten Zeigerposition und verwirft die Kandidaten, wenn das Loslassen im selben Stapel ankommt; eine ganze Geste (Drücken, Bewegen über die Klickschwelle, Loslassen) in einem Frame geht so verloren, während `ui/overlay.js` den Drag auf `pointerdown` beginnt. Den Besitz der Geste wie im Minimap-Werkzeug (Ticket 33, `panels/minimap_tool.rs`) an der Position des Drückens festmachen; Test mit einer Geste in einem Stapel.

## Orakel
kittest je Panel: gefülltes Panel im Move-Mode zeigt Inhalt und Rahmen; leeres Panel zeigt den Namen; Übergang hinein und hinaus. Snapshots. Mutationsprobe: Inhalt im Move-Mode ausblenden → rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Commit `fix(overlay): keep panel content visible in move mode`.

## Grenzen
Keine Änderung an Klemmen oder Schreibkette; am Drag nur der Gestenbeginn aus Schritt 4.

## Answer
