# 31 — Panel: Control-Ward-Zähler
Status: ready
Blocked by: 28, 16
Phase: P3
Type: task

## Ziel
Das Panel `#wards` zählt je Verbündetem die beobachteten Rückgänge an Control Wards wie das Webview-Overlay.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/ward-counter.js` (Render-Teil), `ui/overlay.html` (`#wards`)
- `ui/tests/ward-counter.test.mjs` (DOM-Fälle), `tests/preview/overlay-w2.spec.js`

## Ändere/Erzeuge
- `crates/companion-overlay/src/panels/wards.rs`, `src/store.rs` (trägt `WardState` über Ticks), `tests/panel_wards.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Der Store faltet jeden `live`-Tick mit `companion_core::overlay::wards::update`; bei neuer Spielsitzung beginnt der Zustand leer.
2. Panel nach dem Muster; Schalter-Key `wards_v1`.

## Orakel
kittest über eine Tick-Folge (Kauf, Platzierung, Verkauf, Support-Item). Mutationsprobe am Sitzungs-Reset.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Zuordnung für die DOM-Fälle aus `ward-counter.test.mjs` und die Ward-Fälle aus `overlay-w2.spec.js`.
- Commit `feat(overlay): add the control ward counter panel`.

## Grenzen
Gezählt werden Inventarrückgänge, kein Platzierungsbeweis (DECISIONS D-66).

## Answer
