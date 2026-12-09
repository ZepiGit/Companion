# PerfCode — periodische und stoßweise Arbeit im Spiel

## Beleg und Grenzen

Nur Quellcode, vorhandener Graph und bestehende Logs gelesen; keine Builds, Tests, Programme, Screenshots, Einstellungen oder Prozessaktionen ausgeführt. Host laut HOST.md: Michels Windows-PC. Der vorhandene Graph enthält noch `src_tauri_*`-Knoten; für den heutigen Rust-Code sind die unten direkt gelesenen Dateien maßgeblich.

**Live-Beleg:** `%LOCALAPPDATA%/dev.miche.lolcompanion/logs/companion.2026-12-08.log`, gelesen während dieser Untersuchung. Um 20:03:45.504980Z startet Overlay-PID 15276, Host-PID 18288, `renderer=glow`, Version 0.1.0. Um 20:03:45.139806Z: `CLASSIC`, Map 11, `unsupported_mode_or_queue` für Augments. Die Aufnahme meldet wiederholt **2560×1440 Client / 380×380 ROI bei (2165,1041)**, z.B. 20:23:09.235863Z. Nach Vordergrundverlust 20:22:49.649182Z endet sie 20:22:59.669905Z, also **10.021 s später**; Neustart 20:23:09.235863Z. Kürzerer Verlust 20:25:08.763218Z → `capturing` 20:25:15.642101Z ohne erneuten Capture-Start. Um 20:25:43.681211Z endet sie mit `Beobachtung nicht angefordert`, anschließend `off` (der autorisierte A/B-Agent arbeitet gleichzeitig).

Das Log enthielt beim zweiten Lesen ab 20:00 **169 Zeilen / 23.876 Textbytes**, darunter 29 unterschiedliche Overlay-Window-Records. Das sind keine Tick-Zähler: identische Window-Kommandos werden ausdrücklich **nicht erneut geloggt**, aber trotzdem angewendet. 1/5/6/30/60-Hz-Frequenzen unten sind Code-Cadencen, nicht aus diesem Log gemessene Ausführungsraten. Ebenso beweist der Log weder GPU-Zeit noch eine Korrelation mit League-Frame-Spikes. **Alle Kosten- und Hitch-Einschätzungen sind [INFERENCE], keine Zeitmessungen.** Der Log identifiziert den Renderer, aber keinen Commit; Gleichheit von laufender Build-46-Binärdatei und aktuellem Arbeitsbaum ist nicht bewiesen.

## Rangfolge

### 1. Unbedingtes Topmost-Reassert löst jede Sekunde volle Win32-Anwendung aus — Risiko **mittel**, stärkster vermeidbarer periodischer DWM-Kandidat

- Kette: `live_client.rs:169-170` → `win_overlay.rs:646-665` (`reassert_and_check`) → `:369-418` (`on_league_foreground`) → `:408` `w.reassert_topmost()` → `overlay_windows.rs:269-270` **`send_modify(|_| {})`**, auch bei unverändertem Zustand → Watch-/Pipe-Message `overlay_windows.rs:449-481` → Child `cli.rs:702-744` → `window.rs:127-189`.
- Im normalen foreground-Spiel **1 Hz**, zusätzlich bei Foreground-Hook-Ereignissen. Kein SetWindowPos *auf League*: geändert wird das Overlay; League liefert HWND/Geometrie/Foreground-Belege.
- Jede empfangene Nachricht macht ohne native Felddifferenz: `SetWindowPos(...SWP_NOZORDER|SWP_NOACTIVATE)` für Position/Größe; `ShowWindow(SW_SHOWNOACTIVATE/SW_HIDE)`; `GetWindowLongPtrW`; `SetWindowLongPtrW`; im Layered-Modus `SetLayeredWindowAttributes(...255,LWA_ALPHA)`; zweites `SetWindowPos(HWND_TOPMOST,...SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE)`.
- `last` in `cli.rs:739-744` dedupliziert **nur stderr**, nicht die Win32-Arbeit. Wiederholte Calls können also im Log unsichtbar sein. [INFERENCE] User32-/DWM-Arbeit, Stil-/Sichtbarkeitsnachrichten und neue Kompositionsentscheidungen sind plausibel; **„jeder Call erzwingt DWM-Recomposition“ ist nicht bewiesen**. Bei 240 Hz beträgt ein League-Budget nur ~4,17 ms.
- Minimaler Fix-Vorschlag: Foreground-Ereignis/erste Sichtbarkeit/Geometrieänderung reasserten; Poll nur bei nachgewiesen falschem Z-Order reparieren. Im Child native Feld-Diff anwenden; Topmost explizit nur für nötige Reparatur. Nicht die echte Foreground-Reparatur entfernen.

