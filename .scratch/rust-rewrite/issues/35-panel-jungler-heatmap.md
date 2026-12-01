# 35 — Panel: Gegner-Jungler und Heatmap
Status: resolved
Blocked by: 33, 17
Phase: P3
Type: task

## Ziel
`#jungler` zeigt den Jungler-Status, `#jungler-heatmap` die Wahrscheinlichkeitszellen mit Fade auf der Minimap wie das Webview-Overlay.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/jungle-tracker.js` (Render-Teile: Statuskarte, Heatmap-Canvas, Respawn-Chip), `ui/jungle-tracker.css`
- `CHANGELOG.md` Abschnitt „Performance: Jungle Tracker ingame entlastet"
- Tests: `jungle-tracker.test.mjs` (DOM-Fälle), `tests/preview/jungle-pulse.spec.js`

## Ändere/Erzeuge
- `crates/companion-overlay/src/panels/{jungler,heatmap}.rs`, `tests/{panel_jungler,heatmap}.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Status aus `companion_core::overlay::jungler::derive_jungler_status`; MIA-Puls als Animation, die bei `uiAnim_v1 = "0"` stillsteht.
2. Heatmap: Blobs aus `blob_specs` und `heatmap_plan`, gezeichnet mit dem egui-Painter; Fade 350 ms, Zwischenbilder höchstens mit 30 Hz, erstes und letztes Bild immer.
3. Zeichne nur Wahrscheinlichkeitszellen, keinen Positionspunkt.

## Orakel
kittest für die Zustände gesichtet, MIA, tot, Tracker aus; ein Test zählt die Repaint-Anforderungen während eines Fades (höchstens 30 je Sekunde). Mutationsprobe am Fade-Ende.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Zuordnung für die DOM-Fälle aus `jungle-tracker.test.mjs` und den Overlay-Teil von `jungle-pulse.spec.js`.
- Commit `feat(overlay): add the enemy jungler panel and heatmap`.

## Grenzen
Nur Schätzflächen; keine Information, die das Spiel nicht zeigt.

## Answer

**Gebaut.** Das egui-Overlay zeigt den Gegner-Jungler wie das Webview-Overlay: die Statuskarte `#jungler` (Plattentitel, Karte in fünf Stufen, Sichtungsstreifen, Schätzungs- und Sprachhinweise, MIA-Glühen, Streifenpuls) und die Wahrscheinlichkeitsebene `#jungler-heatmap` über der Minimap (Blobs mit 350-ms-Überblendung, Schätzungs-Tag, Respawn-Chip). Es werden nur Wahrscheinlichkeitszellen gezeichnet, nie ein Positionspunkt.

- **`companion_core::overlay::jungler_page` (neu, pur, keine Uhr):** `Page` hält wie die Seite einen DOM-Stand, den sie bis zum nächsten Render behält: der Controller von `createController` (`Tracker`: Revisionsregel, Spielzeituhr, Empfangsstempel je Sichtung und je Frame, `isGameLive`), `render_panel` (= `createPanelView.render`: Karteninhalt über `derive_jungler_status`, Texte über `i18n`, Streifen über `sighting_strip`, Stale-Wächter, 1-s-Intervall), `render_heat` (= `createHeatmapView.render`: Plan über `heatmap_plan`, Rechteck über `minimap_css_rect`, Frist-Timer über `next_heat_deadline_ms`) und `Fade` (= `createHeatmapRenderer`: 350 ms, Ziele mit höchstens 30 Hz phasenfest zum Start, erstes und letztes Bild immer, Blobs über `blob_specs`). Timer laufen zu ihrem eigenen Zeitpunkt (`run_timers`), auch wenn der Frame spät kommt. Dazu `glow_opacity`/`strip_glow` (die CSS-Kurven `jungle-pulse` und `jungle-sighting-pulse`). Eine Uhr: Alter und Fristen zählen auf der monotonen Linie des Stores; die Wanduhr platziert nur `observedAtUnixMs` auf ihr (Alter bei Ankunft).
- **Store (`store.rs`):** der Page-Zustand liegt im `OverlayState`; gerendert wird an den Stellen, an denen die Seite rendert: Tracker-Snapshot (`controller.onChange`), `live` bei sichtbarem Fenster (`renderAllPanels`), Hold-Flanken und `overlayHold_v1`-Änderung (`applyHoldVisibility`, nicht im Move-Mode), Move-Mode ein/aus, Master-Meldung, Fenster zeigen/verbergen, Ursprungswechsel. `run_jungler(now)` lässt die fälligen Timer und das fällige Überblend-Bild laufen, `jungler_wake` sagt der Shell, wann sie wieder dran ist (plus 1 ms). `Speech` (Zustand der Sprachausgabe) ist Eingabe (`set_speech`), die Ticket 36 füllt; Standard „bereit“.
- **Shell (`app.rs`, `jungler.rs`):** jede Frame-Runde meldet Fensterursprung und Reduced-Motion an den geteilten Store und lässt `run_jungler` laufen; die Karte ist ein verschiebbares Panel im Stack (Anker 0,37/0,2, gemessene Größe, Klemmen), die Ebene liegt zwischen den Beobachtungsebenen und dem Routenpfad (z-index 15 gegen 16). `PulseClock` hält den Start der CSS-Animationen: jeder Render der Seite baut die Elemente neu, also beginnen Glühen und Streifenpuls bei jedem Render von vorn; bei `uiAnim_v1 = "0"` und Reduced Motion steht alles still, beim Wiedereinschalten beginnen sie wieder am ersten Keyframe (wie der Ring aus Ticket 34); 60-Hz-Neuzeichnen nur, solange die sichtbare Karte etwas animiert. Der Move-Mode zeigt den Karteninhalt, den der letzte Render hinterließ (die Seite rendert dort nicht), ein leerer/ausgeblendeter Zustand bekommt den Platzhalter aus Ticket 69.
- **Malen (`panels/jungler.rs`, `panels/heatmap.rs`, `theme.rs`):** `paint` nur aus dem Modell. Karte: gemessene Plattengröße (Breite 190–320 px, Titel, Karte mit senkrechtem Verlauf wie `linear-gradient`, Icon-Kasten 28 px, Chip, Streifen, Notizen), `Boxes` liefert die Rechtecke aller Elemente; das MIA-Glühen ist der `box-shadow: 0 0 14px` als Gauß-Schatten (σ = 7 px), nur außerhalb der Karte, als Textur mit der Deckkraft der Animation. Ebene: der Canvas wird wie der Browser aus den Blobs zusammengesetzt (`source-over`, danach `opacity: 0.55` des Elements) und als Textur gezeigt (neu nur bei einem neuen Bild, also höchstens 30 Hz). Schriften nach den CSS-Stapeln: Karte `"JetBrains Mono", …` (eingebettet, fett über `BOLD_FAMILY`), Ebenen-Texte `var(--font-mono, …)` (`css_mono`). `JunglerPalette` in `Theme` mit den Werten aus `ui/jungle-tracker.css`.

