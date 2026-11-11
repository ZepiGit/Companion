# 38 — Loadscreen-Fenster
Status: ready
Blocked by: 27
Phase: P3
Type: task

## Ziel
Ein zweites Fenster des Overlay-Prozesses zeigt über Leagues Ladebildschirm die 52-px-Spuren mit Rolle, Rang, Champion-Winrate, Form, KDA und L10 wie `loadscreen.html`.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/loadscreen.js`, `ui/loadscreen.html` (Styles, Skalierung `--s` = Höhe / 1440), `ui/loading-view.js:1-60` (Feld-Schalter `lsField_*`)
- `contract.md` (`loading-screen`-Payload, `loadingCalibration_v1`), `src-tauri/src/loadscreen_manager.rs` (Struct `LoadingScreenSnapshot`: `grep -n "struct LoadingScreenSnapshot" -A 40`)
- Tests: `ui/tests/loadscreen.test.mjs` (9), Loadscreen-Fälle in `tests/preview/preview.spec.js` und `responsive.spec.js`

## Ändere/Erzeuge
- `crates/companion-core/src/overlay/loadscreen.rs` (Layout der zehn Spuren, pur, Golden-Fall), `crates/companion-ipc/src/payloads.rs` (`LoadingScreenSnapshot`)
- `crates/companion-overlay/src/panels/loadscreen.rs`, `src/app.rs` (zweites Viewport), `tests/panel_loadscreen.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Layout in core: Rechtecke der zehn Spuren aus Fenstergröße und `loadingCalibration_v1`; Golden-Fall aus dem JS für 1920×1080 und 2560×1440.
2. Das Loadscreen-Viewport folgt der `Window`-Nachricht mit `target: "loadscreen"`; es ist immer click-through.
3. Felder nach `lsField_<field>`; Generation und Revision aus dem Snapshot: ein älterer Snapshot ersetzt keinen neueren.
4. Master-Schalter und `overlay-control` gelten auch hier.

## Orakel
Golden-Fall fürs Layout; kittest für aktiven Ladebildschirm, inaktiv (`players: []`), ausgeblendete Felder. Mutationsprobe an der Revisionsregel.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für alle 9 Fälle aus `loadscreen.test.mjs`.
- Commit `feat(overlay): add the loadscreen window`.

## Grenzen
Die Ansicht im Live-Tab (`loading-view.js`) gehört zu Ticket 56.

## Answer
