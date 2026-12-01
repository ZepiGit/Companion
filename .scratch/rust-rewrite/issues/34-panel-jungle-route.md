# 34 — Panel: statische Jungle-Route
Status: resolved
Blocked by: 33, 17
Phase: P3
Type: task

## Ziel
`#jungle-route` zeigt die Camp-Reihenfolge mit Sollzeiten, `#jungle-route-minimap` den Pfad mit Schritten und dem pulsierenden Ring wie das Webview-Overlay.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/jungle-route.js` (Render-Teil ab `:303`, Sitzungsgate, TTL), `ui/jungle-route.css`, `ui/overlay.js:20-45` (`get_jungle_route`)
- `CHANGELOG.md` Zeile „Jungle-Route-Ring" (Rand wächst je Puls von ~1,44 auf 2 px)
- Tests: `jungle-route.test.mjs` (DOM-Fälle), `tests/preview/jungle-route.spec.js`

## Ändere/Erzeuge
- `crates/companion-overlay/src/panels/jungle_route.rs`, `tests/panel_jungle_route.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Daten über `get_jungle_route(champion_key, side)`; Gate über `companion_core::overlay::jungle_route::admit_live` (Smite, Map 11, Sitzung); Schalter-Key `jungleRoute_v1`.
2. Liste und Minimap-Pfad aus `compute_points`.
3. Ring-Animation mit `ctx.request_repaint_after`; bei `uiAnim_v1 = "0"` steht der Ring still.
4. Ablauf (TTL, Sitzungswechsel) wie im JS.

## Orakel
kittest für blaue und rote Seite, ohne Smite (kein Panel), nach Ablauf. Mutationsprobe am Smite-Gate.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Zuordnung für die DOM-Fälle aus `jungle-route.test.mjs` und für `jungle-route.spec.js`.
- Commit `feat(overlay): add the static jungle route panel`.

## Grenzen
Die Route ist statisch und getrennt vom Gegnertracker (DECISIONS D-68).

## Answer

**Gebaut.** Die statische Jungle-Route des egui-Overlays: die Liste `#jungle-route` (Titel, Hinweis „statische Empfehlung“, ein Eintrag je Camp mit Sollzeit, Quelle, Abrufzeit, bei fehlender Geometrie der Hinweis) und der Pfad `#jungle-route-minimap` (Linien, Punkte, Ziffern, pulsierender Ring um das erste Ziel), mit `get_jungle_route(champion_key, side)` über die Pipe.

