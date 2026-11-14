# 69 — Overlay: Move-Mode zeigt den Panelinhalt
Status: resolved
Blocked by: 29, 30, 31, 32
Phase: P3
Type: bug

## Ziel
Im Move-Mode bleibt der Inhalt eines gefüllten Panels sichtbar; Rahmen, Umriss und Name liegen darüber. Nur ein leeres Panel zeigt den Namen als Platzhalter, wie im Webview-Overlay.

## Herkunft
Review von Ticket 29 (Befund „Move-Mode ersetzt auch ein gefülltes Skill-Panel durch Rahmen und Namen"), vom Orchestrator als Shell-Thema eingeordnet: `crates/companion-overlay/src/app.rs` zeichnet seit Ticket 27/28 im Move-Mode für jedes Panel entweder den Move-Rahmen oder den Inhalt. Betroffen sind alle Panels (Next Buy, Skills, Item-Diff, Wards, Timer und folgende).

## Lies zuerst
- `ui/overlay.js:245–260` (Name nur bei `!el.childElementCount`), `:636`, `ui/overlay.html:74–80` (Sichtbarkeit und Umriss im Move-Mode)
- `crates/companion-overlay/src/app.rs` (`paint_move_chrome`, Paint-Schleife), Answers der Tickets 27 und 28

## Schritte
1. Paint-Schleife: Inhalt zeichnen, wenn das Panel Inhalt hat (unabhängig vom Move-Mode), danach den Move-Rahmen darüber; ohne Inhalt den Namen als Platzhalter wie das JS.
2. Sichtbarkeit im Move-Mode wie `overlay.html:74–80` (auch gegatete oder ausgeschaltete Panels? exakt nach CSS).
3. Gemessene Größe: im Move-Mode die Größe des sichtbaren Inhalts, beim Platzhalter die des Platzhalters.
4. Drag in einem Frame (Fund aus Ticket 33, Runde 3): `wire_drag` in `crates/companion-overlay/src/app.rs` stützt sich auf `drag_started()`/`dragged()`. egui prüft Treffer einmal je Frame an der letzten Zeigerposition und verwirft die Kandidaten, wenn das Loslassen im selben Stapel ankommt; eine ganze Geste (Drücken, Bewegen über die Klickschwelle, Loslassen) in einem Frame geht so verloren, während `ui/overlay.js` den Drag auf `pointerdown` beginnt. Den Besitz der Geste wie im Minimap-Werkzeug (Ticket 33, `panels/minimap_tool.rs`) an der Position des Drückens festmachen; Test mit einer Geste in einem Stapel.

## Orakel
kittest je Panel: gefülltes Panel im Move-Mode zeigt Inhalt und Rahmen; leeres Panel zeigt den Namen; Übergang hinein und hinaus. Snapshots. Mutationsprobe: Inhalt im Move-Mode ausblenden → rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Commit `fix(overlay): keep panel content visible in move mode`.

## Grenzen
Keine Änderung an Klemmen oder Schreibkette; am Drag nur der Gestenbeginn aus Schritt 4.

## Answer

**Gebaut.** Im Move-Mode behält ein Panel mit Inhalt seinen Inhalt, der gestrichelte Umriss liegt darüber; ein leeres Panel zeigt `⠿ <Name>` auf seiner Platte (nur die Plattenpanels haben eine) wie im JS. Die Entscheidung ist pur (`PanelGate::move_view`), die Boxgröße ebenfalls (`move_mode`), egui zeichnet nur. Die Drag-Geste gehört dem Panel an der Druckstelle und läuft Ereignis für Ereignis wie `dispatch` des Minimap-Werkzeugs; ein gemeinsamer Leser (`gesture::replay`) trägt jetzt beide.

**Sichtbarkeit im Move-Mode (Schritt 2), aus der laufenden Seite.** `overlay.html:74-80` nennt sechs ids; `#jungler` zwingt `ui/jungle-tracker.css:18` ebenfalls auf den Schirm. Das Browser-Golden (`moveMode` in `tools/oracle/export-overlay-theme.mjs`, 8 Szenen, je vor/während/nach dem Modus) zeigt: alle sieben bewegbaren Panels sind im Modus `display: block` mit `2px dashed`, auch hinter Hold, bei ausgeschaltetem Schalter und ohne Daten. Die Gate-Menge `Panel::MOVABLE` stimmte also schon; neu ist, *was* sie zeigen:
- Inhalt bleibt, wenn der Renderer welchen gebaut hat. Hinter einem Hold hat er gebaut (`data-holdhidden` versteckt nur), also bleibt der Inhalt. Ein ausgeschaltetes Panel hat der Renderer geleert (Skills, Item-Wert, Wards, Timeline; Golden „skills switched off"), also bekommt es den Namen.
- Rust-Regel (`move_view`): Inhalt = Modell hat Daten **und** das Gate ohne Move-Mode und ohne Hold lässt es zu (Schalter, Evidenzalter). Timeline: das Modell hat Schalter, Holds und Evidenz seiner Zeilengruppen schon durchlaufen, es zählt allein. `JungleRoute`: immer Platzhalter (`overlay.js:248-250` räumt die echte Route vor dem Platzhalter ab; Ticket 34 darf hier nichts ändern).
- Nichts bei Master aus oder verstecktem Fenster (Gate aus Ticket 37/68, `visible` und `move_view` sind eine Entscheidung).

**Gemessene Größe (Schritt 3).** `move_mode.rs`: Inhalt = gemessene Größe, mindestens `min-width: 90px; min-height: 22px` auf der Inhaltsbox (Plattenpanels plus 2×(9+1) / 2×(7+1)); Platzhalter = `16 + Namensbreite` (Namen in 11 px Fett JetBrains Mono mit 0,04 em Laufweite, von egui gemessen). Gegen das Golden: Höhen exakt (22 bzw. 38), Breiten auf 1 px (`the_placeholder_has_the_box_the_page_measures`, alle sieben Panels). Plattenpanels sind Items, Skills, Jungler, Route; Item-Wert, Wards und Timeline haben keine Platte (Golden: 22 px hoch).

**Geste (Schritt 4).** `gesture::replay(ui, key, seen, owner_at)` macht aus den Eingabeereignissen eines Frames geordnete `Step`s (`Press`, `Move`, `Release`, `Cancel`): Besitzer an der Druckstelle, Fokusverlust bricht ab, `PointerGone` beendet nichts (Pointer-Capture), der gehaltene Druck überlebt nur Durchläufe, die der Aufrufer gesehen hat. `minimap_tool::dispatch` ist darauf umgestellt (44 Tests des Werkzeugs unverändert grün, kein Testcode geändert). `OverlayApp::wire_drag(ui, slots, view, tool_frame)` ersetzt die `drag_started()`/`dragged()`-Fassung: `slots` sind die Panels im Modus mit ihrer Box in DOM-Reihenfolge (das spätere liegt oben), Drücke auf dem Kalibrierrahmen, dem Werkzeugpanel und dem Fertig-Knopf gehören nicht den Panels (wie vorher durch egui, jetzt ausdrücklich). Ein Druck beendet und speichert einen vorigen, dessen Loslassen nie kam; ein Fokusverlust ebenso (`pointercancel` ruft `endDrag`); Ende des Modus mit gehaltenem Druck ebenfalls. Klemmen, `PanelDrag` und Schreibkette sind unverändert.

**Orakel.**
- `tests/move_mode.rs` (15): das Browser-Golden Szene für Szene gegen `move_view` (Inhalt/Platzhalter je Panel), Größenformel, Grenzfälle (Route, Timeline, Master, Fenster). `tests/move_mode_shell.rs` (7): ganzer Frame, gefüllt/leer/hinter Hold/ausgeschaltet/hinein und hinaus/verstecktes Fenster/Klemme mit Platzhalterbox, 2 Snapshots. Je Panel: Items, Skills, Item-Wert in `move_mode_shell.rs`; Wards (3 neue) in `panel_wards.rs`; Timeline (1 ersetzt, 1 neu) in `panel_timers.rs`; Item-Wert-Drag in `panel_item_diff.rs` (Behauptung umgekehrt).
- `tests/drag.rs` (+11): ganze Geste in einem Stapel (rot gegen den alten Code: `left: [] right: [(230.0, 130.0)]`), auf Frames verteilt, Druck+Bewegung/Loslassen getrennt, zwei Gesten in einem Stapel, Besitz an der Druckstelle, oberstes Panel, Kalibrierrahmen, Fokusverlust, `PointerGone`, Loslassen kommt nie, Durchlauf ohne Panels.
- Geändert, weil sie das alte Verhalten behaupteten: `panel_timers::move_mode_shows_the_panel_name_in_the_measured_frame` (Zeilen weg, Name da → jetzt Zeilen bleiben, kein Platzhalter; dazu der Platzhalter-Fall) und die erste Behauptung von `panel_item_diff::a_dragged_panel_is_clamped_…` („Your team" ist nicht mehr weg).

**Snapshots.** Neu, keine bestehende geändert (alle 2139 Tests des Gates grün ohne Neuaufnahme): `move_mode_filled` (Next Buy, Skills und Item-Wert mit Inhalt und Umriss; Wards, Jungler, Route als Platzhalter; Minimap-Werkzeug darüber, weil das Fenster im Modus eines hat) und `move_mode_empty` (alle sieben Platzhalter; Item-Wert und Timeline liegen unter dem Werkzeugpanel). Wards und Timeline haben keine Platte, ihr Platzhalter ist Text und Umriss.

**Mutationsproben** (je eine Stelle, Tests gelaufen, per `cmp` wiederhergestellt): Inhalt im Move-Mode nie zeigen → rot (`every_scene_of_the_page…`, 4 Shell-Tests, Timeline-, Item-Wert-Test); Hold nicht umgehen → rot (Golden, Shell, Wards); Schalter nicht prüfen → rot; Route zeigt Inhalt → rot; Shell malt den Inhalt nicht → rot (4 + 2 + 1 Tests); Umriss weglassen → `move_mode_filled` rot; **Druck am letzten Zeigerort des Stapels statt an der Druckstelle (das alte egui-Verhalten) → 5 Drag-Tests und 5 Minimap-Tests rot** (die ganze Geste in einem Stapel ist verloren); Fokusverlust bricht nicht ab → rot (Drag + 3 Minimap); `PointerGone` bricht ab → rot (Drag + 2 Minimap); Durchlaufkette entfernt → rot (Drag + 2 Minimap); Loslassen bewegt nicht zum Loslasspunkt → rot; Druck beendet den vorigen nicht → rot; Kalibrierrahmen behält Drücke nicht → rot; `HINT_PREFIX` 0 und Platte für die Route weg → Größentest rot.

**Abweichungen vom JS.**
1. Das JS friert den Inhalt beim Eintritt ein (die Renderer kehren im Modus sofort zurück); Rust zeigt weiter das lebende Modell. Ein Panel kann im Modus zwischen Inhalt und Platzhalter wechseln, wenn Daten ankommen oder enden.
2. `#panel` (Item-Fortschritt) lässt beim Ausschalten oder Verlassen des Spiels sein altes DOM stehen (`panel.hidden = true` ohne Leeren, `overlay.js:358-370`); im Modus zeigt das JS dann veralteten Inhalt. Rust zeigt dort den Namen.
3. Der Umriss ist gestrichelt (`outline: 2px dashed`, Golden), vorher durchgezogen; der Hinweis ist 11 px fett mit Laufweite statt 12 px regulär; die Platzhalter der Plattenpanels haben Platte und Rand. Das folgt dem CSS, steht aber nicht im Ticket.
4. Die Punkte von `⠿` bleiben gemalt (kein Braille-Glyph in der Schrift); die Platzhalterbreite ist 16 px Vorspann plus Namen, im Chromium der Orakelmaschine (Ausweichschrift) misst derselbe Text bis 0,3 px anders.

**Nähte.** Ticket 34 (läuft parallel, berührt `app.rs`): der Zeichenzweig je Panel steht jetzt in `Models::paint` (neues `Panel::JungleRoute`-Arm dort) und `Models::measure`; der Move-Mode-Zweig der Schleife fragt `PanelGate::move_view`. Die Route zeigt im Modus unabhängig vom Modell den Platzhalter.

**Offen bis Push:** Gesten mit echtem Zeiger unter Windows (schnelle Züge, mehrere Pointer-Ereignisse je Frame), Platzhalterschrift JetBrains Mono Fett und -breiten gegen WebView2 statt Chromium, der Umriss (Strichlänge) gegen das Browser-Bild.

CHANGELOG-Zeile: - **Move-Mode zeigt den Panelinhalt (Ticket 69):** Im Move-Mode des egui-Overlays behält ein Panel mit Inhalt (Next Buy, Skill-Reihenfolge, Item-Wert, Wards, Timeline) seinen Inhalt, auch hinter dem Hold, mit dem gestrichelten Umriss darüber; ein leeres oder ausgeschaltetes Panel zeigt seinen Namen auf der Platte wie das Webview-Overlay, die Maße (mindestens 90×22 px, Platzhalter nach Namensbreite) kommen aus dem CSS und werden gegen die laufende Seite geprüft (`moveMode` im Browser-Orakel, 8 Szenen). Zusätzlich geht eine ganze Drag-Geste (Drücken, Bewegen, Loslassen) in einem Frame nicht mehr verloren: das Panel gehört dem, der darauf drückt, Fokusverlust bricht ab, ein Pointer außerhalb des Fensters hält den Zug, und ein nie eintreffendes Loslassen endet beim nächsten Druck; Minimap-Werkzeug und Panels teilen sich dafür einen Leser (`gesture`). Warum: Review-Befund aus Ticket 29 (Move-Mode ersetzte auch gefüllte Panels durch Rahmen und Namen) und Fund aus Ticket 33. Gates: `scripts/gates.sh rust` (Exit 0, 2139 Tests), `win` (Exit 0), `js` (Exit 0, `oracle:check` ok).
