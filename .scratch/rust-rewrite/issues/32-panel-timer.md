# 32 — Panel: Objektiv-, Todes- und Inhibitor-Timer
Status: ready
Blocked by: 28, 16
Phase: P3
Type: task

## Ziel
Das Panel `#timers` zeigt die Zeitachse aus Drache, Baron, Herold, Todes- und Inhibitor-Timern wie das Webview-Overlay.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/overlay.js` (`renderTimers`), `ui/minimap-timers.js:1-80`, `ui/inhibitor-timers.js`
- `ui/tests/inhibitor-timers.test.mjs`, `ui/tests/minimap-timers.test.mjs`

## Ändere/Erzeuge
- `crates/companion-overlay/src/panels/timers.rs`, `tests/panel_timers.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Model: `companion_core::overlay::timers::timer_rows_data` und `overlay::inhibitors::model`.
2. Timer- und Inhibitorzeilen haben getrennte Schalter (`timers_v1`, `inhibitors_v1`) und getrennte Hold-Tasten; jede Zeilengruppe erscheint nach ihrem eigenen Gate.
3. Countdown-Format wie im JS (`companion_core::format`).

## Orakel
kittest für Szenarien mit Drache/Baron, mit totem Spieler, mit zerstörtem Inhibitor, mit nur einer der beiden Gruppen aktiv. Mutationsprobe an der 300-s-Konstante.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Zuordnung für die Zeitachsen-Fälle der beiden Node-Tests.
- Commit `feat(overlay): add the objective and inhibitor timer panel`.

## Grenzen
Inhibitor-Timer aus `EventTime + 300 s`; keine erfundenen Spawns.

## Answer