- `companion_core::overlay::jungle_route` (erweitert): `Controller` (= `JungleRoute.create`: Ledger mit Quellzeit und Ankunft, Generation, eine Anfrage je Tupel Sitzung/Spieler/Champion/Seite, Rückspulen der Spielzeit, 45-s-Ablauf nach der höchsten Sollzeit) ohne eigene Uhr – `observe/commit/get` bekommen `Clocks { wall_ms, mono_ms }`; `RequestId`/`RouteRequest` als Anfrage-Identität; `view()` (= `render`: Gate der Nutzlast über `evidence_allowed`/`map_allowed`, Abgleich mit der Admission, Texte über `i18n`, Zeit als `m:ss`, Abrufzeit als `toISOString` samt erweitertem Jahr, Punkte aus `compute_points`, Marker-Maße aus `metrics`); `RouteView::path()` liefert Linien/Punkte/Ziffern/Ring. Die Admission bleibt `admit_live` (der Controller liest ihre Antwort, `admit` ist nur das Wieder-Einlesen), `validate_response` und `marker_metrics` sind jetzt dünne Hüllen um typisierte Kerne (`validate`, `metrics`); die 110 Golden-Fälle von Ticket 17 sind unverändert grün.
- `companion-overlay`: `src/jungle_route.rs` (Gate-Kombination wie `renderJungleRoute`: `PanelGate::visible` mit `Panel::freshness()` = Both(Inclusive) auf der einen monotonen Uhr, Master/Schalter/Hold/verstecktes Fenster aus dem Gate, Bewegungsmodus ohne Inhalt; `RingClock` hält den Start der Animation und startet neu, wenn das JS das Element neu baut; `ring_pose` die Keyframes; `ring_animates` = `uiAnim_v1 != "0"` und nicht Reduced Motion), `src/panels/jungle_route.rs` (zeichnet nur: gemessene Plattengröße, Breite 190–320 px, Titel groß/gesperrt, Zeilen mit Nummer/Name/Zeit, Linien als Kapseln mit runden Enden, Ziffern mit schwarzem Umriss, Ring mit Rand 2 px × Skalierung), `store.rs` (Controller im Store, `observe` bei jedem `live`, bei `jungleRoute_v1`-Änderung und bei jeder Master-Benachrichtigung; Ausgang `take_route_requests`; `commit_jungle_route`), `app.rs` (Trait-Methode `Shell::fetch_jungle_route`, Abholen nach jedem Event; Liste im Slot von `Panel::JungleRoute`, Pfad zwischen Beobachtungsebenen und Werkzeug = z-index 16; `request_repaint_after(RING_FRAME)` nur, solange der Ring läuft), `main.rs` (Windows: `PipeShell::fetch_jungle_route` ruft `get_jungle_route` im eigenen Task und bucht die Antwort unter ihrer Id; `LateShell` leitet weiter), `theme.rs` (`JungleRoutePalette`, die Werte aus `ui/jungle-route.css`; Rand/Linien = `--line`, Hinweis = `--warn`).
- Anfrage-Identität: jede Anfrage trägt eine Id; eine Antwort bucht nur, solange ihre Anfrage die jüngste ist – Antwort **und** Fehler einer älteren Anfrage werden verworfen (`commit(id, None)` = Fehler, im JS `commit(token, null)`). Ein Sitzungswechsel (oder Champion/Seite/Spieler/Spielzeit-Rücksprung) verwirft die alte Route wie im JS; eine Antwort nach Ablauf der Evidenz oder nach Abschalten beendet die Anfrage ohne Route.

**Orakel.** `tools/oracle/cases/overlay_jungle_route_panel.mjs` lädt die echte `ui/overlay.html` mit `overlay.js`, `jungle-route.js`, `minimap-geometry.js` (Kette von `_overlay_boot.mjs`, dessen `boot` einen `onInvoke`-Haken und eine Monotonuhr-allein-Bewegung bekam) in jsdom und treibt nur die Ränder (Tauri-Events, `get_jungle_route` per Hand beantwortet oder abgelehnt, AppStorage, beide Uhren, Fensterursprung/DPI). Golden `crates/companion-core/tests/golden/overlay_jungle_route_panel.json`: 58 Fälle, 248 Ops; je Op Liste, Pfad, Anfragen und „Ring ist ein neues Element“ (Identität des Ring-Knotens: ein neuer Knoten startet die CSS-Animation neu). `tests/panel_jungle_route.rs` spielt jeden Fall über den Produktionspfad nach (`receive_event`, `commit_jungle_route`, Hand-Uhren, die Ansicht eines Frames, `RingClock`) – alle 248 Ops stimmen, kein Op ist von der Prüfung ausgenommen. `export-overlay-theme.mjs` hat die Szene „static jungle route“ (echter Renderer, 19 Elementfarben: Rand, Plattenhintergrund, Texte, Regeln, Linien/Punkte/Ring in beiden Tönen, Ziffer samt Umriss, Hinweis) und `jungleRouteRing`: Chromium pausiert die echte Animation an 21 Zeitpunkten und liest Transform und Opacity; dazu `uiAnim_v1 = "0"` (`html.no-anim`) und `prefers-reduced-motion` (Animation `none`, Ring voll und deckend). Tests: `the_colours_are_what_the_overlay_document_computes`, `the_ring_keyframes_are_what_chromium_interpolates` (Dauer 1 s, `ease-out`, `infinite`, Rand 2 px, Abweichung < 2e-6), `the_ring_stands_still_when_the_animation_is_off`. Ring-Rand: wächst je Puls von 2·scale0 ≈ 1,44 px auf 2 px (die Border skaliert mit dem Element), gemalt als Kreisring mit Breite `2·scale`.