**Orakel.**
- Seite in jsdom: `tools/oracle/cases/overlay_jungler_panel.mjs` bootet die echte `overlay.html` mit `jungle-tracker.js` und `overlay.js` (`_overlay_boot.mjs` hat dafür die Option `tracker`: Intervalle, `requestAnimationFrame` auf einem 60-Hz-Raster, aufzeichnender Canvas-Kontext, `matchMedia`, Sprachausgabe da/fehlt; die anderen Seiten-Goldens bleiben byte-gleich) und treibt nur die Ränder (Events, Speicher, beide Uhren, Fensterursprung/DPR). Golden `crates/companion-core/tests/golden/overlay_jungler_panel.json`: 76 Fälle, 347 Ops, 219 Canvas-Befehle; je Op Kartenbaum (`hidden` und Kinder), „Karte neu gebaut“ (neue Elemente starten die CSS-Animationen neu), Ebene samt Canvas-Größe, und jeder Canvas-Befehl mit der Anzeigezeit, zu der er lief. `tests/panel_jungler.rs` und `tests/heatmap.rs` spielen jeden Fall über den Produktionspfad nach (`receive_event`, `set_window_visible`, `set_window_origin`, `run_jungler` zu den fälligen Zeitpunkten und auf dem 60-Hz-Raster, Hand-Uhren mit Bruchteil-Millisekunden): alle 347 Snapshots und 219 Befehle stimmen, kein Op ist ausgenommen. Fades starten 1 ms neben dem 30-Hz-Raster, weil die Seite Gleitkomma-Millisekunden vergleicht und die Shell ihre Uhr in Nanosekunden liest.
- Browser (`tools/oracle/export-overlay-theme.mjs`, Szenen durch die echten Renderer der Vorschau): 41 Elementfarben (`jungler.*`: Platte, Titel, Icon, Namen, vier Stufen mit Rand, Verlauf oben/unten, Chip und Chip-Rand, Muted, Streifen, Notizen, Tag, Respawn-Chip, Glühen); dazu `jungler` mit dem Glühen (35 Stützstellen von `jungle-pulse` an der echten `::after`-Animation, Dauer/Richtung/Wiederholung/Kurve/Schatten/Inset), dem Streifenpuls (35 Stützstellen), Reduced Motion (`animation: none`, Deckkraft 0) und `html.no-anim` (läuft in der Seite weiter, siehe Abweichung 3), den 15 Pixeln des echten Canvas-Renderers (`getImageData`) und den Kästen von acht Zuständen. Zweiter Lauf von `--check` unverändert (der Sensor-Zeitstempel des Frames wird auf 0 gesetzt, damit er deterministisch ist).
- Tests gegen das Browser-Golden: `the_colours_are_what_the_overlay_document_computes` (jede Farbe), `the_glow_keyframes_are_what_chromium_interpolates` (Abweichung < 2e-6), `the_strip_pulse_is_what_chromium_interpolates`, `reduced_motion_leaves_the_card_without_a_glow_or_a_pulse`, `the_page_keeps_pulsing_without_animations_where_the_card_stands_still`, `the_canvas_is_what_chromium_draws` (Alpha ±2, Farbe nach Byte-Genauigkeit, inkl. überlappender Blobs), `the_card_has_the_boxes_the_page_has` (Abstände zwischen den Elementen in sieben Zuständen gegen Chromium; absolute Höhen hängen an der Ausweichschrift der Orakelmaschine, wie in Ticket 69), `the_card_is_as_wide_as_its_widest_element_between_190_and_320` (340 px bei langem Text wie in Chromium), `the_glow_is_the_boxs_shadow_…` (Gauß-Rand).
- kittest: `the_shell_paints_the_card_in_every_state` (gesichtet, tot, tot ohne Respawnzeit, MIA Warnung/Gefahr, verblassend, unbekannt, ohne Jungler, Kalibrierung nötig, nicht unterstützt, Streifen, Sprachhinweis), `a_tracker_that_shows_nothing_leaves_the_card_out` (Tracker aus/Spiel vorbei/aus-, wartend-, nicht verfügbar-Zustände), `the_card_follows_the_hold_key`, `the_master_switch_hides_the_card`, `a_hidden_window_paints_no_card`/`…_no_layer`, `move_mode_keeps_the_card_as_it_was_…` (Einfrieren, Ende mit Render), `an_empty_card_shows_its_name_in_move_mode`, `the_language_is_validated_like_the_pages` (`de_DE` → Englisch, Korean bewusst nicht gemalt, siehe unten), `the_card_is_placed_where_the_page_puts_it`, `the_switch_is_the_snapshots_config_and_not_a_stored_value`, `the_card_asks_for_frames_only_while_something_moves` (≤ 16,7 ms nur beim Glühen; mit `uiAnim_v1 = "0"`, Reduced Motion, Hold-Versteck und ohne Glühen im Leerlauf), `the_fresh_strip_pulses_twice_and_then_stops_asking_for_frames`, `the_pulse_begins_where_the_page_built_the_card`, `animations_switched_back_on_begin_at_their_first_keyframe`; Ebene: `the_shell_paints_the_canvas_over_the_minimap_and_nothing_elsewhere`, `the_layer_leaves_the_screen_in_move_mode_and_comes_back`, `the_respawn_chip_sits_in_the_middle_of_the_layer`, `only_probability_cells_are_drawn_never_a_position`, `animations_switched_off_paint_a_changed_frame_at_once`.
- **Repaint-Zählung während eines Fades:** `a_fade_asks_for_at_most_30_frames_a_second_and_none_after_it` (die Fensterschleife des Rigs: Frame, Uhr auf den vom Frame verlangten Zeitpunkt, nächster Frame): 11–13 Bilder je Fade, höchstens 14 angeforderte Frames, Abstand zwischen Zwischenbildern ≥ 33,3 ms, letzter Frame bei 350 ms, danach Leerlauf-Takt, höchstens 30 Frames in jeder Sekunde; `fades_one_after_the_other_still_stay_within_30_frames_a_second` (alle 400 ms ein neues Bild: ebenfalls ≤ 30 je Sekunde); `a_layer_that_does_not_fade_needs_no_frames`.
- Snapshots (Linux/lavapipe; zweiter Lauf ohne `UPDATE_SNAPSHOTS` unverändert): `jungler_card_warning|danger_glow|danger_still|safe|info|muted|none|strip|state_note|german_speech`, `heatmap_cells|fade|respawn|overlap`. Core-Tests ohne Seite: `companion-core/tests/overlay_jungler_page.rs` (8).

