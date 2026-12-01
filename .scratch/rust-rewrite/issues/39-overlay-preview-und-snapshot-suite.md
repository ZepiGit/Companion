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

CHANGELOG-Zeile: - **Native overlay previews (Ticket 39):** `companion-overlay --preview <scenario>` replays the browser fixture on the first rendered frame, including all ten player tracks for `loadscreen`. The frozen preview measures evidence expiry from that frame. Augment, relic and jungle tracker startup replies share the event stream in wire order; an unanswered request times out without closing the connection. The native suite checks 24 preview scenarios, preserves 46 snapshots, and documents how 92 legacy overlay cases are covered.

### Was gebaut wurde

**Schritt 1 — Szenario-Suite (`crates/companion-overlay/tests/scenarios.rs`).** Das Makro behält 46 Snapshots für 23 Szenarien bei 1920×1080 und 2560×1440. Ein weiterer Test vergleicht den tatsächlich ersten Frame aller 24 aufgezeichneten Szenarien einschließlich `loadscreen`. Der Harness baut die App über `preview::preview_app_at`, rückt die gemeinsame Uhr vor dem ersten Frame um 2 s vor und setzt den Fensterursprung auf (0, 0) wie das `innerPosition` des Mocks. Die Snapshot-Fälle prüfen:
- kein Panic über drei Frames;
- **die gemalten Flächen = die Flächen der echten Seite**: neues `OverlayApp::painted()` (Host-IDs aus `overlay.html`: `panel`, `skills`, `itemdiff`, `wards`, `timers`, `jungler`, `jungle-route`, `minimap-timers`, `inhibitor-timers`, `aram-heal-timers`, `jungler-heatmap`, `jungle-route-minimap`, `augment-badges`, dazu `loadscreen`) gegen `visible` aus `preview-runtime.json`; bei Ladebildschirmen zusätzlich die Spurenzahl (10 bei `loading-live`, 0 bei `loading-roster`/`loading-ended`);
- den Snapshot `scenario_<szenario>_<w>x<h>.png`.

Begleittests: `every_overlay_scenario_is_painted_and_recorded` (Makroliste = Szenarioordner = Runtime), `the_round_of_the_runtime_is_the_round_of_the_scenario_file`, `the_preview_answers_routes_like_the_mock`, `only_the_route_scenarios_seed_the_route_opt_in`, `the_w2_rounds_carry_a_numeric_map_and_an_observation_of_their_moment`.

**Das Orakel dazu (`tools/oracle/export-preview-runtime.mjs`).** Lädt je Szenario `tools/preview/fixtures.js` und `mock-bootstrap.js` unverändert in jsdom (Uhren und Timer gefälscht, `fetch` auf `ui/tests/fixtures`, Canvas/Sprache gestubbt), liest `storage_initialize` und `get_overlay_control`, zeichnet die erste Ereignisrunde des Mocks auf (die Funktions-Payloads, die in `scenarios/*.json` `null` sind: Tracker, Relikte, frische `observedAtUnixMs`), bootet dann die echte Overlay-Kette aus `ui/storage.js` (bzw. die Loadscreen-Kette) über diesen Mock und hält fest, welche Hosts sichtbar sind. Wanduhr 1,8e12 statt der Orakel-Uhr 1,7e12, weil die Fixtures ihre „veraltete" Evidenz genau auf 1,7e12 datieren. Ausgabe: `crates/companion-core/tests/fixtures/preview-runtime.json` (24 Szenarien, `staticMeta`, `jungleRoutes`, `wallClockMs`) und eine byte-gleiche Kopie von `item-db-preview-16.18.1.json`. `--check` lief zweimal stabil; im `js`-Gate über `oracle:check`.

**`--preview`.** Die App lädt den Katalog beim Aufbau, spielt die erste Ereignisrunde jedoch erst beim Zeichnen. Dort beginnen beide Uhren gemeinsam; die Wanduhr verwendet bei einer Aufzeichnung `wallClockMs` als Basis. `loadscreen` zeichnet zehn Spuren im Vorschaufenster, auch mit der einzelnen Szenariodatei ohne Runtime-Export. Die anderen Datei-Fallbacks behalten ihr bisheriges Verhalten.

**Befund aus der Suite: Platzhalter `panel:panel`.** Die Shell malte für `Panel::Live` seit Ticket 26 den Platzhalter `panel:panel` oben links in jedes Spielbild; die Seite hat dafür keinen Host. Die Schleife ist entfernt; `move_mode_filled`/`move_mode_empty` sind deshalb neu aufgenommen (Sichtvergleich: einziger Unterschied ist das verschwundene Label).