**kittest** (ganze Shell über `OverlayApp::ui`): blaue und rote Seite (Texte, Zeilen, Quelle, Abrufzeit = Antwortzeit, kein Platzhalter), ohne Smite (kein Panel, keine Anfrage), nach Ablauf (1200 ms noch da, 1201 ms weg, nächster Tick bringt es zurück), Bewegungsmodus (Rahmen mit Panelname statt Route) und verstecktes Fenster, gemessene Größe (Position im Stapel, Klemmen in einem 700-px-Fenster auf den Rand), Neuzeichnen nur solange der Ring läuft (`repaint_delay ≤ RING_FRAME`; mit `uiAnim_v1 = "0"` und ohne Route zurück beim Leerlauf), Sprache wie `I18N.getLang()` (unbekannter Code = Englisch), keine Fortschrittsworte in vier Sprachen, Route getrennt vom Gegnertracker. Snapshots: `jungle_route_panel_blue|red|german|six_steps|note`, `jungle_route_path_blue` (Ring bei Phase 0,5), `jungle_route_path_red_still`, `jungle_route_path_single_step` (zweiter Lauf ohne `UPDATE_SNAPSHOTS` unverändert). Dazu `companion-core/tests/overlay_jungle_route_controller.rs` (9 Tests des Controllers auf Hand-Uhren: 1200/1201 ms je Uhr, Zukunftszeit, Replay, `get` ändert die Sitzung nicht, `unavailable` mit/ohne Quellzeit, Timeout behält die Identität, Antwort einer nicht-jüngsten Anfrage).

**Rot-Beleg.** Test zuerst gegen Stubs (`Controller::observe` gibt `None`, `view` gibt `None`): `cargo test --locked -p companion-overlay --test panel_jungle_route` → Exit 101, `the_route_reproduces_the_js_golden` FAILED: „blue-route-appears-with-the-answer op 0 ("live") requests: [] vs [{"championKey":"LeeSin","side":"blue"}]“; danach mit echtem Controller „op 1 ("resolve") panel: Null vs Object {title: Recommended jungle route …}“ (die Ansicht fehlte noch), dann grün. Die Snapshots waren vor `UPDATE_SNAPSHOTS=1` rot („Missing snapshot“).

**Mutationsproben** (je per Skript ersetzt, Tests gelaufen, per `cmp` auf das Original zurückgeprüft):

| Mutation | Rot |
|---|---|
| Smite-Gate: `contains("SummonerSmite")` → `contains("Summoner")` | `the_route_reproduces_the_js_golden` (`no-smite-no-request` op 0: Anfrage trotz Heal), `without_smite_there_is_no_route_and_no_request` |
| TTL des Controllers 1200 → 1201 | Golden `a-replayed-tick-ages-by-its-first-arrival` op 5 |
| Timeout-Gnadenfrist 45 → 46 | Golden `the-route-follows-the-timeout-of-its-last-step` op 5 |
| Antwort-Id-Prüfung entfernt (veraltete Antwort/Fehler bucht) | Golden `a-late-answer-of-the-old-session-stays-silent` op 3, `an_answer_of_an_older_request_is_dropped_…` |
| Sitzungswechsel behält die Route | Golden (Anfrage fehlt, `a-late-answer…` op 2), `a_session_change_discards_the_old_route` |
| Ring-Ruhezustand: `RingPose::STILL` mit Skalierung 0,7 | `the_ring_stands_still_when_the_animation_is_off`, Snapshot `jungle_route_path_red_still` |
| `uiAnim_v1` ignoriert / Reduced Motion ignoriert | `the_ring_stands_still_…`, `the_ring_asks_for_frames_only_while_it_moves` bzw. `the_ring_stands_still_…` |
| Ring startet bei jedem Frame neu | Golden `ticks-keep-the-path-and-never-refetch` (`ringRestarted`), `the_animation_restarts_only_with_a_new_ring` |
| kein `request_repaint_after` für den Ring | `the_ring_asks_for_frames_only_while_it_moves` |
| ISO-Minuten falsch | Golden `the-fetch-time-is-an-iso-string-for-every-year-range` |
| Gate (`PanelGate::visible`) ignoriert | Golden `the-hold-key-opens-the-panel` op 1 |
| Verstecktes-Fenster-Gate entfernt | Golden `move-mode-and-a-hidden-window-show-no-route` op 4, `move_mode_shows_the_frame_and_the_hidden_window_nothing` |
| `gameForeground` nicht verlangt | Golden `the-game-must-be-in-the-foreground` op 3 |
| (äquivalent, bewusst nicht rot) `Freshness` von `JungleRoute` auf `None`; Map-11-Prüfung in `view`; Rückfall-Sprache in `lang_of` | Die Frische deckt der Ledger des Controllers ab (er ist nie jünger als der Gate-Stempel) und den Ablauf-Frame der Minimap-Ablaufzeit; Map 11 verlangt die Admission selbst (im JS ebenso doppelt); `Store::language` liefert nur gültige Codes. |