### 2. Jungle WGC + synchrone GPU→CPU-Readback — Risiko **mittel bis hoch**, aktiver gemeinsam genutzter GPU-Pfad

- `jungle_tracker.rs:22,1530-1730,1885-1888`: dedizierter Thread, **~6 Hz / 166,667 ms**, solange eingeschaltet, passendes Live-Binding und Spiel foreground. Win32-Probes `find_game`, `is_foreground`, `geometry` pro Tick, zusätzliche Geometrie-/Foreground-Checks vor 1-Hz-Publikation (`:1800-1855`).
- `augment_capture.rs:207-235`: Hardware-D3D11-Gerät, im Jungle-Worker wiederverwendeter `CaptureDevice` (`jungle_tracker.rs:1535`), nicht pro Tick neu erstellt; Gerät wird bei Disable/fehlendem aktiven Binding verworfen (`:1576`). `:322-352` WGC-FreeThreaded-Framepool in **voller Fenstergröße**, BGRA8, Cursor aus.
- Wichtig gegen Übertreibung: **POOL_BUFFERS=1** (`augment_capture.rs:69-75`). Ein Frame wird bis zum nächsten Tick gehalten; laut konkreter Implementierung werden während belegtem Pool neue Frames verworfen statt laufend kopiert. Das ist **nicht automatisch Capture mit 240 Hz**. `take_newest` gibt den Slot frei, wartet bis 50 ms auf ein frisches Frame (`:506-549`, 1-ms-Sleeps) und hält dieses anschließend wieder.
- WGC-Oberfläche bei 2560×1440 = **14.745.600 Bytes / 14,06 MiB** pro vollem BGRA-Frame; bei genau einem neuen Frame pro 6-Hz-Tick rechnerisch ~84,4 MiB/s Oberfläche, **keine gemessene Speicherbandbreite**. Staging nur ROI: `CopySubresourceRegion` unmittelbar gefolgt von blockierendem `Map(...D3D11_MAP_READ, flags=0)` (`:435-497`), danach CPU-Kopie/Unmap. ROI aus Log **577.600 Bytes / 564 KiB**, ~3,31 MiB/s gepackte CPU-Nutzdaten bei 6 Hz, nicht volle 14 MiB pro Map. Staging und Pixel-Vec wiederverwendet.
- [INFERENCE] Auch ein kleiner Map kann auf vorhergehende GPU-Arbeit warten; eigener Thread schützt Tokio, aber nicht League vor GPU-/Copy-/DWM-Konkurrenz. Capture-Start/Stop bei A/B oder längerem Alt-Tab verursacht zusätzliche Pool-/Session-Arbeit.
- Minimal: zunächst asynchrones Readback mit mindestens zwei ROI-Staging-Slots und readiness-Abfrage; nicht sofort dieselbe Kopie blockierend mappen. Danach datenbasiert niedrigere CV-Frequenz prüfen. Vollfenster-WGC lässt sich nicht durch bloßes Verkleinern der CPU-ROI wegoptimieren; OS-Capture-ROI-Fähigkeiten separat prüfen.

### 3. Vollflächiges transparentes Glow-Overlay: 4 Hz Idle, 30-Hz-Puls, 60-Hz-Ring — Risiko **mittel bis hoch**, abhängig vom sichtbaren Inhalt

