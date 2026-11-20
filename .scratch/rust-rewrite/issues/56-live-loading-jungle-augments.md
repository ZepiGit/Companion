# 56 — Dioxus: Live-Tab, Ladephase, Jungle-Karte, Augment-Anzeige
Status: ready
Blocked by: 55
Phase: P5
Type: task

## Ziel
Der Live-Tab zeigt während des Ladebildschirms die Spielerstatistik, im Spiel die Karte zum gegnerischen Jungler und in Arena/Mayhem die erkannten Augments wie die alte UI.

## Lies zuerst
- `spec.md` „Muster: Dioxus-Bereich"
- `ui/loading-view.js`, `ui/loading-view.css`, `ui/index.html` (`#live-loading`, `#jungle-live-card`)
- `ui/jungle-tracker.js` (Hauptfenster-Teil: Statuskarte, Einstellungen, `window.jungleUi`), `ui/augment-selection.js` (Hauptfenster-Teil), `ui/main.js` (`:4600-4620`, `get_augment_selection_snapshot`)
- Tests: `tests/preview/jungle-pulse.spec.js` (Hauptfenster-Teil), Loading-Fälle in `preview.spec.js`, `ui/tests/augment-source.test.mjs`

## Ändere/Erzeuge
- `crates/companion-app/src/live/{loading,jungle_card,augments}.rs`, SSR-Tests
- `tests/preview/next-parity.json`, `CHANGELOG.md`

## Schritte
1. Ladephase: `loading-screen`-Snapshot (Typ aus Ticket 38), Feld-Schalter `lsField_*`, `get_loadscreen_live_enabled`, `replay_runtime_snapshot` beim Öffnen; Generation/Revision schützen vor veralteten Snapshots.
2. Jungle-Karte: `jungle-tracker`-Snapshot, Status über `companion_core::overlay::jungler`; die Karte baut ihr DOM nur bei aktivem Tab neu; MIA-Puls respektiert `uiAnim_v1` und `prefers-reduced-motion`.
3. Augment-Anzeige im Live-Tab aus `augment-selection`.
4. Stellt die alte UI für Specs `window.jungleUi.refresh()` bereit, liefert der Web-Build denselben Test-Hook.
5. Übernimm den aus Ticket 39 zurückgestellten Hauptfenster-Fall `tests/preview/jungle-pulse.spec.js` › „main window status card shares the pulse and shows no glow under .no-anim“ als Dioxus-Test der Statuskarte und trage ihn in `docs/OVERLAY_TESTS.md` ein.

## Orakel
Hauptfenster-Teil von `jungle-pulse.spec.js` und die Loading-Fälle im Paritäts-Manifest; SSR-Tests. Mutationsprobe an der Revisionsregel.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh next && scripts/gates.sh js`

## Fertig, wenn
- Eingetragene Spec-Fälle grün. Steht ein Fall in `baseline.md` als rot, gilt: er verhält sich in `next` nicht schlechter; notiere sein Ergebnis.
- Commit `feat(app): add loading view, jungle card and augment display to the live tab`.

## Grenzen
Die Jungle-Karte zeigt Schätzungen, keine Positionen.

## Answer