**Zuordnung `ui/tests/jungle-route.test.mjs`:**

| Node-Test | Neuer Test |
|---|---|
| :107 Skript ohne Nebenwirkung, eingefrorene API; :128 `create` verlangt Anbieter, Controller unabhängig; :194 `get` liefert Kopie | JS-Modulform; entfällt (Rust: `Controller::new` je Store, `get` gibt einen eigenen `Snapshot` zurück) |
| :137 zwölf Camp-Positionen | Ticket 17 (`campLocators`-Golden) |
| :161 Lee Sin fragt die passende Seite, Route unverändert; :184 Diana-Route mit sechs Schritten | Golden `blue-/red-route-appears-with-the-answer`, `a-six-step-route-keeps-its-order`, `a-new-champion-side-or-player-asks-again`; `the_request_names_the_champion_and_the_side` |
| :208 jede eigene Smite-Variante, Position nicht nötig; :219 alles andere ist keine Identität; :264 nur Map 11 | Golden `any-own-smite-variant-is-evidence`, `the-jungle-position-is-not-required`, `no-smite-no-request`, `smite-is-matched-…`, `an-unknown-team-is-not-red`, `only-an-exact-map-11-is-admitted`; `admitLive`-Golden (17) |
| :292 beide Gates exakt wahr | Golden `nothing-shows-without-the-opt-in`, `the-opt-out-…`, `the-master-switch-…`; `initial_disabled_and_waiting_snapshots_are_empty` (`1`/`"true"`/`null` als Gate gibt es in Rust nicht: `bool`) |
| :308 leere Anfangs-/Warte-Schnappschüsse | `initial_disabled_and_waiting_snapshots_are_empty`; in jedem Golden-Op ohne Route `panel: null` |
| :320 eine Anfrage je Tupel, 1-s-Ticks dedupliziert | Golden `ticks-keep-the-path-and-never-refetch` |
| :333 neue Sitzung/Champion/Seite/Spieler/Rücksprung | Golden `a-new-session-replaces-a-ready-route`, `a-new-champion-side-or-player-asks-again`, `the-game-clock-running-backwards-asks-again`; `a_game_clock_running_backwards_…` |
| :354 späte Antwort von A nie in B; :468 Antwort nach Ablauf verworfen; :484 Antwort nach Abschalten verworfen | Golden `a-late-answer-of-the-old-session-stays-silent`, `a-late-failure-…`, `the-answer-waits-and-is-dropped-after-the-evidence-ran-out`, `the-opt-out-clears-at-once-…`, `the-master-switch-clears-the-route-and-its-answer`; `an_answer_of_an_older_request_is_dropped_whether_it_is_a_route_or_an_error`, `an_answer_of_a_request_that_is_not_the_newest_changes_nothing` |
| :370 späte Antwort nach Aus→An; :385 An belebt keine alte Evidenz; :398 Replay mit frischer Quellzeit, alter Ankunft | Golden `opting-in-again-needs-a-fresh-tick-and-asks-again`, `the-master-switch-off-then-on-asks-nothing-without-a-tick`, `a-replayed-tick-ages-by-its-first-arrival` |
| :410 Replay erneuert Ankunft nicht | Golden `a-replayed-tick-renews-nothing`; `a_replayed_tick_asks_for_nothing_and_renews_nothing` (Benachrichtigung entfällt: das Overlay zeichnet jeden Frame aus dem Stand) |
| :426 alt/zukünftig/alte Ankunft nicht admittiert | Golden `a-tick-observed-1201-ms-ago-is-not-admitted-1200-ms-ago-is`, `the-arrival-of-a-tick-is-judged-on-the-monotonic-clock`, `the-route-ends-with-the-live-evidence-…`; `the_evidence_is_fresh_up_to_and_including_1200_ms_on_both_clocks`; Gate-Regeln: Ticket 68 (`gate.rs`, `evidence_clock.rs`) |
| :455 `get` ändert die Identität nicht | `reading_the_snapshot_never_changes_the_session` |
| :494 `reset`; :506 `dispose`; :523 `onChange` | entfällt: `overlay.js` ruft `reset` nie, der Controller lebt so lange wie der Store, kein Listener (Frame-Zeichnen) |
| :541 Fehler/ungültige Antworten → unavailable ohne Anfrage-Sturm; :586 alte Route überlebt keinen Fehler | Golden `an-unavailable-answer-…`, `a-failed-request-shows-nothing-and-does-not-storm`, `an-invalid-answer-shows-nothing`, `a-failed-request-of-the-next-session-leaves-no-old-route`; `an_explicit_unavailable_keeps_its_source_time_and_every_failure_loses_it`; `validateResponse`-Golden (17) |
| :597 Timeout gegen höchste Sollzeit + 45 s; :617 späte Antwort schon ausgelaufen | Golden `the-route-follows-the-timeout-of-its-last-step`, `an-answer-past-its-timeout-is-timed-out`; `a_timed_out_route_keeps_who_it_was_for_and_loses_its_steps` |
| :659 nummerierte Schritte, Sollzeiten, Quelle, UTC-Zeit | Golden `blue-route-appears-with-the-answer`, `the-fetch-time-is-an-iso-string-for-every-year-range`; `the_shell_paints_the_blue_route`, Snapshot `jungle_route_panel_blue` |
| :677 Zeiten ceil, keine Restzeit; :684 nie Fortschritt | Golden `times-round-up-to-whole-seconds`, `ticks-keep-…`; `the_route_never_claims_progress` |
| :696 ohne Geometrie Liste mit Hinweis, keine Marker | Golden `an-invalid-saved-frame-blocks-every-fallback`; Snapshot `jungle_route_panel_note` |
| :705 jedes globale Gate/Kontext leert beide Hosts | Golden `the-game-must-be-in-the-foreground`, `the-hold-key-opens-the-panel`, `a-custom-hold-key`, `move-mode-and-a-hidden-window-show-no-route`, `only-an-exact-map-11-is-admitted`, `an-unknown-team-is-not-red`, `the-master-switch-…` |
| :754 Timeout-Grenze max+45 noch sichtbar; :772 veralteter Controller-Stand ohne Marker | Golden `the-route-follows-the-timeout-of-its-last-step` (205 sichtbar, 205,001 weg), `the-route-ends-with-…`, `a-replayed-tick-ages-…` |
| :786 Bewegungsmodus: Platzhalter ja, Route nie | Golden `move-mode-and-a-hidden-window-show-no-route`; `move_mode_shows_the_frame_and_the_hidden_window_nothing` (Platzhalter/Rahmen gehören der Shell, Ticket 69) |
| :809 gleiche Eingabe baut das DOM nicht neu (Ring startet nicht neu), neue Eingabe schon | Golden `ringRestarted` in `ticks-keep-…`, `the-language-changes-the-texts-and-rebuilds-the-ring`, `the-window-origin-and-scale-move-the-path`; `the_animation_restarts_only_with_a_new_ring` |
| :822 Gegnertracker unberührt | `the_route_stays_apart_from_the_enemy_tracker` |
| :843 zwölf Camps bei DPI/Spiegelung/negativem Ursprung; :870 gespeicherter Anker; :890 ungültige Anker/Geometrie leeren die Ebene; :912 Marker-Größe 13·S mit Mindestmaß | `computePoints`-/`markerMetrics`-Golden (17); Golden `the-minimap-flip-mirrors-the-frame-not-the-camps`, `a-second-monitor-with-a-negative-origin`, `the-window-origin-and-scale-move-the-path`, `a-saved-camp-anchor-wins-…`, `a-saved-anchor-outside-the-frame-…`, `an-invalid-saved-frame-…`, `a-window-origin-that-is-not-known-yet`, `the-minimap-scale-and-global-scale-size-the-markers` |
| :957 Farben, Reihenfolge, Formen; :981 ein Schritt ohne Linie | Golden (Füllungen/Striche als Strings); `the_colours_are_what_the_overlay_document_computes`; Snapshots `jungle_route_path_*`; `a-single-step-has-no-link` |
| :989 Stylesheet: versteckte Hosts bleiben versteckt, Ebene ohne Eingabe über der Heatmap, Ring ruhig ohne Animation | `the_ring_keyframes_are_what_chromium_interpolates`, `the_ring_stands_still_when_the_animation_is_off` (CSS selbst gegen Chromium); `[hidden]` hat in egui kein Gegenstück, die Ebene fragt nichts ab (`pointer-events: none`) und liegt in `paint_minimap` zwischen Beobachtungsebenen und Werkzeug |