**Schritt 2 — Integrationsfälle (`tests/integration.rs`, 5 Tests).** Boot-Teilordnung: `the_start_asks_the_host_in_the_order_the_page_boots` prüft `storage_initialize`, `get_overlay_control` und `replay_runtime_snapshot` in dieser Reihenfolge, danach die drei Consumer-Abrufe als ungeordnete Menge. Das Abschlusssignal sind ihre Antworten im Ereignisstrom. Zusammenspiel der Panels: `one_inhibitor_kill_stands_on_the_layer_and_the_timeline_and_its_switch_takes_both` (Ebenen-Label = Zeitachsenzeile, `inhibitors_v1` nimmt beide und lässt die Drachenzeile). Master-Schalter aus: `the_master_switch_takes_every_surface_and_gives_them_back_with_their_evidence`, `after_the_master_switch_the_plates_wait_for_a_new_generation`, `the_master_switch_takes_the_loadscreen_tracks_and_gives_them_back`.

**Schritt 3 — `docs/OVERLAY_TESTS.md`.** Das Inventar zählt **92 alte Testfälle und 92 Tabellenzeilen**, einschließlich zehn Augment-Quell-/Layout-Fällen, je einem Route-Bootfall pro Seite und dem HTML-Axe-Fall für Overlay und Loadscreen. Die Hauptfenster-Erwartung von Axe bleibt bestehen. `--check` vergleicht die Liste der Runner mit der Tabelle und prüft, ob die genannten Testfunktionen und Playwright-Titel existieren; die fachlichen Erwartungen prüfen die jeweils zugeordneten Tests.

**Schritt 4 — Hydration beim Start.** Prüfung je Strom, den ein Panel liest:

| Strom | Panels | Webview-Overlay beim Start | Nativ vorher | Nativ jetzt | Test „Start nach der letzten Veröffentlichung" |
|---|---|---|---|---|---|
| `app-storage-changed` (Prefs) | alle | `storage_initialize` nach dem Abonnieren (ui/storage.js:179-186) | `storage_initialize` (backend_pipe.rs) | unverändert | `hydration.rs::the_storage_written_before_the_start_reaches_the_store_without_an_event` |
| `overlay-control` | alle (Master) | `get_overlay_control` nach `listen` (ui/overlay-control.js:55) | `get_overlay_control`, Revisionsregel | unverändert | `hydration.rs::a_master_switch_set_before_the_start_is_known_without_an_event` |
| `locale` | Item-Katalog | Host-Replay (`replay_runtime_snapshot` der Loadscreen-Seite, host.rs:383-404), Katalog lädt beim Start | Replay + `CatalogSync::request(None)` beim Start | unverändert | `hydration.rs::the_client_language_set_before_the_start_is_replayed` |
| `loading-screen` | Ladebildschirm | `replay_runtime_snapshot` nach `listen` (ui/loadscreen.js:182-183) | Replay (`replay_loading_screen`) | unverändert | `hydration.rs::a_loading_screen_running_before_the_start_is_replayed_and_laid_out` |
| `jungle-tracker` | Jungler-Karte, Heatmap, Callouts | `get_jungle_tracker_snapshot` nach `subscribe` (ui/jungle-tracker.js:495-500) | `hydration.rs` (Ticket 35) | unverändert, jetzt über `connect_consumers` | `panel_jungler.rs::a_game_that_is_already_running_shows_its_card_without_a_later_publication`, `jungler_hydration.rs` |
| `augment-selection` | Augment-Badges | `get_augment_selection_snapshot` nach `listen`, Antwort mit Transportalter (ui/overlay.js:901-904, ui/augment-selection.js:266-277) | **fehlte** (kein Replay) | **neu**: `Snapshot::Augments`, Transportalter in Controller und Gate-Fristen | `hydration.rs::an_offer_open_before_the_start_shows_its_plates_without_a_new_publication`, `::the_time_the_augment_call_took_is_taken_off_the_life_of_its_answer`, `::an_augment_event_before_the_answer_is_taken_and_the_answer_is_its_repeat`, `::an_augment_answer_before_the_event_is_taken_with_its_transport_age` |
| `relic-timers` | Heilrelikte | `get_relic_timers_snapshot` nach `listen` und bei jeder `relicTracker_v1`-Änderung, nur die jüngste Antwort (ui/overlay.js:789, 1030-1046) | **fehlte** (kein Replay) | **neu**: `Snapshot::Relics(n)`, Annahme wie das Ereignis (Highwater), Minimap-Render danach | `hydration.rs::heal_numbers_counting_before_the_start_show_without_a_new_publication`, `::a_relic_switch_change_asks_again_and_only_the_newest_answer_counts`, `::a_relic_event_queued_before_an_older_answer_stays`, `::a_relic_event_before_the_answer_of_its_revision_is_the_one_held`, `::a_relic_answer_before_the_event_of_its_revision_is_the_one_held` |
| `live`, `move-mode`, `global-key` | Panels, Shell, Hold | kein Getter, nur `listen` | nur Ereignisse | unverändert (die Seite hydriert nicht) | — |