**Rot-Beleg.** Test zuerst gegen Stubs (`Page::accept` gibt `false`, `render_*` leer): `cargo test --locked -p companion-overlay --test heatmap` → Exit 101, `the_layer_reproduces_the_js_golden` FAILED: „status-spotted op 0 ("snapshot") heat.hidden left: Bool(true) right: Bool(false)“; danach erst die Implementierung (beide Replays im ersten vollständigen Lauf grün; der erste Karten-Lauf zeigte, dass das Orakel den Platzhalter der Shell (`.op-move-hint`, Ticket 69) als Kartenkind aufzeichnete – er steht jetzt nicht mehr im Karten-Golden). Weitere Rot-Läufe auf dem Weg: Wiederholung desselben Fades erzeugte 20 statt ≤ 14 Frames (Uhr auf eine Nanosekunde vor der Fälligkeit; Korrektur: Wake-Aufschlag von 1 ms), 31 Frames je Sekunde (die Rig-Schleife zählte einen nicht angeforderten Frame mit).

**Mutationsproben** (je eine Stelle per Skript ersetzt, Tests der drei Dateien gelaufen, Original per Vergleich zurückgeprüft):

| Mutation | Rot |
|---|---|
| Fade-Ende: `FADE_MS` 350 → 351 | `the_layer_reproduces_the_js_golden` |
| Fade-Ende: letztes Bild erst bei `progress > 1` | `the_layer_reproduces_the_js_golden` |
| 30-Hz-Deckel: 1000/30 → 1000/60 | Golden, `the_fade_draws_its_first_image_…`, beide Repaint-Zählungen |
| 30-Hz-Ziel ab letztem Bild statt ab Fade-Start | Golden, `the_fade_draws_its_first_image_…`, `the_layer_half_way_through_a_fade` |
| erstes Bild nicht immer | Golden, `the_fade_draws_its_first_image_…` |
| Status: MIA-Gefahr ab 46 s | `the_card_reproduces_the_js_golden` |
| Status: tot schlägt gesichtet nicht mehr | Golden (`status-dead-beats-spotted`) |
| Status: gesichtet schlägt MIA nicht mehr | Golden, `an_info_card`, 2 Shell-Tests |
| MIA-Puls steht nicht still (Glühen ohne Animation) | `animations_switched_back_on_begin_at_their_first_keyframe` |
| `uiAnim_v1` ignoriert | `animations_switched_off_paint_a_changed_frame_at_once`, `the_card_asks_for_frames_only_while_something_moves` |
| Fade überblendet trotz „Animationen aus“ | `a_fade_stands_still_without_animations_…`, `animations_switched_off_…`, Golden |
| Puls beginnt nach Wiedereinschalten nicht von vorn | `animations_switched_back_on_begin_at_their_first_keyframe` |
| Render startet den Puls nicht neu | `the_pulse_begins_where_the_page_built_the_card` |
| Spiel vorbei erst nach 16 s | Golden, `a_timer_runs_at_its_own_moment_…`, `a_tracker_that_shows_nothing_…` |
| Streifen-Intervall 2 s | Golden |
| Move-Mode rendert die Karte | Golden |
| Hold-Flanke rendert die Karte nicht | `the_card_follows_the_hold_key`, Golden, `the_pulse_begins_…` |
| Schalter wieder aus dem gespeicherten `jungleTracker_v1` | 12 Shell-Tests inkl. `the_switch_is_the_snapshots_config_…` |
| Wake ohne Aufschlag | beide Repaint-Zählungen |
| Glühen σ 6 statt 7 px | `a_danger_card_with_its_glow`, `the_glow_is_the_boxs_shadow_…` |
| Canvas-Deckkraft 0,5 | `the_canvas_is_what_chromium_draws`, 3 Snapshots |
| Blobs ohne `source-over` | `the_canvas_is_what_chromium_draws` |
| Breite ohne 320-Deckel | `the_card_is_as_wide_as_…`, Snapshot |

