# Abschlussbericht Aufräumrunde 3

Stand 2026-12-12. Branch `cleanup/audit-r3` (Basis `5bf48fc`), Entwurfs-PR #5. Dieselben Änderungen auf
dem neuen main (`c6c4976`) liegen auf `cleanup/audit-r3-main`. Nach Michels Vorgabe vom 12.12. wird
nichts nach main gemerged.

## Vorgehen
1. Audit der ganzen Codebase in 24 Bereichen, je zwei Prüfer mit getrennten Blickwinkeln (A: von unten,
   was kann weg; B: von oben, Design und Laufzeit). Rund 1.000 Befunde.
2. Triage in vier Körbe: 1 sofort, 2 mit Sorgfalt (benannter Test zuerst), 3 Frage an Michel, 4 nicht
   jetzt. 45 Arbeitspakete (U01-U45), 61 Fragen.
3. Umsetzung je Bereich, jede Änderung am Code nachgeprüft; Grenzdateien (lcu_client.rs,
   live_client.rs, hold_keys.rs, game_config.rs, win_overlay.rs) nicht angefasst.

## Ergebnis
- Netto rund 2.400 Zeilen weniger (+4.834 / -7.258 in 288 Dateien, ohne Lockfiles).
- Umgesetzt: U01-U38, U40-U45, dazu Q-SEASON (Saison aus der Spielversion des Clients) und
  Q-LINUXCI (Linux-CI und Linux-Prüfungen in deny.toml entfernt), beide von Michel entschieden.
- Nicht umgesetzt: U39 (eine Testbinary je Crate). Das spart Linkzeit, benennt aber alle Testnamen um
  und lässt Tests mit globalem Zustand in einem Prozess laufen; lohnt eine eigene Runde mit Messung.
- Einzelne Befunde innerhalb der Pakete wurden übersprungen, wenn sie am Code nicht hielten,
  sichtbares Verhalten, eine Naht, ein Golden oder einen Snapshot geändert hätten oder einen
  Windows-Build zum Prüfen brauchten. Die Gründe stehen je Befund in den Gruppenberichten
  (Projektdateien `companion/r3/impl/*.md`).

## Commits
```
cd792e1 cleanup(r3): ipc: a null HUD value no longer loses the in-game state, an oversized reply fails only its request, shared test helpers
7698d50 cleanup(r3): backend: season labels come from the client's game version
da3e512 cleanup(r3): rust-toolchain.toml is the one place the version is written
b251c96 cleanup(r3): app: one live parse per tick, cached page assets, settings search work only for a query, 51 shadowed style.css rules, desktop errors in the log files, shared test helpers
ebd3a4b cleanup(r3): overlay: frame copies share prefs, monotonic catalog backoff, failed icons retried, duplicate tests and helpers merged, goldens parsed once
2dddbf6 cleanup(r3): core: test-only pet models and dead fields removed, exact golden counts, goldens parsed once per test binary
294bb15 cleanup(r3): tooling and CI: drop linux-core job and Linux-only deny checks, cargo audit, web-time and unused features; docs follow the moved tests
9fb3547 cleanup(r3): app: dead CSS and test-only models removed, escape bridge on use_bridge, helper copies merged, season rows kept in the stored snapshot
0a1c8b5 cleanup(r3): backend: shared bounded body reader, per-request provider cooldown, backfill errors reported, jungle constants adopted from core
8276464 cleanup(r3): preview suite: next-parity all-only, dead overlay scenarios and mock paths, valid standalone snapshots
```

## Prüfungen
- Linux (lokal, mit einem nicht eingecheckten Linux-Patch für ab_glyph und zwei cfg-Stellen):
  fmt grün; clippy der Root-Crates nur mit den 116 vorbestehenden dead-code-Fehlern in
  Windows-Dateien, mit `-A dead_code` sauber; 2.454 Root-Tests und 677 App-Tests grün; `npm test`
  grün (mapping-check 0 Probleme); `next:build` und `standalone` bauen.
- Windows-CI per workflow_dispatch auf `cleanup/audit-r3`: windows, windows-app, supply-chain grün.
- Nicht gelaufen: die Playwright-Suite der App. Der Browser-Download ist in dieser Umgebung gesperrt,
  und die CI führt die Suite nicht aus.
- `cleanup/audit-r3-main`: Root-Crates grün (2.461 Tests). Die App kompiliert dort nicht, weil main
  selbst eine Pet-API aus dem Kern nutzt, die nicht im Repo liegt (MilestonePreview, BondProgress,
  MILESTONES, milestone_by_id, milestone_rules_js, IdlePose::play_preview, Bond::progress). Zusätzlich
  fehlte auf main `scraper` im Lockfile der App; das ist auf dem Branch nachgezogen.

## Offene Punkte
- Folgeaufräumen aus den Gruppenberichten: `MOCK_ONLY` in backend contract.rs und der Eintrag
  `get_app_version` in mock-command-args.json; docs/mapping/next-parity.md und docs/APP_TESTS.md
  nennen gelöschte next-parity-Tests; Kommentare in panel_wards.rs/panel_timers.rs nennen entfernte
  Fixture-Namen; App-Clippy für wasm hat vier vorbestehende Fehler.

## Fragen an Michel (Korb 3)

Format: ids | what | files | lines | touches | confidence. Then the question in German and what a yes deletes or changes. Related findings are bundled into one question.

### Urgent
- **Q-SEASON** BE2-A-01 + B-01 | season labels hard-coded 2026/2025, wrong from the next season start (about 4 weeks) | be game_watcher.rs | ~10 L | visible after rollover; wire shape same | 90+85
  **Entschieden (Michel, 12.12.):** aus dem League-Client; umgesetzt (Spielversion, Patch-Major + 2010).
  Frage: Die Saison-Beschriftungen sind fest auf 2026/2025 programmiert und stimmen ab dem nächsten Saisonstart nicht mehr. Sollen wir die Saison künftig aus dem Datum (oder aus den Daten des Clients) ableiten? Ja = Beschriftung wechselt automatisch; du sagst uns, nach welcher Regel (Datum oder Client-Daten).