Umsetzung (Stand nach Review-Runde 1, siehe unten): `hydration.rs` hat `Snapshot`, `Call` (Tracker oder Schnappschuss), `OpenCalls` und `send` (geordnete Anfrage der Sitzung); `app::commit_call`; `OverlayState::connect_augments`/`connect_relics`/`take_snapshot_requests`/`commit_snapshot`/`augment_transport`; `app::connect_consumers` (Tracker, Augments, Relikte in der Reihenfolge der Seite) und `app::commit_snapshot`; `Shell::fetch_snapshot` (Standard: nichts); `main.rs` ruft `connect_consumers` nach dem Nehmen der Ströme; Ereignisse und Antworten kommen aus einem Zweig, `EventStream::next_ordered`. Ein fehlgeschlagener Relikt-Abruf lässt den Zustand unbekannt, ein fehlgeschlagener Augment-Abruf zeichnet einmal, solange nichts bekannt ist (`catch { if (!current) emit(); }`).

**Schritt 5 — README.** Abschnitt „Natives Overlay (Beta)": Aktivierung über `COMPANION_OVERLAY=native` oder `overlayRenderer_v1 = native` (Neustart), was beim Start geholt wird, Hinweis „Live-Abnahme im Spiel steht aus", `--preview`/`--fixtures`. `docs/LIVE_SUITE.md` verweist auf `OVERLAY_TESTS.md` und die Szenario-Suite.

### Mutationsproben (je eine Stelle, danach per `cmp` zurückgesetzt)

| Mutation | Rot |
|---|---|
| Wards-Panel aus der Shell-Schleife genommen (`Panel::MOVABLE` ohne `Wards`) | `scenarios.rs::overlay_w2_wards::at_1920x1080`, `::at_2560x1440` (`left: {"itemdiff","panel"}`, `right: {…,"wards"}`) |
| Gate bleibt, aber der Malaufruf der Wards fehlt | dieselben zwei, Snapshot (44 137 Pixel) |
| `connect_consumers` ohne `connect_augments` | `hydration.rs::an_offer_open_before_the_start_shows_its_plates_without_a_new_publication` |
| Transportalter der Augment-Antwort 0 (in Runde 1 wiederholt) | `::the_time_the_augment_call_took_is_taken_off_the_life_of_its_answer`, `::an_augment_answer_before_the_event_is_taken_with_its_transport_age` |
| `relicTracker_v1`-Änderung fragt nicht erneut | `::a_relic_switch_change_asks_again_and_only_the_newest_answer_counts` |
| Antwort eines überholten Relikt-Abrufs zählt | dieselbe |
| (Runde 0) `settle_hydrated` bucht die Antwort vor den eingereihten Ereignissen | damals `::an_augment_event_queued_before_…`; die Funktion gibt es seit Runde 1 nicht mehr, siehe Proben der Runde 1 |
| Tabelle: Testname verfälscht / eine Zeile gelöscht | `overlay-test-inventory --check`: „has no fn …" bzw. „has 0 row(s), the runners report 1" |

### Gates (Worktree-Wurzel, Endstand)

- `scripts/gates.sh rust` Exit 0: fmt, clippy `-D warnings`, 2566 Tests der neutralen Crates und von `companion-app`, 0 fehlgeschlagen. `companion-overlay` allein 885 Tests, zweimal hintereinander grün ohne `UPDATE_SNAPSHOTS` (Snapshots stabil).
- `scripts/gates.sh win` Exit 0 (Cross-Clippy baut die geänderte `main.rs`: `connect_consumers`, Antwortzweig, `fetch_snapshot`, `--preview` mit Runtime).
- `scripts/gates.sh js` Exit 0: 720/720, `check:js` über 165 Dateien inkl. der zwei neuen Skripte, `oracle:check` inkl. `export-preview-runtime ok (23 scenarios)` und `overlay-test-inventory ok (79 old cases, 79 rows)`.
- `scripts/gates.sh live` (`VITE_PORT=6239`) Exit 1: HMR-Smoke grün, Playwright 171/183. Rot: 8 Screenshot-Fälle ohne `-chromium-linux.png`-Baseline (die Baselines sind `win32`; champ-detail:63, preview 15/267/365/443/456, settings-previews:29 ×2), `settings-previews.spec.js:315` (30-s-Timeout, lastempfindlich, Ticket 74), `overlay-w2.spec.js:28` (im Einzellauf grün), `jungle-pulse.spec.js:29` und `:46` (auch im Einzellauf rot). Nichts davon hängt an diesem Ticket: der Diff berührt weder `ui/`, `tools/preview/`, `tests/preview/` noch die Vite-/Playwright-Konfiguration (`git diff --stat` dort leer), und `jungle-pulse.spec.js` scheitert auf dem unveränderten Basis-Commit `86121ce` genauso (per `git stash` geprüft: 2 rot, 1 grün). Für einen grünen `live`-Lauf braucht es den Windows-Runner (win32-Baselines) und eine Klärung von `jungle-pulse` gegen das Chromium dieser VM (`animationName` des `::after` kommt leer zurück). Laufartefakte (`*-chromium-linux.png`, `test-results/`) sind gelöscht.