**Zuordnung `ui/tests/jungle-tracker.test.mjs`** (Golden = `overlay_jungler_panel`, „rein“ = Golden von Ticket 14 `overlay_jungler`):

| Node-Test | Neuer Test |
|---|---|
| :40 Bridge hydriert, nimmt Events an, speichert Antwort | Events: Golden `an-older-revision-changes-nothing`, Core `a_snapshot_of_an_older_or_equal_revision_is_dropped`; Hydration und `set_jungle_tracker_config` laufen nicht im Overlay-Prozess (Hauptfenster/Backend, Ticket 49) |
| :68 falsches Schema/Status/Revision/Config | rein (`validateSnapshot`); Golden `an-invalid-snapshot-changes-nothing` |
| :76 disabled/waiting tragen nichts mit | Golden `state-disabled-shows-nothing`, `state-waiting_game-shows-nothing`; rein |
| :85 kaputte Zellen | rein |
| :91 Statusvorrang | Golden `status-*` (u. a. `dead-beats-spotted`, `spotted-beats-mia`, `mia-danger-from-45-seconds`, `unseen-mia-without-evidence`); `the_shell_paints_the_card_in_every_state` |
| :108 / :119 Faktoren, Blob-Alpha/Farbe | rein; Golden `blob-colours-and-alphas-follow-the-cells` |
| :132 / :147 / :155 Heatmap-Plan, Respawn-Chip, Gates | Golden `the-layer-follows-the-gates-of-the-plan`, `the-layer-needs-the-master-switch-and-not-move-mode`, `a-respawn-chip-replaces-the-cells`, `a-frame-before-1-15-has-no-estimate-note`, `the-stale-game-hides-the-layer-at-its-deadline`; `the_respawn_chip_sits_in_the_middle_of_the_layer` |
| :167 Minimap-Geometrie | rein; Golden `the-window-origin-and-scale-place-the-layer`, `a-window-origin-that-is-not-known-yet` |
| :196 erstes Bild sofort, Überblendung 350 ms, Reduced Motion | Golden `a-changed-frame-fades-over-350-ms-on-30-hz-targets`, `a-fade-runs-through-the-whole-350-ms-frame-by-frame`, `reduced-motion-paints-a-changed-frame-at-once`; Core `the_fade_draws_its_first_image_…` |
| :214 gleiche Zellen, neue Streuung | Golden `identical-cells-with-a-new-spread-repaint-at-once`, `a-spread-change-mid-fade-is-a-new-target` |
| :224 gleiches Ziel mitten im Fade | Golden `the-same-target-in-a-later-snapshot-keeps-the-running-fade`, `a-new-target-mid-fade-starts-from-the-committed-image` |
| :235 Verbergen räumt und bricht ab | Golden `hiding-clears-and-cancels-a-running-fade`, `every-hidden-render-clears-the-canvas-again`, `move-mode-clears-the-canvas-…`, `a-resize-cancels-the-fade-and-draws-at-once`, `a-different-minimap-size-redraws-without-a-fade` |
| :286 Zeichenbefehle gleich Formelreferenz | Golden (jeder Befehl samt Alpha/Farbe/Radius aus der laufenden Seite); `the_canvas_is_what_chromium_draws` |
| :306 / :324 30-Hz-Ziele, erstes/letztes Bild | Golden (219 Befehle mit Zeit), `a_fade_asks_for_at_most_30_frames_a_second_and_none_after_it`, Core `the_fade_draws_its_first_image_…` |
| :349 Hilfsgerät `controllerHarness`, :361 ältere Revisionen | Golden `an-older-revision-changes-nothing` |
| :372 / :382 / :390 / :399 Config-Befehle | Hauptfenster/Backend (Ticket 49), nicht Overlay |
| :407 Spiel läuft nur bei bewegter Uhr (15 s) | Golden `the-game-is-over-after-15-seconds-without-a-moving-clock`, `a-moving-clock-restarts-the-window`, `a-snapshot-without-a-game-time-counts-from-its-observation`, `a-snapshot-observed-in-the-future-counts-from-now`, `a-snapshot-observed-long-ago-is-stale-at-once`; Shell `a_tracker_that_shows_nothing_…` |
| :418 Streifen: 5 s Puls, 180 s Ablauf | Golden `the-strip-runs-from-the-local-receipt`; rein (`sightingStrip`) |
| :431 / :446 / :461 Sichtung: Empfang bei Ankunft, Wiederholung, neue Sitzung | Golden `a-repeated-sighting-keeps-its-first-receipt`, `a-sighting-older-than-the-strip-lifetime-in-an-event-still-shows`, `a-new-session-gives-the-same-sighting-a-new-receipt`, `a-snapshot-without-a-session-has-no-strip` |
| :454 Alarm bei erster Sicht schon älter | nur Hydration (Antwort/Getter); das Overlay bekommt nur Events (Abweichung 7) |
| :470 / :486 Frame lebt 3,5 s ab Ankunft | Golden `a-frame-already-old-on-arrival-lives-from-its-arrival`, `cells-draw-at-once-and-fade-out-3-5-seconds-after-arrival` |
| :518 nur ein neuer Frame erneuert die Frist | Golden `only-a-new-frame-renews-the-frame-lifetime` |
| :543 hydrierter/befehlsgelieferter Frame ohne Empfang | nur Hydration (Abweichung 7); ein Event bekommt immer einen Empfang |
| :564–:627 Sprachansagen | Ticket 36 (`Speech` ist hier Eingabe; Golden `a-missing-speech-engine-is-reported-while-callouts-are-on`) |
| :628 / :658 / :672 / :692 / :717 Kalibrier-Vorschlag, Settings | Hauptfenster (Ticket 49/53) |
| :740 / :756 Statuskarte im Live-Tab | Hauptfenster (Live-Tab) |
| :772 Overlay erklärt fehlende Kalibrierung | Golden `state-needs_calibration-with-a-reason`, `state-needs_calibration`, `state-unsupported*`, `state-loading_icons`; `the_shell_paints_the_card_in_every_state` |
| :788 Anzeigemodell trennt wartend/veraltet/nicht verfügbar/Tracking | Golden `state-*-shows-nothing`, `the-game-is-over-…`, `the-estimate-note-follows-the-frame-and-its-lifetime` |

