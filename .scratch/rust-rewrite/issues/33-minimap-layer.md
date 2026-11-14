# 33 — Minimap-Layer: Timer, Inhibitoren, Relikte, Kalibrierwerkzeug
Status: resolved
Blocked by: 32, 15
Phase: P3
Type: task

## Ziel
Auf der Minimap erscheinen manuelle Camp-Timer, Inhibitor- und Relikt-Countdowns an den richtigen Stellen; das Kalibrierwerkzeug setzt `minimapCalibration_v1`; der Minimap-Frame geht weiter an die Bridge.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/minimap-timers.js` (ganz), `ui/inhibitor-timers.js` (`placement`), `ui/aram-heal-timers.js` (`drawables`), `ui/overlay.js` (`:1118-1135`, `publish_native_overlay_minimap`)
- `src-tauri/src/native_overlay_bridge.rs:32-130` (`MinimapFrame`, `Marker`, Grenzen: 32 Marker, TTL 1200 ms)
- Tests: `minimap-timers.test.mjs`, `aram-heal-timers.test.mjs`, `tests/preview/minimap-timers.spec.js`, `overlay-w2.spec.js`

## Ändere/Erzeuge
- `crates/companion-overlay/src/panels/{minimap_layer,minimap_tool}.rs`, `src/bridge_frame.rs`, `tests/{panel_minimap_layer,minimap_tool,bridge_frame}.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Geometrie über `companion_core::minimap::resolve_geometry` (Kalibrierung oder Formel, DPI).
2. Layer zeichnet drei Markerarten: manuelle Timer (`minimapDuration_v1`), Inhibitoren (Gate `inhibitors_v1`), Relikte (aus `relic-timers`, nur Map 12, nur beobachtete Aufnahmen).
3. Kalibrierwerkzeug im Move-Mode: Rechteck ziehen und skalieren, speichern als `minimapCalibration_v1`; manuelle Timer per Klick auf die Minimap setzen.
4. `bridge_frame` (pur): baut aus den sichtbaren Markern den `MinimapFrame` in der JSON-Form der Bridge; die Shell sendet ihn über `publish_native_overlay_minimap` im selben Takt wie `overlay.js`.

## Orakel
kittest für Map 11 und 12, kalibriert und unkalibriert; `tests/bridge_frame.rs` vergleicht das JSON mit einem Golden-Fall aus dem JS. Mutationsprobe an der Marker-Obergrenze.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für die DOM-Fälle der drei Node-Tests und für `minimap-timers.spec.js`.
- Commit `feat(overlay): add the minimap layer and calibration tool`.

## Grenzen
`native_overlay_bridge.rs` bleibt unverändert. Relikte: nur sichtbares present→absent (DECISIONS D-66).

## Answer

**Gebaut.** Die Minimap-Ebene des egui-Overlays zeigt die drei Zahlenarten des Webview-Overlays an denselben Stellen, das Kalibrierwerkzeug läuft im Move-Mode, und der Marker-Frame geht wie bisher an die Bridge.

- `companion_core::overlay::minimap_layer` (neu, pur): der Controller von `MinimapTimers.create` (`observe`, `start`, `frame` samt Löschen abgelaufener Handtimer an der Render-Stelle, 32-Marker-Obergrenze `MARKER_CAP`), `bridge_payload` (genau `{evidenceBinding, markers:[{xPx,yPx,text,remainingSeconds,source,kind}]}`, ohne Binding nichts, ganze Zahlen ohne `.0`, kein `ttlMs` – das setzt die Bridge selbst), `BridgePublisher` (`lastNativeMinimapFrame`: gleicher Frame geht einmal raus, nach Ablehnung erneut), `LayerView::build` (Marker-Badges über `clientToCss`, Inhibitor-Ebene und Heilrelikt-Ebene wie `renderObservedMinimapLayers`, Hosts über `placeMinimapHost`), `Calibrations` (`LolData.readJSON("minimapCalibration_v1", {})` mit Reihenfolge der Einträge, unlesbarer Wert wird erkannt, ungültiger Eintrag blockiert jeden Fallback, Speichern mit höchstens 20 Einträgen, älteste zuerst raus, Zahlen wie `JSON.stringify`), `legacy_reference`, `geometry_live`. Geometrie ausschließlich über `minimap::resolve_geometry`. Inhibitoren über `inhibitors::model/spans`, Relikte über `relics::model/layout` (nur beobachtetes present→absent, D-66).
- `companion_core::overlay::minimap_tool` (neu, pur): `createView` als Zustandsmaschine – Entwurf je Layout-Key (gespeicherter oder gemessener Rahmen, sonst Standardrahmen 400 px vom Rand unten rechts), Status-Keys, Zielliste vom Layout-Wechsel, Eingabefelder mit der Wert-Bereinigung von `<input type=number>`, Ziehen/Skalieren mit den Klemmen des JS, Punkt setzen (`pointerdown` im Rahmen) mit Speichern, Handstart nur für Camps mit ganzzahliger Dauer 1–3600, gesperrte Bedienelemente tun nichts.
- `companion-overlay`: `src/minimap.rs` (Gate-Kombination wie im JS: Marker = Master+`timers_v1`+Timers-Hold bzw. Move-Mode+`Panel::Minimap`-Frische strikt; Inhibitoren = `Panel::Inhibitors`; Relikte = Master+Timers-Hold+`Panel::Relics`-Frische ohne Speicherschalter; Fensterursprung aus `ViewportInfo::inner_rect`×`pixels_per_point`; `apply_tool_action`), `src/bridge_frame.rs` (Render-Stellen: `after_event` nach jedem Event der Pipe-Schleife und nach rendernden Werkzeugaktionen, `on_frame` = der Ablauf-Timer `scheduleEvidenceExpiry` mit `floor(min)+1 ms`), `panels/minimap_layer.rs` und `panels/minimap_tool.rs` (zeichnen nur; Labels mit gemessener Größe zentriert, Schatten wie im JS, Farben aus `Theme::minimap`), `store.rs` (Controller, Werkzeug, Publisher, Ablaufzeit; `observe` beim Eintreffen jedes `live`), `main.rs` (Frames gehen in Render-Reihenfolge über einen Kanal nacheinander als `publish_native_overlay_minimap` raus; Ablehnung leert die Bridge-Erinnerung), `theme.rs` (`MinimapPalette` mit den Werten aus `ui/overlay.html` und den beiden Ebenen-Skripten). Die Shell malt für Inhibitoren, Minimap und Relikte keine Platzhalter mehr.
- Eine Uhr: Empfangsstempel und Frame-`now` aus `OverlayState::evidence_now()` (`PageClock`), Wanduhr aus dem Store; Frische entscheidet `Panel::freshness()` (Minimap `Both(Exclusive)`, Inhibitoren `Both(Inclusive)`, Relikte `LiveAndOwn`). Countdowns laufen gegen die Spielzeit des Payloads.
- Fund und Korrektur im Store (overlay.js:913-916): eine Master-Benachrichtigung „aus“ beendet den Move-Mode und vergisst gehaltene Tasten; nach „an“ gilt beides erst wieder mit neuer Flanke bzw. neuem Move-Mode-Event. Der Store hielt beides bisher über das Ausschalten hinweg (sichtbar im Golden `markers-gates` Op 11 und `tool-master-off-hides-everything`).

**Orakel.** `tools/oracle/cases/overlay_minimap.mjs` lädt die echte `ui/overlay.html` mit `shared.js`, `i18n.js`, `dom.js`, `overlay-control.js`, `minimap-geometry.js`, `minimap-timers.js`, `inhibitor-timers.js`, `aram-heal-timers.js`, `overlay.js` (Kette wie `overlay-w2-integration.test.mjs`) in jsdom und treibt nur die Ränder (Tauri-Events/Invokes, AppStorage, monotone Uhr und Wanduhr samt Timern, Fensterursprung/DPR, Klicks, Eingaben, Pointer-Events auf dem Rahmen; `getBoundingClientRect` des Rahmens aus seinem Inline-Style, da jsdom kein Layout hat). Golden `crates/companion-core/tests/golden/overlay_minimap.json`: 30 Fälle, 255 Ops, je Op Marker, beide Ebenen mit Hosts, Werkzeug, veröffentlichte Frames (75), `set_overlay_move_mode`-Aufrufe und beide Speicherwerte. Vier Ops tragen `check: false` (reiner Uhrsprung auf eine Grenze, an der die Seite nicht rendert); die Frames werden kumulativ am nächsten geprüften Op verglichen. Die drei Overlay-Tests spielen jeden Fall über den Produktionspfad nach (`receive_event`, `apply_tool_action`, `on_frame`, Hand-Uhren des Stores): `tests/bridge_frame.rs` (Frames), `tests/panel_minimap_layer.rs` (Ebenen), `tests/minimap_tool.rs` (Werkzeug, Speicher, Fertig), gemeinsamer Helfer `tests/minimap_replay/mod.rs`.

**kittest** (über `OverlayApp::ui` mit Ursprung aus dem Viewport): Map 11 ohne Rahmen (Inhibitor-Boxen nach Formel, kein Baron-Marker), Map 11 mit Rahmen (Drache/Baron an den Pit-Punkten, Positionen = Golden), Map 12 ohne Rahmen (gemessenes Profil, Relikte 53/23, 30 an der Grenze, anderer HUD-Key ohne Profil zeigt nichts), Map 12 mit Rahmen (nur gespeicherte Punkte; ungültiger Rahmen blockiert; unlesbarer Wert wird entfernt, Messprofil zurück), Map 12 bei Skalierung 2 und negativem Ursprung, Move-Mode (Marker bleiben, beobachtete Zahlen weg), Master aus, Sprache. Werkzeug: öffnet nur im Move-Mode, Eingaben verschieben den Rahmen und „Rahmen speichern“ schreibt exakt den JS-Wert, Zielknopf startet Camp mit getippter Dauer, Start braucht ganze Sekunden, Ziehen und Skalieren unter dem Zeiger bei Skalierung 1,5 (Speicherwert = Golden), „Position setzen“ + Druck in den Rahmen (Speicherwert = Golden), „Fertig“ ruft den Host, ohne Layout gesperrt. Snapshots: `minimap_map11-uncalibrated`, `minimap_map11-calibrated`, `minimap_map11-manual-camp`, `minimap_map12-measured`, `minimap_map12-calibrated`, `minimap_tool_panel`, `minimap_tool_frame` (zweiter Lauf ohne `UPDATE_SNAPSHOTS` unverändert). CSS-/Skriptwerte gegen `ui/overlay.html`, `tokens.css`, `inhibitor-timers.js`, `aram-heal-timers.js` geprüft; ein Theme aus lauter eigenen Werten färbt Badge, Rand (`--state-warning` = `warn` für manuell), Inhibitor-Text und 8 Schatten, 4 Relikt-Schatten.