### Abweichungen

1. Dateien über „Ändere/Erzeuge" hinaus: `crates/companion-overlay/src/{app,store,hydration,preview,main}.rs` (Flächen-Probe, Platzhalter entfernt, Hydration, Vorschau-Runtime), `tests/{hydration,integration}.rs`, `tests/common/wire_host.rs` (Host auf der Leitung), `crates/companion-ipc/src/protocol/{session,mod}.rs` und `tests/protocol.rs` (geordnete Antworten, Runde 1), `tests/panel_augment_badges.rs` (Runde 1), `tests/move_mode_shell.rs` (nur ein Kommentar, der den Platzhalter nannte) und dessen zwei Snapshots, `tools/oracle/{export-preview-runtime,overlay-test-inventory}.mjs`, `package.json` (beide Skripte in `oracle`/`oracle:check`), `crates/companion-core/tests/fixtures/{preview-runtime.json,item-db-preview-16.18.1.json}`. Keine neue Dependency. `CHANGELOG.md` und `STATE.md` unberührt (Zeile oben).
2. Die Tabelle kennt neben „entfällt mit dem Webview" die Kategorie „Hauptfenster" für Fälle der Overlay-Dateien, die das Hauptfenster prüfen; sie sind keine Webview-Eigenheiten und werden deshalb nicht als „entfällt" geführt.
3. Advisor (Opus), `accept-documented`: `--preview` entspricht der Browser-Vorschau mit `&liveFrozen` bzw. `&jungleFrozen`. Die 1-s-Ticks des Mocks sind keine Produktlogik; gegenüber der normalen Browser-Vorschau betrifft das nur `ingame-jungle-route`, `ingame-jungle-route-red` und `ingame-jungler`. Die erste Runde und beide Uhren beginnen im ersten gezeichneten Frame. Ab dort gelten 1,2 s für die Live-Evidenz und 3,5 s für die Heatmap. Das laufende Verhalten bleibt durch `ticks-keep-the-path-and-never-refetch` sowie `the_route_leaves_with_its_evidence_and_returns_with_the_next_tick` in `panel_jungle_route.rs` abgedeckt.
4. Die Szenario-Tests prüfen bei 2560×1440 dieselbe Flächenmenge wie die bei 1920×1080 aufgezeichnete Seite (das Orakel misst die Seite bei 1920×1080).
5. Der Boot-Test pinnt die auf der Leitung garantierte Teilordnung: Storage, Master-Schalter und Runtime-Replay zuerst, dann die drei Consumer-Abrufe bei offenem Ereignisstrom. Die Getter laufen auf eigenen Tasks; der Test wartet auf ihre drei echten geordneten Antworten und vergleicht danach ihren Inhalt ohne Annahme über die Reihenfolge untereinander.

### Offen bis Push

- Windows-Laufzeit der neuen Abrufe (`get_augment_selection_snapshot`, `get_relic_timers_snapshot` über die Pipe, Antwortzweig der Ereignisschleife): nur per Cross-Clippy gebaut; die Reihenfolgeregel selbst läuft unter Linux über eine echte `ClientSession`.
- `companion-overlay --preview <szenario>` als Fenster unter Windows ansehen (hier nur die Bibliothekswege im Test; die VM hat kein Display).
- Die Szenario-Snapshots sind Lavapipe-Bilder von Linux.
- Echte Win32-Klickdurchlässigkeit der Augment-Platten bei den geprüften Größen, DPI-Stufen und verschobenem Client. Der Linux-Harness belegt nur, dass die native Ansicht keine interaktiven AccessKit-Rollen anbietet.
- Live-Abnahme des nativen Overlays in einer echten Partie (README).
- Ein Dioxus-Test für den Timer-Modus-Einstieg der Einstellungen fehlt (Zeile in `OVERLAY_TESTS.md`; jetzt Schritt 7 in Ticket 63), ebenso der Statuskarten-Puls des Hauptfensters (Schritt 5 in Ticket 56).