**Zuordnung `tests/preview/jungle-pulse.spec.js` (Overlay-Teil):**

| Spec | Neuer Test |
|---|---|
| Overlay: MIA-Glühen pulsiert die Deckkraft von `::after` mit festem Schatten (Name `jungle-pulse`, 1 s, alternate, infinite, `position: relative`, nur `opacity`, `pointer-events: none`) | `the_glow_keyframes_are_what_chromium_interpolates` (dieselben Fakten und 35 Stützstellen), Snapshot `jungler_card_danger_glow`, `the_glow_is_the_boxs_shadow_…`, Golden `status-mia-danger` |
| Overlay: Reduced Motion zeigt kein Glühen (`animation none`, Basis-Deckkraft 0, Schatten bleibt) | `reduced_motion_leaves_the_card_without_a_glow_or_a_pulse`, `the_card_asks_for_frames_only_while_something_moves` (Reduced Motion), `animations_switched_back_on_begin_at_their_first_keyframe` |
| Hauptfenster-Statuskarte teilt den Puls und zeigt unter `.no-anim` kein Glühen | Hauptfenster (Live-Tab), nicht Overlay; die Overlay-Seite stoppt unter `.no-anim` nicht (Abweichung 3) |

**Gates** (Worktree-Wurzel): `scripts/gates.sh rust` Exit 0 (fmt, clippy `-D warnings`, 2254 Tests der neutralen Crates und der Dioxus-Crate; davon 33 in `panel_jungler`, 15 in `heatmap`, 8 in `overlay_jungler_page`), `scripts/gates.sh win` Exit 0, `scripts/gates.sh js` Exit 0 (720/720 Node-Tests, `oracle:check` mit `overlay_jungler_panel.json ok (76 cases)` und `overlay_theme.json ok`).

**Abweichungen.**
1. **Schalter:** Die Karte und das Gate (`gate_input_for`) lesen den Schalter aus der Config des Snapshots (`snapshot.config.enabled`, `ui/jungle-tracker.js:707`), nicht mehr aus dem gespeicherten `jungleTracker_v1` (das Backend schreibt beides; ein Ereignis und ein Speicher-Event können einander überholen). Das war die Vorgabe der Seite.
2. **Frische:** `Panel::Jungler` bleibt `Freshness::None` (so sagt es die Answer von Ticket 68: „eigene Regel“). Die Fristen des Trackers (Spielzeituhr 15 s, Frame 3,5 s ab Ankunft, Streifen 180 s) liegen in `jungler_page` auf der monotonen Linie des Stores; die Wanduhr dient nur dazu, `observedAtUnixMs` als Alter bei Ankunft auf diese Linie zu legen. Die Formulierung des Auftrags („Jungler hat eine Altersregel aus Ticket 68“) trifft die Regel der Seite, nicht die Tabelle des Gates.
3. **`uiAnim_v1 = "0"`:** In der Webview-Seite bleibt MIA-Glühen und Streifenpuls dabei an (die Regel `.no-anim` steht in `ui/style.css`, das die Overlay-Seite nicht lädt; das Golden hält es fest, die Überblendung der Heatmap folgt dort nur der System-Einstellung). Auftrag und Ticket verlangen Stillstand bei `uiAnim_v1 = "0"`: Glühen, Puls und Überblendung stehen hier still (Test `the_page_keeps_pulsing_without_animations_where_the_card_stands_still` hält die Abweichung fest).
4. **Heatmap als Textur:** Der Canvas wird auf der CPU wie der Browser zusammengesetzt (Gruppendeckkraft 0,55 erst nach dem Zusammensetzen, nicht je Blob) und als Textur gemalt, statt Kreise einzeln zu malen; so stimmen auch überlappende Blobs mit dem echten Canvas überein.
5. **Icon:** Die Seite fragt `champIconUrl` beim Render; der Katalog liegt hier in der App, also wird die URL beim Malen aufgelöst (das Icon erscheint, sobald der Katalog den Champion kennt, nicht erst beim nächsten Render).
6. **Sprachhinweis:** Der Zustand der Sprachausgabe (`Speech`) ist eine Eingabe des Stores (`set_speech`, Standard „bereit“); Ticket 36 liefert den echten Zustand. Der Hinweis erscheint nur bei `calloutsEnabled`.
7. **Keine Hydration:** Der Overlay-Prozess ruft `get_jungle_tracker_snapshot` und `set_jungle_tracker_config` nicht auf; Snapshots kommen nur als Events. Die Sonderregeln für Antwort-/Getter-Snapshots (kein Empfang bei altem Zeitstempel) entfallen damit.
8. **Neuzeichnen:** Das Glühen einer sichtbaren Gefahrenkarte fordert 60 Hz an, solange die Karte zu sehen ist (die Seite animiert auf dem Compositor); der Streifenpuls nur in seinen 2,4 s. Die Überblendung fordert höchstens ein Bild je 33,3 ms an (plus erstes und letztes).
9. **Dateien über „Ändere/Erzeuge“ hinaus:** `companion-core/src/overlay/jungler_page.rs` (neu; Logik gehört nach Core) mit `mod.rs`, `jungler.rs` (`frame_factor`, `clock_text` jetzt `pub(crate)`), `item_diff/view.rs` (`champion_icon_url`), `companion-overlay/src/{store,app,gate,jungler,lib,theme}.rs` und `panels/mod.rs`, `tests/{jungler_replay,common,gate}`, `companion-core/tests/overlay_jungler_page.rs`, Orakel (`_overlay_boot.mjs`, `overlay_jungler_panel.mjs`, `export-overlay-theme.mjs`) und beide Goldens. Keine neue Dependency; `CHANGELOG.md`/`STATE.md` unberührt; kein Vanguard-/`native-overlay/`-Zugriff; Capture/Estimator im Backend unverändert.
10. **Hinweis am Rand (nicht Teil dieses Tickets):** Das Overlay installiert keine CJK-Schrift; koreanischer Text zeichnet in Produktion als Kästchen (egui-Standard „Tofu“), im kittest-Harness bricht er mit einer Panik ab. Der Sprachtest malt deshalb Deutsch, Spanisch, Englisch und das Französisch-Easter-Egg; Koreanisch ist über das Page-Golden abgedeckt.