**Rot-Beleg.** Tests zuerst gegen leere Stubs (`bridge_frame::after_event`, `minimap::layer_view` …): `cargo test --locked -p companion-overlay --test bridge_frame` → Exit 101, `the_published_frames_reproduce_the_js_golden` FAILED: „markers-map11-uncalibrated-formula op 0 published: [] vs [{"evidenceBinding":{"gameId":4101,…},"markers":[]}]“, ebenso `the_frame_goes_out_when_the_event_arrives`. Danach erst die Implementierung.

**Mutationsproben** (je eine Stelle per Skript ersetzt, Tests gelaufen, Original per `cmp` zurückgeprüft, alle wiederhergestellt):

| Mutation | Rot |
|---|---|
| `MARKER_CAP` 32 → 1 | 10 Tests, u. a. `the_published_frames_reproduce_the_js_golden` (markers-map11-calibrated op 0), `the_layers_reproduce_the_js_golden`, `at_most_thirty_two_markers_reach_the_bridge`, 2 Snapshots |
| `MARKER_CAP` 32 → 33 | `the_frame_holds_at_most_thirty_two_markers` (40 synthetische Marker; echte Daten erreichen höchstens 16) |
| Minimap-Frische über `Panel::Inhibitors` (inklusiv) statt `Panel::Minimap` | Frames + Ebenen (markers-ttl-is-strict op 4: bei genau 1200 ms) |
| `Panel::Minimap` auf `Both(Inclusive)` (TTL-Regel im Gate) | dieselben |
| Ablauf-Render (`on_frame`) nie fällig | `the_frame_goes_out_when_the_event_arrives`, Frames (manual-camp-start-missing op 15) |
| Relikt-Regel: jeder Zustand außer `unknown` zählt (present→absent aufgeweicht) | `the_layers_reproduce_the_js_golden` (heals-map12-measured op 8: heal:2 „present“ mit Zeiten) |
| Kalibrierschreiben fällt weg | 7 Tests (Frames, Werkzeug-Golden, Ziehen, Position setzen, Eingaben speichern, Snapshot, Ebenen) |
| Kalibrierung unter falschem Key | dieselben 7 |
| Kürzen auf 21 statt 20 Einträge | `the_tool_reproduces_the_js_golden` (tool-prunes-to-twenty-entries op 2) |
| Master-aus-Regel im Store entfernt | Frames (markers-gates op 11), Werkzeug-Golden, `the_tool_opens_in_move_mode_only`, Ebenen |
| Publisher ohne Dedupe | `an_unchanged_frame_goes_out_once…`, Frames |
| Abgelaufene Handtimer bleiben in der Startreihenfolge | Frames (manual-camp-order op 7), Ebenen |
| Beobachtete Ebenen auch im Move-Mode | `move_mode_keeps_the_markers…`, Ebenen (inhibitors-gates op 10) |
| Relikt-Ebene ohne Timers-Hold | Ebenen (heals-gates op 1) |
| Inhibitor-Ebene ohne Gate | 4 Tests in `evidence_clock`, Ebenen, Move-Mode-Test |
| Manueller Rand fest `marker_border` statt `warn` | `the_layer_takes_its_colours_from_the_theme_it_is_given`, Snapshot `minimap_map11-manual-camp` |

**Zuordnung `ui/tests/minimap-timers.test.mjs`** (Zeitachsen-Teile bei Ticket 32):

| Node-Test | Neuer Test |
|---|---|
| `:29` API-Oberfläche | JS-Modulform; entfällt |
| `:34` Inhibitoren verlassen den Legacy-Frame | Golden `markers-map11-uncalibrated-formula`, `markers-map12-measured` (Inhibitor-Events, Frame ohne Marker), `the_published_frames_reproduce_the_js_golden`; Zeitachse → 32 |
| `:44` Heilrelikte nur Kalibrierziel, kein Start, kein Marker | Golden `tool-map12-measured` (Start/Dauer versteckt, Klick auf heal-Ziel wählt nur), `done_ends_move_mode_through_the_host` |
| `:53` neue Ziele nur mit numerischem `mapNumber` | Golden-Optionslisten aller `tool-*`-Fälle; `timers::targets`-Golden aus 15/16 |
| `:67` veraltete Evidenz, Master, Hold, unbekannte Geometrie | Golden `markers-gates`, `markers-ttl-is-strict`, `bridge-binding-dedupe-reject`; `move_mode_keeps_the_markers…` |
| `:80` Kalibrierung leckt nicht über HUD-Skala, Clientgröße, Seite | Golden `tool-layout-key-resets-the-draft`, `tool-map12-user-inhibitor-anchor` Op 14 (Flip); `map12_without_a_frame_uses_the_measured_profile` |
| `:91` Map-11-Formel schaltet nichts Legacy frei | Golden `markers-map11-uncalibrated-formula`, `manual-camp-start-missing` Op 4; `map11_without_a_frame_shows_the_inhibitors_and_no_legacy_marker` |
| `:100` künftige/ungültige Ereignisse | Ticket 32 (`timerRowsData`) |
| `:111` SR-Camp braucht Rahmen und Dauer, Sitzung beendet | Golden `manual-camp-start-and-session`, `manual-camp-start-missing`; `a_target_button_starts_its_camp…`, `the_start_button_needs_a_whole_duration` |
| `:127` Elder nur mit vollständiger Seelen-Historie | Golden `markers-map11-calibrated` Ops 0–6 (vollständig, Elder, unvollständig, Swiftplay, Terrain) |
| `:165` Werkzeug ohne Timer-Opt-in, Zahlen aus | Golden `tool-without-the-timer-switch`, `tool-map12-measured`; `the_tool_opens_in_move_mode_only` |
| `:183` manuelle SR-Camps: Start, Dauer, „M“ | Golden `manual-camp-*`, Snapshot `minimap_tool_panel`, `minimap_map11-manual-camp` |

**Zuordnung `ui/tests/aram-heal-timers.test.mjs`:**

| Node-Test | Neuer Test |
|---|---|
| 1–5 Modell (Oberfläche, Label/Farbe, Reihenfolge/Duplikate, Ablehnungsmatrix, keine Kopie) | Ticket 16 (`overlay_relics`-Golden); integriert: Golden `heals-map12-measured` (present beendet, unknown, Revisionen, Sitzung, Status, falsche Frist), `heals-session-boundary` |
| 6 gemessenes Profil DPI 1/2: Mitte, Schrift, Umriss | Golden `heals-map12-measured`, `heals-origin-dpi`; `map12_without_a_frame…`, `map12_with_a_frame_at_a_scale_of_two`, `every_label_is_centred_with_its_measured_size`, Snapshot `minimap_map12-measured` |
| 7 Benutzerprofil gewinnt, fehlender Punkt zeichnet nichts, Flip ohne Profil leert | Golden `heals-user-profile`; `map12_with_a_frame_uses_the_saved_points_only`; Flip: `tool-map12-user-inhibitor-anchor` Op 14 |
| 8 Stil: 14 px bei 280, Farben, vier schwarze Schatten | `the_colours_are_what_the_overlay_document_computes`, `the_measures_are_the_pages`, `the_layer_takes_its_colours_from_the_theme_it_is_given`; Herkunft `data-source="capture"` ist DOM-only |
| 9 Render idempotent, leert bei Verlust, verwirft kaputte Zeilen | Ticket 16 (`layout`-Golden); egui malt je Frame aus dem Modell, es gibt keine stehenbleibenden Knoten |

**Zuordnung `ui/tests/inhibitor-timers.test.mjs`** (Render-Fälle, von Ticket 32 hierher übergeben): 11–13, 15–17 Platzierung, Skalierung, DPI, Map-12-Punkte, Benutzerpunkte, Formel → `render-*` des Core-Goldens (16) plus Golden `inhibitors-map11-formula`, `inhibitors-map11-user-point`, `inhibitors-map12-measured`, `markers-map11-point-anchors`, `markers-origin-and-scale`, kittest `map11_without_a_frame…`, Snapshots; 14 Stil (weiß, fett, 8 Schatten `#1c1c1f`) → `the_colours_are_what_the_overlay_document_computes`, `the_measures_are_the_pages`, `the_layer_takes_its_colours…`; 18 fehlende Daten leeren den Host → Golden `inhibitors-gates`; 19 kaputte Zeilen → Core-Golden 16; 20 Modell → Renderer, nächster Tick → Golden `inhibitors-map11-formula` (0:01, dann weg).

**Zuordnung `tests/preview/minimap-timers.spec.js`:** Einstellungs-Eintrag → Hauptfenster (Dioxus), nicht Overlay; Relikt-Zahlen nur aus Capture-Snapshot mit Hold, Master, Match-Grenze → Golden `heals-gates`, `heals-session-boundary`, kittest Map-12-Tests; manuelle Camps bleiben manuell, beschriftet, sitzungsgebunden → Golden `manual-camp-start-and-session`, `manual-camp-start-missing`, `a_target_button_starts_its_camp…`; Kalibrierung speichert nur den HUD-Kontext und einen Inhibitor-Punkt → Golden `tool-map12-user-inhibitor-anchor` (gleiche Schritte und Koordinaten), `set_location_places_the_selected_target…`, Snapshot `minimap_map12-calibrated`.