### Korrekturen nach Review-Runde 2

- Die Antwortfrist beginnt nach dem erfolgreichen Schreiben. Antwort und Frist konkurrieren um dieselbe Request-ID; der Reader liefert den Gewinner einmal auf der Ereignis-Queue. Die Probe ohne Frist scheiterte (`/tmp/t39-ipc-red4.log`), mit Frist bestand sie (`/tmp/t39-ipc-margin.log`, 1/1, `EXIT=0`): fehlende Antwort läuft ab, späte Antwort bleibt folgenlos, Ereignisse und ein Folgeabruf kommen weiter an.
- Der erste Frame aller 24 aufgezeichneten Vorschauen entspricht der Browser-Referenz. Die Blue- und Red-Route und ihr Minimap-Pfad sind nach 1,0 s noch sichtbar, nach 1,5 s verschwunden. Das exakte Szenario `loadscreen` zeichnet im ersten Frame zehn Spieler-Spuren, auch ohne Runtime-Export. Pro Seite trägt die einzige Route-Anfrage den lokalen Lee Sin und die korrekte Seite; der Test prüft auch Camp-Folge und Live-Payload. `/tmp/t39-r3-frame-boot-retry.log`, `EXIT=0`: Route 1/1, Szenario-Verträge 7/7, Integration einschließlich Boot-Teilordnung 5/5. Die 46 Snapshot-Fälle sind Teil des Rust-Gates.
- Gegenprobe zum ersten Frame: Die Vorschau spielte die Runde wie vor der Korrektur schon beim Aufbau ab. Der einzelne Test scheiterte bei `ingame-jungle-route: the route is on the first frame` (`/tmp/t39-r3-first-frame-proof/early.log`, `EXIT=101`). Nach byte-identischer Wiederherstellung und erneutem Aufbau bestand er (`restored.log`, 1/1, `EXIT=0`).
- Die Augment-Suite bestand alle 50 Fälle ohne Snapshots (`/tmp/t39-r3-badges-final.log`, `EXIT=0`): Custom Mayhem mit Queue 3270, isoliert ungültige Bewertung, fehlende Population und falscher Patch, numerische Tier-Farbe, drei DPI-/Client-Paare mit Versatz, Pickrate in en/de/es/ko, langer Name mit Ellipse bei 1× und vier kleine Clients ohne interaktive AccessKit-Rollen.
- Die zwei Responsive-Loops laufen als 24 einzeln gezählte Route-/Viewport-Fälle mit denselben Assertions (`/tmp/t39-responsive-fix.log`, 24/24, `EXIT=0`). Damit hängt kein Fall mehr von zehn früheren Navigationsschritten im selben Test ab.
- Der erste Windows-Cross-Clippy-Lauf stoppte an `reader_task` mit acht Parametern. Der Reader übernimmt seine Queue-Endpunkte jetzt in einem privaten Bündel; die Deadline-Arbitrierung und die Wire-Reihenfolge bleiben unverändert. Der folgende Rust-Lauf stoppte an einer überflüssigen Lebensdauer im Augment-Testhelfer; die Signatur verwendet jetzt Elision, der Test bleibt unverändert. `win` danach `EXIT=0` (`/tmp/t39-gate-win.log`): Cross-Clippy für Workspace und App. Das prüft die Windows-Laufzeit nicht. `fmt` und `rust` danach `EXIT=0` (`/tmp/t39-gate-{fmt,rust}.log`): 2589 bestandene Tests, 0 Fehler.
- `js` (`/tmp/t39-gate-js.log`, `EXIT=0`): 720/720 Tests, `export-preview-runtime` mit 24 Szenarien und `overlay-test-inventory` mit **92 alten Fällen und 92 zugeordneten Zeilen** auf dem korrigierten Stand. Nach Runde 3 sind es 94 Fälle und 94 Zeilen.

### Korrekturen nach Review-Runde 3

Advisor (Opus), `accept-documented` (R3-Befund 3): Sind Antwort und abgelaufene Frist zugleich bereit, entscheidet die Lesereihenfolge des Readers. Beide Zweige entfernen die ID unter demselben Lock, daher genau ein Ergebnis je ID in Leitungsreihenfolge. Bei voller Event-Queue sieht der Reader nicht, wann eine gepufferte Antwort eintraf; eine Regel „Fristzeitpunkt gewinnt“ würde rechtzeitige, nur spät gelesene Antworten zu Timeouts machen. Beide Ausgänge sind behandelt (Timeout → Retry, späte Antwort folgenlos); das JS kennt keine Frist; der Fall setzt ≥ 5 s Verbraucherstau voraus.