**Offen bis Push.**
- Windows-Laufzeit: `SPI_GETCLIENTAREAANIMATION` für Reduced Motion, der 60-Hz-Takt und die Kosten der Textur-Neuerstellung (höchstens 30 Hz) im echten Fenster; Schriften (JetBrains Mono eingebettet für die Karte, Consolas aus dem System für Tag und Respawn-Chip), Glühen/Verlauf im echten WebView2 statt Chromium der Orakelmaschine.
- Snapshots stammen von Linux/lavapipe; Glyphen unter Windows können abweichen.
- Ob der Host dem Overlay beim Verbinden den letzten `jungle-tracker`-Snapshot nachliefert (sonst zeigt die Karte erst den nächsten Event).

CHANGELOG-Zeile: - **Gegner-Jungler und Heatmap (Ticket 35):** das egui-Overlay zeigt den Gegner-Jungler wie das Webview-Overlay: die Statuskarte (gesichtet, tot mit Respawn, MIA mit Warn- und Gefahrenstufe, verblassend, unbekannt; Sichtungsstreifen, Schätzungs- und Sprachhinweis) mit dem MIA-Glühen und dem Streifenpuls, und auf der Minimap die Wahrscheinlichkeitszellen als weiche Blobs mit 350-ms-Überblendung (Zwischenbilder höchstens mit 30 Hz, erstes und letztes Bild immer), Schätzungs-Tag und Respawn-Chip; gezeichnet werden nur Schätzflächen, nie ein Positionspunkt. Jede Entscheidung (Texte, Status, Fristen auf der einen monotonen Uhr, Timer, Überblendung, Rendermomente der Seite, MIA-Puls und sein Neubeginn bei jedem Render) liegt als pure Funktion in `companion-core`, gepinnt an 76 Orakelfälle (347 Ops, 219 Canvas-Befehle) der echten Overlay-Seite in jsdom; Farben, die beiden CSS-Animationen (an 35 Stützstellen) und die Pixel des echten Canvas-Renderers gegen Chromium. Animationen stehen bei `uiAnim_v1 = "0"` und Reduced Motion still und beginnen beim Wiedereinschalten von vorn; neu gezeichnet wird nur, solange etwas läuft (60 Hz für das Glühen, höchstens 30 Zwischenbilder je Sekunde beim Überblenden). Der Move-Mode zeigt den zuletzt gebauten Karteninhalt. **Warum:** das Webview-Overlay entfällt mit dem Cutover. **Gates:** `scripts/gates.sh rust`, `win` und `js` grün.

### Nachbesserung (Review)

Drei Befunde der Prüfung (sol, CHANGES_REQUIRED). Die Abweichungen 1, 2, 3 (Stillstand laut Ticket), 6, 8 und 9 sind angenommen; **Abweichung 5 (Icon beim Malen aufgelöst) und Abweichung 7 (keine Hydration) sind damit aufgehoben**, die Korea-Schrift geht an ein eigenes Shell-Ticket.

**Befund 1 – das Icon gehört zum gebauten Karteninhalt.** Die Seite löst `champIconUrl` beim Bauen der Karte auf (`ui/jungle-tracker.js:637-642`); der Abschluss des Katalogs rendert dieses Panel nicht (`ui/overlay.js:67-72` zeichnet nur Items, Item-Wert und Wards). Jetzt fragt `Page::render_panel` den Katalog beim Bauen (`Env::icon`, `IconLookup`; der Store bekommt die Auskunft vom Katalog: `ItemCatalog::champion_icon_lookup`, je Frame und in `main.rs` gesetzt) und `Head::icon` hält die URL (oder ihr Fehlen) mit der Karte. Gemalt wird nur, was die Karte hält: ein schon erzeugtes Bild lädt asynchron weiter (Kasten bis zur Ankunft), ein fehlgeschlagenes Bild blendet den Kasten aus (`icon.hidden = true`), ob es ein Bild gibt, wird nicht neu entschieden. Der Move-Mode friert den gehaltenen Wert ein (`Frozen` trägt den Karteninhalt samt URL); `jungler_icon_url`, `Models::jungler_icon` und die Frame-Auflösung aus dem Katalog sind weg. Tests: `a_catalogue_that_arrives_between_two_renders_gives_the_built_card_no_icon` (Katalog nach dem Bauen, Frames, Eintritt in den Move-Mode, erst der nächste Render zeigt das Icon), `a_card_built_with_its_icon_keeps_it_whatever_the_catalogue_does_next` (Katalog vergisst den Champion, Karte und Move-Mode behalten es), `an_image_that_fails_to_load_hides_the_box_the_page_built`; das Page-Golden prüft das Kind (`img src`) mit einer Auskunft, die der Seite entspricht.

