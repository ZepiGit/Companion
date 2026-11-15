# 39 — Overlay-Preview, Snapshot-Suite und Phasenabschluss P3
Status: resolved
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

CHANGELOG-Zeile: - **Overlay-Szenario-Suite und Phasenabschluss P3 (Ticket 39):** jedes Overlay-Szenario der Browser-Vorschau (`overlay-…`, `ingame-…`, `loading-…`, 23 Stück) wird vom ganzen nativen Overlay bei 1920×1080 und 2560×1440 gemalt, auf stehenden Uhren, und muss genau die Flächen zeigen, die die echte `overlay.html` nach derselben Ereignisrunde zeigt (in jsdom aufgezeichnet von `tools/oracle/export-preview-runtime.mjs`, mit Storage, Master-Schalter, erster Mock-Runde, Routen-Antworten und Item-Katalog der Vorschau), dazu 46 Snapshots; `companion-overlay --preview <szenario>` spielt dieselbe Runde und zeigt damit jedes Szenario (vorher blieb das Fenster leer: Master-Schalter unbekannt, keine Vorschau-Speicherwerte, kein Katalog). Augment-Auswahl und Heilrelikte holen sich beim Start ihren Schnappschuss wie die Seite (`get_augment_selection_snapshot` mit Transportalter, `get_relic_timers_snapshot` auch nach jeder Änderung von `relicTracker_v1`, nur die jüngste Antwort zählt), hinter den Ereignissen, die vor der Antwort eintrafen; ein Overlay, das nach der letzten Veröffentlichung startet, zeigt also offene Augment-Karten und laufende Relikt-Zähler sofort. Der übrig gebliebene Platzhalter `panel:panel` der Live-Ebene ist aus dem Bild. `docs/OVERLAY_TESTS.md` ordnet alle 79 alten Overlay-Testfälle (mechanisch gezählt, `tools/oracle/overlay-test-inventory.mjs`, Teil von `oracle:check`) ihren nativen Tests zu; README-Abschnitt „Natives Overlay (Beta)". **Warum:** Abschluss der Overlay-Phase, Parität gegen die laufende Seite statt gegen Annahmen. **Gates:** `rust`, `win`, `js` grün; `live` 171/183 mit den bekannten umgebungsbedingten Ausfällen (siehe Ticket 39).

### Was gebaut wurde

**Schritt 1 — Szenario-Suite (`crates/companion-overlay/tests/scenarios.rs`).** Ein Makro erzeugt je Szenario zwei Tests (`<szenario>::at_1920x1080`, `::at_2560x1440`), 23 × 2 = 46, dazu fünf Begleittests (51 insgesamt). Jeder Fall baut die App über denselben Weg wie `--preview` (`preview::preview_app`), mit `PageClock` und `WallClock` als stehenden Uhren (kein `OverlayState::new()` mit echten Uhren, Befund aus Ticket 75), setzt den Fensterursprung auf (0, 0) wie das `innerPosition` des Mocks und prüft:
- kein Panic über drei Frames;
- **die gemalten Flächen = die Flächen der echten Seite**: neues `OverlayApp::painted()` (Host-IDs aus `overlay.html`: `panel`, `skills`, `itemdiff`, `wards`, `timers`, `jungler`, `jungle-route`, `minimap-timers`, `inhibitor-timers`, `aram-heal-timers`, `jungler-heatmap`, `jungle-route-minimap`, `augment-badges`, dazu `loadscreen`) gegen `visible` aus `preview-runtime.json`; bei Ladebildschirmen zusätzlich die Spurenzahl (10 bei `loading-live`, 0 bei `loading-roster`/`loading-ended`);
- den Snapshot `scenario_<szenario>_<w>x<h>.png`.