**Zuordnung `tests/preview/jungle-route.spec.js`:**

| Spec | Neuer Test |
|---|---|
| `ingame-jungle-route` und `-red`: Liste, drei Ziffern, zwei Linien in der echten Overlay-Seite | `the_shell_paints_the_blue_route`/`_red_route`; Golden `blue-/red-route-appears-with-the-answer` (3 Punkte, 2 Linien, Ziffern „1“–„3“, Ring); Ebene `aria-hidden`/inert: kein Zugriff in `paint_path`; Texte, Quelle und Abrufzeit = Antwortzeit; keine Fortschrittsworte; über die 1200 ms hinaus bei laufenden Ticks sichtbar (`ticks-keep-…`); genau ein Aufruf `{championKey: LeeSin, side}` (Golden `requests`); Tracker unberührt (`the_route_stays_apart_from_the_enemy_tracker`) |
| neue Sitzung, Aus, TTL, unbekannter Champion, fehlerhafte Karte verstecken die Route; verspätete Antwort belebt nichts | Golden `the-route-ends-with-the-live-evidence-…`, `only-an-exact-map-11-is-admitted`, `a-new-champion-side-or-player-asks-again` (Diana: nichts, kein Ersatzplan), `a-late-answer-of-the-old-session-stays-silent`, `the-opt-out-clears-at-once-and-a-late-answer-revives-nothing` |
| Dashboard: Schalter per Zeiger/Tastatur, bleibt nach Neuladen, Hauptfenster fragt keine Route | Hauptfenster (Dioxus), Ticket 49 (`jungleRoute_v1`-Karte); im Overlay-Prozess stellt nur der Controller die Anfrage |