**Zuordnung `tests/preview/overlay-w2.spec.js`:** Inhibitoren Map 11/12 eigene Ebene, Schalter, Gate-Verlust, TTL → Golden `inhibitors-map11-formula`, `inhibitors-gates`, `inhibitors-map12-measured` (KIWI), `evidence_clock` (TTL 1200/1201); Zeitachsen-Teil → 32. ARAM-Heal mit Hold/Timer-Schalter/unknown → Golden `heals-gates`, `heals-map12-measured`; `overlay-w2-relic-unknown/-stale` → Golden `heals-map12-measured` Op 6, `heals-gates` (veraltete Ströme). Item-Diff, Wards, Einstellungen → andere Tickets. Weitere: `overlay-w2-integration.test.mjs:220-399` (Inhibitoren) und `:407-575` (Relikte, Ursprung/DPI, Formel ohne Legacy-Marker) liegen in denselben Golden-Fällen.

**Gates** (Worktree-Wurzel): `scripts/gates.sh rust` Exit 0 (fmt, clippy `-D warnings`, alle Tests der neutralen Crates und der Dioxus-Crate), `scripts/gates.sh win` Exit 0, `scripts/gates.sh js` Exit 0 (720/720 Node-Tests, `oracle:check` inkl. `overlay_minimap.json ok (30 cases)`). Zahlen der letzten Läufe stehen im Bericht an den Orchestrator.

**Abweichungen.**
1. Dateien über „Ändere/Erzeuge“ hinaus: `companion-core/src/overlay/{minimap_layer,minimap_tool}.rs` und `mod.rs` (Logik gehört nach Core), `timeline.rs` (vier vorhandene Prüfungen `pub(crate)`: `evidence_allowed`, `map_allowed`, `context_allowed`, `js_truthy`), `companion-overlay/src/minimap.rs` (Gates, Ursprung, Werkzeugaktionen), `app.rs` (`gate_input` als `gate_input_for` frei für Store-Nutzer, `paint_minimap`, Ablaufzeit in `repaint_after`, `Shell::publish_minimap`, `apply_event` → `after_event`, Platzhalter für die drei Ebenen entfallen), `gate.rs` (drei kleine öffentliche Helfer), `store.rs`, `theme.rs`, `main.rs`, `lib.rs`, `panels/mod.rs`, `tests/minimap_replay/mod.rs`, `tests/evidence_clock.rs` (prüft jetzt die echten Inhibitor-/Relikt-Labels statt der Platzhalter `panel:inhibitors`/`panel:timers`; Aussagen von 68 unverändert), Orakel, Golden, 7 Snapshots. Keine neue Dependency. `CHANGELOG.md`/`STATE.md` unberührt.
2. Store-Korrektur Master aus (s. o.) wirkt auf alle Hold-Panels und den Move-Mode der Shell (JS-treu).
3. Die Relikt-Ebene fragt `relicTracker_v1` nicht ab (das JS auch nicht; das Opt-in ist der Backend-Status `tracking`).
4. ~~Schriften: Inhibitor „bold Roboto, sans-serif“ und Marker „600 Consolas“ zeichnen mit der eingebetteten Bold-Familie~~ – überholt, siehe Nachbesserung (Befund 4).
5. ~~`document.hidden` hat kein Gegenstück (`visible` immer wahr)~~ – überholt, siehe „Merge mit Ticket 37“.
6. Der `title` der Marker steht im Modell (und im Golden), wird aber nicht als Tooltip gezeigt: die Ebene nimmt wie im JS (`pointer-events: none`) keine Zeigereingaben.
7. ~~Bridge-Versand: der Pipe-Shell wartet je auf die Antwort~~ – überholt, siehe Nachbesserung (Befund 1).
8. Ein gebrochener `minimapScaleMilli` (nicht ganzzahlig) gibt in Rust keine Formel (Geometrietypen aus 15 halten ganze Milli-Werte; das Backend sendet ganze Zahlen).
9. Eine Option, deren Ziel ohne Layout-Wechsel verschwindet, behält ihr Erstellungs-Label (das JS behält das letzte gerenderte).
10. Werkzeug-Eingaben sind egui-Textfelder; ihr Wert folgt der HTML-Bereinigung von `type=number` (jsdom-Fälle im Unit-Test gepinnt), Spinner gibt es nicht.
11. Ein nur als Variable-Font installiertes Roboto (`Roboto[wdth,wght].ttf`) wird nicht genutzt, die Inhibitoren zeichnen dann in Arial Bold, weil egui keine benannte Instanz (Bold) eines Variable-Fonts zeichnen kann, Windows kein Roboto mitbringt und der Fall einer statischen `Roboto-Bold.ttf` abgedeckt ist.

**Offen bis Push.**
- Windows-Laufzeit des Bridge-Versands: `PipeShell::publish_minimap` → Kanal → `publish_native_overlay_minimap` an den echten Host; Annahme durch `NativeOverlayBridge::publish` (Evidenz-Binding, aktives Client-Rect, `deny_unknown_fields`) nur per Cross-Clippy gebaut, Payload-Form nativ getestet.
- Fensterursprung aus `ViewportInfo::inner_rect` unter Win32 (DPI-Skalierung, negativer Ursprung auf Zweitmonitor) und Interaktivität des Werkzeugs im Move-Mode (Host schaltet das Fenster interaktiv).
- Snapshots stammen von Linux/lavapipe; Glyphen unter Windows (Consolas/JetBrains Mono) können abweichen.

CHANGELOG-Zeile: - **Minimap-Layer (Ticket 33):** das egui-Overlay zeigt auf der Minimap wie das Webview-Overlay die Drachen-/Baron-Marker und manuell gestarteten Camp-Timer („M“) auf einem bestätigten Rahmen, die beobachteten Inhibitor-Countdowns (`EventTime + 300 s`, Map 11 nach Formel oder Punkt, Map 12 nach Messprofil oder Punkt) und die Heilrelikt-Countdowns (nur beobachtetes present→absent, D-66), jeweils hinter ihren Schaltern, Hold-Tasten und der Frische auf der einen monotonen Uhr; im Move-Mode setzt das Kalibrierwerkzeug Rahmen und Punkte (`minimapCalibration_v1`, höchstens 20 HUD-Layouts) und startet Camps mit eigener Dauer (`minimapDuration_v1`); der Marker-Frame geht wie bei `overlay.js` an jeder Render-Stelle und beim Evidenzablauf, dedupliziert, über `publish_native_overlay_minimap` an die Bridge. Logik als pure Funktionen in `companion-core`, gepinnt an 30 Orakelfälle (255 Ops) der echten Overlay-Seite in jsdom; dabei korrigiert: „Master aus“ beendet im Store wie im JS Move-Mode und gehaltene Tasten. **Warum:** das Webview-Overlay entfällt mit dem Cutover. **Gates:** `scripts/gates.sh rust`, `win` und `js` grün.

### Nachbesserung (Review)

**Befund 1 [blocker] – Bridge-Versand wartete auf jede Antwort.** Der Sender liegt jetzt in der Bibliothek (`companion_overlay::bridge_frame::spawn_sender`, `main.rs` nutzt ihn): jeder Frame wird sofort und in Empfangsreihenfolge als `publish_native_overlay_minimap` abgeschickt, wie `invoke` ohne `await` in ui/overlay.js:1138. Der erste Poll des Invokes läuft im Sende-Task in Frame-Reihenfolge (Request-ID, Schreiben oder Einreihen in die FIFO-Schreibsperre der Session); nur das Warten auf die Antwort wandert in einen eigenen Task. Eine Ablehnung ruft weiter `rejected` (leert die Bridge-Erinnerung), auch wenn sie spät kommt. Tests über eine echte `ClientSession` (`tests/bridge_frame.rs`): `the_next_frame_goes_out_while_an_earlier_reply_is_still_pending` (Host hält die Antwort auf A zurück; B erreicht den Host vor As Antwort und innerhalb der Bridge-TTL von 1200 ms; C, D, E folgen in Reihenfolge; As späte Ablehnung wird gemeldet, sonst keine) und `on_a_thread_pool_the_requests_leave_in_the_order_of_the_frames` (Multi-Thread-Runtime, roher Host ohne Antworten, 50 Frames in Sendereihenfolge auf der Leitung, alle innerhalb der TTL). Rot-Beleg: mit dem bisherigen, wartenden Sender (zuerst unverändert in die Bibliothek verschoben) `cargo test … --test bridge_frame the_next_frame` → Exit 101, „B reaches the host within its TTL although A is unanswered: Elapsed(())“.

**Befund 2 [major] – Klick auf ein Ziel erreichte den Rahmen.** Zielknöpfe nehmen jetzt Klick und Ziehen (`Sense::click_and_drag`) und liegen über dem Rahmen; damit gehört egui jeder Druck auf ein Ziel dem Ziel, der Rahmen sieht ihn nicht (wie die Geschwisterebene im JS). Tests mit echtem Zeiger (`tests/minimap_tool.rs`): `a_click_on_a_target_while_locating_places_nothing` (im Modus „Position setzen“ Klick auf „Blue Wolves“: kein Punkt, `minimapCalibration_v1` unverändert, Auswahl wechselt, Picken läuft weiter, Status „startMissing“ wie im JS ohne Dauer) und `a_drag_that_starts_on_a_target_does_not_move_the_frame` (Ziehen ab „Dragon“: X/Y bleiben 1640/800). Rot-Beleg vor der Korrektur: Punkt `inhib:T1:R` an der Zielposition geschrieben bzw. Rahmen auf 1490/680 verschoben. Dabei sichtbar: Zielknöpfe überdecken sich (die spätere Schaltfläche liegt oben, wie im DOM); der Ziehtest von `the_frame_moves_and_resizes_under_the_pointer` drückt deshalb auf eine freie Rahmenstelle (geprüft, dass dort kein Knopf liegt) statt auf (1100, 500), wo ein Ziel den Druck bekommt – Bewegungen und gespeicherter Wert sind dieselben wie im Golden.

**Befund 3 [major] – Druck und Loslassen im selben Frame gingen verloren.** Der Druck wird jetzt aus den Eingabe-Events des Frames gelesen (`primary_press`), Besitzer ist der Rahmen bzw. Griff, wenn die Taste auf ihm unten ist oder er im selben Stapel angeklickt wurde (`is_pointer_button_down_on() || clicked()`); danach folgt im selben Frame das Loslassen (`PointerUp`), eine Bewegung nur, wenn der Zeiger den Druckpunkt verlassen hat. Test `a_press_and_its_release_in_one_batch_still_place_the_point`: Druck+Loslassen in einem Stapel bei (1710, 1010) schreibt exakt den Golden-Wert von `tool-anchor-pick` Op 5. Rot-Beleg vorher: Wert unverändert (`anchors: {}`).