- Befund 1: die Vorschau pinnt ihren Ursprung und öffnet das Fenster in der aufgezeichneten Client-Größe. Der Harness setzt den Ursprung nicht mehr selbst.
- Befund 2: die zwei Datenverträge aus `runtime-contract.spec.js` stehen in der Tabelle. Die rote Route hat dieselbe volle Form und dieselbe Kopientrennung wie die blaue. Die Zählung ist 94/94.
- Befund 4: der Pickrate-Test prüft zusätzlich, dass Label und Wert innerhalb des gemalten Clips liegen.
- Befund 5: `tokio` `test-util` hängt nur noch an der Dev-Abhängigkeit von `companion-ipc`.
- `live` (`/tmp/t39-gate-live.log`): HMR grün; Playwright **195/205**, `EXIT=1`, keine Fehler außerhalb der dokumentierten Baseline. Sieben fehlende Linux-Baselines (`champ-detail:63`, `preview:15/267/365/443/456`, `settings-previews:29` bei 1080); Timeouts in `settings-previews:29` bei 1568 und `:315`; bekannte verspätete Ausblendung der Augment-Platten in `preview:621`. Die sieben neu erzeugten ungetrackten Screenshots wurden entfernt.

### Review-Runde 1

**1. `jungle-pulse.spec.js:29` und `:46` — Umgebung (Timing), kein Defekt in `ui/`.** Belege:
- Eigenständige Chromium-Probe auf `overlay.html?preview=ingame-jungler&jungle=mia&pet=off`: `jungle-tracker.css` ist geladen (40 Regeln, darunter `.ov-jungler--danger::after`, `@keyframes jungle-pulse` und die `prefers-reduced-motion`-Regel), `matchMedia("(prefers-reduced-motion: reduce)")` ist `false`, kein `.no-anim`, `getComputedStyle(el, "::after").animationName === "jungle-pulse"`, `document.getAnimations()` zeigt `jungle-pulse` auf `::after`.
- Diagnose-Spec in der Fixture der Suite (danach gelöscht), alle 50 ms: über `locator.evaluate` kommen `animationName` und `opacity` genau dann leer (`""`) zurück, wenn der Knoten schon `isConnected === false` ist (z. B. bei 943, 1139 und 2122 ms); verbundene Knoten liefern immer `jungle-pulse`. Im Seitenkontext über `document.querySelector` gemessen ist es durchgehend `jungle-pulse`. Ein `MutationObserver` auf `#jungler` zeigt `childList`-Neuaufbauten etwa alle 470–530 ms (`renderJungle` baut die Kinder der Karte neu, so gewollt).
- Mechanismus: `pulse()` der Spec löst den Locator auf, die Seite ersetzt die Karte dazwischen, und `getComputedStyle` auf einem gelösten Element liefert leere Werte. Unter VM-Last (Load 7–8) trifft das öfter.
- Bisect: temporärer Worktree unter `/tmp` auf dem Basis-Commit `25e1064` (Ticket 02; Playwright 1.62.1 wie HEAD), drei Läufe: 3 rot / `:29` und `:46` grün, `:57` rot / `:29` rot, `:46` grün, `:57` rot; dort zeigte die Diagnose-Spec ebenfalls gelöste Proben. Auf HEAD drei Läufe: alle grün / `:29` und `:46` rot / alle rot. Die Geschichte von `ui/jungle-tracker.css`, `ui/jungle-tracker.js` und der Spec enthält keinen Übergang „grün → rot"; der Fall war schon immer zeitabhängig. Im `live`-Lauf dieser Runde waren alle drei grün.
- Vorschlag für `baseline.md` (nicht eingetragen): `tests/preview/jungle-pulse.spec.js:29:5` und `:46:5` — flaky, Timing-Rennen: `pulse()` liest `getComputedStyle(el, "::after")` per `locator.evaluate` an einem Knoten, den das Jungler-Rendering der Seite etwa alle 0,5 s ersetzt; ein gelöster Knoten liefert `""`. Auch auf `25e1064` reproduziert (wechselnd grün/rot); im Seitenkontext gemessen immer `jungle-pulse`. Kein Defekt in `ui/`. Eine Testkorrektur ohne Abschwächung wäre, den Knoten innerhalb eines `page.evaluate` frisch zu holen oder mit `expect.poll` zu lesen.