**Gates** (Worktree-Wurzel): `scripts/gates.sh rust` Exit 0 (fmt, clippy `-D warnings`, 2136 Tests der neutralen Crates und der Dioxus-Crate, davon 25 in `panel_jungle_route`, 9 in `overlay_jungle_route_controller`), `scripts/gates.sh win` Exit 0, `scripts/gates.sh js` Exit 0 (720/720 Node-Tests, `oracle:check` inkl. `overlay_jungle_route_panel.json ok (58 cases)` und `overlay_theme.json ok`).

**Abweichungen.**
1. Dateien über „Ändere/Erzeuge“ hinaus: `companion-core/src/overlay/jungle_route.rs` (Controller und Ansicht gehören nach Core), `companion-overlay/src/{jungle_route,store,app,main,theme,lib}.rs`, `src/panels/mod.rs`, `tests/{jungle_route_replay/mod.rs,common/mod.rs,minimap_replay/mod.rs}` (Helfer: `ring_golden`, `HandClock::advance_mono`), `companion-core/tests/overlay_jungle_route_controller.rs`, Orakel (`overlay_jungle_route_panel.mjs`, `_overlay_boot.mjs`, `export-overlay-theme.mjs`), Golden (`overlay_jungle_route_panel.json`, `overlay_theme.json`). Keine neue Dependency. `CHANGELOG.md`/`STATE.md` unberührt. `app.rs`-Änderungen klein und lokal (Feld, Ansicht je Frame, Größenmessung, ein `else if` für das Panel, Pfad in `paint_minimap`, Methode im Trait).
2. Die Admission bleibt `admit_live` (Wert-Hülle für das Golden); der Controller liest ihre Antwort in einen typisierten Satz Felder ein, statt sie ein zweites Mal zu implementieren.
3. Die Ansicht entscheidet zusätzlich aus der Nutzlast (`evidence_allowed`, `map_allowed`) und gibt damit `liveEvidenceAllowed`/`liveMapAllowed` wieder, soweit sie nicht schon das Gate (Master, Schalter, Hold, Fenster, Alter) tut.
4. Das Overlay zeichnet jeden Frame aus dem Controller-Stand; das JS zeichnet an seinen Ereignissen und hält das DOM dazwischen. Unterschiede nur an Grenzen, die das Orakel prüft (kein Op ist von der Prüfung ausgenommen).
5. Linien mit runden Enden sind ein geschlossener Kapsel-Polygonzug (8 Segmente je Halbkreis), der Ziffern-Umriss (`paint-order: stroke`) 16 Kopien des Textes im Abstand der halben Strichbreite. Der Ring wird als Kreisring gemalt (Mittellinie `scale·size/2 − scale`, Breite `2·scale`), nicht als Element mit Transform.
6. Schriften: Familie `CssMono`/`CssMonoBold` wie bei Ticket 33 (CSS: `var(--font-mono, "Fira Code", Consolas, monospace)`; Titel, Nummer und Ziffern `font-weight: 800` → fett); ohne Windows-Consolas die eingebettete JetBrains Mono.
7. `--preview <szenario>` und der Testrahmen beantworten keine Route (`Shell::fetch_jungle_route` ist dort leer): die Route bleibt „loading“ und zeigt nichts, wie die Seite vor einem Backend.