**Befund 4 [major] – Schriften der Ebenen.** Je CSS-Stapel eine eigene Familie in `theme.rs`, die Systemschriften werden zur Laufzeit gelesen wie Consolas für `CssMono` (keine neue eingebettete Schrift): Marker `600 … Consolas, monospace` → `CssMonoBold` = Consolas Bold (`%SystemRoot%\Fonts\consolab.ttf`), dahinter Consolas regulär (der Browser würde emboldenen, egui kann das nicht), dahinter egui-Monospace; Inhibitoren `bold … Roboto, sans-serif` → `CssSansBold` = Roboto Bold, falls installiert (System- oder Benutzer-Schriftordner), sonst Arial Bold (`arialbd.ttf`, Chromiums generische `sans-serif` unter Windows), dahinter egui-Proportional ohne JetBrains Mono; Relikte bleiben `CssMono`; die `h3`-Überschrift des Werkzeugs nimmt `CssMonoBold`. Neu: `SystemFaces`, `system_face_paths`, `read_system_faces(_from)`, `install_fonts_and_faces`, `css_mono_bold`, `css_sans_bold`; `install_fonts_with` bleibt unverändert nutzbar. Tests (`tests/panel_minimap_layer.rs`): `each_label_takes_the_family_its_css_stack_resolves_to` (Familie jeder gemalten Marke, jedes Inhibitor-Labels samt 8 Schatten, jeder Reliktzahl samt 4 Schatten), `the_system_faces_lead_their_css_families_and_egui_stands_in_for_the_generic_ones` (Familienlisten mit und ohne Systemschriften, nie JetBrains Mono), `the_webview_faces_are_looked_up_where_windows_keeps_them` (Pfade, Reihenfolge Roboto vor Arial, leere Datei zählt nicht). Rot-Beleg: `left: [Name("JetBrainsMono-Bold")] right: [Name("CssMonoBold")]`. Fünf Minimap-Snapshots bewusst neu erzeugt (Inhibitor-Labels und Marker in den neuen Familien; auf Linux ohne Systemschriften egui-Proportional bzw. -Monospace), zwei weitere Läufe ohne `UPDATE_SNAPSHOTS` unverändert; `minimap_tool_panel`/`minimap_tool_frame` unverändert.

**Mutationsproben** (je per Skript ersetzt, getestet, per `cmp` zurückgeprüft):

| Mutation | Rot |
|---|---|
| Sender wartet wieder auf jede Antwort | `the_next_frame_goes_out…`, `on_a_thread_pool…` |
| Ohne ersten Poll im Sende-Task (jeder Invoke nur in eigenem Task) | `on_a_thread_pool…` 20 von 20 Läufen (mit erstem Poll 0 von 20) |
| Späte Ablehnung nicht gemeldet | `the_next_frame_goes_out…` |
| Zielknöpfe wieder nur `Sense::click` | `a_click_on_a_target_while_locating…`, `a_drag_that_starts_on_a_target…` |
| Kein `clicked()`-Rückfall für Druck+Loslassen | `a_press_and_its_release_in_one_batch…` |
| Marker in `CssMono` statt `CssMonoBold` | `each_label_takes_the_family…` |
| Inhibitoren in `Proportional` | `each_label_takes_the_family…`, 4 Snapshots |
| `CssSansBold` mit JetBrains Mono | `the_system_faces_lead…`, 4 Snapshots |
| Arial vor Roboto gesucht | `the_webview_faces_are_looked_up…` |

**Dateien dieser Runde:** `crates/companion-overlay/src/{bridge_frame,main,theme}.rs`, `src/panels/{minimap_layer,minimap_tool}.rs`, `tests/{bridge_frame,minimap_tool,panel_minimap_layer}.rs`, Snapshots `minimap_map11-calibrated`, `minimap_map11-manual-camp`, `minimap_map11-uncalibrated`, `minimap_map12-calibrated`, `minimap_map12-measured`. Keine neue Dependency, keine gesperrte Datei.

**Abweichungen dieser Runde.** Die Ordnung auf der Leitung beruht darauf, dass `ClientSession::invoke` beim ersten Poll schreibt bzw. sich in die faire (FIFO) Tokio-Sperre einreiht; `companion-ipc` bleibt unverändert, der Thread-Pool-Test pinnt das Verhalten. Roboto als reiner Variable-Font: Abweichung 11. Die Reihenfolge, in der der Host parallele Publish-Handler ausführt, liegt beim Host (unverändert).

**Offen bis Push (zusätzlich).** Consolas Bold, Arial Bold und ein installiertes Roboto unter Windows lesen und zeichnen; Laufzeit des nicht wartenden Versands gegen den echten Host.

CHANGELOG-Zeile (ersetzt die obige): - **Minimap-Layer (Ticket 33):** das egui-Overlay zeigt auf der Minimap wie das Webview-Overlay die Drachen-/Baron-Marker und manuell gestarteten Camp-Timer („M“) auf einem bestätigten Rahmen, die beobachteten Inhibitor-Countdowns (`EventTime + 300 s`, Map 11 nach Formel oder Punkt, Map 12 nach Messprofil oder Punkt) und die Heilrelikt-Countdowns (nur beobachtetes present→absent, D-66), jeweils hinter ihren Schaltern, Hold-Tasten und der Frische auf der einen monotonen Uhr, in den Schriften ihrer CSS-Stapel (Consolas Bold, die `sans-serif`-Schrift der WebView, Consolas – zur Laufzeit aus dem System); im Move-Mode setzt das Kalibrierwerkzeug Rahmen und Punkte (`minimapCalibration_v1`, höchstens 20 HUD-Layouts, Zielknöpfe gehören ihre Drücke selbst) und startet Camps mit eigener Dauer (`minimapDuration_v1`); der Marker-Frame geht wie bei `overlay.js` an jeder Render-Stelle und beim Evidenzablauf, dedupliziert und ohne auf frühere Antworten zu warten, in Reihenfolge über `publish_native_overlay_minimap` an die Bridge. Logik als pure Funktionen in `companion-core`, gepinnt an 30 Orakelfälle (255 Ops) der echten Overlay-Seite in jsdom; dabei korrigiert: „Master aus“ beendet im Store wie im JS Move-Mode und gehaltene Tasten. **Warum:** das Webview-Overlay entfällt mit dem Cutover. **Gates:** `scripts/gates.sh rust`, `win` und `js` grün.

#### Runde 2

**Merge `rewrite/p0-fundament` (Tickets 70/71, 44, 51).** Konflikt nur in `crates/companion-overlay/src/main.rs`: die eigene `install_fonts` aus Runde 1 (eingebettete Schrift plus Systemschriften) entfällt, `main.rs` ruft wie main `theme::install_overlay_fonts`; die Verdrahtung von `bridge_frame::spawn_sender` bleibt. `theme.rs` war textuell gemischt und ist geprüft: von main `Theme::overlay()` (vormals `Theme::terminal()`, Werte aus dem Overlay-Dokument), die eingebettete JetBrains Mono (`bundled_font_files`, `FONT_LICENSE`) und `install_overlay_fonts`; die Familien `CssMonoBold`/`CssSansBold` hängen jetzt dort ein: `install_overlay_fonts` ruft `install_fonts_and_faces(ctx, bundled_font_files(read_system_mono()), read_system_faces())`, `install_fonts_with` behält mains Signatur und legt die Familien ohne Systemschriften an. Neuer Test `the_overlay_install_registers_the_minimap_families` (`tests/panel_minimap_layer.rs`): der Installer des Prozesses legt beide Familien an, ohne Systemschriften gleich egui-Monospace bzw. -Proportional, nie mit JetBrains Mono. Er entstand nach der Verdrahtung; seine Zähne zeigen zwei Proben (Tabelle unten). Dass er unter Windows die Systemschriften liest, ist nur dort sichtbar (Offen bis Push).

**Minimap-Farben aus dem Overlay-Dokument.** `Theme::minimap` (`MinimapPalette::overlay()`) wird jetzt gegen das Browser-Orakel von Ticket 71 geprüft statt gegen den CSS-Text der Seite. `tools/oracle/export-overlay-theme.mjs` hat zwei neue Szenen, die die echten Renderer der Seite treiben: „minimap layer and calibration tool“ (Szenario `overlay-w2-inhib-sr`; Marker samt Baron-Kill auf bestätigtem Rahmen, Inhibitor-Countdown, Move-Mode mit Werkzeug, Rahmen und Zielknöpfen, ein per Zielknopf gestartetes Camp mit `data-source="manual"`) und „heal relics“ (Szenario `overlay-w2-relic`; Reliktzahl normal bei 150 s und gold unter 30 s). `readColours` liest dazu `text-shadow`. `tests/golden/overlay_theme.json` ist neu erzeugt (104 statt 80 Elemente, davon 24 `minimap.*`); `--check` lief zweimal stabil. `the_colours_are_what_the_overlay_document_computes` (Marker-Füllung, -Rand, -Text, manueller Rand = `theme.warn`, Inhibitor-Text und -Schatten, Relikt-Kontur, Relikt normal/gold aus `relics::COLOR_*`) und `the_tool_colours_are_what_the_overlay_document_computes` (`tests/minimap_tool.rs`: Werkzeug, Knöpfe, Eingaben, Rahmen, Griff, Zielknöpfe) vergleichen über `tests/common::overlay_element` mit dem Golden; die Maße prüfen `the_measures_are_the_pages` und `the_tool_measures_are_the_pages`. Alle Werte stimmten schon mit der bisherigen Palette überein: keine Farbänderung, kein Snapshot neu.