### Boundary files (lcu_client.rs, live_client.rs, hold_keys.rs, game_config.rs, win_overlay.rs)
- **Q-LCU** BE2-A-03, A-12, A-13, A-15 + B-15 (shim part), B-08, B-10 | lcu_client.rs cleanups: AppState.game_started written 4x and never read; two one-field wrapper structs; emit_status source always "lcu"; game_context.rs forwarding shim; blocking disk/registry probes on async threads; idle backoff not reset when the lockfile appears | be lcu_client.rs, state.rs, loadscreen_manager.rs, game_context.rs, host.rs | ~90 L | boundary lcu_client.rs; B-10 connects up to 25 s sooner | 60-90
  Frage: Dürfen wir in lcu_client.rs aufräumen (totes Feld, zwei Hüllen-Structs, einen festen Parameter, eine Weiterleitungsdatei entfernen; Dateizugriffe aus dem Async-Thread nehmen; Wartezeit zurücksetzen, sobald die Lockfile da ist)? Ja = ca. 90 Zeilen weniger, Verbindung zum Client nach dem Start bis zu 25 s schneller, sonst kein sichtbarer Unterschied.
- **Q-GAMECFG** BE2-A-05, A-06, A-08 + B-03, A-02/B-02 (guard part) | game_config.rs: one test can never fail and probes the real machine; parse tests go through cwd files + global cache + lock; per-tick info! logs and a LOG_DIRECTIVE exception; the game.cfg write path has no guard or log | be game_config.rs, lib.rs | ~95 L | boundary game_config.rs | 70-90
  Frage: Dürfen wir die Tests in game_config.rs vereinfachen (einen Test streichen, der nie fehlschlagen kann und deinen echten Rechner abfragt) und die Logzeilen bei jedem Tick entfernen? Und soll das Schreiben in game.cfg eine Sicherung und einen Logeintrag bekommen? Ja = ca. 95 Zeilen weniger, ruhigere Logdatei, Schreiben in game.cfg nachvollziehbar.
- **Q-LOCKFILE** BE2-A-09 + B-07 | lockfile discovery: 36 hard-coded paths; the registry is not used | be lcu_client.rs, game_config.rs | ~20 L | boundary; more installs found | 85/60
  Frage: Der Client wird nur über 36 fest eingetragene Pfade gefunden. Sollen wir zusätzlich den Installationsort aus der Registry lesen? Ja = Installationen an ungewöhnlichen Orten werden gefunden; die Liste kann kürzer werden.
- **Q-WINLAYER** BE5-A-01 + B-01, BE5-A-02/B-02 (win part) + IPCWIN-A-02 + B-02, IPCWIN-A-04 | window layer: OverlaySwitch/LoadscreenSwitch/NoWindow/NoShellWindow + shell-to-native handover carry one live case; Alt-Tab hardening in win_overlay.rs unreachable; twin types RectPx/LoadingTarget with hand conversions | be overlay_windows.rs, host.rs, inproc.rs, loadscreen_manager.rs, startup.rs; app desktop/host.rs; win win_overlay.rs | ~460 L | boundary win_overlay.rs | 80-88 (four reviewers)
  Frage: Rund um die Overlay-Fenster gibt es Umschalter und Härtungs-Code, der in der echten App nie läuft. Dürfen wir das löschen, auch die Teile in win_overlay.rs? Ja = ca. 460 Zeilen weniger, keine sichtbare Änderung; wir testen auf Windows (Overlay, Ladebildschirm, Alt-Tab).
- **Q-LIVEPOLL** BE2-B-06 | one failed live poll is treated as "game ended" (cards flicker) | be live_client.rs | ~5 L | boundary; visible | 55 | **Entschieden (Michel, 12.12.): umgesetzt, zwei Fehlschläge hintereinander**
  Frage: Ein einziger fehlgeschlagener Abruf der Live-Daten gilt als Spielende, die Karten können kurz verschwinden. Sollen erst zwei Fehlschläge hintereinander zählen? Ja = kein Flackern, Spielende wird bis zu 1 s später erkannt.
- **Q-HOLDKEYS** BE2-B-12 | hold-key poller samples keys system-wide also outside the game | be hold_keys.rs, ipc payloads.rs | ~5 L | boundary | 55 | **Entschieden (Michel, 12.12.): umgesetzt, nur während eines Spiels**
  Frage: Die Halte-Tasten werden auch außerhalb des Spiels systemweit abgefragt. Sollen wir das nur während eines Spiels tun? Ja = keine Tastenabfrage mehr auf dem Desktop.
- **Q-TUNGSTENITE** TOOLING-B-14 | shipped exe carries two tungstenite versions (0.23 backend, 0.28 via dioxus) | be Cargo.toml, lcu_client.rs | ~5 L | boundary | 70
  Frage: Die App enthält die WebSocket-Bibliothek in zwei Versionen. Dürfen wir das Backend auf die neuere heben (kleine Änderung in lcu_client.rs)? Ja = kleinere exe, eine Version weniger zu pflegen.
- **Q-AUGPICKS** BE3-A-11 + B-04 | augment_picks builds its JSON by hand next to the typed ipc AugmentPicksPayload | be augment_picks.rs, lcu_client.rs | ~45 L | seam + boundary | 55+65
  Frage: Die Augment-Auswahl baut ihr JSON von Hand, obwohl es einen fertigen Typ dafür gibt. Dürfen wir den Typ verwenden (Bytes bleiben gleich, per Test geprüft)? Ja = ca. 45 Zeilen weniger.

### Goldens and frozen snapshots
- **Q-I18N** CORE5-A-01 + B-01 + APP2-A-09, CORE5-B-06 + TCORE1-B-02, CORE5-A-05 + B-03 | 36-37 i18n keys no product reads + 7 read only by test lists; dict-key-count golden (995) was "recorded from JS" but is now hand-edited and pins nothing; settings_model::extra_text is a second translation table for 5 keys | core assets/i18n.json, tests/golden/i18n.json, tests/i18n.rs, settings_model.rs; app tests | ~330 L | golden (count) | 75-88
  Frage: Im Übersetzungskatalog stehen etwa 40 Texte, die die App nie anzeigt, und eine kleine zweite Übersetzungstabelle. Dürfen wir die Texte löschen, die Tabelle in den Katalog ziehen und die Zahl der Schlüssel im Golden anpassen (oder diesen Zähltest ganz streichen)? Ja = ca. 330 Zeilen weniger, Anzeige unverändert.