**Befund 2 – Hydration nach dem Abonnieren.** Die Seite abonniert und holt dann `get_jungle_tracker_snapshot` (`jungle-tracker.js:495-500, 988-991`); der Host spielt kein `JungleTracker`-Event nach (`host.rs:383-403`). Jetzt: `Page::connect`/`take_request`/`hydrated` (ein Aufruf zur Zeit, Antwort über `OverlayState::commit_jungler_snapshot` unter der Anfrage-Id, `Shell::fetch_jungler_snapshot`), `main.rs` ruft nach dem Nehmen der Streams `connect_jungler` und schickt die Anfrage (`PipeShell` ruft den Befehl im eigenen Task und bucht die Antwort im geteilten Store). Die Revisionsregel bleibt (`accept` verwirft ältere und gleiche Stände, auch aus der Antwort), der Empfang folgt den Regeln einer Quelle, die kein Event ist: eine gehaltene Sichtung, die älter als 180 s ist, und ein Frame, der älter als 3,5 s ist (Alter gegen die Wanduhr), bekommen **keinen** Empfang (`receipts`/`probability` halten `Option`); ein Frame oder eine Sichtung, die ein Event schon brachte, ist auch aus der Antwort eine Wiederholung. Scheitert die Antwort oder ist sie ungültig und die Seite hat noch keinen Stand, rendert sie (`emit`) und fragt nach 5 s wieder (`RETRY_MS`, ein eigener Timer; er läuft auch, wenn ein Event inzwischen einen Stand gebracht hat, wie `armRetry`/`connect` der Seite). Das Orakel hat die Hydration: `get_jungle_tracker_snapshot` wartet auf Ops `hydrate {call, payload, stamp, frameAge, sightingAge}` und `hydrateFail {call}`, jeder Op zeichnet `hydrationCalls` auf (die Anfragen bis dahin); 12 neue Fälle, 88 Fälle insgesamt: `startup-with-an-existing-snapshot-and-no-later-event`, `a-hydrated-frame-older-than-its-lifetime-is-not-a-new-frame`, `a-hydrated-frame-inside-its-lifetime-lives-from-its-arrival`, `a-hydrated-sighting-has-a-strip-only-while-it-is-younger-than-the-strip-lifetime`, `a-hydrated-sighting-older-than-the-strip-lifetime-has-no-strip`, `a-hydrated-copy-of-a-frame-an-event-brought-is-a-repeat`, `an-older-hydrated-snapshot-than-the-events-is-dropped`, `a-failed-hydration-is-asked-again-after-5-seconds-until-there-is-a-snapshot`, `an-invalid-hydration-answer-is-a-failure`, `an-event-before-a-failed-hydration-arms-no-retry`, `a-retry-that-an-event-overtook-still-asks-once`, `hydration-in-move-mode-renders-after-the-mode`. Shell-Tests: `a_game_that_is_already_running_shows_its_card_without_a_later_publication` (die erste Frame-Runde schickt die Anfrage, die Antwort allein zeigt die Karte, keine zweite Anfrage), `a_failed_request_is_sent_again_by_the_frame_after_5_seconds`.

**Befund 3 – Mindestbreite im Move-Mode.** `body.moving #jungler` setzt `min-width: 90px` statt 190 (`ui/jungle-tracker.css:18-23`). `panels/jungler.rs` hat `plate_size_with`/`paint_with` mit der Mindestbreite des Inhaltskastens (`plate_size`/`paint` bleiben auf 190); die Shell misst und malt einen gehaltenen Karteninhalt im Move-Mode mit `move_mode::MIN_CONTENT.0` (90 px). Browser-Orakel: `jungler.moveBoxes` misst eine kompakte (Hinweis „Wait“, Zustand „Symbole laden“) und eine breite Karte (Tracking) in beiden Zuständen: kompakt 210 px normal, 165,7 px im Modus (Inhaltsbreite plus 20 px), breit unverändert 271,7 px. Test `a_filled_card_is_as_narrow_as_its_content_in_move_mode_and_190_wide_otherwise` vergleicht Golden und Shell (normal 210; im Modus schmaler als 190+20, nicht unter 110 und gleich der Inhaltsbreite plus Platte; eine breitere Karte ist in beiden Zuständen gleich).

**Fund am Weg:** `with_shared`/`with_catalog` dürfen den Store nicht sperren (der Test `the_window_size_reaches_the_shared_store_through_the_app` hält beim Bauen eine Sperre); die Icon-Auskunft setzt deshalb die Frame-Runde und `main.rs` vor dem ersten Event.

**Rot-Belege.** Als Rot-Beleg zählen die Mutationsproben unten: jede stellt das alte Verhalten an einer Stelle wieder her (Mindestbreite 190 im Move-Mode, Icon-Entscheidung am Katalog vorbei, keine Anfrage beim Lauschen) und macht mindestens einen Test rot; danach wurde das Original zurückgeprüft.

**Mutationsproben** (je eine Stelle per Skript ersetzt, Tests der Overlay-/Core-Dateien gelaufen, Original per Vergleich zurückgeprüft):

| Mutation | Rot |
|---|---|
| gefüllte Karte behält 190 im Move-Mode | `a_filled_card_is_as_narrow_as_its_content_…` |
| Icon wird nie gebaut | 8 Tests (Icon-Tests, Snapshots) |
| Icon-Anwesenheit am Katalog vorbei | `a_catalogue_that_arrives_between_two_renders_…`, `a_card_built_with_its_icon_keeps_it_…`, Golden |
| Tracker fragt beim Lauschen nicht | Golden (Ebene und Karte), `a_game_that_is_already_running_…`, `a_failed_request_is_sent_again_…` |
| alte gehaltene Sichtung bekommt Empfang | Karten-Golden |
| alter gehaltener Frame bekommt Empfang | Ebenen- und Karten-Golden |
| Antwort als Event behandelt | Ebenen- und Karten-Golden |
| Wiederholung nach 4 s | `a_failed_request_is_sent_again_…`, Karten-Golden |
| Fehlschlag ohne Wiederholung | Ebenen-/Karten-Golden, `a_failed_request_is_sent_again_…` |
| ältere Antwort ersetzt den Stand | `a_snapshot_of_an_older_or_equal_revision_is_dropped`, Karten-Golden |