**Befund R2-1 [major] – eine ganze Geste in einem Stapel ging verloren.** Ursache: egui prüft Treffer einmal je Frame an der letzten Zeigerposition des Stapels (`interact_pos`) und verwirft beim Loslassen im selben Stapel die Kandidaten. Druck, Bewegung über die Klickschwelle (6 pt) und Loslassen in einem Stapel hinterlassen deshalb weder `is_pointer_button_down_on` noch `clicked`; außerdem reicht egui's Treffer um den Interaktionsradius (5 pt) über den Rand eines Widgets hinaus. Korrektur in `panels/minimap_tool.rs`: der Druck gehört dem Rahmen nach der Druckstelle, wie beim `pointerdown` des Browsers. Er muss im Rahmen liegen, auf keinem Zielknopf (deren Boxen werden jetzt vor dem Rahmen ausgelegt) und unter keiner höheren Ebene (`ctx.layer_id_at` gleich der Ebene des Rahmens; das schließt Werkzeug-Panel und Fertig-Knopf aus); ein Druck im Griff ändert die Größe. Die Regel gilt für jeden Druck, nicht nur für bewegte, und ersetzt die Besitzregel aus Befund 3 (`is_pointer_button_down_on() || clicked()`); damit entfällt auch der Radius-Treffer neben dem Rahmen. Rahmen und Griff fühlen weiter Klick und Ziehen, damit kein Druck an die Move-Chrome der Panels darunter fällt. Einen Klick im Stapel seines Drucks zählt ein Zielknopf nur, wenn der Druck auf ihm lag; sonst handelten Rahmen und Ziel auf denselben Druck.

Tests mit echten Events in einem Stapel (`gesture_in_one_batch`: Druck, zwei Bewegungen, Loslassen; der Abstand über `max_click_dist` wird geprüft), `tests/minimap_tool.rs`:
- `a_press_that_moves_on_in_its_batch_still_places_the_point`: Position setzen, Druck bei (1710, 1010), Loslassen 72 pt weiter, ergibt den Golden-Wert von `tool-anchor-pick` Op 5. Rot vorher: `anchors: {}`.
- `a_drag_inside_one_batch_still_moves_and_resizes_the_frame`: der Rahmen um (−100, −50) ergibt X/Y 1370/605 wie im Mehrframe-Test, der Griff um (−200, −200) Breite 80 bei gleicher Position. Rot vorher: `("1520", "680")` statt `("1370", "605")`.
- `a_press_beside_a_target_that_slides_onto_it_in_one_batch_is_the_frames`: 2 pt neben „Blue Wolves“ gedrückt und 4 pt auf den Knopf geschoben, unter der Schwelle; der Punkt steht an der Druckstelle, die Auswahl bleibt `inhib:T1:R`. Rot vorher: kein Punkt (`left: 0, right: 1`).
- `a_press_just_outside_the_frame_is_not_its`: Druck 3 pt links neben dem Rahmen, über mehrere Frames gezogen; der Rahmen bleibt. Rot mit egui's Urteil für den unbewegten Druck: `("1540", "700")`.
- Wächter, vor und nach der Korrektur grün: `a_drag_inside_one_batch_from_a_target_leaves_the_frame_alone` (Start auf „Blue Wolves“, Ende auf freiem Rahmen: kein Punkt, Picken läuft), `a_drag_inside_one_batch_from_the_tool_panel_leaves_the_frame_alone` (Rahmen per X/Y = 0 unter das Werkzeug gelegt, Druck auf dem Panel, `layer_id_at` = Foreground geprüft: der Rahmen bleibt bei 0/0), `a_drag_inside_one_batch_from_beside_the_frame_leaves_it_alone`.

**R2-2 Roboto als Variable-Font.** Auf Entscheid des Orchestrators nicht umgesetzt; der Rückfall auf Arial Bold bleibt und steht als Abweichung 11 in der Answer.

**Mutationsproben dieser Runde** (je per Skript ersetzt, getestet, per `cmp` zurückgeprüft):

| Mutation | Rot |
|---|---|
| Zielknöpfe nicht ausgeschlossen | `a_drag_that_starts_on_a_target…`, `a_drag_inside_one_batch_from_a_target…`, `a_click_on_a_target_while_locating…` |
| Keine Ebenenprüfung | `a_drag_inside_one_batch_from_the_tool_panel…` |
| Zielklick ohne Prüfung der Druckstelle | `a_press_beside_a_target…` |
| Griff ändert nie die Größe | `a_drag_inside_one_batch_still_moves_and_resizes…`, `the_frame_moves_and_resizes_under_the_pointer` |
| Jeder Druck gehört dem Rahmen | `a_drag_inside_one_batch_from_beside_the_frame…`, `a_press_just_outside_the_frame…` |
| Rahmen um egui's Radius (5 pt) erweitert | `a_press_just_outside_the_frame…` |
| Letzte Zeigerposition statt Druckstelle | `a_press_that_moves_on…`, `a_drag_inside_one_batch_still_moves…`, `a_drag_inside_one_batch_from_a_target…`, `a_press_beside_a_target…` |
| Prozess-Installer ohne Minimap-Familien | `the_overlay_install_registers_the_minimap_families` |
| JetBrains Mono als Bold-Systemschrift | `the_overlay_install_registers_the_minimap_families` |
| Marker-Füllung `#050607` → `#050608` | `the_colours_are_what_the_overlay_document_computes` |
| Inhibitor-Schatten `#1c1c1f` → `#1c1c1e` | `the_colours_are_what…`, `the_layers_reproduce_the_js_golden` |
| Rahmen-Füllung Alpha 20 → 21 | `the_tool_colours_are_what…` |
| Zielknopf-Rand `#8c8c8c` → `#8c8c8d` | `the_tool_colours_are_what…` |

**Dateien dieser Runde:** `crates/companion-overlay/src/main.rs` (Merge-Konflikt gelöst), `src/theme.rs` (Merge geprüft, `install_overlay_fonts`), `src/panels/minimap_tool.rs`, `tests/{minimap_tool,panel_minimap_layer}.rs`, `tests/golden/overlay_theme.json`, `tools/oracle/export-overlay-theme.mjs`, dieses Ticket. Kein Snapshot geändert, keine neue Dependency, keine gesperrte Datei.

**Abweichungen dieser Runde.** Nur der Druck im eigenen Stapel wird an der Druckstelle geprüft. Klicks auf Zielknöpfe über mehrere Frames folgen weiter egui (Klickschwelle 6 pt, Interaktionsradius), der Browser klickt dagegen bei Druck und Loslassen auf demselben Element unabhängig von der Strecke. Die Ebenenprüfung nutzt wie egui selbst die Flächen des Vorframes.

**Offen bis Push (zusätzlich).** Gesten mit echtem Zeiger unter Windows, auch schnelle Ziehbewegungen, die das bei Bedarf rendernde Fenster in einem Frame hört; dass `install_overlay_fonts` dort Consolas Bold und Arial Bold bzw. Roboto Bold findet.

CHANGELOG-Zeile (ersetzt die obigen): - **Minimap-Layer (Ticket 33):** das egui-Overlay zeigt auf der Minimap wie das Webview-Overlay die Drachen-/Baron-Marker und manuell gestarteten Camp-Timer („M“) auf einem bestätigten Rahmen, die beobachteten Inhibitor-Countdowns (`EventTime + 300 s`, Map 11 nach Formel oder Punkt, Map 12 nach Messprofil oder Punkt) und die Heilrelikt-Countdowns (nur beobachtetes present→absent, D-66), jeweils hinter ihren Schaltern, Hold-Tasten und der Frische auf der einen monotonen Uhr, in den Farben des Overlay-Dokuments (Browser-Orakel) und den Schriften ihrer CSS-Stapel (Consolas Bold, die `sans-serif`-Schrift der WebView, Consolas – zur Laufzeit aus dem System, installiert mit den eingebetteten Schriften); im Move-Mode setzt das Kalibrierwerkzeug Rahmen und Punkte (`minimapCalibration_v1`, höchstens 20 HUD-Layouts) und startet Camps mit eigener Dauer (`minimapDuration_v1`), wobei ein Druck wie im Browser dem gehört, was an der Druckstelle oben liegt, auch wenn Druck, Ziehen und Loslassen in einem Frame ankommen; der Marker-Frame geht wie bei `overlay.js` an jeder Render-Stelle und beim Evidenzablauf, dedupliziert und ohne auf frühere Antworten zu warten, in Reihenfolge über `publish_native_overlay_minimap` an die Bridge. Logik als pure Funktionen in `companion-core`, gepinnt an 30 Orakelfälle (255 Ops) der echten Overlay-Seite in jsdom; dabei korrigiert: „Master aus“ beendet im Store wie im JS Move-Mode und gehaltene Tasten. **Warum:** das Webview-Overlay entfällt mit dem Cutover. **Gates:** `scripts/gates.sh rust`, `win` und `js` grün. Zwei Review-Runden.

#### Runde 3