- **Q-GOLDSPEC** CORE3-B-16, CORE1-A-06, CORE2-A-12 + B-10, CORE5-A-10 | meta question: are the JS-recorded goldens still the spec, or the shipped Rust behaviour? Code exists only so frozen goldens can replay it (describe_jungler/fade_plan/points twins, project_world, OverlayControl::disposed, pet Grid.quiet, EYES_WIDE...) | core overlay/jungler.rs, jungle_route.rs, minimap.rs, overlay_control.rs, pet.rs | ~500 L | goldens | 60-95
  Frage: Ein Teil des Codes existiert nur noch, damit eingefrorene Goldens aus der alten JS-Version durchlaufen. Gilt künftig das, was die Rust-App wirklich ausliefert, als Maßstab? Ja = wir dürfen golden-only Code und die zugehörigen Golden-Fälle löschen (ca. 500 Zeilen); jeder Fall einzeln mit Begründung. Nein = alles bleibt, wir markieren es nur.
- **Q-GOLDHARNESS** CORE1-A-03 + B-06, CORE1-A-04 + B-08, CORE4-A-01 + B-04, CORE4-A-07 + B-02, CORE4-A-18 + B-12 + B-11 | typed rewrites that need the golden harness re-pointed: inhibitor/relic/heal layers go typed -> JSON -> re-validated per frame; jungler heat map uses ad-hoc JSON; TrendsController test-only twin state machine; two parsers for the same match rows; wire-mirror Serialize halves and unread fields (incl. timeline item events cached for 50 games) only for ipc roundtrip tests | core overlay/minimap_layer.rs, jungler_page.rs, trends.rs, profile_overview/sidebar.rs, profile_history/data.rs; ipc tests | ~500 L | golden harness (files unchanged, harness code changes) | 55-85
  Frage: Mehrere Stellen wandeln typisierte Daten in JSON und zurück, nur weil die Golden-Tests JSON einspeisen. Dürfen wir den Test-Rahmen (nicht die Golden-Dateien) umbauen, damit der Produktcode typisiert bleibt? Ja = ca. 500 Zeilen weniger, keine sichtbare Änderung; nur bei fehlerhaften Match-Zeilen kann "Meistgespielt" leicht anders zählen.
- **Q-RECELEM** CORE3-A-04 + B-02 + TCORE2-A-05 + B-01 | the recElem_items_v1 legacy-key migration is golden-pinned but the app never runs it | core rec_model/visibility.rs | ~25 L | golden + storage keys | 85+90
  Frage: Es gibt eine Übernahme alter Einstellungen (welche Build-Abschnitte ausgeblendet sind), die die App nie ausführt. Löschen oder einbauen? Löschen = 25 Zeilen und ein Golden-Fall weniger; einbauen = Nutzer mit sehr alten Einstellungen sehen danach Abschnitte ausgeblendet wie früher.
- **Q-SNAPSHOTS** OV2-A-07 + B-07 + TOV2-A-06 + B-10, TOV1-B-01, TOV1-B-02 | render-smoke panels::paint/PanelModel + tests/snapshot.rs + empty_panel.png; red jungle-route snapshot is byte-identical to the blue one; a blank 1920x1080 frame is pixel-compared to prove "nothing painted" | ov panels/mod.rs, tests/snapshot.rs, panel_jungle_route.rs, panel_augment_badges.rs, 3 PNGs | ~70 L + 3 PNGs (~70 KB) | frozen snapshots (removed, none changed) | 60-90
  Frage: Drei eingefrorene Snapshot-Bilder prüfen nichts Eigenes (eins ist leer, eins ist identisch mit einem anderen, eins prüft eine Funktion, die nur für diesen Test existiert). Dürfen wir sie mit ihren Tests löschen (für das leere Bild prüfen wir stattdessen, dass nichts gezeichnet wird)? Ja = 3 Bilder und ca. 70 Zeilen weniger, kein anderes Bild ändert sich.
- **Q-SCENARIOQHD** TOV2-B-11 | every preview scenario snapshotted at 1920x1080 and 2560x1440 (23 QHD PNGs, 3.4 MB) | ov tests/scenarios.rs, 23 PNGs | 3.4 MB | frozen snapshots | 40 (reviewer leans "keep")
  Frage: Jedes Vorschau-Szenario wird in zwei Auflösungen als Bild verglichen. Reicht 1920x1080? Ja = 23 Bilder (3,4 MB) weg und schnellere Tests, aber Skalierungsfehler in 1440p fallen nicht mehr auf. Empfehlung: eher behalten.
- **Q-LEGACYCSS** TOV2-A-07 + B-09 | frozen legacy-overlay.css (312 lines, deleted ui/overlay.html, Ticket 63) is only asserted against literals | ov tests/fixtures/legacy-overlay.css, tests/theme.rs | ~380 L | frozen fixture | 75+70
  Frage: Die eingefrorene Kopie des alten Overlay-CSS wird nur mit festen Texten verglichen und kann keinen Fehler der App finden. Dürfen wir die Datei löschen, wenn die Panel-Tests sie nicht mehr lesen (siehe U36)? Ja = 312 Zeilen Fixture und ca. 70 Zeilen Tests weniger.
- **Q-PET64** TCORE2-A-04 | 64-combination loop in the pet presentation test cannot fail; CORE5-B-04 says an R2 RULE protects that test | core tests/pet.rs | ~43 L | reverses R2 rule (reviewers contradict) | 85
  Frage: In Runde 2 wurde festgelegt, den 64-Kombinationen-Test des Haustiers zu behalten. Ein Prüfer sagt jetzt, er kann nie fehlschlagen. Bleibt es bei der Regel? Nein = 43 Zeilen Test weniger.

### Visible behaviour or product decisions
- **Q-MAYHEM** BE1-A-05 + CORE4-A-14 + B-18 | "no Mayhem data" is decided by matching German error-text substrings and "404"; an empty parse also counts as "no data" | be recommendations/blitz.rs, core champs_model.rs | ~10 L | visible; golden + Playwright error texts | 70+85+70
  Frage: Ob es "keine Mayhem-Daten" gibt, erkennt die App an deutschen Wörtern in Fehlermeldungen. Sollen wir ein eigenes Kennzeichen dafür einführen? Ja = robuster; wenn die Quelle ihr Format ändert, siehst du eine Fehlermeldung statt "keine Daten".
