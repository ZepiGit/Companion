# Abschlussbericht Runde 2: zurückgestellte Findings

Stand 2026-12-11, Branch `cleanup/audit-r2` auf `df0f4d3` (Build 50), Windows-MSVC.

## Ergebnis

Die 9 260 ungeprüften Findings aus Anhang B und C sind einzeln am Code geprüft. Was sich in einer Datei
verhaltensgleich umsetzen ließ, ist umgesetzt. Die fünf benannten Punkte sind nach deinen Entscheidungen
bearbeitet. 22 belegte Fehler im Produkt sind mit je einem Test behoben, dazu vier Tests, die zu wenig prüften. Das Opus-Gesamtreview fand in allen vier Teilen
Pflichtkorrekturen; sie sind eingearbeitet und nachgeprüft (APPROVED).

Offen bleibt mehr, als ich angekündigt hatte: Der zweite Durchgang für dateiübergreifende Findings hat je Crate
nur einen Teil geschafft (231 von rund 830 Zeilen), und die Shell-Fenster-Schicht ist nur im ersten Schritt
vereinfacht.

## Vorgehen

| Schritt | Wer | Was |
|---|---|---|
| Welle A, B, C | 64 Ember-Worker (Muse Ember 1.1 über OpenRouter, xhigh), je ein Dateibereich | jede Zeile prüfen, in den eigenen Dateien umsetzen, Urteil je Zeile schreiben; kein Build |
| Gate je Welle | Orchestrator | fmt, Clippy mit und ohne Features, alle Tests, Node-Tests; Kompilierfehler behoben |
| Benannte Punkte | 5 Ember-Worker | Trends-Fallback, `js_round`, Stiefel, Bridge-Schalter, Shell-Fenster-Schicht |
| Durchgang E | je Crate ein Ember-Worker mit Build- und Testrecht | dateiübergreifende Findings und belegte Fehler |
| Gesamtreview | Opus 5.5 high, vier Teile, danach Nachprüfung | Verhalten, Tests, Vertragsflächen |
| Korrekturen | 4 Ember-Worker | alle Pflichtpunkte des Reviews |

Die Modellzuordnung habe ich je Agent am Sitzungsprotokoll geprüft.

## Urteile über die 9 260 Zeilen

| Urteil | Zeilen | Bedeutung |
|---|---|---|
| DUP | 5 062 | dieselbe Sache wie eine andere Zeile |
| DONE | 1 306 | im ersten Durchgang umgesetzt |
| RULE | 954 | stimmt, aber eine Regel verbietet die Änderung (Verhalten, Vertrag, Kopien weichen ab) |
| CROSS | 755 | stimmt, braucht mehrere Dateibereiche |
| NOCHANGE | 495 | stimmt, aber es gibt keine sinnvolle verhaltensgleiche Änderung |
| ALREADY | 365 | war schon erledigt |
| FALSE | 247 | Behauptung falsch |
| BUG | 76 | belegtes Fehlverhalten |

Durchgang E über CROSS und BUG: 231 umgesetzt, 5 schon erledigt, 719 übersprungen. Die Zahl 719 enthält
Zeilen, die in zwei Crate-Listen standen. Bei `core/ipc` wurden 250 Zeilen nicht mehr erreicht.

Nicht bearbeitet: 102 Zeilen zu `.scratch/` (du hattest die Archivierung abgelehnt), 84 Zeilen zu
`native-overlay/` (eingefrorener C++-Renderer), 51 Zeilen zu Manifesten und CI, 15 Zeilen ohne auffindbaren Ort.

## Zeilen

Ohne Doku und Lockfiles: 505 Dateien, +13 369 / −15 649, netto −2 280.

| Bereich | hinzu | entfernt | netto |
|---|---|---|---|
| `companion-core/src` | 2 754 | 2 752 | +2 |
| `companion-backend/src` | 3 997 | 4 091 | −94 |
| `companion-app/src` | 2 788 | 2 910 | −122 |
| `companion-overlay/src` | 1 111 | 1 039 | +72 |
| `companion-ipc/src`, `companion-win/src` | 241 | 343 | −102 |
| CSS und i18n-Katalog | 26 | 430 | −404 |
| Rust-Tests (`crates/*/tests`) | 1 626 | 2 807 | −1 181 |
| Playwright, Tools, Skripte | 812 | 1 276 | −464 |