Begleittests: `every_overlay_scenario_is_painted_and_recorded` (Makroliste = Szenarioordner = Runtime), `the_round_of_the_runtime_is_the_round_of_the_scenario_file`, `the_preview_answers_routes_like_the_mock`, `only_the_route_scenarios_seed_the_route_opt_in`, `the_w2_rounds_carry_a_numeric_map_and_an_observation_of_their_moment`.

**Das Orakel dazu (`tools/oracle/export-preview-runtime.mjs`).** Lädt je Szenario `tools/preview/fixtures.js` und `mock-bootstrap.js` unverändert in jsdom (Uhren und Timer gefälscht, `fetch` auf `ui/tests/fixtures`, Canvas/Sprache gestubbt), liest `storage_initialize` und `get_overlay_control`, zeichnet die erste Ereignisrunde des Mocks auf (die Funktions-Payloads, die in `scenarios/*.json` `null` sind: Tracker, Relikte, frische `observedAtUnixMs`), bootet dann die echte Overlay-Kette aus `ui/storage.js` (bzw. die Loadscreen-Kette) über diesen Mock und hält fest, welche Hosts sichtbar sind. Wanduhr 1,8e12 statt der Orakel-Uhr 1,7e12, weil die Fixtures ihre „veraltete" Evidenz genau auf 1,7e12 datieren. Ausgabe: `crates/companion-core/tests/fixtures/preview-runtime.json` (23 Szenarien, `staticMeta`, `jungleRoutes`, `wallClockMs`) und eine byte-gleiche Kopie von `item-db-preview-16.18.1.json`. `--check` lief zweimal stabil; im `js`-Gate über `oracle:check`.

**`--preview`.** `preview::PreviewRuntime` (laden, Katalog bauen, Runde spielen, Routen beantworten) und `preview::preview_app`; `main.rs` startet die Wanduhr bei `wallClockMs` und lässt sie laufen. Ladebildschirm-Szenarien malen ihre Spuren in das Vorschaufenster (`with_inline_loadscreen`), weil es keinen Host gibt, der das Loadscreen-Viewport zeigt. Szenarien außerhalb der Runtime spielen wie bisher nur ihre Datei.

**Befund aus der Suite: Platzhalter `panel:panel`.** Die Shell malte für `Panel::Live` seit Ticket 26 den Platzhalter `panel:panel` oben links in jedes Spielbild; die Seite hat dafür keinen Host. Die Schleife ist entfernt; `move_mode_filled`/`move_mode_empty` sind deshalb neu aufgenommen (Sichtvergleich: einziger Unterschied ist das verschwundene Label).

**Schritt 2 — Integrationsfälle (`tests/integration.rs`, 5 Tests).** Boot-Reihenfolge: `the_start_asks_the_host_in_the_order_the_page_boots` (auf der Leitung: `storage_initialize`, `get_overlay_control`, `replay_runtime_snapshot`, dann `get_jungle_tracker_snapshot`, `get_augment_selection_snapshot`, `get_relic_timers_snapshot`). Zusammenspiel der Panels: `one_inhibitor_kill_stands_on_the_layer_and_the_timeline_and_its_switch_takes_both` (Ebenen-Label = Zeitachsenzeile, `inhibitors_v1` nimmt beide und lässt die Drachenzeile). Master-Schalter aus: `the_master_switch_takes_every_surface_and_gives_them_back_with_their_evidence`, `after_the_master_switch_the_plates_wait_for_a_new_generation`, `the_master_switch_takes_the_loadscreen_tracks_and_gives_them_back`.

