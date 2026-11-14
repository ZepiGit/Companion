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
| 8 Stil: 14 px bei 280, Farben, vier schwarze Schatten | `the_colours_and_measures_are_the_pages`, `the_layer_takes_its_colours_from_the_theme_it_is_given`; Herkunft `data-source="capture"` ist DOM-only |
| 9 Render idempotent, leert bei Verlust, verwirft kaputte Zeilen | Ticket 16 (`layout`-Golden); egui malt je Frame aus dem Modell, es gibt keine stehenbleibenden Knoten |

**Zuordnung `ui/tests/inhibitor-timers.test.mjs`** (Render-Fälle, von Ticket 32 hierher übergeben): 11–13, 15–17 Platzierung, Skalierung, DPI, Map-12-Punkte, Benutzerpunkte, Formel → `render-*` des Core-Goldens (16) plus Golden `inhibitors-map11-formula`, `inhibitors-map11-user-point`, `inhibitors-map12-measured`, `markers-map11-point-anchors`, `markers-origin-and-scale`, kittest `map11_without_a_frame…`, Snapshots; 14 Stil (weiß, fett, 8 Schatten `#1c1c1f`) → `the_colours_and_measures_are_the_pages`, `the_layer_takes_its_colours…`; 18 fehlende Daten leeren den Host → Golden `inhibitors-gates`; 19 kaputte Zeilen → Core-Golden 16; 20 Modell → Renderer, nächster Tick → Golden `inhibitors-map11-formula` (0:01, dann weg).

**Zuordnung `tests/preview/minimap-timers.spec.js`:** Einstellungs-Eintrag → Hauptfenster (Dioxus), nicht Overlay; Relikt-Zahlen nur aus Capture-Snapshot mit Hold, Master, Match-Grenze → Golden `heals-gates`, `heals-session-boundary`, kittest Map-12-Tests; manuelle Camps bleiben manuell, beschriftet, sitzungsgebunden → Golden `manual-camp-start-and-session`, `manual-camp-start-missing`, `a_target_button_starts_its_camp…`; Kalibrierung speichert nur den HUD-Kontext und einen Inhibitor-Punkt → Golden `tool-map12-user-inhibitor-anchor` (gleiche Schritte und Koordinaten), `set_location_places_the_selected_target…`, Snapshot `minimap_map12-calibrated`.

**Zuordnung `tests/preview/overlay-w2.spec.js`:** Inhibitoren Map 11/12 eigene Ebene, Schalter, Gate-Verlust, TTL → Golden `inhibitors-map11-formula`, `inhibitors-gates`, `inhibitors-map12-measured` (KIWI), `evidence_clock` (TTL 1200/1201); Zeitachsen-Teil → 32. ARAM-Heal mit Hold/Timer-Schalter/unknown → Golden `heals-gates`, `heals-map12-measured`; `overlay-w2-relic-unknown/-stale` → Golden `heals-map12-measured` Op 6, `heals-gates` (veraltete Ströme). Item-Diff, Wards, Einstellungen → andere Tickets. Weitere: `overlay-w2-integration.test.mjs:220-399` (Inhibitoren) und `:407-575` (Relikte, Ursprung/DPI, Formel ohne Legacy-Marker) liegen in denselben Golden-Fällen.

**Gates** (Worktree-Wurzel): `scripts/gates.sh rust` Exit 0 (fmt, clippy `-D warnings`, alle Tests der neutralen Crates und der Dioxus-Crate), `scripts/gates.sh win` Exit 0, `scripts/gates.sh js` Exit 0 (720/720 Node-Tests, `oracle:check` inkl. `overlay_minimap.json ok (30 cases)`). Zahlen der letzten Läufe stehen im Bericht an den Orchestrator.

