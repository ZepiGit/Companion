# 39 — Overlay-Preview, Snapshot-Suite und Phasenabschluss P3
Status: ready
Blocked by: 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38
Phase: P3
Type: task

## Ziel
Jedes Overlay-Szenario der alten Live Suite hat einen nativen Test; `companion-overlay --preview <szenario>` zeigt jedes Szenario; die Zuordnung alt → neu ist vollständig dokumentiert.

## Lies zuerst
- Die Answers der Tickets 26–38 (Zuordnungstabellen)
- `tests/preview/overlay-w2.spec.js`, `jungle-route.spec.js`, `minimap-timers.spec.js`, `jungle-pulse.spec.js`, `overlay-control.spec.js`, `responsive.spec.js`, Overlay-Fälle in `preview.spec.js`
- `ui/tests/overlay-w2-integration.test.mjs`, `overlay-w3-integration.test.mjs`, `overlay-w2-contracts.test.mjs`
- `docs/LIVE_SUITE.md`

## Ändere/Erzeuge
- `crates/companion-overlay/tests/scenarios.rs` (rendert das ganze Overlay je Szenario), Snapshots
- `docs/OVERLAY_TESTS.md` (neu: Zuordnungstabelle), `docs/LIVE_SUITE.md` (Verweis), `README.md` (nativer Overlay-Modus, Aktivierung), `CHANGELOG.md`
- `.scratch/rust-rewrite/STATE.md` wird vom Orchestrator gepflegt, nicht von dir

## Schritte
1. `tests/scenarios.rs`: für jedes Szenario unter `crates/companion-core/tests/fixtures/scenarios/`, dessen Name mit `overlay-`, `ingame-` oder `loading-` beginnt, das gesamte Overlay bei 1920×1080 und 2560×1440 rendern: kein Panic, erwartete Panels sichtbar, Snapshot.
2. Integrationsfälle aus `overlay-w2-integration` und `overlay-w3-integration`: Boot-Reihenfolge, Zusammenspiel der Panels, Master-Schalter aus — je ein nativer Test.
3. `docs/OVERLAY_TESTS.md`: Tabelle mit einer Zeile je altem Testfall (Datei, Titel) und dem neuen Test (Datei, Name). Fälle, die nur Webview-Eigenheiten prüfen (DOM-Reihenfolge, CSS-Klassen), tragen den Vermerk „entfällt mit dem Webview" und eine Begründung in einem Satz.
4. Hydration beim Start (Fund aus dem Review von Ticket 35): für jeden Ereignisstrom, den ein Panel liest, prüfen, ob das Webview-Overlay beim Start einen Schnappschuss lädt (`get_*_snapshot` nach dem Abonnieren, z. B. `ui/jungle-tracker.js:495–500`) und ob der native Prozess das ebenso tut oder der Host ihn im Replay liefert (`crates/companion-backend/src/host.rs`, `ReplayRuntimeSnapshot`); fehlende Hydration nachziehen, je Strom ein Test „Start nach der letzten Veröffentlichung".
5. README: Abschnitt „Natives Overlay (Beta)" mit Aktivierung über `COMPANION_OVERLAY=native` oder den Key `overlayRenderer_v1` und dem Hinweis, dass die Live-Abnahme im Spiel aussteht.

## Orakel
`cargo test -p companion-overlay` mit allen Szenarien grün; die Tabelle hat keine leere Zelle. Mutationsprobe: nimm ein Panel aus der Shell, sieh den Szenario-Test rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js && scripts/gates.sh live`

## Fertig, wenn
- Anzahl alter Overlay-Testfälle = Anzahl Zeilen in `docs/OVERLAY_TESTS.md` (beide Zahlen im Answer).
- Commit `test(overlay): add the scenario suite and map the old overlay tests`.

## Grenzen
Die alten Tests bleiben bis zum Cutover bestehen und grün.

## Answer