**Schritt 3 — `docs/OVERLAY_TESTS.md`.** Alte Testfälle, mechanisch gezählt (`node tools/oracle/overlay-test-inventory.mjs`: Playwright `--list` und node:test-Lauf, Schleifen und `describe` einzeln; aus `preview.spec.js`/`responsive.spec.js` nur Fälle, die `overlay.html`/`loadscreen.html` öffnen): **79**. Zeilen in der Tabelle: **79**, keine leere Zelle; `--check` prüft Fall für Fall und zusätzlich, dass jede genannte Rust-Testfunktion und jeder genannte Playwright-Titel existiert. Aufteilung: 62 auf native Tests, 8 „entfällt mit dem Webview" (je ein Satz: Autoscale/Zoom, Begleiter-Skript, zweimal `pagehide`, dreimal Standalone-HTML, DOM-Hosts/CSS von `overlay.html`), 9 „Hauptfenster" (keine Overlay-Fälle; sieben davon nennen ihren Dioxus-Test, zwei bleiben bis Ticket 56 bzw. zum Cutover beim alten Test).

**Schritt 4 — Hydration beim Start.** Prüfung je Strom, den ein Panel liest:

| Strom | Panels | Webview-Overlay beim Start | Nativ vorher | Nativ jetzt | Test „Start nach der letzten Veröffentlichung" |
|---|---|---|---|---|---|
| `app-storage-changed` (Prefs) | alle | `storage_initialize` nach dem Abonnieren (ui/storage.js:179-186) | `storage_initialize` (backend_pipe.rs) | unverändert | `hydration.rs::the_storage_written_before_the_start_reaches_the_store_without_an_event` |
| `overlay-control` | alle (Master) | `get_overlay_control` nach `listen` (ui/overlay-control.js:55) | `get_overlay_control`, Revisionsregel | unverändert | `hydration.rs::a_master_switch_set_before_the_start_is_known_without_an_event` |
| `locale` | Item-Katalog | Host-Replay (`replay_runtime_snapshot` der Loadscreen-Seite, host.rs:383-404), Katalog lädt beim Start | Replay + `CatalogSync::request(None)` beim Start | unverändert | `hydration.rs::the_client_language_set_before_the_start_is_replayed` |
| `loading-screen` | Ladebildschirm | `replay_runtime_snapshot` nach `listen` (ui/loadscreen.js:182-183) | Replay (`replay_loading_screen`) | unverändert | `hydration.rs::a_loading_screen_running_before_the_start_is_replayed_and_laid_out` |
| `jungle-tracker` | Jungler-Karte, Heatmap, Callouts | `get_jungle_tracker_snapshot` nach `subscribe` (ui/jungle-tracker.js:495-500) | `hydration.rs` (Ticket 35) | unverändert, jetzt über `connect_consumers` | `panel_jungler.rs::a_game_that_is_already_running_shows_its_card_without_a_later_publication`, `jungler_hydration.rs` |
| `augment-selection` | Augment-Badges | `get_augment_selection_snapshot` nach `listen`, Antwort mit Transportalter (ui/overlay.js:901-904, ui/augment-selection.js:266-277) | **fehlte** (kein Replay) | **neu**: `Snapshot::Augments`, Transportalter in Controller und Gate-Fristen | `hydration.rs::an_offer_open_before_the_start_shows_its_plates_without_a_new_publication`, `::the_time_the_augment_call_took_is_taken_off_the_life_of_its_answer`, `::an_augment_event_queued_before_the_answer_is_taken_and_the_answer_is_its_repeat` |
| `relic-timers` | Heilrelikte | `get_relic_timers_snapshot` nach `listen` und bei jeder `relicTracker_v1`-Änderung, nur die jüngste Antwort (ui/overlay.js:789, 1030-1046) | **fehlte** (kein Replay) | **neu**: `Snapshot::Relics(n)`, Annahme wie das Ereignis (Highwater), Minimap-Render danach | `hydration.rs::heal_numbers_counting_before_the_start_show_without_a_new_publication`, `::a_relic_switch_change_asks_again_and_only_the_newest_answer_counts`, `::a_relic_event_queued_before_an_older_answer_stays` |
| `live`, `move-mode`, `global-key` | Panels, Shell, Hold | kein Getter, nur `listen` | nur Ereignisse | unverändert (die Seite hydriert nicht) | — |

