# 26 — Overlay-Shell: Zustand, Theme, Pipe-Anbindung
Status: resolved
Blocked by: 19, 23, 08
Phase: P3
Type: task

## Ziel
`companion-overlay` hält den Overlay-Zustand aus Events, kennt Frische, Master-Schalter, Opacity, Sprache und Theme und bezieht alles über `PipeBackend`; mit `--preview <szenario>` läuft es ohne Hauptprozess.

## Lies zuerst
- `ui/overlay.js` (ganz: Listener, TTL/Frische, `renderAllPanels`, Opacity `:70`), `ui/overlay.html` (Struktur, Inline-Styles), `ui/overlay-control.js`
- `ui/tokens.css`, `ui/themes.css`, `ui/terminal.css` (Farben, Schrift, Radien), `ls ui/assets` (Schriftdateien)
- `contract.md` Abschnitt 3, `crates/companion-ipc/src/protocol/`

## Ändere/Erzeuge
- `crates/companion-overlay/src/{store,theme,gate,backend_pipe,preview,app}.rs`, `src/panels/mod.rs`, `src/main.rs`
- `tests/{store,gate,theme}.rs`, `kittest.toml` falls nötig, `CHANGELOG.md`

## Dependencies
`companion-core`, `companion-ipc`, `serde_json`, `tokio` (`rt-multi-thread`, `sync`, `time`). Dev: `egui_kittest` mit den Features `snapshot`, `wgpu`.

## Schritte
1. `store::OverlayState`: je Event aus `contract.md` Abschnitt 3 ein Feld mit Empfangszeit; `apply(&AppEvent, now)` ist pur und testbar. `PrefStore` aus `companion_core::prefs` hält die Storage-Werte.
2. `gate::PanelGate`: entscheidet je Panel aus Master-Schalter (`overlay-control`, Revisionsregel aus `companion_core::overlay_control`), Panel-Schalter-Key, Frische (TTL-Werte aus `overlay.js` übernehmen und im Answer auflisten), Hold-Zustand. Pur, mit Tests für jede Kombination, die `overlay.js` unterscheidet.
3. `theme::Theme`: Farben und Maße aus `tokens.css`/`themes.css` als Konstanten; `apply(ctx)` setzt `egui::Visuals` und Schriften. Test: jede übernommene Farbe wird gegen den Wert in der CSS-Datei geprüft (der Test liest die CSS-Datei).
4. `backend_pipe::PipeBackend` implementiert `Backend` über `ClientSession`; beim Start `storage_initialize`, `get_overlay_control`, `replay_runtime_snapshot`.
5. `preview`: `--preview <szenario>` lädt `crates/companion-core/tests/fixtures/scenarios/<szenario>.json` (zur Laufzeit per Pfad-Argument `--fixtures <dir>`), spielt die Events ein und zeigt ein normales, opakes Fenster.
6. `app`: eframe-App; jeder Frame liest den Zustand, fragt `PanelGate` und ruft die Panels (noch leer). Opacity aus `overlayOpacity_v1`.
7. Prüfe, dass Snapshots auf der VM rendern (lavapipe): ein Snapshot-Test eines leeren Panels. Rendert er nicht, dokumentiere die Fehlermeldung; Panel-Tickets nutzen dann nur AccessKit-Abfragen.

## Orakel
`tests/store.rs`, `tests/gate.rs`, `tests/theme.rs`. Mutationsprobe an einer TTL-Grenze.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Im Answer: Liste der TTL-Werte mit Fundstelle in `overlay.js`; Ergebnis des Snapshot-Versuchs.
- Commit `feat(overlay): add state store, panel gate, theme and pipe backend`.

## Grenzen
Noch kein Panel-Inhalt, keine Fenstersteuerung (Ticket 27).

## Answer
