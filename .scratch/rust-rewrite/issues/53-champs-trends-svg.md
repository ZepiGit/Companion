# 53 — Dioxus: Champion-Trends als SVG
Status: ready
Blocked by: 52
Phase: P5
Type: task

## Ziel
Die Trends-Ansicht zeigt Win-, Pick- und Bannrate über die Patches als SVG-Diagramm samt Rang- und Delta-Karten; Chart.js wird für die neue UI nicht mehr gebraucht.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/trends.js` (ganz), `ui/index.html` (`#champion-trends-panel`)
- Tests: `ui/tests/trends.test.mjs` (11), Trends-Fälle in `tests/preview/champ-detail.spec.js`

## Ändere/Erzeuge
- `crates/companion-core/src/trends.rs` (erweitern: Reihen, Achsen, Skalen, Pfadpunkte, Delta-Karten — pur), Golden-Fälle
- `crates/companion-ipc/src/payloads.rs` (Trends)
- `crates/companion-app/src/champs/trends/{mod,chart,cards}.rs`, SSR-Tests, `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Model in core: aus dem `fetch_champion_trends`-Ergebnis die Datenreihen, Achsenbeschriftungen und die Punkte je Linie in Diagrammkoordinaten; Kontext-Vergleich über `same_context`, damit überholte Antworten nicht rendern.
2. `chart`: ein `<svg>` mit Achsen, Gitter, drei Linien, Punkten mit `<title>` für Werte; Farben über Tokens; `role="img"` mit Beschriftung. Der Container behält id und Klassen der alten Ansicht, damit die Specs ihn finden.
3. Rang- und Delta-Karten nach `trends.js`.
4. Prüfen die Specs auf ein `<canvas>` oder auf `Chart`, passe den betreffenden Spec-Fall an das SVG an und begründe die Änderung im Answer (ein Satz, alter und neuer Selektor).

## Orakel
Golden-Fälle für Skalen und Punkte; Trends-Fälle der Spec im Paritäts-Manifest. Mutationsprobe an der Y-Skala.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für alle 11 Node-Fälle.
- Commit `feat(app): render champion trends as svg`.

## Grenzen
`ui/chart.umd.js` bleibt für die alte UI liegen und entfällt am Cutover.

## Answer