Umsetzung: `hydration.rs` hat neben dem Tracker-Weg `Snapshot`, `fetch` und `settle_hydrated` (gemeinsames `drain`: erst alle schon eingereihten Ereignisse, dann die Antwort, wie bei `settle`); `OverlayState::connect_augments`/`connect_relics`/`take_snapshot_requests`/`commit_snapshot`/`augment_transport`; `app::connect_consumers` (Tracker, Augments, Relikte in der Reihenfolge der Seite) und `app::commit_snapshot`; `Shell::fetch_snapshot` (Standard: nichts); `main.rs` ruft `connect_consumers` nach dem Nehmen der Ströme und hat einen eigenen `select!`-Zweig für die Antworten. Ein fehlgeschlagener Relikt-Abruf lässt den Zustand unbekannt, ein fehlgeschlagener Augment-Abruf zeichnet einmal, solange nichts bekannt ist (`catch { if (!current) emit(); }`).

**Schritt 5 — README.** Abschnitt „Natives Overlay (Beta)": Aktivierung über `COMPANION_OVERLAY=native` oder `overlayRenderer_v1 = native` (Neustart), was beim Start geholt wird, Hinweis „Live-Abnahme im Spiel steht aus", `--preview`/`--fixtures`. `docs/LIVE_SUITE.md` verweist auf `OVERLAY_TESTS.md` und die Szenario-Suite.

### Mutationsproben (je eine Stelle, danach per `cmp` zurückgesetzt)

| Mutation | Rot |
|---|---|
| Wards-Panel aus der Shell-Schleife genommen (`Panel::MOVABLE` ohne `Wards`) | `scenarios.rs::overlay_w2_wards::at_1920x1080`, `::at_2560x1440` (`left: {"itemdiff","panel"}`, `right: {…,"wards"}`) |
| Gate bleibt, aber der Malaufruf der Wards fehlt | dieselben zwei, Snapshot (44 137 Pixel) |
| `connect_consumers` ohne `connect_augments` | `hydration.rs::an_offer_open_before_the_start_shows_its_plates_without_a_new_publication` |
| Transportalter der Augment-Antwort 0 | `::the_time_the_augment_call_took_is_taken_off_the_life_of_its_answer`, `::an_augment_event_queued_before_…` |
| `relicTracker_v1`-Änderung fragt nicht erneut | `::a_relic_switch_change_asks_again_and_only_the_newest_answer_counts` |
| Antwort eines überholten Relikt-Abrufs zählt | dieselbe |
| `settle_hydrated` bucht die Antwort vor den eingereihten Ereignissen | `::an_augment_event_queued_before_the_answer_is_taken_and_the_answer_is_its_repeat` |
| Tabelle: Testname verfälscht / eine Zeile gelöscht | `overlay-test-inventory --check`: „has no fn …" bzw. „has 0 row(s), the runners report 1" |

### Gates (Worktree-Wurzel, Endstand)