Der Produktcode schrumpft kaum, weil die Fehlerkorrekturen und ihre Tests in denselben Dateien liegen.

## Entfernte und neue Dateien

Entfernt: `crates/companion-app/src/desktop/smoke.rs` (eine Konstante, jetzt in `main.rs`),
`crates/companion-overlay/tests/smoke.rs`, `crates/companion-ipc/tests/fixtures/mayhem_tiers_partial.json`,
`crates/companion-ipc/tests/fixtures/recommendations_rift_older_patch.json` (beide werden im Test aus der
vollen Fixture abgeleitet), `tools/augment-probe/fixtures.json` (kein Leser). Neu: `tests/preview/node-helpers.js`.

Dependencies: keine entfernt. `companion-backend` hat jetzt das Feature `test-support` (nur über die eigene
Dev-Dependency aktiv).

## Tests

| Crate | Tests vorher | nachher | Namen entfernt | Namen neu |
|---|---|---|---|---|
| core | 621 | 624 | 2 | 5 |
| ipc | 118 | 118 | 2 | 2 |
| backend | 857 | 872 | 23 | 38 |
| overlay | 842 | 847 | 7 | 12 |
| app | 675 | 679 | 10 | 14 |
| win | 10 | 10 | 0 | 0 |

„Namen entfernt“ enthält Umbenennungen. Alle Namen stehen in `r2/test-names.json`.

Gelöscht, weil der getestete Code entfernt wurde: die vier Tests des HTML-Trends-Parsers
(`trends_parser_normalizes_all_four_series`, `trends_parser_skips_data_blocks_that_do_not_decode`,
`trends_parser_rejects_missing_or_malformed_series`, `live_champion_trends_top_and_adc_match_contract`),
`opgg_mode_url_uses_the_mayhem_slug`, vier Tests der `catalog_args`-Orakel-API (ihre drei Aussagen sind im
verbliebenen Test wieder festgehalten), `demo_panel_renders_the_gold_label`,
`the_timers_panel_opens_when_either_row_group_is_allowed`, Tests zum entfernten `fresh`-Parameter des
Relic-Trackers.

Gelöscht, weil sie keinen Produktcode aufriefen: `every_ported_js_test_has_a_golden_case`,
`golden_case_ids_are_unique`, `a_disconnected_client_answers_null`, `the_old_default_dropped_them`,
`the_panel_measures_match_overlay_html`, `an_accepted_snapshot_stays_hidden_until_the_live_switch_is_on`,
`a_newer_release_reaches_the_update_badge`.

Playwright: kein Test gelöscht, sechs Titel an den Inhalt angepasst.

## Gates

| Gate | Build 50 (`df0f4d3`) | Nachher |
|---|---|---|
| fmt, Clippy `-D warnings` alle Targets | ok | ok |
| Clippy ohne Features (lib, bins), wasm-Check | ok | ok |
| Wurzel-Tests | 1 595 | 1 611 bestanden, 3 umgebungsbedingt rot |
| Overlay-Tests (ein Thread) | 924 | 928 |
| App-Tests | 678 | 682 |
| `npm test` mit `mapping-check` | ok | ok, 1 822 Referenzen, 0 Probleme |
| `npm run design` | ok | ok |
| Playwright `test:next` / `standalone` | 410 + 4 beim ersten Lauf in frischem Worktree | 418 + 4 am Endstand, 0 rot |
| Coverage Wurzel Zeilen / Funktionen | 85,04 % / 83,83 % | 85,52 % / 84,28 % |
| Coverage App Zeilen / Funktionen | 74,81 % / 73,75 % | 75,15 % / 74,21 % |

- Die drei roten Tests sind die von `companion-ipc/tests/pipe_windows.rs`. Sie scheitern, solange Build 50
  läuft, weil der Pipe-Name belegt ist. Im Gate der Welle A, als die App nicht lief, bestanden sie.
- Der erste Playwright-Lauf in einem frischen Worktree legt die Windows-Bilder an und meldet dabei acht Tests
  als rot. Die Läufe danach vergleichen gegen diese Bilder: nach Welle A 418, nach Welle C mit den Spec-Helfern 418.
- Coverage wurde vor den Review-Korrekturen gemessen.

## Was die Gates und das Review gefunden haben