- `cli.rs:334-345` NativeOptions verwendet Defaults, Renderer-Start im Log `glow`; `window.rs:166-173` setzt Layered-Alpha explizit, damit DWM **jedes neue OpenGL-Frame** komponiert. Live-Log bestätigt Window-Größe 2560×1440.
- `app.rs:60,489-510,1492-1496`: sichtbares Fenster hat **250-ms-Idle-Repaint (4 Hz)**, weitere frühere Expiries/Events können es überholen. `:1476-1488`: animierter sichtbarer Jungler-Puls **30 Hz**. `:675-683` + `jungle_route.rs:31`: aktiver Routenring **60 Hz**. Nicht pauschal 240 Hz; ein 240-Hz-Monitor bedeutet keine 240 Overlay-Repaints.
- Sichtbare Backend-Events fragen zusätzlich Repaint an (`cli.rs:966-980`). Egui shared state wird pro Frame gesperrt; vollständiger Store wird nur bei neuer Revision geklont (`app.rs:1205-1218`), nicht auf jedem unveränderten Animationsframe.
- [INFERENCE] Voller Backbuffer/transparentes Clear/Present und DWM-Komposition können trotz weniger gemalter Karten mit League konkurrieren. 2560×1440×4 = 14,06 MiB Farbfläche; reine einmalige Farbflächenberührung 30/60 Hz rechnerisch 422/844 MiB/s, **kein tatsächlicher GPU-Traffic-Messwert**, nicht additive Copy-Beweisführung. Treiber/eframe kann Schäden/Leerlauf anders behandeln.
- Vsync wird in unserer Konfiguration **nicht explizit gesetzt** (`NativeOptions ..Default::default()`); **Vsync an, konkrete SwapInterval- oder Present-Wartezeit kann aus diesen Dateien nicht bewiesen werden**. Repaint führt über eframe zur Ausgabe; keine eigene endlose Present-Schleife in diesen App-Pfaden.
- Minimal: sichtbaren Idle-Repaint nur für tatsächliche zeitabhängige Inhalte setzen; statische/geleerte Oberfläche ereignisgetrieben ruhen lassen. Animationen auf niedrigere Rate oder kleine unabhängige Fenster begrenzen; Route/Puls nicht unnötig weiterzeichnen.

### 4. Leeres Fenster bleibt im Match physisch sichtbar — Risiko **mittel**, wichtige A/B-Falle

- `cli.rs:128-137,718-726,1064-1074`: `keep_window_shown` hält das bereits sichtbare HWND bei laufendem Spiel auch dann sichtbar, wenn der Host `visible=false` wünscht. Zweck: leeren transparenten Frame ausgeben, ohne ständige Sichtbarkeitswechsel.
- Live-Beleg: z.B. 20:20:54.312264Z und 20:25:08.672879Z `visible=false ... kept_shown=true`. Das ist **kein Beweis, dass Panels weiter sichtbar sind**. Logisches `window_visible=false` deaktiviert normale Idle-/Puls-Repaints (`app.rs:489-499`); technische Expiry/Retry-Repaints bleiben möglich.
- [INFERENCE] „Overlay-Schalter aus“ ist damit nicht automatisch „kein transparentes HWND / keine DWM-Beteiligung“. Das verfälscht einen einfachen A/B-Schluss über Komposition.
- Minimal: nach bestätigtem leeren Present einmal wirklich verstecken, statt dauerhaft gezeigt lassen; beim nächsten Show ausschließlich notwendige Reparatur. Nicht während des Matches ungeprüft ändern.

### 5. Jungle-CPU-Bildanalyse und Schätzer — Risiko **mittel**, Burst statt permanenter Last