**2. Reihenfolge von Antwort und Ereignissen an der Transportgrenze.** Statt Sequenznummern laufen die Antworten der Schnappschuss-Abrufe jetzt selbst durch die Ereigniswarteschlange der Sitzung: `ClientSession::reserve_ordered` (synchron, merkt die ID vor) und `send_ordered`; der Reader-Task legt eine Antwort mit vorgemerkter ID als `Queued::Response` in dieselbe `mpsc`-Warteschlange wie die Ereignisse, genau an der Stelle, an der er sie liest. `EventStream::next_ordered` liefert `Ordered::Event` oder `Ordered::Response` in Leitungsreihenfolge; als reiner `Stream` liefert er weiter nur Ereignisse und hebt solche Antworten für später auf; ein normales `invoke` bleibt beim Oneshot. Warum nicht Sequenznummern: Die Antwort käme weiter über einen eigenen Kanal, und die Schleife könnte Ereignisse hinter der Antwort verarbeiten, bevor die Antwort ihren Kanal erreicht; mit einer einzigen Warteschlange gibt es diese Lücke nicht. `hydration.rs` ist dafür neu geschnitten (`Call`, `OpenCalls`, `send`; `settle`/`settle_hydrated`/`drain` entfallen), `app::commit_call`, `main.rs` hat einen einzigen Zweig `events.next_ordered()`. `wire_host.rs` kann Ereignisse vor und hinter die Antwort skripten (`after`, `then`, `and_hang_up`), `play_queue` spielt die Warteschlange wie die Pipe-Schleife.
Tests in beiden Reihenfolgen je Strom: Augments `hydration.rs::an_augment_event_before_the_answer_is_taken_and_the_answer_is_its_repeat` (Ereignis angenommen, Transportalter 0: sichtbar bei +1199 ms, weg bei +1200 ms, im Controller und gemalt) und `::an_augment_answer_before_the_event_is_taken_with_its_transport_age` (Antwort angenommen mit 300 ms Transportalter: sichtbar bei +899, weg bei +900; das gleiche Ereignis dahinter ist eine Wiederholung). Relikte `::a_relic_event_before_the_answer_of_its_revision_is_the_one_held` / `::a_relic_answer_before_the_event_of_its_revision_is_the_one_held` (gehaltener Spawn 400 bzw. 300, Empfangszeit = Ankunft). Tracker `jungler_hydration.rs::an_event_queued_before_the_answer_gives_the_frame_its_receipt` / `::an_answer_before_the_event_of_its_revision_keeps_the_frame_without_its_receipt`. Sitzung: `crates/companion-ipc/tests/protocol.rs::an_ordered_response_arrives_between_the_events_it_was_sent_between`, `::a_plain_reader_keeps_an_ordered_response_for_later`, `::a_plain_invoke_is_answered_to_its_waiter_not_into_the_stream`.

**3. Kleine Clients der Augment-Plaketten.** `panel_augment_badges.rs`: `a_1080_by_720_window_at_1_25_keeps_three_whole_plates_apart_inside_the_client_in_{english,german}` und `a_1568_by_1029_window_at_1_5_…_in_{english,german}`. Je Fall: Client `round(inner × DPR)` (1350×900 bzw. 2352×1544), Capture 1920×1080, Erwartung nach der Formel `augmentExpected` der Spec im Test nachgerechnet (nicht aus dem Modell); gemalt in einem Fenster der Viewport-Größe bei diesem `pixels_per_point`; geprüft je Plakette: Breite in [minWidth−0,5, maxWidth+0,5], im Client, Oberkante ≈ descBottom − 0,2·Höhe und Höhe ≈ Formel (±0,05), in der Karte ±7,9, Unterkante ≤ min(Viewport, Client) − 8 + 0,5, zentriert ±1, Abstand zur vorigen; Texte genau `S/B/A`, `Blitz · For Ahri`/`Blitz · Für Ahri`, `Pick Rate 9.59%`/`Pickrate 9.59%`, `General`/`Allgemein`, `Blitz`, keiner elidiert, rechts im Inhaltskasten (`textFits`: +1 wie `scrollWidth ≤ clientWidth + 1`), Tier-Schrift = tierFont; zusätzlich die Shell (`Rig`) bei derselben Fenstergröße, Skala und Sprache: jede Tier-Zeile und jede Textzeile liegt in der gemalten Plakette. Zeilen 65–68 von `OVERLAY_TESTS.md` zeigen jetzt auf diese vier (neben dem Golden). Mutationsprobe: Abstand Tier → Text ×3 im Painter → alle vier rot.

**`jungle-pulse.spec.js` — das Rennen steckte im Test, nicht in `ui/`.** `pulse()` löste den Locator auf und las `getComputedStyle` erst danach; `renderJungle` ersetzt die Karte etwa alle 0,5 s, und ein schon ersetzter Knoten liefert `""`. Behoben, ohne die Erwartungen zu ändern: ein `page.evaluate` holt `.ov-jungler--danger` und liest die Styles in derselben Aufgabe. Gemessen (Chromium-Projekt der Live-Suite, `VITE_PORT=6239`, `--retries=0`):