**Befund R3-1 [major] – Schrifttest nur off Windows richtig.** `the_overlay_install_registers_the_minimap_families` erwartete ohne Plattformwache egui's generische Familien; unter Windows stellt `install_overlay_fonts` aber Consolas, Consolas Bold und Arial bzw. Roboto Bold voran, und der Windows-Lauf von `verify.yml` wäre rot. Neu in `theme.rs` ist die Naht `install_overlay_fonts_from(ctx, system_mono, faces)`; `install_overlay_fonts` ruft sie mit `read_system_mono()` und `read_system_faces()`. Der alte Test ist durch zwei ersetzt (`tests/panel_minimap_layer.rs`):
- `the_overlay_install_puts_the_faces_of_a_windows_machine_first`, plattformunabhängig: drei echte Schriften, die nicht JetBrains Mono sind (egui's Hack, Ubuntu-Light, egui-icons), stehen für Consolas, Consolas Bold und Arial Bold. Geprüft wird: `CssMono` = SystemMono + generisch, `CssMonoBold` = SystemMonoBold + SystemMono + generisch, `CssSansBold` = SystemSansBold + generisch; jede Systemschrift hält ihre eigenen Bytes; JetBrains Mono führt weiter die generischen Familien der Plattenpanels; ohne Consolas Bold vertritt Consolas regulär.
- `the_overlay_install_takes_the_faces_this_machine_has`: der Installer des Prozesses auf der Maschine, die testet. Erwartet wird, was `read_system_mono()`/`read_system_faces()` dort finden: jede vorhandene Schrift führt ihre Familie mit den gelesenen Bytes, fehlende lassen die generische Familie, ohne Annahme, dass Dateien existieren.

Rot-Beleg: die alte Erwartung gegen den eingespeisten Windows-Satz ergab `left: ["SystemMonoBold", "SystemMono", "Hack", "Ubuntu-Light", "egui-icons"] right: ["Hack", "Ubuntu-Light", "egui-icons"]`, „CssMonoBold off Windows“. `scripts/gates.sh win` übersetzt nur; zusätzlich lief die Testdatei als Windows-Binary (`--target x86_64-pc-windows-gnu`, eigenes Zielverzeichnis unter `target/`, danach gelöscht) unter Wine mit eigenem Präfix. Mit Liberation-Schriften als `consola.ttf`, `consolab.ttf`, `arialbd.ttf` in `C:\windows\Fonts` fanden die echten `cfg(windows)`-Leser alle drei (vorübergehende Prüfung: `(true, true, true)`); der Test von Runde 3 scheiterte dort genau wie im CI erwartet, die beiden neuen Tests und `the_system_faces_lead…`/`the_webview_faces…` waren mit und ohne diese Dateien grün.

**Befund R3-2 [major] – der Besitzer eines Drucks ging über Frames verloren.** Fall: Druck 2 pt neben „Blue Wolves“, im selben Frame 4 pt auf den Knopf geschoben (unter der Klickschwelle), Loslassen im nächsten Frame. Den Klick meldete egui dann dem Ziel, weil sein Treffer am Ende des Druck-Stapels lag, und das Ziel wertete ihn, weil es im Loslass-Frame keinen Druck mehr sah. Korrektur in `panels/minimap_tool.rs`: `PressOwner` (`Frame`, `Target(id)` = der oberste Zielknopf unter dem Druck, `Elsewhere` = höhere Ebene oder nichts vom Werkzeug) wird beim Druck an der Druckstelle entschieden und in egui's Temp-Speicher gehalten, bis die Taste oben ist. Der Rahmen erhält nur Drücke mit Besitzer `Frame`. Ein Zielknopf wertet egui's Klick nur, wenn ihm der Druck gehört; ein Klick ohne bekannten Zeigerdruck (Tastatur, Barrierefreiheit) bleibt egui's. Damit ersetzt eine Besitzentscheidung die beiden Prüfungen von Runde 2 (Rahmen-Treffertest und Zielklick nur bei Druck im eigenen Stapel).

Tests (`tests/minimap_tool.rs`, gemeinsame Helfer `beside_and_onto`, `slide`, `assert_placed_at_the_press`):
- `a_press_beside_a_target_that_slides_onto_it_and_is_released_a_frame_later_is_the_frames`, das Gegenstück des Stapeltests: der Punkt steht an der Druckstelle, die Auswahl bleibt `inhib:T1:R`. Rot vorher: `left: Some("jungle:OrderWolves1") right: Some("inhib:T1:R")`.
- `a_press_beside_a_target_that_slides_onto_it_starts_no_camp`, im selben und im geteilten Frame, mit gespeicherten 30 s: kein „M 0:30“. Rot vorher: „no camp started (split: true)“.
- Kontrollen, vorher und nachher grün: `a_press_on_a_target_released_a_frame_later_starts_its_camp` (der eigene Druck des Ziels bleibt sein eigener), `a_target_activated_without_the_pointer_starts_its_camp` (`click_accesskit` nach einem abgeschlossenen Zeigerklick auf den Rahmen) und `a_press_where_targets_overlap_is_the_later_ones` (Druck in der Überlappung von „Dragon“ und dem Flusscamp am Drachen wählt `jungle:DragonEelCamp`, den späteren Knopf).

**Mutationsproben dieser Runde** (je per Skript ersetzt, getestet, per `cmp` zurückgeprüft):

| Mutation | Rot |
|---|---|
| Besitzer nicht über Frames gelesen | `…released_a_frame_later_is_the_frames`, `…starts_no_camp` |
| Besitzer nie gespeichert | `…released_a_frame_later_is_the_frames`, `…starts_no_camp` |
| Besitzer nach dem Loslassen behalten | `a_target_activated_without_the_pointer…` |
| Klick ohne Zeigerdruck abgelehnt | `a_target_activated_without_the_pointer…` |
| Unterster statt oberster Zielknopf | `a_press_where_targets_overlap…` |
| Keine Ebenenprüfung | `a_drag_inside_one_batch_from_the_tool_panel…` |
| Jeder Druck gehört dem Rahmen | `a_drag_inside_one_batch_from_beside_the_frame…`, `a_press_just_outside_the_frame…` |
| Zielknöpfe nicht als Besitzer erkannt | sechs Tests, u. a. `a_click_on_a_target_while_locating…`, `a_target_button_starts_its_camp…` |
| Jeder Besitzer darf klicken | `…released_a_frame_later_is_the_frames`, `…in_one_batch_is_the_frames`, `…starts_no_camp` |
| Installer ohne `faces` | `the_overlay_install_puts_the_faces_of_a_windows_machine_first` |
| Installer ohne Consolas | `the_overlay_install_puts_the_faces…` |
| Systemschrift hinter der generischen Familie | `the_overlay_install_puts_the_faces…`, `the_system_faces_lead…` |
| JetBrains-Mono-Bytes unter dem Namen einer Systemschrift | `the_overlay_install_puts_the_faces…` |

**Dateien dieser Runde:** `crates/companion-overlay/src/theme.rs` (`install_overlay_fonts_from`), `src/panels/minimap_tool.rs`, `tests/{minimap_tool,panel_minimap_layer}.rs`, dieses Ticket. Kein Snapshot geändert, keine neue Dependency, keine gesperrte Datei.

**Abweichungen dieser Runde** (ersetzen die von Runde 2). Ein Zielknopf aktiviert, wenn ihm der Druck gehört und egui klickt, also innerhalb von 6 pt Bewegung und 0,8 s; der Browser klickt bei Druck und Loslassen auf demselben Element unabhängig von Strecke und Dauer. Ebenen- und Knopfflächen stammen wie bei egui selbst aus dem Vorframe. Wine ist nicht Windows: Schriftdateien und Pfade lagen dort wie unter Windows, die Darstellung der echten Consolas/Arial ist damit nicht geprüft.

**Offen bis Push (zusätzlich).** Der Windows-Lauf von `verify.yml` (`cargo test --workspace`) mit den echten Schriften des Runners.

CHANGELOG-Zeile (ersetzt die obigen): - **Minimap-Layer (Ticket 33):** das egui-Overlay zeigt auf der Minimap wie das Webview-Overlay die Drachen-/Baron-Marker und manuell gestarteten Camp-Timer („M“) auf einem bestätigten Rahmen, die beobachteten Inhibitor-Countdowns (`EventTime + 300 s`, Map 11 nach Formel oder Punkt, Map 12 nach Messprofil oder Punkt) und die Heilrelikt-Countdowns (nur beobachtetes present→absent, D-66), jeweils hinter ihren Schaltern, Hold-Tasten und der Frische auf der einen monotonen Uhr, in den Farben des Overlay-Dokuments (Browser-Orakel) und den Schriften ihrer CSS-Stapel (Consolas Bold, die `sans-serif`-Schrift der WebView, Consolas – zur Laufzeit aus dem System, installiert mit den eingebetteten Schriften); im Move-Mode setzt das Kalibrierwerkzeug Rahmen und Punkte (`minimapCalibration_v1`, höchstens 20 HUD-Layouts) und startet Camps mit eigener Dauer (`minimapDuration_v1`), wobei ein Druck wie im Browser bis zum Loslassen dem gehört, was an der Druckstelle oben liegt, auch wenn Druck, Ziehen und Loslassen in einem Frame ankommen; der Marker-Frame geht wie bei `overlay.js` an jeder Render-Stelle und beim Evidenzablauf, dedupliziert und ohne auf frühere Antworten zu warten, in Reihenfolge über `publish_native_overlay_minimap` an die Bridge. Logik als pure Funktionen in `companion-core`, gepinnt an 30 Orakelfälle (255 Ops) der echten Overlay-Seite in jsdom; dabei korrigiert: „Master aus“ beendet im Store wie im JS Move-Mode und gehaltene Tasten. **Warum:** das Webview-Overlay entfällt mit dem Cutover. **Gates:** `scripts/gates.sh rust`, `win` und `js` grün. Drei Review-Runden.

#### Runde 4

**Ein Druckmodell für Rahmen und Zielknöpfe.** Beide Befunde dieser Runde (Zielklick hing an egui's Klickgrenzen; der Besitzer überlebte Abbrüche) löst ein Modell in `panels/minimap_tool.rs`, das die Eingabe-Events eines Frames in ihrer Reihenfolge abarbeitet (`Gesture::of`):
- Druck: der Besitzer ist das oberste Element an der Druckstelle (`PressOwner::at`, unverändert aus Runde 3: Ebene, oberster Zielknopf, Rahmen, sonst nichts). Gehört der Druck dem Rahmen, geht er als `PointerDown` an den Store.
- Loslassen: ein Zielknopf klickt, wenn ihm der Druck gehörte und dieselbe Prüfung an der Loslass-Stelle wieder ihn ergibt. Das ist der DOM-`click` der Seite (ui/minimap-timers.js:250), ohne egui's 6 pt und 0,8 s. Danach ist der Druck verbraucht.
- Abbruch: `WindowFocused(false)` oder `PointerGone` löschen den Besitzer und beenden einen Rahmenzug wie `pointercancel` (ui/minimap-timers.js:280). Ein Druck danach im selben Stapel gilt wieder.
- Haltbarkeit: der Besitzer überlebt einen Frame nur, wenn das Werkzeug ihn im vorigen Durchlauf gesehen hat (`cumulative_pass_nr`). Jeder Frame ohne Werkzeug (Move-Mode aus) oder ohne gültigen Rahmen verwirft ihn, ohne dass `app.rs` etwas davon wissen muss.
- Tastatur und Barrierefreiheit: egui's Klick zählt nur noch, wenn ihn kein Zeiger ausgelöst hat (`clicked() && !clicked_by(Primary)`), also für Leertaste/Enter und `accesskit::Action::Click`.

Die Hilfsfunktionen `press_owner` und `primary_press` von Runde 3 entfallen.

Tests (`tests/minimap_tool.rs`, Helfer `camps`, `frame_with`, `selected`, `assert_the_press_is_cancelled_by`):
- `a_target_clicks_whatever_the_pointer_did_between_press_and_release_on_it`: 10 pt innerhalb von „Blue Wolves“, im selben und im geteilten Frame, und eine Sekunde gehalten: je ein Camp. Rot vorher: „10 pt within the button (split: false)“, `left: 0, right: 1`.
- `a_target_press_released_beside_it_clicks_nothing`: 2 pt innen gedrückt, 2 pt außen losgelassen, innerhalb von egui's Klickdistanz: kein Camp. Rot vorher: `left: 1, right: 0`.
- Abbruchpfade, je mit Druck auf „Blue Wolves“, dann Abbruch, dann Barrierefreiheits-Klick auf „Red Wolves“ (startet sein Camp, Auswahl `jungle:ChaosWolves1`), dann Loslassen über „Blue Wolves“ (startet nichts): `a_lost_focus_cancels_the_press`, `a_pointer_that_leaves_the_window_cancels_the_press`, `the_end_of_move_mode_cancels_the_press` (Move-Mode aus, Werkzeug weg, wieder an) und `a_frame_that_goes_away_cancels_the_press` (Breite 10, Rahmen und Ziele weg, alte Breite zurück). Rot vorher: alle vier „Red Wolves started without the pointer“, `left: 0, right: 1`.
- `a_lost_focus_or_a_pointer_that_leaves_ends_a_frame_drag`: nach dem Abbruch ist der Rahmen nicht mehr gehalten, eine weitere Bewegung verschiebt ihn nicht. Rot vorher: „WindowFocused(false) ends the drag“.
- Wächter, vorher und nachher grün: `a_release_without_its_press_clicks_nothing` (ein Loslassen allein und ein zweites nach einem ganzen Klick klicken nichts) und `a_press_after_a_cancellation_in_the_same_batch_holds`.
- Alle Tests der Runden 1 bis 3 zu Rahmen, Zielen und Stapeln bleiben unverändert grün (37 Tests in der Datei).

**Mutationsproben dieser Runde** (je per Skript ersetzt, getestet, per `cmp` zurückgeprüft):

| Mutation | Rot |
|---|---|
| Loslassen klickt das Druck-Ziel, wo auch immer | `a_target_press_released_beside_it…` |
| Zielklick wieder über egui's Klick | fünf Tests, u. a. `a_target_clicks_whatever_the_pointer_did…`, `…beside_it…`, `…released_a_frame_later_is_the_frames` |
| Kein Tastatur-/Barrierefreiheitsweg | `a_target_activated_without_the_pointer…` und die vier Abbruchpfade |
| Keine Durchlaufkette | `the_end_of_move_mode_cancels…`, `a_frame_that_goes_away_cancels…` |
| Abbruch lässt den Besitzer stehen | `a_lost_focus_cancels…`, `a_pointer_that_leaves_the_window_cancels…` |
| Abbruch beendet keinen Rahmenzug | `a_lost_focus_or_a_pointer_that_leaves_ends_a_frame_drag` |
| Nur Fokusverlust bricht ab | `a_pointer_that_leaves_the_window_cancels…`, `…ends_a_frame_drag` |
| Druck nach Abbruch bleibt abgebrochen | `a_press_after_a_cancellation_in_the_same_batch_holds` |
| Besitzer nach dem Loslassen behalten | `a_release_without_its_press_clicks_nothing` |
| Keine Ebenenprüfung | `a_drag_inside_one_batch_from_the_tool_panel…` |
| Unterster statt oberster Zielknopf | `a_press_where_targets_overlap…` |
| Jeder Druck gehört dem Rahmen | `…from_beside_the_frame…`, `a_press_just_outside_the_frame…` |

Eine explizite Löschung beim Verschwinden des Rahmens war neben der Durchlaufkette überzählig: eine Probe ohne sie blieb grün. Sie ist entfernt, die Kette ist der eine Mechanismus für Move-Mode-Ende und Rahmenverlust.

**Dateien dieser Runde:** `crates/companion-overlay/src/panels/minimap_tool.rs`, `tests/minimap_tool.rs`, dieses Ticket. Kein Snapshot geändert, keine neue Dependency, keine gesperrte Datei, `app.rs` unverändert.

**Abweichungen dieser Runde** (ersetzen die von Runde 3). `PointerGone` beendet einen Rahmenzug; die Seite hält mit `setPointerCapture` den Zeiger und zöge außerhalb des Fensters weiter. Das Overlay-Fenster deckt den Spiel-Client ab, und der Rahmen bleibt ohnehin im Client. Ebenen- und Knopfflächen stammen wie bei egui selbst aus dem Vorframe.

**Offen bis Push (zusätzlich).** Unter Windows: ob egui-winit beim Verlassen des Fensters während eines gehaltenen Drucks `PointerGone` meldet, und Fokuswechsel (Alt-Tab) mitten im Ziehen.

CHANGELOG-Zeile (ersetzt die obigen): - **Minimap-Layer (Ticket 33):** das egui-Overlay zeigt auf der Minimap wie das Webview-Overlay die Drachen-/Baron-Marker und manuell gestarteten Camp-Timer („M“) auf einem bestätigten Rahmen, die beobachteten Inhibitor-Countdowns (`EventTime + 300 s`, Map 11 nach Formel oder Punkt, Map 12 nach Messprofil oder Punkt) und die Heilrelikt-Countdowns (nur beobachtetes present→absent, D-66), jeweils hinter ihren Schaltern, Hold-Tasten und der Frische auf der einen monotonen Uhr, in den Farben des Overlay-Dokuments (Browser-Orakel) und den Schriften ihrer CSS-Stapel (Consolas Bold, die `sans-serif`-Schrift der WebView, Consolas – zur Laufzeit aus dem System, installiert mit den eingebetteten Schriften); im Move-Mode setzt das Kalibrierwerkzeug Rahmen und Punkte (`minimapCalibration_v1`, höchstens 20 HUD-Layouts) und startet Camps mit eigener Dauer (`minimapDuration_v1`). Dabei folgen Drücke dem Modell des Browsers: ein Druck gehört dem obersten Element an der Druckstelle, auch wenn Druck, Ziehen und Loslassen in einem Frame ankommen; ein Zielknopf klickt bei Druck und Loslassen auf ihm, gleich wie weit und wie lange; Fokusverlust, ein Zeiger außerhalb des Fensters, das Ende des Move-Modes oder ein verschwundener Rahmen brechen den Druck ab; Tastatur und Barrierefreiheit bleiben eigene Wege. Der Marker-Frame geht wie bei `overlay.js` an jeder Render-Stelle und beim Evidenzablauf, dedupliziert und ohne auf frühere Antworten zu warten, in Reihenfolge über `publish_native_overlay_minimap` an die Bridge. Logik als pure Funktionen in `companion-core`, gepinnt an 30 Orakelfälle (255 Ops) der echten Overlay-Seite in jsdom; dabei korrigiert: „Master aus“ beendet im Store wie im JS Move-Mode und gehaltene Tasten. **Warum:** das Webview-Overlay entfällt mit dem Cutover. **Gates:** `scripts/gates.sh rust`, `win` und `js` grün. Vier Review-Runden.

#### Runde 5

**Ein Verteiler statt Zustandsflaggen.** `panels/minimap_tool.rs` trennt jetzt Verteilen und Malen. `dispatch` macht aus den Eingabe-Events eines Frames, in ihrer Reihenfolge, die geordnete Aktionsliste, die die Shell in dieser Reihenfolge anwendet: `PointerDown`, `PointerMove`, `PointerUp` (auch als Abbruch, wie `endDrag` der Seite für `pointerup` und `pointercancel`) und `Target(id)`. `frame_box` und `target_button` malen nur noch; ein Zielknopf meldet allein seinen Klick ohne Zeiger. `Gesture`, `frame_press`, `cancelled` und die Prüfung „`dragging || pressed_here` mit letzter Zeigerposition“ entfallen. Die Befunde dieser Runde fallen damit so heraus:
1. Abbruch an seiner Stelle: `WindowFocused(false)` beendet einen Rahmenzug dort, wo es im Stapel steht. Bewegungen und Drücke danach gehören einer neuen Geste und bewegen den abgebrochenen Zug nicht.
2. Verschwinden beendet den Zug: läuft im Store ein Zug, ohne dass das Werkzeug einen Rahmendruck aus dem vorigen Durchlauf hält (Move-Mode aus, Rahmen ungültig, oder ein Druck, dessen Loslassen nie kam), geht zuerst `PointerUp` an den Store. Ohne Rahmen läuft der Verteiler ohne Trefferflächen und lässt jeden Druck los. Weiterziehen braucht einen neuen Druck.
3. Klicks in Loslass-Reihenfolge: jeder Zielklick steht als eigene Aktion an seiner Stelle in der Liste, Wiederholungen bleiben.
4. `PointerGone` beendet nichts: die Seite hält den Zeiger fest (ui/minimap-timers.js:263–280), und winit meldet den eingefangenen Cursor beim Verlassen des Fensters (egui's `PointerGone`) und schickt weiter Bewegungen. Ein Zielknopf-Druck überlebt das ebenfalls; losgelassen außerhalb liegt kein Knopf darunter, also kein Klick.

Tests (`tests/minimap_tool.rs`, Helfer `dragging_rig`, `xy`, `is_dragging`, `assert_fresh_press_drags`), Rot-Belege mit dem Code von Runde 4:
- (1) `a_lost_focus_ends_a_frame_drag_where_it_comes_in_the_batch`: Fokusverlust, dann eine Bewegung, bzw. Fokusverlust, Druck auf „Blue Wolves“, Bewegung, alles in einem Stapel. Rot: `("1295", "560")` statt `("1370", "605")`, beide Varianten.
- (2) `the_end_of_move_mode_ends_a_frame_drag` und `a_frame_that_goes_away_ends_its_drag`, je mit laufendem Zug: nach der Rückkehr bewegt die alte Taste nichts, `dragging()` ist falsch, ein neuer Druck zieht wieder um 30 px. Rot: „the old press moves nothing“, `("1295", "560")` statt `("1370", "605")`.
- (3) `target_clicks_of_one_batch_apply_in_their_order`, über die Shell: „Red Wolves“ und dann „Blue Wolves“ in einem Stapel (umgekehrt zur Listenreihenfolge) ergibt die Auswahl `jungle:OrderWolves1` und zwei Camps. Rot: `Some("jungle:ChaosWolves1")`. Dazu `every_target_click_of_a_batch_is_reported_in_its_order`: Rot, Rot nach Blau nach Rot ergibt genau diese drei `Target`-Aktionen. Rot: `["jungle:OrderWolves1", "jungle:ChaosWolves1"]`.
- (4) `a_frame_drag_goes_on_while_the_pointer_is_outside_the_window`: Zug, `PointerGone`, Bewegung außerhalb des Fensters, zurück, Loslassen; der Rahmen steht nach der ganzen Geste bei 1430/635. Rot: `("1370", "605")`. Dazu `a_target_press_lives_through_the_pointer_leaving_the_window`: zurück auf dem Knopf losgelassen ergibt ein Camp, außerhalb keines. Rot: `left: 0, right: 1`.
- Angepasst aus Runde 4, weil ihre Annahme Befund 4 widerspricht: `a_pointer_that_leaves_the_window_cancels_the_press` entfällt (ersetzt durch den Test darüber); `a_lost_focus_or_a_pointer_that_leaves_ends_a_frame_drag` wird `a_lost_focus_ends_a_frame_drag` und prüft das Ende schon im Frame des Fokusverlusts; `a_press_after_a_cancellation_in_the_same_batch_holds` bricht mit Fokusverlust ab.
- Neuer Wächter: `a_release_away_from_the_last_move_takes_the_frame_there` (Loslassen ohne vorherige Bewegung: erst `PointerMove` zum Loslasspunkt, dann `PointerUp`).
- 44 Tests in der Datei, die ganze Overlay-Crate 550, alle grün; kein Snapshot geändert.

**Mutationsproben dieser Runde** (je per Skript ersetzt, getestet, per `cmp` zurückgeprüft):

| Mutation | Rot |
|---|---|
| Kein Abbruch für einen Zug ohne gehaltenen Druck | `the_end_of_move_mode_ends_a_frame_drag`, `a_frame_that_goes_away_ends_its_drag` |
| Ohne Rahmen bleibt der Druck gehalten | `a_frame_that_goes_away_cancels_the_press`, `a_frame_that_goes_away_ends_its_drag` |
| Keine Durchlaufkette | `the_end_of_move_mode_cancels_the_press`, `the_end_of_move_mode_ends_a_frame_drag` |
| Wiederholte Zielklicks zusammengefasst | `every_target_click_of_a_batch_is_reported_in_its_order` |
| `PointerGone` bricht ab | `a_frame_drag_goes_on_while_the_pointer_is_outside_the_window`, `a_target_press_lives_through…` |
| Fokusverlust ohne `PointerUp` | `a_lost_focus_ends_a_frame_drag` (Ende erst im nächsten Frame) |
| Fokusverlust lässt den Besitzer stehen | `a_lost_focus_cancels_the_press` |
| Keine Bewegung zum Loslasspunkt | `a_release_away_from_the_last_move…`, `a_frame_that_goes_away_ends_its_drag`, `the_end_of_move_mode_ends_a_frame_drag` |
| Loslassen klickt das Druck-Ziel, wo auch immer | `a_target_press_released_beside_it…`, `a_target_press_lives_through…` |
| Kein Tastatur-/Barrierefreiheitsweg | fünf Tests, u. a. `a_target_activated_without_the_pointer…` |
| Griff ändert nie die Größe | `a_drag_inside_one_batch_still_moves_and_resizes…`, `the_frame_moves_and_resizes_under_the_pointer` |

Eine Probe blieb grün und ist äquivalent: Bewegungen auch dann senden, wenn der Store zu Beginn des Frames zieht, der Rahmen den Druck aber nicht mehr hält. Jeder Weg dorthin hat vorher `PointerUp` gesendet, und `pointer_move` des Stores tut ohne Zug nichts. Ein `PointerUp` beim neuen Druck während eines gehaltenen Rahmendrucks war neben der Prüfung am Frame-Anfang überzählig (keine Probe konnte es unterscheiden) und ist entfernt.

**Dateien dieser Runde:** `crates/companion-overlay/src/panels/minimap_tool.rs`, `tests/minimap_tool.rs`, dieses Ticket. Kein Snapshot geändert, keine neue Dependency, keine gesperrte Datei, `app.rs` und `minimap.rs` unverändert.

**Abweichungen dieser Runde** (ersetzen die von Runde 4; bewusst dokumentiert, nicht weiter verfeinert):
- Die Trefferflächen gelten für den ganzen Stapel so, wie der Frame begann: zieht ein Stapel den Rahmen und klickt danach ein Ziel, wird das Ziel an seinem alten Platz geprüft (die Seite prüft nach jedem `pointermove` neu gelayoutet).
- Klicks über Tastatur oder Barrierefreiheit stehen hinter den Zeiger-Aktionen ihres Frames; ein Tastatur- und ein Zeigerklick desselben Knopfs im selben Frame zählen einmal (egui's `clicked_by` verdeckt den einen).
- Kommt das Loslassen eines Rahmenzugs außerhalb des Fensters nie an, bleibt der Zug bis zum nächsten Druck oder Fokusverlust gehalten.
- Ebenen- und Knopfflächen stammen wie bei egui selbst aus dem Vorframe.

**Offen bis Push (zusätzlich).** Unter Windows mit echtem Zeiger: Ziehen über den Fensterrand und zurück, Alt-Tab mitten im Ziehen.

CHANGELOG-Zeile (ersetzt die obigen): - **Minimap-Layer (Ticket 33):** das egui-Overlay zeigt auf der Minimap wie das Webview-Overlay die Drachen-/Baron-Marker und manuell gestarteten Camp-Timer („M“) auf einem bestätigten Rahmen, die beobachteten Inhibitor-Countdowns (`EventTime + 300 s`, Map 11 nach Formel oder Punkt, Map 12 nach Messprofil oder Punkt) und die Heilrelikt-Countdowns (nur beobachtetes present→absent, D-66), jeweils hinter ihren Schaltern, Hold-Tasten und der Frische auf der einen monotonen Uhr, in den Farben des Overlay-Dokuments (Browser-Orakel) und den Schriften ihrer CSS-Stapel (Consolas Bold, die `sans-serif`-Schrift der WebView, Consolas – zur Laufzeit aus dem System, installiert mit den eingebetteten Schriften); im Move-Mode setzt das Kalibrierwerkzeug Rahmen und Punkte (`minimapCalibration_v1`, höchstens 20 HUD-Layouts) und startet Camps mit eigener Dauer (`minimapDuration_v1`). Dabei folgen Drücke dem Modell des Browsers, aus den Eingabe-Events eines Frames in ihrer Reihenfolge: ein Druck gehört dem obersten Element an der Druckstelle, auch wenn Druck, Ziehen und Loslassen in einem Frame ankommen; ein Zielknopf klickt bei Druck und Loslassen auf ihm, gleich wie weit und wie lange, mehrere Klicks eines Frames in ihrer Reihenfolge; Fokusverlust, das Ende des Move-Modes oder ein verschwundener Rahmen beenden Druck und Rahmenzug, ein Zeiger außerhalb des Fensters nicht (die Seite fängt ihn ein); Tastatur und Barrierefreiheit bleiben eigene Wege. Der Marker-Frame geht wie bei `overlay.js` an jeder Render-Stelle und beim Evidenzablauf, dedupliziert und ohne auf frühere Antworten zu warten, in Reihenfolge über `publish_native_overlay_minimap` an die Bridge. Logik als pure Funktionen in `companion-core`, gepinnt an 30 Orakelfälle (255 Ops) der echten Overlay-Seite in jsdom; dabei korrigiert: „Master aus“ beendet im Store wie im JS Move-Mode und gehaltene Tasten. **Warum:** das Webview-Overlay entfällt mit dem Cutover. **Gates:** `scripts/gates.sh rust`, `win` und `js` grün. Fünf Review-Runden.

#### Merge mit Ticket 37 (`rewrite/p0-fundament`)

Mit Ticket 37 kennt der Store das verdeckte Fenster (`set_window_visible`, `window_hidden` in `gate_input_for`). Die Minimap folgt ihm wie die Seite: der Marker-Frame hat `visible: !document.hidden` (ui/minimap-timers.js:308, `FrameGates::visible` statt fest `true`), die Inhibitoren schließt `PanelGate::visible`, die Relikte der verdeckte Zustand im `base` der beobachteten Ebenen (ui/overlay.js:1073), das Kalibrierwerkzeug `tool.hidden` (ui/minimap-timers.js:283). Test `a_hidden_window_shows_no_minimap_layer_and_no_tool` (`tests/panel_minimap_layer.rs`): Marker, Inhibitor, Relikt und Werkzeug verschwinden beim Verdecken und kommen beim Zeigen wieder; eine Render-Stelle im verdeckten Zustand veröffentlicht den leeren Frame. Rot vorher: „no marker while hidden“. Proben: Frame ohne Sichtbarkeit, Relikte ohne Sichtbarkeit, Werkzeug ohne Sichtbarkeit, je rot. Konfliktlösung: `gate_input` delegiert weiter an `gate_input_for`, das Ticket 37s `HoldMode::Always` für die Augment-Platten und `window_hidden` übernimmt; Theme mit beiden Feldgruppen; `tests/evidence_clock.rs` mit den echten Labels beider Tickets (Relikt „32“, Augment „General“); `overlay_theme.json` aus dem zusammengeführten Exporter neu erzeugt (122 Elemente, jedes gleich dem Wert beider Eltern).

**Abweichung:** Bei Live-Ticks überspringt die Seite im verdeckten Zustand `renderAllPanels` und veröffentlicht nichts. Das Overlay veröffentlicht an der nächsten Render-Stelle den leeren Frame; die Bridge verwirft den alten nach 1200 ms ohnehin. Nach dem Zeigen zeichnet die Seite sofort (`visibilitychange`); das Overlay malt sofort, veröffentlicht aber erst mit dem nächsten Tick oder Ablauf.