- Rund 60 Kompilier- und Lint-Fehler nach den drei Wellen (die Worker durften nicht bauen), alle behoben.
- Drei Änderungen an Tests, die falsch waren (eine Erwartung von 8100 auf 8000 gedreht, ein „No-op“-`replace`
  entfernt, das keiner war, ein neuer Test mit falscher Annahme), zurückgenommen.
- Next-Buy-Panel 2 px höher nach einer „einmal messen“-Vereinfachung: Datei zurückgesetzt.
- Zahnrad-Icon der Tab-Leiste beim Abtippen beschädigt, 49 Pixel Abweichung auf fünf Screenshots: behoben.
- Review Overlay: Selbst-Deadlock bei fehlgeschlagenem Schreibauftrag, entfernter Lesepfad für
  `overlayBackground_v1` (widersprach einer festgehaltenen Entscheidung), abgeschwächte Assertion.
- Review Backend: `context.population` war zum Zahlenwert geworden; Provider hätten sich keine Abschnitte mehr
  geliehen. Zurückgenommen, mit Test.
- Review Core: JADE-Korrektur löste eine neue Empfehlungsanfrage aus; auf Namen und Icons begrenzt.
- Review App: Pet-Karte im Suchindex und drei CSS-Korrekturen änderten einen Spec-Text und zwei eingefrorene
  Screenshots; zurückgenommen.

## Offene Punkte

1. **Abnahme im Spiel.** Item-Diff (jetzt mit zwei weiteren Korrekturen in der Erkennung), Skills- und
   Wards-Panel, Ladebildschirm mit Vorsaison-Rang, Overlay-Fenster nach dem Umbau der Probe.
2. **Belegt, nicht umgesetzt, weil sichtbar:** Schriftfamilie der Gold-Ziffern und des Wards-Panels
   (`--font-mono` laut Vorlage, das Overlay nimmt JetBrains Mono); Pet-Karte fehlt im Suchindex der
   Einstellungen; Trennlinien im Item-Diff-Vorschaubild sind unsichtbar (`.preview-muted` ohne Regel);
   `--bg3` und `--bg-card` sind nicht definiert. Jede dieser Korrekturen braucht neue Referenzbilder.
3. **Shell-Fenster-Schicht:** `OverlaySwitch`, `LoadscreenSwitch`, `NoShellWindow` und `NoWindow` existieren
   noch. Der Rest braucht Signaturänderungen in `loadscreen_manager.rs`, `overlay_window.rs`, `startup.rs` und
   `companion-win`.
4. **Rund 45 belegte Fehler ohne Korrektur**, zum Beispiel: `hotkey_target_active` wird nie gesetzt;
   manuelles Next-Buy-Ziel umgeht die Besitzprüfung; `hold_config_for` in `prefs.rs` ohne die
   Item-Diff-Ausnahme; `accept()` zählt einen verschwundenen Client doppelt; Riot-Backfill meldet Fehler als
   „aktuell“; Trends-Zweig für Rift cached leere Antworten; fester Temp-Dateiname in `write_cached`;
   Phase-Abruf im LCU-Client ohne Statusprüfung (prüfpflichtige Datei); Schreib-Queue meldet fremde Fehler
   (`flush_errors_since`); Standalone-Datei liefert die alte Empfehlungsform. Alle stehen mit Auslöser in den
   Berichten `r2/reports/*.md` unter „Bugs“.
5. **Nicht erreichte dateiübergreifende Findings:** vor allem Zusammenlegungen und Test-API-Gating in
   `companion-core` (250 Zeilen) und `companion-app` (173).
6. **Belege für Stiefel:** 3005, 3008 und 3175 sind über die Rezeptliste eines Stiefel-Items belegt, nicht über
   ein eigenes Tag. Acht IDs bleiben für Blitz draußen, bis ein voller Item-Katalog vorliegt.
7. **Kleine Verhaltensänderungen außerhalb der Liste**, vom Review als vertretbar eingestuft:
   `launch-latest.ps1` wirft bei unlesbarem Manifest statt 0.2.0 anzunehmen; `gates.sh` ignoriert dieselben
   drei Advisories wie `deny.toml`; der Cache-Schlüssel `auto:v3:ddg` wird nicht mehr gelesen; das DOM verliert
   ungelesene Attribute (`data-data-state`, `data-team-id` und weitere).
8. **Linux-CI** unverändert offen.

## Ablage

Tickets, Urteile je Zeile, Berichte und Reviews liegen unter `.scratch/cleanup-audit/r2/`.