- `scripts/gates.sh rust` Exit 0: fmt, clippy `-D warnings`, 2566 Tests der neutralen Crates und von `companion-app`, 0 fehlgeschlagen. `companion-overlay` allein 885 Tests, zweimal hintereinander grün ohne `UPDATE_SNAPSHOTS` (Snapshots stabil).
- `scripts/gates.sh win` Exit 0 (Cross-Clippy baut die geänderte `main.rs`: `connect_consumers`, Antwortzweig, `fetch_snapshot`, `--preview` mit Runtime).
- `scripts/gates.sh js` Exit 0: 720/720, `check:js` über 165 Dateien inkl. der zwei neuen Skripte, `oracle:check` inkl. `export-preview-runtime ok (23 scenarios)` und `overlay-test-inventory ok (79 old cases, 79 rows)`.
- `scripts/gates.sh live` (`VITE_PORT=6239`) Exit 1: HMR-Smoke grün, Playwright 171/183. Rot: 8 Screenshot-Fälle ohne `-chromium-linux.png`-Baseline (die Baselines sind `win32`; champ-detail:63, preview 15/267/365/443/456, settings-previews:29 ×2), `settings-previews.spec.js:315` (30-s-Timeout, lastempfindlich, Ticket 74), `overlay-w2.spec.js:28` (im Einzellauf grün), `jungle-pulse.spec.js:29` und `:46` (auch im Einzellauf rot). Nichts davon hängt an diesem Ticket: der Diff berührt weder `ui/`, `tools/preview/`, `tests/preview/` noch die Vite-/Playwright-Konfiguration (`git diff --stat` dort leer), und `jungle-pulse.spec.js` scheitert auf dem unveränderten Basis-Commit `86121ce` genauso (per `git stash` geprüft: 2 rot, 1 grün). Für einen grünen `live`-Lauf braucht es den Windows-Runner (win32-Baselines) und eine Klärung von `jungle-pulse` gegen das Chromium dieser VM (`animationName` des `::after` kommt leer zurück). Laufartefakte (`*-chromium-linux.png`, `test-results/`) sind gelöscht.

### Abweichungen

1. Dateien über „Ändere/Erzeuge" hinaus: `crates/companion-overlay/src/{app,store,hydration,preview,main}.rs` (Flächen-Probe, Platzhalter entfernt, Hydration, Vorschau-Runtime), `tests/{hydration,integration}.rs`, `tests/common/wire_host.rs` (Host auf der Leitung), `tests/move_mode_shell.rs` (nur ein Kommentar, der den Platzhalter nannte) und dessen zwei Snapshots, `tools/oracle/{export-preview-runtime,overlay-test-inventory}.mjs`, `package.json` (beide Skripte in `oracle`/`oracle:check`), `crates/companion-core/tests/fixtures/{preview-runtime.json,item-db-preview-16.18.1.json}`. Keine neue Dependency. `CHANGELOG.md` und `STATE.md` unberührt (Zeile oben).
2. Die Tabelle kennt neben „entfällt mit dem Webview" die Kategorie „Hauptfenster" für Fälle der Overlay-Dateien, die das Hauptfenster prüfen; sie sind keine Webview-Eigenheiten und werden deshalb nicht als „entfällt" geführt.
3. `--preview` spielt die erste Runde einmal. Die 1-s-Ticks, mit denen der Mock die Jungle-Route- und Jungler-Szenarien weiterlaufen lässt, sind nicht nachgebaut; Panels mit Evidenzfrist verschwinden im Vorschaufenster nach 1,2 s (wie auf der Seite ohne Ticks).
4. Die Szenario-Tests prüfen bei 2560×1440 dieselbe Flächenmenge wie die bei 1920×1080 aufgezeichnete Seite (das Orakel misst die Seite bei 1920×1080).
5. Die Boot-Reihenfolge ist auf einer Single-Thread-Runtime gepinnt; im Binary starten die drei Schnappschuss-Abrufe aus eigenen Tasks einer Multi-Thread-Runtime, ihre Reihenfolge untereinander ist dort (wie die asynchronen `invoke` der Seite) nicht garantiert.

### Offen bis Push

- Windows-Laufzeit der neuen Abrufe (`get_augment_selection_snapshot`, `get_relic_timers_snapshot` über die Pipe, Antwortzweig der Ereignisschleife): nur per Cross-Clippy gebaut; die Reihenfolgeregel selbst läuft unter Linux über eine echte `ClientSession`.
- `companion-overlay --preview <szenario>` als Fenster unter Windows ansehen (hier nur die Bibliothekswege im Test; die VM hat kein Display).
- Die Szenario-Snapshots sind Lavapipe-Bilder von Linux.
- Live-Abnahme des nativen Overlays in einer echten Partie (README).
- Ein Dioxus-Test für den Timer-Modus-Einstieg der Einstellungen fehlt (Zeile in `OVERLAY_TESTS.md`).