- `jungle_tracker.rs:1727-1755`: auf frischem ROI jedes ~6-Hz-Tick `Detector::detect`; `jungle_vision.rs:696-1080`: pixelweise BGRA→Maske, Summed-Area-Table, mehrere Skalen/Antwortflächen, Kandidaten-/Ring-/Template-/Histogramm-Vergleiche. 380×380 = **144.400 Pixel**, mindestens ~866.400 Eingangspixel/s; mehrere Durchläufe und Skalen erhöhen reale Arbeit erheblich. Kein einfacher „nur 6 kleine Operationen/s“-Pfad.
- Große Arbeitsbuffers/Responses werden im Detektor wiederverwendet (`jungle_vision.rs:677-683`), aber pro Bild entstehen u.a. Kandidaten/Ergebnis-/Zuordnungs-Vektoren (`:867` u.a.). Estimator-Update wird jedes Tick aufgerufen, Diffusion/Step nur bei **>=0,5 s** (`jungle_estimator.rs:17,281-285`); Snapshot/Probability-Klon und JSON/Event nur **~1 Hz** (`jungle_tracker.rs:1800-1855`). Facts werden je identischem Arc-Live-Paket gecacht (`:1751-1765`).
- [INFERENCE] Ein eigener normal priorisierter Thread verhindert nicht CPU-Scheduling-/Cache-Bursts auf dem 7800X3D; konkrete Millisekunden fehlen. Komplexität hängt auch von roten Kandidaten im Minimap-Bild ab.
- Minimal: vorhandene Phasentimer messen, danach Kandidaten-/Ergebnisbuffers wiederverwenden und das billigste Red-Mask-Gate zum frühen Überspringen nutzen; CV-Takt nur ändern, wenn Qualitätsverlust akzeptabel.

### 6. Live-Client-API + JSON + Event-Fanout — Risiko **niedrig bis mittel**, typischer 1-Hz-Burst

- `live_client.rs:26-58,169,215-325,345` und `game_watcher.rs:863-870`: **1 s zwischen Request-Startzeiten**, nicht eine Sekunde *nach* fertiger Arbeit. HTTPS `/liveclientdata/allgamedata`, kompletter JSON-Parse in `Arc<Value>`, Spieler-/Inventar-/Ereignis-/Abilities-Aufbereitung, Context-Bindung, Tracker-Aufrufe, neues JSON `Live` für alle Consumer. Kein Spielprozess-Memoryread.
- [INFERENCE] Vollantwort und Event-Historie wachsen im Match; erneute Tree-/String-/Vec-Allokationen und Serialisierung verursachen kurze CPU-/Allocator-Bursts auf beiden Seiten der Pipe sowie im UI. Request trifft außerdem Riots lokalen API-Server. Verschiedene Mutex-Locks schützen kleine Statusbereiche; keine große durchgehende Sperre im hier gelesenen Loop.
- Log hat keinen Live-Tick-Zähler: **1 Hz nur aus Code**, nicht durch fehlende Logzeilen widerlegt. Fehler verlängern bis 5 s; ungültiger/Null-Clock-Pfad kann 250 ms schlafen (`live_client.rs:147-154`), nicht Normalfall eines laufenden Matches.
- Minimal: konsumentenbezogene kompakte typisierte Snapshots/Delta-Weitergabe, unveränderte Daten nicht erneut aufbereiten; vollständige API-Historie nur dort scannen, wo erforderlich. Keine künstliche schnellere Wiederholung bei überlangem Tick.

### 7. Zusätzliche Win32-Abfragen und Loadscreen-Supervisor — Risiko **niedrig bis mittel**, unnötiger Window-Manager-Pfad

