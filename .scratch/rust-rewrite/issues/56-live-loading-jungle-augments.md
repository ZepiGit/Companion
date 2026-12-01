# 56 — Dioxus: Live-Tab, Ladephase, Jungle-Karte, Augment-Anzeige
Status: resolved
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

Ladephase: `LoadingGate::receive` übernimmt die Revisionsregel aus `ui/loading-view.js` (neuere Generation gewinnt, gleiche Generation nur bei höherer Revision und bevor sie endete). `loading-screen` landet in `AppState.loading`, `#live-loading` bleibt versteckt, bis ein aktiver Snapshot akzeptiert ist. Jungle-Karte: `#jungle-live-card` setzt `ov-jungler--danger` erst ab 45 s MIA und nur wenn Animation an ist und reduced motion aus ist. Augment-Anzeige: `#live-augments` nimmt einen Snapshot nur für dasselbe laufende Spiel und denselben Champion.

**Mutationsprobe:** Ohne die Revisionsprüfung in `receive` fällt `a_newer_revision_wins_and_an_older_one_changes_nothing` (`/tmp/t56-revision-mut.log`, `APP_EXIT=101`). Quelle danach bytegleich. Grün: `/tmp/t56-surfaces2.log`, 23/23, `APP_EXIT=0`.

Feld-Schalter: `visible_stats` lässt ein Feld weg, dessen `lsField_<field>` den Wert `"0"` hat (`a_field_whose_key_is_zero_is_omitted`). `#live-loading` bleibt versteckt, bis `LoadscreenModel::live_view().live_checked` wahr ist (`an_accepted_snapshot_stays_hidden_until_the_live_switch_is_on`). Beim Sichtbarwerden des Live-Tabs ruft der Host einmal `replay_runtime_snapshot`; ein fehlgeschlagener Aufruf lässt die Liste stehen. Die Jungle-Karte liest `uiAnim_v1` über `anim_enabled`, fragt `prefers-reduced-motion` nach dem ersten Frame und bleibt außerhalb des Live-Tabs versteckt. Der Web-Build setzt `window.jungleUi.refresh` neben `window.jungleTracker`. `#live-augments` gibt es einmal: der Board-Platzhalter trägt die Id, der Host füllt nur die Zeilen.

**Runde 1, geschlossen:** Augment-Vergleich über `matchSessionId` ohne `gameId` (`a6ccd93`). Champion-WR rundet wie die alte UI (`67% · 3`). Mastery kommt mit. Die Jungle-Karte liest `derive_jungler_status`; ein gesehener Jungler mit MIA 0 bleibt sichtbar; die Gefahrklasse bleibt, der Puls geht bei ausgeschalteter Animation aus (`fd67772`, `a_seen_jungler_with_no_mia_stays_visible`).

**Runde 1, danach geschlossen:** Die Ladezeilen stehen in zwei Teams, das eigene zuerst (`a1cdd29`). `window.jungleUi.refresh` ruft `refresh_ui` (`2543a16`, Test `jungle_refresh_renders_settings_and_the_live_card`). Die Augment-Session muss `"{gameId}:{championId}"` des laufenden Spiels sein (`d5a24e3`).

**Runde 5, Advisor `fix`, geschlossen auf `b7ef8cf`:** Der Replay wartet auf den `loading-screen`-Listener. Die Ladeform zählt die Ergebnisfolge (`3/5` plus W/L-Chips, Next-Fälle grün in `/tmp/t56-loading-next.log`). Die Jungle-Karte hält den letzten Körper, solange der Tab nicht aktiv ist, und malt übersetzten Text (`MIA 0:50`, `Last seen: bot`). Eine fehlgeschlagene, leere oder unpassende Champion-Quelle bleibt als Zustandskarte sichtbar. Eine passende Quelle fragt bei ihrer eigenen Frist erneut, ein Fehler behält die 60 Sekunden. Der Advisor hat die frühere Wiederholung nach einem Fehler verworfen, weil die alte UI die Frist vor dem Aufruf setzt (`ui/main.js:3170`). Der Puls-Fall läuft in `tests/preview/next/live.spec.js` und war in den 374 grün.

**Gates auf `b7ef8cf`:** rust `EXIT=0` (`/tmp/t56-gate-rust22.log`), win `EXIT=0` und js `EXIT=0` (`/tmp/t56-gate-winjs13.log`), next 374/374 `EXIT=0` (`/tmp/t56-gate-next14.log`).

**Gates auf `2543a16`:** rust `EXIT=0` (`/tmp/t56-gate-rust11.log`), win und js `EXIT=0` (`/tmp/t56-gate-winjs6.log`), next 371/371 `EXIT=0` (`/tmp/t56-gate-next7.log`).

**Gates auf `fd67772`:** rust `EXIT=0` (`/tmp/t56-gate-rust7.log`), win `EXIT=0` und js `EXIT=0` (`/tmp/t56-gate-winjs3.log`), next 371/371 `EXIT=0` (`/tmp/t56-gate-next4.log`).

**Gates auf `a20516f`:** rust `EXIT=0` (`/tmp/t56-gate-rust5.log`), win `EXIT=0` (`/tmp/t56-gate-win2.log`), js `EXIT=0` (`/tmp/t56-gate-js2.log`), next 371/371 `EXIT=0` (`/tmp/t56-gate-next3.log`). Der Duplikat-Id-Fall `preview.spec.js:227` ist nach dem Fix einzeln grün (`/tmp/t56-dup-id5.log`). `collection.spec.js:576` war im vorherigen Volllauf rot und einzeln grün; im letzten Volllauf ist er mitgelaufen.

CHANGELOG-Zeile: - **Live-Tab: Ladephase, Jungle-Karte, Augments (Ticket 56):** Die Ladephase verwirft veraltete `loading-screen`-Snapshots nach Generation und Revision, lässt abgeschaltete `lsField_*` weg und bleibt versteckt, bis der Live-Schalter an ist. Die Jungle-Statuskarte pulst nur bei Gefahr, eingeschalteter Animation und ohne reduzierte Bewegung. Die Augment-Anzeige gehört nur zum laufenden Spiel desselben Champions.