**Gates** (Worktree-Wurzel, auf dem Endstand): `scripts/gates.sh rust` Exit 0 (2260 Tests), `win` Exit 0, `js` Exit 0 (720/720, `overlay_jungler_panel.json ok (88 cases)`, `overlay_theme.json ok`).

**Offen bis Push (zusätzlich).** Windows-Laufzeit der Hydration: `PipeShell::fetch_jungler_snapshot` → `get_jungle_tracker_snapshot` im Hauptprozess und die Buchung im geteilten Store nur per Cross-Clippy gebaut; ob der Befehl vor dem ersten Frame antwortet (die Karte erscheint dann mit dem ersten Frame nach der Antwort).

#### Runde 2

**Befund (major):** `main.rs` buchte die Hydrationsantwort aus einem eigenen Task (`commit_jungler_snapshot`), die Events liefen durch die Event-Schleife. Der Transport ordnet beide Wege nicht: der Reader legt ein Event in den Puffer (`event_tx.send`) und weckt den Antwort-Warter (`sender.send(outcome)`), die Antwort kann also vor dem Event verarbeitet werden. Folge: die Antwort mit Revision R kam als `Source::Snapshot` zuerst (ein alter Frame oder eine alte Sichtung bekommt keinen Empfang), das Event mit R fiel danach an der Revisionsregel (`revision <= held.revision`) heraus, und Ebene und Streifen blieben aus, obwohl das Live-Event einen frischen Empfang gegeben hätte. Die Seite wendet das Event zuerst mit `accept(..., "event")` an (`ui/jungle-tracker.js:431-460`).

**Änderung.** Neues Modul `crates/companion-overlay/src/hydration.rs` (plattformneutral, damit der Transport unter Linux prüfbar ist):
- `fetch_snapshot` ruft `get_jungle_tracker_snapshot` im eigenen Task und gibt die Antwort nur in einen Kanal (`UnboundedSender<Answer>`); der Task berührt den Store nicht mehr.
- `settle` ist der einzige Weg der Antwort in den Store: Es wendet zuerst jedes bereits wartende Event an (nicht blockierend gepollt, Reihenfolge wie im Strom) und bucht dann die Antwort. Das trägt, weil der Reader ein Event vor dem Dekodieren der nächsten Zeile einreiht: eine Antwort, die die Schleife erreicht hat, steht hinter allen Events, die der Host vor ihr schickte. Endet oder scheitert der Strom beim Anwenden, meldet `settle` `Settled::Ended`, und die Schleife endet wie bei einem eigenen `events.next()`-Ende.
- `main.rs`: `PipeShell.answers` (Sender), die Event-Schleife hat einen Zweig `answers.recv()`, der `settle` mit demselben Event-Handler aufruft, den auch der `events.next()`-Zweig nutzt (als Closure `handle_event` herausgezogen, kein zweiter Pfad). Die Revisionsregel bleibt unverändert im Core (`Tracker::accept`), es gibt kein zusätzliches Rendern: ein Event rendert einmal, die Antwort nach ihm als Wiederholung nicht.

**Tests** (`crates/companion-overlay/tests/jungler_hydration.rs`, ein roher Host auf der Leitung, der Event und Antwort in einem Schreibvorgang sendet, die Events bleiben bis `settle` unverbraucht):
- `an_event_queued_before_the_answer_gives_the_frame_its_receipt` (Event R vor Antwort R, Frame zehn Sekunden alt: die Ebene steht, keine zweite Anfrage, der Strom ist leer),
- `an_answer_alone_gives_an_old_frame_no_receipt` (Kontrolle: ohne Event keine Ebene),
- `every_event_queued_before_the_answer_is_applied_in_order` (R1, R2, Antwort R2: Revision 2 aus dem Event),
- `a_failed_answer_still_follows_the_queued_events`,
- `a_session_that_ended_after_the_answer_ends_the_loop_with_the_events_applied` (`Settled::Ended`).

**Rot zuerst.** Mit einem `settle`, das die Antwort ohne Abholen der Events bucht (Stand vor der Änderung), waren drei der damals vier Tests rot (FAILED: `an_event_queued_before_…`, `every_event_queued_before_…`, `a_failed_answer_still_…`); die Kontrolle blieb grün. Danach kam die Implementierung.

**Mutationsproben** (Original danach zurückgeprüft):

| Mutation | Rot |
|---|---|
| Antwort ohne Abholen der Events | `an_event_queued_before_…`, `a_failed_answer_still_…`, `every_event_queued_before_…` |
| Antwort vor den wartenden Events gebucht | `an_event_queued_before_…`, `every_event_queued_before_…` |
| nur das erste wartende Event | `every_event_queued_before_…` |
| beendeter Strom als offen gemeldet | `a_session_that_ended_after_…` (Test dafür ergänzt, die Probe überlebte zuerst) |
| Fehler im Strom wird übergangen | `a_session_that_ended_after_…` |

**Gates** (Worktree-Wurzel): `scripts/gates.sh rust` Exit 0 (2265 Tests, 0 fehlgeschlagen), `win` Exit 0 (Cross-Clippy baut die geänderte `main.rs`), `js` Exit 0.

**Offen.** Die Schleife in `main.rs` ist Windows-only und nur per Cross-Clippy gebaut; die Reihenfolge-Regel selbst (`settle`) läuft unter Linux im Test über eine echte `ClientSession`. Die Verdrahtung des `answers`-Zweigs ist dort nicht ausgeführt.