- **Q-WITHSTATUS** BE1-A-04 + B-09 + IPCWIN-B-04 + CORE3-A-09 | the withStatus:false bare catalog answer is only reached by tests; every reader still handles it ("older host" tolerance in a single exe) | be static_data.rs, inproc.rs; ipc payloads/catalog.rs; core item_status.rs; ov; app | ~115 L | seam (answer shape) | 55-85
  Frage: Der Item-Katalog kennt noch eine alte Antwortform ohne Status, die nur Tests benutzen. Dürfen wir sie überall entfernen? Ja = ca. 115 Zeilen weniger; die Befehlsform ändert sich (nur intern).
- **Q-MATCHUPS** BE1-A-01 | Lolalytics Rift builds compute, cache and ship a `matchups` list nobody reads | be lolalytics_direct.rs | ~20 L | seam (JSON key disappears) | 80
  Frage: Die Lolalytics-Builds liefern eine Gegnerliste mit, die die App nie anzeigt. Weglassen? Ja = 20 Zeilen weniger, kleinerer Cache.
- **Q-QUICKPICK** APP2-B-02 + CORE4-B-10 | quick-pick profile tiles load once at boot, never after the client connects | app champs/mod.rs | ~10 L | visible (tiles appear after connect; one extra get_profile) | 70+70
  Frage: Die Profil-Kacheln in der Schnellauswahl laden nur beim Start. Wenn du den LoL-Client erst danach startest, bleiben sie leer. Sollen sie nachladen, sobald der Client verbunden ist? Ja = Kacheln erscheinen nach dem Verbinden.
- **Q-ELDER** BE4-B-04 | backend and core disagree on Elder timing after soul (300 vs 360 s) | be jungle_objectives.rs, core overlay/timers.rs | ~10 L | visible | 80 | **Entschieden (Michel, 12.12.): umgesetzt, 360 s; das Backend rechnet nach der Seele jetzt wie der Kern**
  Frage: Backend und Overlay rechnen nach der Drachenseele mit unterschiedlichen Elder-Zeiten (300 s gegen 360 s). Welche gilt? Die andere Stelle passen wir an.
- **Q-TOOLTIP** CORE4-A-15 + B-19 | rank emblem tooltip hard-coded German "-Rangabzeichen" | core profile_overview/ranks.rs | ~2 L | visible; golden profile_overview.json | 90+90
  Frage: Der Tooltip am Rang-Abzeichen ist in allen Sprachen deutsch ("-Rangabzeichen"). Übersetzen? Ja = Tooltip in der UI-Sprache, ein Golden-Wert ändert sich.
- **Q-FAVORED** APP4-B-10 | FAVORED chip uses class state-chip--success, which no CSS defines | app style.css, core draft_board/session.rs | +3 L | visible (chip gets colour) | 85
  Frage: Der "FAVORED"-Chip im Draft soll grün sein, hat aber keine Farbe, weil die CSS-Klasse fehlt. Farbe ergänzen? Ja = Chip wird farbig, ein Screenshot ändert sich.
- **Q-TABKEYS** APP4-A-02 | tab shortcuts 1-5 exist in the web build only, not in the desktop exe | app router.rs, app.rs | ~40 L | visible | 85
  Frage: Die Tasten 1-5 zum Tab-Wechsel gibt es nur in der Web-Vorschau, nicht in der Windows-App. In die App einbauen oder auch aus der Vorschau entfernen?
- **Q-COMPAT** CORE2-A-01 + A-02 | Live tab renders a permanently hidden "compat" host; core computes items/source/meta only for it; the "live rec unavailable" text lands only there | core live_board/panel.rs, board.rs, session.rs; app live board | ~150 L | golden live_board.json | 90+85
  Frage: Der Live-Tab enthält einen immer unsichtbaren Bereich, und der Hinweis "Live-Empfehlung nicht verfügbar" landet nur dort. Löschen, oder den Hinweis sichtbar machen? Löschen = ca. 150 Zeilen weniger; sichtbar = du siehst den Hinweis.
- **Q-QUIETTICK** CORE2-B-01 | the TickStamp quiet-tick sensor almost never reports quiet (it includes the m:ss game time); pinned on purpose by unit tests | core live_board/board.rs | ~105 L | edge (one more notify on identical tick) | 75
  Frage: Ein Mechanismus soll unveränderte Live-Ticks überspringen, greift aber fast nie. Löschen (samt der Tests, die ihn absichtlich festhalten)? Ja = ca. 105 Zeilen weniger, kein sichtbarer Unterschied.
- **Q-RIOT** BE5-B-06 + B-05, (BE5-A-09) | Riot web API feature: no screen can set the key any more; backfill batch exceeds the stated rate limit and resume starts at 0 | be riot_api.rs, storage.rs; app backfill button | ~900 L | seam (commands, storage key) | 80/70
  Frage: Für die Riot-API kann man keinen Schlüssel mehr eingeben. Soll die Funktion ganz raus? Ja = ca. 900 Zeilen weniger; wer noch einen alten Schlüssel gespeichert hat, verliert den Verlaufs-Nachimport. Nein = wir reparieren Ratenlimit und Fortsetzen.
- **Q-BRIDGE** BE5-A-05 + B-04 | native overlay bridge loop runs for an off-by-default reader of a frozen renderer (D-65/70/71) | be native_overlay_bridge.rs (760), ov bridge_frame.rs, core bridge_payload, startup.rs, live_client.rs | ~450-900 L | seam (publish_native_overlay_minimap) + boundary live_client.rs | 80+75
  Frage: Die "native Overlay-Brücke" arbeitet für einen Leser, der standardmäßig aus ist und nicht mehr weiterentwickelt wird. Ganz entfernen? Ja = 450-900 Zeilen weniger, die Opt-in-Option verschwindet.
- **Q-LSIMPORT** BE5-A-06 | legacy localStorage import write branch cannot run any more | be storage.rs, inproc.rs, ipc args | ~150 L | seam (storage_initialize args) | 85
  Frage: Die Übernahme von Einstellungen aus der alten Tauri/Browser-Version kann nicht mehr laufen. Löschen? Ja = ca. 150 Zeilen weniger, Befehlsargumente werden kleiner.