- Per 1-Hz-Reassert: `win_overlay.rs:559-665` FindWindowW (mehrfach über Foreground-Helfer), GetForegroundWindow, GetWindowThreadProcessId, IsIconic; `:328-364,492-549` GetWindowRect, MonitorFromWindow/GetMonitorInfoW, SHQueryUserNotificationState, EnumWindows für Z-Order. Letzteres läuft im monitorfüllenden Spiel, wenn Shell nicht D3D-Fullscreen signalisiert. EnumWindows füllt jedes Mal einen neuen Vec.
- `on_league_foreground` queued Arbeit und `sync_window` (`:374,418`); `loadscreen_manager.rs:1624-1642` fragt **vor** der Präsentationsentscheidung erneut `probe_loading_target` ab. `win_overlay.rs:176-215` enumeriert alle Top-Level-Fenster und liest IsWindow/GetClassName/PID, danach Client-Geometrie (GetClientRect, ClientToScreen, IsIconic). Auch versteckter Loadscreen kann diese Probe kosten.
- Solange `loading.active` und passende Generation: `loadscreen_manager.rs:1312-1378` Supervisor **200-ms-Sleep (~5 Hz)**, `sync_window` jedes Tick; alle fünf Ticks weitere Zielprobe + LCU-Phase-GET. `current` (`:528-534`) hängt an `active`, **nicht nur daran, ob Loadscreen sichtbar ist**. Daher kann das bis zur Lifecycle-Beendigung weiterlaufen; Laufzeit des konkreten Supervisors nicht aus dem Log messbar. 500-ms-Roster-/Identity-Retries sind Loading-Arbeit, kein unbedingter Match-Takt.
- Bei echtem sichtbarem Loadscreen zusätzliche Topmost-Pulse **150/400 ms nach Trigger** (`:26,1597-1615`), session-/foreground-validiert, nicht endloser 150-ms-Timer. `hide_loadscreen` prüft Sichtbarkeit vor Hide (`:1730-1735`).
- [INFERENCE] Synchrone User32/Shell-Abfragen können verzögern; diese APIs sind keine absichtlichen SendMessage-Aufrufe an League, und eine konkrete Verzögerung von League dadurch ist unbewiesen. `host.rs:135-156` serialisiert Hauptthread-Jobs über MAIN_THREAD_TURN; langsame Probe verzögert andere Companion-Jobs.
- Minimal: Loadscreen-Zielprobe überspringen, wenn Lifecycle sicher nichts darstellen/überwachen muss; HWND/PID/Bounds wiederverwenden und bei Fenster-/Foreground-/DPI-Ereignissen invalidieren. Fullscreen-Diagnostik nicht jede Sekunde vollständig wiederholen.

### 8. Haupt-App/WebView2 empfängt weiter Events trotz Minimieren — Risiko **niedrig bis mittel**, kein bewiesener hochfrequenter Renderloop

- `companion-app/src/app.rs:119-126` startet dauerhaft `boot_and_pump`; `state.rs:439-494` pumpt Events ohne Sichtbarkeits-/Minimiert-Gate. `state.rs:578-609`: Live wird typisiert geparst, teilweise nochmals als Value; Board und Overlay-Settings aktualisiert. Gleiches Inventar/InGame/Id weckt Signale nicht erneut. `settings/overlay/events.rs:44-78` parst Live nochmals, erhöht Tick-/Renderzähler, refresh_settings auch bei versteckten Settings; falls Model gebunden, Notify. Jungle setzt unabhängig von Minimierung `state.jungle` (`:112-125`), ~1 Hz im aktiven Tracker.
- **Ja: Hintergrundzustand/Event-Verarbeitung bleibt aktiv. Nein: daraus folgen nicht 30/60/240 WebView-Frames/s.** Browser-Occlusion/Minimierungs-Throttling und tatsächliche GPU-Ausgabe wurden hier nicht gemessen.
- Drafttimer `live/draft/mod.rs:592-615` 1 s nur solange Timer läuft; Visibility-Bridge `live/draft/bridges.rs:62-69` liefert document.hidden, Domain-Modell erhält Sichtbarkeit. Pet `pet.rs:241-254,1084,1160` hat 1-s- und **120-ms** JS-Intervalle, sendet auch hidden-Metadaten solange Pet an; Walk wird in Rust bei `in_game`/hidden gestoppt (`:1163-1172`). Somit Bewegung aus, aber mögliche ~8,3-Hz-IPC-Ticks bleiben; Chromium kann sie im minimierten Zustand drosseln. Kein A*-Walk während des Matches in diesem Pfad.
- Minimal: autoritativen Zustand weiter empfangen, aber Render-/Settings-Aufbereitung bis Sichtbarkeit bündeln; Pet-Timer schon im JS bei inGame/hidden aussetzen statt Nachricht schicken und erst Rust-seitig verwerfen.