**Offen bis Push.**
- Windows-Laufzeit des Aufrufs: `PipeShell::fetch_jungle_route` → Session → `get_jungle_route` im Hauptprozess (nur per Cross-Clippy gebaut; Argumentform `{championKey, side}` und `JungleRouteSide` durch `companion-ipc`-Tests gepinnt), Buchung der Antwort im geteilten Store, Wiederzeichnen nach dem Idle-Takt (≤ 250 ms).
- Ring-Takt unter Windows (`SPI_GETCLIENTAREAANIMATION` für Reduced Motion, 60-Hz-Takt `RING_FRAME`), Glyphen von Consolas Bold (Titel, Zahlen, Ziffern), Snapshots stammen von Linux/lavapipe mit JetBrains Mono; Abgleich der Animation mit WebView2 statt Chromium.

CHANGELOG-Zeile: - **Jungle-Route (Ticket 34):** das egui-Overlay zeigt die statische Jungle-Route wie das Webview-Overlay: die Liste mit Camp-Reihenfolge, Sollzeiten, Quelle und Abrufzeit und den Pfad auf der Minimap mit nummerierten Schritten und dem pulsierenden Ring um das erste Ziel (Rand wächst je Puls von ~1,44 auf 2 px; steht still bei `uiAnim_v1 = "0"` und bei „Animationen aus“ in Windows, Neuzeichnen im 60-Hz-Takt nur, solange der Ring läuft). Hinter Smite, Map 11 und Sitzung (`admit_live`), `jungleRoute_v1`, Master, Hold-Taste, sichtbarem Fenster und frischer Live-Evidenz auf der einen monotonen Uhr; die Route wird einmal je Sitzung/Champion/Seite über `get_jungle_route` mit Anfrage-Identität geholt, veraltete Antworten und Fehler werden verworfen, ein Sitzungswechsel verwirft die alte Route, und sie endet 45 s nach der höchsten Sollzeit. Controller und Ansicht als pure Funktionen in `companion-core`, gepinnt an 58 Orakelfälle (248 Ops) der echten Overlay-Seite in jsdom; Farben und die Ring-Animation (Dauer, Beschleunigung, Ruhezustand) gegen Chromium. **Warum:** das Webview-Overlay entfällt mit dem Cutover. **Gates:** `scripts/gates.sh rust`, `win` und `js` grün.

### Nachbesserung (Review)

Der Ring beginnt nach dem Wiedereinschalten der Animation (`uiAnim_v1` "0" → "1" oder Reduced Motion aus) bei unveränderter Route wieder beim ersten Keyframe (`RingClock::observe` bekommt den Animationszustand und setzt den Start beim Übergang aus → an zurück; Test `the_ring_starts_again_when_the_animation_is_switched_back_on` rot→grün, Mutationsprobe „Start nicht zurückgesetzt“ rot, Chromium-Orakel `reEnabled` in `overlay_theme.json`).