- **Q-TAURIERR** BE5-B-10 | command_args reproduces Tauri error texts for a single backend | be command_args.rs, Playwright mocks | ~175 L | error texts change; contract tests | 55
  Frage: Fehlermeldungen der Befehle ahmen noch das alte Tauri-Format nach. Vereinfachen? Ja = ca. 175 Zeilen weniger, Fehlertexte lauten anders.
- **Q-OVPOS** BE2-A-14 + B-16 | OverlayPos.x_px/y_px legacy fields | be settings.rs | ~8 L | persisted settings.json loses 2 keys | 85+70
  Frage: Zwei alte Positionsfelder in settings.json werden nicht mehr gebraucht. Löschen? Ja = beim nächsten Speichern fehlen sie in der Datei, sonst keine Änderung.
- **Q-CALIBKEY** BE4-B-02 | minimapCalibration_v1 layout key built in 3 places; 4 HUD parsers | be jungle_tracker.rs, relic_vision.rs | ~85 L | storage key format (must stay byte-identical) | 70
  Frage: Der Speicherschlüssel der Minimap-Kalibrierung wird an drei Stellen gebaut. Dürfen wir das zusammenlegen (Schlüssel bleibt Byte für Byte gleich)? Ja = ca. 85 Zeilen weniger.
- **Q-JUNGLEPORT** BE4-A-05 + B-07, BE4-A-03, BE4-B-05, BE4-B-06, BE4-B-12 | jungle estimator: branches only tests reach (port fidelity); 4 MB item catalogue is a hard precondition for an optional trigger; two minimap-size formulas, neither fits the measured datum; relic thresholds and jungle constants from third-party bytecode, never validated | be jungle_estimator.rs, jungle_tracker.rs, jungle_capture.rs, relic_vision.rs, jungle_map.rs; core minimap.rs | ~120 L | core golden numbers (formula) | 35-90
  Frage: Der Jungle-Schätzer ist eine Portierung mit nie gemessenen Konstanten. Sollen wir (a) ungenutzte Zweige löschen statt der Vorlage treu zu bleiben, (b) den Tracker auch ohne den 4-MB-Item-Katalog starten und (c) mit einer Aufnahme aus einem echten Spiel die Minimap-Größe und die Schwellen nachmessen? Ja zu (a) = ca. 60 Zeilen weniger; (b) Tracker läuft öfter; (c) braucht deine Aufnahmen.
