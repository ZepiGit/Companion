# 34 — Panel: statische Jungle-Route
Status: ready
Blocked by: 33, 17
Phase: P3
Type: task

## Ziel
`#jungle-route` zeigt die Camp-Reihenfolge mit Sollzeiten, `#jungle-route-minimap` den Pfad mit Schritten und dem pulsierenden Ring wie das Webview-Overlay.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/jungle-route.js` (Render-Teil ab `:303`, Sitzungsgate, TTL), `ui/jungle-route.css`, `ui/overlay.js:20-45` (`get_jungle_route`)
- `CHANGELOG.md` Zeile „Jungle-Route-Ring" (Rand wächst je Puls von ~1,44 auf 2 px)
- Tests: `jungle-route.test.mjs` (DOM-Fälle), `tests/preview/jungle-route.spec.js`

## Ändere/Erzeuge
- `crates/companion-overlay/src/panels/jungle_route.rs`, `tests/panel_jungle_route.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Daten über `get_jungle_route(champion_key, side)`; Gate über `companion_core::overlay::jungle_route::admit_live` (Smite, Map 11, Sitzung); Schalter-Key `jungleRoute_v1`.
2. Liste und Minimap-Pfad aus `compute_points`.
3. Ring-Animation mit `ctx.request_repaint_after`; bei `uiAnim_v1 = "0"` steht der Ring still.
4. Ablauf (TTL, Sitzungswechsel) wie im JS.

## Orakel
kittest für blaue und rote Seite, ohne Smite (kein Panel), nach Ablauf. Mutationsprobe am Smite-Gate.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Zuordnung für die DOM-Fälle aus `jungle-route.test.mjs` und für `jungle-route.spec.js`.
- Commit `feat(overlay): add the static jungle route panel`.

## Grenzen
Die Route ist statisch und getrennt vom Gegnertracker (DECISIONS D-68).

## Answer
