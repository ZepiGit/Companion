# 61 — Dioxus: Scuttler-Haustier
Status: ready
Blocked by: 60
Phase: P5
Type: task

## Ziel
Der Scuttler läuft über die Oberfläche, weicht Elementen aus, lässt sich füttern und streicheln und hält seine Bindung — wie `pet.js`, abschaltbar und ruhig bei reduzierter Bewegung.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/pet.js` (ganz), Haustier-Regeln im CSS (`grep -n "pet" ui/style.css ui/terminal.css | head -40`)
- `CHANGELOG.md` Abschnitte „Welle 3 — Hintergrundlast" und „Spiel-Last des Haustiers" (nur geänderte Werte schreiben, `transform` statt `left/top`, während eines Matches keine Messung)
- Tests: `ui/tests/pet-bond.test.mjs` (25), `pet-curiosity.test.mjs` (6), `tests/preview/pet-bond.spec.js`
- Dioxus-Doku zu `onmounted` und `MountedData::get_client_rect` (Quelle im Answer)

## Ändere/Erzeuge
- `crates/companion-core/src/pet/{mod,grid,astar,bond,schedule}.rs`, Golden-Fälle, `tools/oracle/cases/pet.mjs`
- `crates/companion-app/src/pet/{mod,sprite,grass,settings}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Pur in core: Raster aus Hindernis-Rechtecken (`build_grid`), A* mit acht Nachbarn (`astar`), Sichtbarkeits-Budget (`off_duration`), Bindung und Fütterlogik als Zustandsmaschine (`petBond_v1`, `petSettings_v1`). Golden-Fälle aus dem JS.
2. Komponente: misst die Hindernisse über gemountete Elemente, bewegt Sprite und Klickflächen per `transform`, schreibt je Frame nur geänderte Werte; während eines Matches misst sie nicht.
3. Einstellungen des Haustiers im Sub-Tab „Darstellung".
4. Liest `pet-bond.spec.js` `window.LoLPet`, stellt der Web-Build denselben Test-Hook mit den gelesenen Feldern bereit.

## Orakel
Golden-Fälle (Pfadsuche, Bindung); `pet-bond.spec.js` im Paritäts-Manifest. Mutationsprobe an der Pfadsuche (Diagonalen aus), Golden rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für alle 31 Node-Fälle; `pet-bond.spec.js` grün oder nicht schlechter als in `baseline.md`.
- Commit `feat(app): add the scuttler pet`.

## Grenzen
Kein dauerhafter Layout-Zwang: die Lastwerte aus dem Changelog sind die Messlatte.

## Answer