### 9. Child-200-ms-Retry ist überwiegend Abfrage, **kein** 5-Hz-SetWindowPos — Risiko **niedrig**

- `cli.rs:115,960,1053-1074`: **5 Hz**. `apply_live_window` prüft zunächst `pending`; nach Anwendung wird es None (`:709-710,738`), also kein Win32-Apply in jedem Retry-Tick, wenn kein neues Kommando vorliegt.
- Stetiger Rest: shared Mutex kurz für game_live; zweimal FindWindowW nach Overlay-Titel und zweimal IsWindowVisible (äußerer Check + `reassert_root_visibility`, `:1069-1074,764-777`); ShowWindow ausschließlich bei wirklicher Sichtbarkeitsabweichung. Temporäre HSTRING-/Titelallokation pro Find. Bei pending HWND-Start außerdem zwei Fenster-Auflösungen möglich.
- Minimal: HWND nach Erstellung cachen, bei !IsWindow invalidieren; nach eframe-Startup zunächst gezielt reparieren, später niedrigeres Watchdog-Tempo. Nicht als Hauptursache vor GPU/Capture verfolgen.

### 10. Hold-Key-Thread — Risiko **niedrig**, kleine 33-Hz-Allokationen

- `hold_keys.rs:20-25,80-85,120-155`: **30 ms / ~33,3 Hz** bei Spiel + mindestens einem überwachten Key, sonst 250 ms. GetAsyncKeyState je Key unter Hold-Mutex, neuer `Vec<bool>` je Poll; unverändert keine Namenskopie/Events. Zweiter kurzer Hold-Lock für has_keys. Events nur Down/Up-Kanten, keine Eingabeautomation.
- [INFERENCE] sehr kleine User32-/Allocator-Last; bei vielen gehaltenen Schaltern kein Event-Sturm, solange Zustand unverändert. Kein plausibler GPU-Hitch-Primärkandidat.
- Minimal: `now`-Buffer im Thread wiederverwenden oder Bits direkt vergleichen, nicht funktional langsamer pollen.

### 11. Augment-/Relic-Beobachter im normalen 5v5 — Risiko **niedrig / nicht aktiv erfassend**

- Augment `augment_overlay.rs:555-576`: Arena/Mayhem/gebundene Queue zwingend, sonst on_game_end; Log bestätigt CLASSIC Map11 abgewiesen. Worker `:1207-1255` schläft **500 ms inaktiv**, kein WGC. In Arena/Mayhem dagegen **250-ms-Capture**, Start-/Retry-Bursts, Tierrefresh 60 s (`:29-35`), also dort erneut GPU-relevant. **Nicht dem Jungle-Capture im 5v5 zurechnen.**
- Relic `relic_tracker.rs:489-505`: Map12 + ARAM/KIWI + erlaubte Queues/Terrain/Master zwingend. Worker alle **200 ms** (`:24,879-881`), aber ohne aktives Live-Binding View=None; **kein Capture im Map11-CLASSIC-5v5**. Im zugelassenen Modus eigene WGC-Session/ROI/Map, nicht geteilte Jungle-Session.
- Minimal: inaktive Worker per Notify wecken statt Timer; geringe Priorität. Capture-Teilen nur für tatsächlich gleichzeitig zugelassene Modi prüfen, nicht vorsorglich komplexer machen.

### 12. Disk, Logging, Start-/Reconnect-Bursts — Risiko **niedrig stetig**, **mittel bei Start/Reconnect**