| Lauf | :29 (bzw. :35) | :46 (bzw. :52) | :57 (bzw. :63) |
|---|---|---|---|
| geänderte Spec, `--repeat-each=20` | 20/20 grün | 20/20 grün | 20/20 grün |
| unveränderte `pulse()` aus `deaf7ed`, Wegwerf-Spec, `--repeat-each=20` | 8/20 rot | 6/20 rot | 11/20 rot |

Alle 25 roten Läufe der alten Fassung erwarteten einen Stilwert und bekamen `""` — dasselbe Rennen, auch bei `:57` (11/20, nicht eine andere Ursache). Die Zeile in `baseline.md` bleibt deshalb entfernt; der frühere Nachtrag „0 rot bei 2 × `--repeat-each=20`" war nicht belegt und ist dort durch diese Zahlen ersetzt. Im anschließenden `live`-Lauf waren alle drei Fälle grün.

**Zurückgestellte Hauptfenster-Fälle** stehen jetzt als Schritte in den Tickets: Ticket 56 Schritt 5 (`jungle-pulse.spec.js` › „main window status card shares the pulse and shows no glow under .no-anim"), Ticket 63 Schritt 7 (`minimap-timers.spec.js` › „the settings entry opens and closes only Companion timer mode").

**Mutationsproben der Runde 1** (je eine Stelle, danach aus der Sicherung zurückgeschrieben):

| Mutation | Rot |
|---|---|
| `poll_ordered` stellt eine Antwort hinter das nächste schon eingereihte Ereignis | `protocol.rs::an_ordered_response_arrives_between_the_events_it_was_sent_between`, `hydration.rs::an_augment_answer_before_the_event_is_taken_with_its_transport_age`, `::a_relic_answer_before_the_event_of_its_revision_is_the_one_held`, `jungler_hydration.rs::an_answer_before_the_event_of_its_revision_keeps_the_frame_without_its_receipt` |
| Transportalter der Augment-Antwort 0 | `::an_augment_answer_before_the_event_is_taken_with_its_transport_age`, `::the_time_the_augment_call_took_is_taken_off_the_life_of_its_answer` |
| Abstand Tier → Textblock ×3 im Plaketten-Painter | die vier Kleiner-Client-Fälle |

**Gates der Runde 1** (Worktree-Wurzel):
- `rust` Exit 0: fmt, clippy `-D warnings`, 2577 Tests, 0 fehlgeschlagen.
- `win` Exit 0 (im ersten Lauf ein `unused_mut` in der Windows-Schleife von `main.rs`, behoben).
- `js` Exit 0: 720/720, `oracle:check` inkl. `overlay-test-inventory ok (79 old cases, 79 rows)`. Nachprüfung nach der `pulse()`-Korrektur: `scripts/gates.sh js` Exit 0, wieder 720/720 und `overlay-test-inventory ok (79 old cases, 79 rows)`.
- `live` (`VITE_PORT=6239`) Exit 1: HMR-Smoke grün, Playwright 174/183; rot nur die 8 Screenshot-Fälle ohne Linux-Baseline (champ-detail:63, preview 15/267/365/443/456, settings-previews:29 ×2) und `settings-previews.spec.js:315` (Timeout unter Last). `jungle-pulse.spec.js` und die vier Kleiner-Client-Fälle von `preview.spec.js` waren grün. Artefakte gelöscht.
- Nachprüfung nach der `pulse()`-Korrektur: `scripts/gates.sh live` (`VITE_PORT=6239`) Exit 1. HMR-Smoke grün (Port 41999). Playwright 154/183, 29 rot; `jungle-pulse.spec.js:35`, `:52` und `:63` grün. Die 29 sind keine neue `pulse()`-Ursache: 26 sind Test-Timeouts (30 s, einmal 180 s bei `preview.spec.js:809`) unter der Last dieses Laufs (Platte zwischenzeitlich auf 11 GB), dazu `minimap-timers.spec.js:99` (`Cannot read properties of null (reading 'x')`), `overlay-control.spec.js:57` (`#panel` nicht verborgen) und `pet-bond.spec.js:92` (`toBeLessThan`). Davon stehen `preview.spec.js:267` und `settings-previews.spec.js:29` (×2) und `:315` schon in `baseline.md`; der Rest ist über die dort geführten Referenzroten hinaus und unter dieser Last aufgetreten, nicht durch die Spec-Änderung (die nur `pulse()` anfasst). Artefakte dieses Laufs gelöscht.