**Abweichungen.**
1. Dateien über „Ändere/Erzeuge“ hinaus: `companion-core/src/overlay/{minimap_layer,minimap_tool}.rs` und `mod.rs` (Logik gehört nach Core), `timeline.rs` (vier vorhandene Prüfungen `pub(crate)`: `evidence_allowed`, `map_allowed`, `context_allowed`, `js_truthy`), `companion-overlay/src/minimap.rs` (Gates, Ursprung, Werkzeugaktionen), `app.rs` (`gate_input` als `gate_input_for` frei für Store-Nutzer, `paint_minimap`, Ablaufzeit in `repaint_after`, `Shell::publish_minimap`, `apply_event` → `after_event`, Platzhalter für die drei Ebenen entfallen), `gate.rs` (drei kleine öffentliche Helfer), `store.rs`, `theme.rs`, `main.rs`, `lib.rs`, `panels/mod.rs`, `tests/minimap_replay/mod.rs`, `tests/evidence_clock.rs` (prüft jetzt die echten Inhibitor-/Relikt-Labels statt der Platzhalter `panel:inhibitors`/`panel:timers`; Aussagen von 68 unverändert), Orakel, Golden, 7 Snapshots. Keine neue Dependency. `CHANGELOG.md`/`STATE.md` unberührt.
2. Store-Korrektur Master aus (s. o.) wirkt auf alle Hold-Panels und den Move-Mode der Shell (JS-treu).
3. Die Relikt-Ebene fragt `relicTracker_v1` nicht ab (das JS auch nicht; das Opt-in ist der Backend-Status `tracking`).
4. ~~Schriften: Inhibitor „bold Roboto, sans-serif“ und Marker „600 Consolas“ zeichnen mit der eingebetteten Bold-Familie~~ – überholt, siehe Nachbesserung (Befund 4).
5. `document.hidden` hat kein Gegenstück (`visible` immer wahr); Sichtbarkeit des Fensters entscheidet der Host.
6. Der `title` der Marker steht im Modell (und im Golden), wird aber nicht als Tooltip gezeigt: die Ebene nimmt wie im JS (`pointer-events: none`) keine Zeigereingaben.
7. ~~Bridge-Versand: der Pipe-Shell wartet je auf die Antwort~~ – überholt, siehe Nachbesserung (Befund 1).
8. Ein gebrochener `minimapScaleMilli` (nicht ganzzahlig) gibt in Rust keine Formel (Geometrietypen aus 15 halten ganze Milli-Werte; das Backend sendet ganze Zahlen).
9. Eine Option, deren Ziel ohne Layout-Wechsel verschwindet, behält ihr Erstellungs-Label (das JS behält das letzte gerenderte).
10. Werkzeug-Eingaben sind egui-Textfelder; ihr Wert folgt der HTML-Bereinigung von `type=number` (jsdom-Fälle im Unit-Test gepinnt), Spinner gibt es nicht.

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

**Abweichungen dieser Runde.** Die Ordnung auf der Leitung beruht darauf, dass `ClientSession::invoke` beim ersten Poll schreibt bzw. sich in die faire (FIFO) Tokio-Sperre einreiht; `companion-ipc` bleibt unverändert, der Thread-Pool-Test pinnt das Verhalten. Ein nur als Variable-Font installiertes Roboto (`Roboto[wdth,wght].ttf`) wird nicht erkannt; dann gilt Arial Bold. Die Reihenfolge, in der der Host parallele Publish-Handler ausführt, liegt beim Host (unverändert).

**Offen bis Push (zusätzlich).** Consolas Bold, Arial Bold und ein installiertes Roboto unter Windows lesen und zeichnen; Laufzeit des nicht wartenden Versands gegen den echten Host.

CHANGELOG-Zeile (ersetzt die obige): - **Minimap-Layer (Ticket 33):** das egui-Overlay zeigt auf der Minimap wie das Webview-Overlay die Drachen-/Baron-Marker und manuell gestarteten Camp-Timer („M“) auf einem bestätigten Rahmen, die beobachteten Inhibitor-Countdowns (`EventTime + 300 s`, Map 11 nach Formel oder Punkt, Map 12 nach Messprofil oder Punkt) und die Heilrelikt-Countdowns (nur beobachtetes present→absent, D-66), jeweils hinter ihren Schaltern, Hold-Tasten und der Frische auf der einen monotonen Uhr, in den Schriften ihrer CSS-Stapel (Consolas Bold, die `sans-serif`-Schrift der WebView, Consolas – zur Laufzeit aus dem System); im Move-Mode setzt das Kalibrierwerkzeug Rahmen und Punkte (`minimapCalibration_v1`, höchstens 20 HUD-Layouts, Zielknöpfe gehören ihre Drücke selbst) und startet Camps mit eigener Dauer (`minimapDuration_v1`); der Marker-Frame geht wie bei `overlay.js` an jeder Render-Stelle und beim Evidenzablauf, dedupliziert und ohne auf frühere Antworten zu warten, in Reihenfolge über `publish_native_overlay_minimap` an die Bridge. Logik als pure Funktionen in `companion-core`, gepinnt an 30 Orakelfälle (255 Ops) der echten Overlay-Seite in jsdom; dabei korrigiert: „Master aus“ beendet im Store wie im JS Move-Mode und gehaltene Tasten. **Warum:** das Webview-Overlay entfällt mit dem Cutover. **Gates:** `scripts/gates.sh rust`, `win` und `js` grün.