- In gelesenen Live/Jungle/Relic-Produktionspfaden kein periodisches SQLite-Schreiben jedes Capture-/Live-Tick. Jungle-Config einmal gelesen (`jungle_tracker.rs:350`); Frames bleiben RAM. Öffentliche Assets werden am Session-/Generation-Start oder nach Fehlerretry geladen: `:969-1042`, Cache-Datei-Lesen/Download/PNG-/Template-Aufbereitung und atomisches Temp-Write/Rename `:1130-1152,1235-1263`. Fehlerretry 15 s (`:1630-1660`). Das sind reale Startbursts, keine 6-Hz-Diskwrites.
- `lcu_client.rs:329-393`: verbunden blockiert auf WS (`:530`), **kein aktiver 3-s-Lockfile-Scan**; 3-s-Pause erst nach Disconnect. Reconnect bringt REST-/WS-Handshake, Queue, Locale, Summoner, Background-History-Sync (`:450-505,857-873`). History kann beim ersten Start bis 200 Matches nach SQLite nachziehen; deshalb möglicher Disk-/CPU-Burst beim späten Start im laufenden Spiel. EOG-/Gameflow-Arbeit ereignisgetrieben, kein ständiger Match-Import.
- Storage `storage.rs:262-282` Verbindungsmutex, WAL, busy_timeout 5000 ms; [INFERENCE] DB-Arbeit kann andere Storage-Nutzer blockieren, aber keine beobachtete 5-s-Blockade. User-Settings/Hotkey-Zieländerungen können bei Interaktion persistieren; nicht gleichbedeutend mit periodischem Frame-Logging.
- Logs: `jungle_tracker.rs:1505-1528` Status/Stop nur auf Übergängen, Child-Window-Record nur bei verändertem Snapshot; Augment-Admission im Live-Log nicht jede Sekunde. ~24 KB ab 20:00 im gelesenen Ausschnitt spricht **gegen massives stetiges Trace-Disk-I/O**. Keine Per-Frame-Bilddateien.
- Fullscreen-game.cfg-Fallback `win_overlay.rs:459-491` maximal ein Versuch je Session/HWND, off-thread; kein Disk-Scan pro Poll.
- Native-Overlay-Bridge `native_overlay_bridge.rs:17,382-405`: 250-ms-Sender **erst nach Pipe-Connect**, ansonsten wartet Server; kein Beleg für einen verbundenen nativen League-Peer in diesem Match. Bei Verbindung zusätzliche PID-/Rect-/Snapshot-Checks/JSON-Pipe, nicht allein durch normalen egui-Child-Start aktiv.
- Minimal: Asset-/History-Bursts vor Match oder nach Spielende vorbereiten/verschieben, Cache nutzen; Lock-Haltezeiten gezielt messen, nicht Logger pauschal stummschalten. Keine relevante Änderung aus dem bloßen Vorhandensein von busy_timeout ableiten.

## Rundenwechsel / Fremdlast

Main meldete nach der Logauswertung: vorige Runde beendet, neue Runde startet; League bekommt eine neue PID. Die oben zitierten 20:xx-Logs sind daher **historische Belege dieser beobachteten Runde**, keine Messung der neuen Runde. Es wurde hier kein Prozesssample erhoben und kein Zwischenrundenwert als Ingame-Last ausgegeben. Main nennt außerdem den externen Python-`headroom-ai`-Proxy (PID 1996) mit Spitzen bis sieben Kernen bei Agent-Traffic. Diese Last ist **von Main gemeldet, hier nicht selbst gemessen**, muss bei der Ursachenbewertung getrennt von Companion betrachtet werden; keine Prozessänderung vorgenommen.

## Was als Nächstes durch Messungen entschieden werden muss

1. League-Spikezeitpunkte gegen **1-Hz-Reassert**, **6-Hz-Capture/Map/Detector** und **30/60-Hz-Present** korrelieren; vorhandenes Log reicht dafür nicht.
2. A/B Jungle aus lässt weiterhin transparentes Overlay-HWND und dessen andere Panels/Animationen bestehen. Deshalb Capture und tatsächliche Overlay-Präsenz getrennt betrachten; kein „Master aus = GPU null“-Schluss ohne Sichtbarkeitsbeleg.
3. Die engsten minimalen Kandidaten sind unnötige vollständige Win32-Anwendung unveränderter Topmost-Nachrichten und synchrones GPU-Map. Welche davon den beobachteten League-Ruckler verursacht, bleibt **offen**, bis die Messagenten Frame-/Prozessdaten zuordnen.