- **Q-AUGMENT** BE3-A-04 + B-03 (+A-08), BE3-A-18 + B-01, BE3-B-15, BE3-B-18, BE1-B-06 | augments: apply_rating re-validates the envelope + unreachable non-blitz branch (reverses R2 #156); Arena branch of the HTML tier parser lives only through its tests (R2 RULE kept it); failed tier refresh waits 60 s like success (a test pins that); hard-coded queue list gates the feature; Blitz tiers through 3 pipelines | be augment_selection.rs, augment_overlay.rs, augment_tiers.rs, mayhem.rs, blitz.rs | ~250 L (+ up to 1000 for the pipeline merge) | reverses R2 decisions; seam for the merge | 45-85 (reviewers split on the Arena branch: A Q 50, B delete 85)
  Frage: Bei den Augments wurden in Runde 2 zwei Dinge bewusst behalten (doppelte Prüfung, Arena-Zweig). Dürfen wir sie jetzt löschen? Soll ein fehlgeschlagenes Laden der Tier-Liste schneller als nach 60 s neu versucht werden? Soll die feste Queue-Liste durch eine Modus-Prüfung ersetzt werden? Ja = ca. 250 Zeilen weniger, schnellere Erholung nach Fehlern; neue Spielmodi bekommen Augments automatisch.
- **Q-DEADLINE** BE1-B-05 | timeout/retry/deadline mismatch; 4 commands without deadline (recorded decision D-57) | be transport.rs, resolver.rs | ~0 L | visible latency; reverses D-57 | 70
  Frage: Vier Befehle haben keine Gesamtfrist (Entscheidung D-57). Soll das so bleiben? Nein = bei hängenden Quellen erscheint früher eine Meldung.
- **Q-CHAMPLOADER** BE1-B-11 | startup champion loader duplicates the static_data download, no disk fallback | be data_dragon.rs, static_data.rs | ~100 L | visible timing, status source | 60
  Frage: Beim Start werden die Champion-Daten doppelt geladen, einmal ohne Rückgriff auf die Festplatte. Zusammenlegen? Ja = ca. 100 Zeilen weniger, App kann offline schneller starten; Status-Meldung beim Start kann sich ändern.
- **Q-ALOCALE** CORE1-A-01 + B-01 + TCORE1-B-04 | app_locale: 2,380-line port of Chromium's locale matcher, used only to break ties when choosing a TTS voice (+ tools/locale generator) | core overlay/app_locale.rs, app_locale/data.rs, tests/overlay_app_locale*, tools/locale/ | ~2380 L | tests/goldens of that module | 90+90 | **Entschieden (Michel, 12.12.): umgesetzt, einfache Regel, Matcher entfernt**
  Frage: Fast 2.400 Zeilen bilden Chromes Sprachauswahl nach, nur um bei mehreren passenden Sprachausgabe-Stimmen eine zu wählen. Durch eine einfache Regel ersetzen (z. B. exakte Sprache, sonst erste Stimme der Sprache)? Ja = ca. 2.380 Zeilen weniger; bei regionalen UI-Sprachen kann eine andere Stimme gewählt werden.
- **Q-TRENDSROUTE** CORE4-A-16 | trends hash deep link (route.rs) still a product feature on desktop? | core trends/route.rs, page.rs | ~370 L | visible (reload restore); golden trends_view | 50
  Frage: Die Trends-Seite merkt sich Filter in der Adresse (#...). In der Windows-App sieht man keine Adresse. Brauchst du das? Nein = ca. 370 Zeilen weniger, Filter gehen beim Neuladen verloren.
- **Q-CHARTJS** CORE4-A-17 + PW-B-10 | trends/layout.rs re-implements Chart.js box layout for pixel parity; a 208 KB Chart.js copy is kept only to compare axes with the deleted UI | core trends/layout.rs (560), tests/preview/fixtures/chart.umd.js, trends.spec.js | ~455 L + 208 KB | golden + snapshots | 40/50
  Frage: Das Trends-Diagramm rechnet das Layout von Chart.js pixelgenau nach, und für den Vergleich liegt eine 208-KB-Kopie von Chart.js im Repo. Ist Pixelgleichheit mit der alten Oberfläche noch nötig? Nein = ca. 450 Zeilen und die Kopie weg; Achsen können sich leicht verschieben.
- **Q-TRENDSGATE** CORE4-B-13 | trends answer: strict typed gate, then a lenient reader | app champs/trends/mod.rs, ipc payloads/trends.rs | ? | seam; diagnostic text | 75
  Frage: Die Trends-Antwort wird erst streng geprüft und dann trotzdem nachsichtig gelesen. Eine der beiden Prüfungen streichen? Welche, entscheidest du: streng (Fehler sichtbar) oder nachsichtig (zeigt, was geht).
- **Q-LIVEGATE** IPCWIN-A-05 + B-05 (typed-gate part) | ActiveLiveSnapshot is a strict typed tree although the product reads only inGame + items | ipc payloads.rs, app state.rs | ? | contract doc | 70+75
  Frage: Die Live-Daten werden komplett streng geprüft, obwohl die App nur zwei Felder braucht; jede Formatänderung von Riot bricht alles. Nur die benötigten Felder prüfen? Ja = robuster bei Riot-Änderungen, Vertrag wird lockerer.
- **Q-PETSTORE** APP4-A-07 + B-04 | two pet store adapters; Playwright drives the web one, which never ships | app pet.rs, settings/hook.rs, pet specs | ~120 L | spec rework | 60+70
  Frage: Die Playwright-Tests des Haustiers prüfen einen Speicherweg, den nur die Web-Vorschau hat. Auf den echten Weg umstellen und den Web-Weg löschen? Ja = ca. 120 Zeilen weniger, Tests prüfen das, was du auslieferst.
- **Q-PREVIEWHOOK** APP1-A-01 + B-07 | wasm preview hook profileBackgroundUrl + one Playwright spec case, double-pinned | app profile/web_hooks.rs, profile spec | ~68 L | Playwright spec | 75+90
  Frage: Ein Vorschau-Hook und ein Playwright-Fall prüfen dasselbe zweimal. Beide löschen? Ja = ca. 68 Zeilen weniger.
- **Q-GAMEIMG** APP2-B-04 | GameImg duplicates FallbackImg (R2 rejected merging) | app champs/mod.rs + 5 callers | ~75 L | edge; reverses R2 | 65
  Frage: In Runde 2 wurde abgelehnt, die beiden Bild-Komponenten zusammenzulegen. Neu überdenken? Ja = ca. 75 Zeilen weniger, bei fehlenden Bildern kann der Platzhalter minimal anders aussehen.
- **Q-COLLATION** APP2-B-05 | WebView name-collation machinery for champion names | app champs/name_order.rs, champs/mod.rs | ~150 L | visible for some locales | 75
  Frage: Champion-Namen werden mit einer eigenen Sortiermaschine über die WebView sortiert. Reicht einfache Sortierung? Ja = ca. 150 Zeilen weniger; in manchen Sprachen ändert sich die Reihenfolge leicht.
- **Q-ABOUTURL** APP3-A-09 | About card links the old repo URL and relies on a redirect | app settings/app.rs | ~0 L | visible (link target) | 80
  Frage: Der Link im "Über"-Bereich zeigt auf die alte Repo-Adresse. Auf die neue ändern? Ja = Link geht direkt zum Ziel.
- **Q-CSP** APP4-A-11 | CSP connect-src keeps Tauri-era sources | app desktop/index.rs, tests/desktop_shell.rs | ~0 L | maybe visible; test pins the CSP | 55
  Frage: Die Sicherheitsrichtlinie der App erlaubt noch Verbindungen aus der Tauri-Zeit. Streichen (nach Test auf Windows)? Ja = strengere Richtlinie, ein Test wird angepasst.
- **Q-DEBUGPORT** APP4-A-13 | release exe accepts --remote-debugging-port | app desktop/host.rs, verify.yml | ~5 L | flag stops working in release | 60 | **Entschieden (Michel, 12.12.): umgesetzt, nur Debug-Builds und Feature cdp-smoke**
  Frage: Die ausgelieferte exe akzeptiert einen Debug-Port, über den andere Programme die Oberfläche steuern können. Nur in Test-Builds erlauben? Ja = sicherer; der CI-Smoke-Test nutzt dann einen Test-Build.
- **Q-BUNDLE** APP4-B-13 | Dioxus.toml [bundle]/NSIS + icon.icns unused | app Dioxus.toml, icons/ | ~20 L + 2 files | none | 70
  Frage: Installer-Einstellungen (NSIS) und ein macOS-Icon werden nicht benutzt. Löschen? Ja = 20 Zeilen und 2 Dateien weniger.
- **Q-PREVIEW** OV1-A-12 + OV2-A-08 + B-11 | the overlay --preview player ships in the release exe, with the build machine's source path compiled in as default fixtures path | ov cli.rs, preview.rs | ~80 L | CLI surface | 40/60/75
  Frage: Die Overlay-exe enthält einen Vorschau-Modus mit einem Pfad von deinem Build-Rechner. Nur in Test-Builds behalten? Ja = kleinere exe, kein fremder Pfad darin; `--preview` in der ausgelieferten exe entfällt.
- **Q-OVCATALOG** OV1-B-12 | overlay runs a second JS-shaped catalogue loader; host could push it instead | ov catalog.rs (~700 + 2000 test) | ~700 L | additive seam | 50
  Frage: Das Overlay lädt den Item-Katalog selbst nach, statt ihn von der App zu bekommen. Umbauen? Ja = langfristig ca. 700 Zeilen weniger, aber ein neuer Befehl zwischen App und Overlay. Großer Umbau.
- **Q-OVSECRETS** OV1-B-13 | the overlay process keeps every app setting including API keys | ov backend_pipe.rs, store.rs | ~20 L | none if allow-list complete | 55 | **Entschieden (Michel, 12.12.): umgesetzt, Allow-List in store.rs und host.rs**
  Frage: Der Overlay-Prozess bekommt alle Einstellungen, auch API-Schlüssel. Nur die nötigen Einstellungen schicken? Ja = Schlüssel bleiben im Hauptprozess.
- **Q-RING** OV2-A-03 + B-05 | route ring repaints the whole overlay at 60 Hz (jungler page capped at 30 Hz) | ov jungle_route.rs, app.rs, tests pin RING_FRAME | ~1 L | visible (ring 30 fps) | 65+75
  Frage: Der Ring der Jungle-Route zeichnet das ganze Overlay 60-mal pro Sekunde neu. Auf 30 senken? Ja = weniger Last im Spiel, Animation etwas weniger flüssig.
- **Q-FONTS** OV2-B-01 | two system-font fallbacks are active (eframe system_fonts provider + hand-written Hangul loader) | ov Cargo.toml, theme.rs, system_fonts.rs, cli.rs | ~630 L | maybe snapshots | 90
  Frage: Das Overlay sucht Ersatzschriften auf zwei Wegen. Einen streichen? Welchen, hängt davon ab, ob koreanische/asiatische Namen auf deinem Rechner mit beiden Wegen korrekt erscheinen; Ja = bis zu 630 Zeilen weniger.

### Tooling, CI, Linux
- **Q-RELEASEPROFILE** TOOLING-A-01 + B-01 | the root [profile.release] never reaches the shipped exe (companion-app is its own workspace) | Cargo.toml (root), crates/companion-app/Cargo.toml | ~5 L | (b) changes the shipped binary | 95+90 | **Entschieden (Michel, 12.12.): umgesetzt, Profil in crates/companion-app/Cargo.toml**
  Frage: Die Optimierungs-Einstellungen für Release-Builds im Haupt-Cargo.toml wirken auf die ausgelieferte exe gar nicht. Löschen oder in die App übernehmen? Übernehmen = exe wird kleiner/anders optimiert (testen); Löschen = nichts ändert sich.
- **Q-LOCKFILES** TOOLING-B-02 | two lockfiles; 147 of 501 shared crates have different versions, so tests run on a different dependency graph than the exe (R1 C-43 deferred this) | Cargo.toml, crates/companion-app, two Cargo.lock | ? | dependency versions move once | 80
  Frage: Getestet wird mit anderen Bibliotheksversionen als ausgeliefert (147 Unterschiede). Sollen wir die App in den Haupt-Workspace holen (in Runde 1 verschoben)? Ja = Tests prüfen genau die ausgelieferten Versionen; einmalig ändern sich viele Versionen.
- **Q-LINUXCI** TOOLING-B-03 + TOOLING-B-13 | the Linux CI job cannot pass at HEAD (scoreboard_probe uses a cfg(windows) module) and gates nothing; deny.toml audits non-shipping Linux/BSD targets (5 ignores) | verify.yml linux-core, gates.sh, kittest [linux], deny.toml | ~60 L + 45 min CI | none | 90/65
  **Entschieden (Michel, 12.12.):** kann weg; umgesetzt (Job und Linux-Ziele in deny.toml entfernt).
  Frage: Du hast gesagt, Linux ist nicht wichtig. Den Linux-CI-Job (der zur Zeit sowieso fehlschlägt) und die Linux-Prüfungen in deny.toml streichen? Ja = 45 Minuten CI weniger und 5 Ausnahmen weniger; Linux-Builds werden nicht mehr geprüft.
- **Q-SHELLSMOKE** TOOLING-A-11 | the "Shell smoke with debugging port" CI step is covered by the CDP smoke after it (Ticket 09 requirement) | verify.yml | ~6 L | loses the --smoke + port exit-0 check | 55
  Frage: Ein CI-Schritt aus Ticket 09 prüft dasselbe wie der nächste Schritt. Streichen? Ja = schnellere CI, die Ticket-Anforderung gilt dann als vom zweiten Schritt abgedeckt.
- **Q-PROBEFIXTURE** TOOLING-A-12 + B-16 | tools/augment-probe/fixtures-2026-09-23.json has no reader; README cites a deleted twin | tools/augment-probe/, README.md | ~48 L + dir | none | 85+90
  Frage: Eine Aufnahme-Datei unter tools/augment-probe wird von nichts gelesen. Brauchst du sie als Archiv? Nein = Datei weg, README korrigiert.
- **Q-PWWORKERS** PW-B-08 | Playwright runs with workers=1 because of the opt-in Helium browser; parallel Chromium would cut 8-15 min | playwright.config.js | ~2 L | gate time | 55
  Frage: Die Playwright-Tests laufen nacheinander wegen des Helium-Browsers. Mit Chromium parallel laufen lassen? Ja = 8-15 Minuten schneller; Helium nur noch auf Wunsch.


## Korb 4: vorerst nicht

ids | title | confidence | why skipped. Mostly unmeasured performance work, low confidence, or a contradiction between reviewers.

- APP1-A-07 + B-01 | LiveHost read-only access through the write guard wakes subscribers | 45/85 | reviewers contradict on the worth
- APP1-B-03 + CORE4-B-09 | ProfilePayload held twice + deep clones on render (Rc props) | 75/70 | ~15 sites, edge on identical re-delivery, no measured cost
- APP1-B-06 | single history signal for everything | 75 | no measured cost, low-med risk
- APP1-B-09 | ward emblem O(W^2) | 70 | W is tiny
- APP1-B-10 | CollectionPage second run | 55 | low confidence
- APP1-B-11 | ShapeNode component per SVG element | 70 | may touch SSR output
- APP1-B-12 + CORE4-B-15 | seed_rank_history takes typed ranks as JSON | 60+60 | 12 golden cases pass Value; harness churn for ~6 lines
- APP2-A-02 + APP4-B-02 | components and theme read lang/mode off the whole-store signal (4 evals per store write) | 65/75 | edge: pro-row ages stop refreshing; wide change. A theme.rs-only memo could be revisited.
- APP3-A-01 + B-11 | live tick 1 Hz re-renders the hidden Settings tab; aging texts silently depend on it | 75/60 | hidden coupling, edge (age texts freeze without an explicit clock); B frames it as an owner question
- APP3-B-08 | Inputs::of clones rec/syn JSON | 65 | med risk, no measurement
- APP3-B-10 | StaticData dirty-flag cache + duplicate catalogs | 55 | med risk
- APP3-B-12 | BoardView built 3x per tick | 60 | overlaps CORE3-B-04 (B2), do that first
- APP4-A-08 + B-14 (tr part) | delete the tr helper (216 call sites, 59 files) | A delete / B keep | reviewers contradict; pure churn
- BE1-A-02 + B-03 | item evidence docs in a process global; store per locale | 60+70 | changes the cache disk layout
- BE1-A-03 | get_item_db re-reads the item table each call | 50 | low confidence
- BE1-B-02 | one op.gg lane doc, 3 download paths/caches | 70 | med risk, unclear saving
- BE1-B-07 | MayhemTiers own detached-write engine | 55 | low confidence
- BE1-B-08 | DDragon versions.json fetched in 4 places with 4 cache policies | 60 | changes freshness 1h -> 6h
- BE1-B-10 | RecCache serializes the whole map under the lock | 55 | unmeasured
- BE2-A-15 (phase GET part) | extra gameflow phase GET | 70 | boundary + edge timing
- BE2-B-04 | loading screen: gameflow fetched 3 ways, one loop never ends | 60 | med risk, timing
- BE2-B-09 | draft/gameflow session cloned every champ-select event | 65 | boundary-adjacent, unmeasured
- BE2-B-13 | loading window resynced ~9x/s from two loops | 50 | boundary, low confidence
- BE2-B-14 | one 2 s timeout for loopback and Riot-proxied LCU | 45 | speculative
- BE3-A-13 | ActionKind variants + no-op override test-only | 50 | low confidence
- BE3-A-14 | slots_complete restates len()==3 + its test | 62 | tiny
- BE3-A-15 | fixture key mayhemMetadata unread | 70 | ticket T2.7 says fixture keys are fixed
- BE3-A-16 + B-14 | find_game requires exact title + install folder name | 45+50 | observation only (D-55)
- BE3-A-17 | provider code bends to tests (schema escape) | 55 | low confidence
- BE3-B-13 | card geometry calibrated on 16:9 only | 60 | needs recordings
- BE3-B-16 | 4 Hz capture for the whole match, cost never measured | 70 | measure first
- BE3-B-17 | tier refresh every 60 s re-clones envelopes | 60 | unmeasured
- BE3-B-19 | two augment catalogs from two hosts | 45 | low confidence
- BE4-B-10 | jungle on_live resets the tracker every second in a settled state | 60 | edge on generation, med risk
- BE4-B-11 | HUD-circle download: rename table + HTML scrape | 65 | no change proposed
- BE4-B-13 | two 1 s throttles in series; sighting alert never cleared | 55 | cadence edge
- BE5-B-08 | publish sink fallible though it cannot fail | 65 | touches lcu_client.rs tests for ~15 lines
- BE5-B-11 | needs_damage_backfill deep-syncs forever without damage | 35 | low confidence
- BE5-B-12 | two producers build the same history row/detail | 40 | med-high risk, seam
- BE5-B-13 | every event wakes 3 subscribers, copied twice | 60 | unmeasured
- CORE1-A-08 + B-10 | jungle_route::view rebuilt every 60 Hz frame | 70+60 | memo key completeness risk
- CORE1-A-09 + B-05 (part 2) | inhibitor layer deserializes events per frame | 85+90 | part 1 (early return) is in U21; part 2 is wider
- CORE1-B-12 | two minor per-call recomputations | 70 | negligible
- CORE2-A-11 (full) | merge preview.rs icon builder into assets_url | 55 | const part is in U22
- CORE2-B-04 | stored JSON parsed repeatedly in one tick | 85/60 | must keep corrupt-liveHidden removal timing
- CORE3-B-04 (equality-guard part) | skip identical BoardView | 60 | accessor part in U24
- CORE3-B-08 | BoardLabels: 20 strings cloned into 6 components | 70 | 7 app files + golden test code
- CORE5-A-11 | i18n dictionary parsed into a Value tree + leaked second copy | 55 | low confidence
- CORE5-B-09 | champ_id normalizes the whole champion table per call | 50 | low confidence
- IPCWIN-B-07 | host writes to the overlay without deadline; unbounded event queue | 55 | visible restart behaviour, med risk
- OV1-A-03 | GateInput hold key + clone of all held keys | 65 | med risk
- OV1-A-07 + B-03 | panel models + timeline rebuilt on every store revision | 50+55 | memo key risk
- OV1-A-08 | UI language String -> Lang per frame | 55 | low value
- OV1-A-10 | test-only probes maintained every production frame | 50 | needs a test redesign
- OV1-A-11 | CatalogSync::load classifies results for tests only | 45 | low confidence
- OV1-B-02 | pipe loop Windows-only; Linux tests run a hand copy | 65 | owner: Linux not important
- OV1-B-04 | Retained deep-compares/clones 4 panel models per frame | 60 | unmeasured
- OV2-A-05 | Hangul fallback loaded for every language | 50 | depends on Q-FONTS
- OV2-B-04 | plate panels build the layout plan twice per frame | 80 | wide change, snapshots are the only check
- PW-B-07 (b) | mount gate fixed 150 ms per page load | 50 | part (a) in U42
- PW-B-09 | /ui/pet.js route seam replaceable by a boot seed | 50 | overlaps Q-PETSTORE
- TAPPBE-A-05 + B-11 | item_freshness router + text_of tests test only fakes | 70+55 | pin only indirect (fails the strict test rule)
- TAPPBE-A-10 + B-08 | item_freshness oracle waits on 100/300 ms wall-clock guesses | 40+65 | low confidence
- TAPPBE-B-13 | warm_fallback 600 ms real wait | 50 | paused clock risk
- TCORE1-A-07 + B-07 | 6.9 MB PNG fixtures decoded at opt-level 0 | 50+50 | unmeasured
- TOV1-A-10 | "saved beyond top-left" shell tests repeat layout.rs clamp tests | 60 | top-inset case may not be covered
- TOV2-B-04 | share one wgpu device across rendering harnesses | 50 | lavapipe crash note in CI, snapshots indirectly
- TOV2-B-07 (paused-clock part) | run hydration tests with start_paused | 50 | ClientSession may do real I/O

