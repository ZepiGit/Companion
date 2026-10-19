# Feature 4 · `loadscreen` — Companion-Ist

Stand: 2026-10-16. **Design bleibt; Gegenstand ist Show-/Hide-Steuerung.** Statische Code-Karte nach dem Ist-Template (`docs/research/overlays/2026-10-16/README.md:72-83`), keine Laufzeitdiagnose. Es wurden ausschließlich diese Analyse geschrieben und Quellen gelesen; keine Tests, Builds, Formatter oder Spielstarts ausgeführt.

Alle Pfade unten sind repo-relativ. `LM` bezeichnet zur besseren Lesbarkeit **`src-tauri/src/loadscreen_manager.rs`**, `WO` **`src-tauri/src/win_overlay.rs`**. Zeilenbereiche gehören zum gelesenen Arbeitsbaum, nicht zur Git-Historie.

## 1. Ist-Stand bestätigt

- Zwei reine Suchagenten (`IstLoadscreen.LoadscreenTestSearch`, `IstLoadscreen.LoadscreenFixtureSearch`) bestätigten unabhängig Test-, Caller-, Fixture-, Settings- und Sprachinventar. Die folgenden Codeaussagen wurden direkt gelesen. Korrektur am Scout-Ergebnis: aktuelle Node-Testanfänge sind **70, 85, 110**, nicht 68/83/109 (`ui/tests/loadscreen.test.mjs:70-127`). Der Scout-Verweis auf `overlay_window::target_monitor_bounds` gilt **nicht** für den Loadscreen: dieser liest direkt den Spiel-Clientbereich (`LM:150-156`; Vergleich `src-tauri/src/overlay_window.rs:50-68`).
- Der Auftrag nennt `game_watcher.rs` als Caller; tatsächlich startet dessen `run()` nur Live-Poll und LCU-Lifecycle. Phasenentscheidungen liegen in `lcu_client.rs`, Live-Start in `live_client.rs` (`src-tauri/src/game_watcher.rs:27-28,1793-1799`; `src-tauri/src/lcu_client.rs:487-528`; `src-tauri/src/live_client.rs:41-54,83-100`).
- Datenlebensdauer, native HWND-Sichtbarkeit und sichtbares DOM sind drei getrennte Achsen: `LoadingState.active`; `sync_window()`; `#stage.hidden` (`src-tauri/src/state.rs:102-132`; `LM:118-140`; `ui/loadscreen.js:21-24,85-141`). Ein aktives Loading-Event ist deshalb kein Beweis für gezeichnete Spuren.
- Native Sichtbarkeit verlangt aktive Session, Master an, natives Feature an, nicht Live-only, keinen Startmarker und League im Vordergrund (`LM:122-129`). Daten werden dagegen auch bei Master aus erzeugt, wenn die unabhängige Live-Ansicht an ist (`LM:12-15`).
- **Keine Mindest- oder Maximalanzeigedauer im Ist.** Sofort-Hide steht ausdrücklich im Code und im neueren D-51. Das historische D-29 verlangt Mindestdauer ohne Zahl; D-51 beschreibt später die Sessionlösung ohne Mindest-/Maximaldauer (`LM:185-193`; `docs/DECISIONS.md:131-133,244-255`). Keine Timerzahl aus D-29 erfinden.
- Der vorhandene Graph wurde als Navigation konsultiert (Loadscreen-Community, `graphify-out/GRAPH_REPORT.md:451-453`; Graphdatum `:1`). Seine älteren Zeilen ersetzen nicht die nachfolgenden aktuellen Quelldateien.

## 2. Dateien, Funktionen und Verträge

### 2.1 Backend-Karte

| Datei/Funktion | Bestehende Verantwortung / genaue Fläche |
|---|---|
| `LM:12-20` `enabled`, `payload` | Datenfreigabe und vollständiges Event-Envelope. |
| `LM:26-95` `commit`, Replay, Finish, Started | Generation prüfen; unter kurzem `loading`-Lock mutieren/klonen; anschließend emittieren und Sichtbarkeit synchronisieren. Replay mutiert keine Revision. |
| `LM:98-115` `live_game_started` | Separater GET `https://127.0.0.1:2999/liveclientdata/gamestats`; nur endliche positive `gameTime` ist Start. |
| `LM:118-193` `sync_window`, `show_loadscreen`, `hide_loadscreen` | UI-Thread-Sichtbarkeitsentscheidung, physische Position/Größe, click-through, TOPMOST, Hide. |
| `LM:196-242` `start_loading`, `current` | Opt-ins, LCU-Port/Token-Bindung, Generation, Taskstart und Gültigkeit. Keine Credentials werden ins Event übertragen (`LM:17-20`). |
| `LM:245-380` `run_loading` | Session-REST, gameId-Abgleich, früher Startdetektor, eigenes PUUID, Roster-Commit, parallele Stats-/Supervisor-Zweige. |
| `LM:382-426` `supervise` | Startdetektor, Fenster-Sync, periodischer Phase-/Zielverlust-Check. |
| `LM:428-533` `player_stats` | Read-only LCU-Enrichment: Name, Rang, Mastery, Match-History; liefert pro Spieler erst die gesammelte Map. |
| `src-tauri/src/lcu_client.rs:362-381,433-440,650-674` | Initialphase per REST vor WS; WAMP-Subscribe; Eventcache/emit `{phase}` und `handle_phase`. |
| `src-tauri/src/lcu_client.rs:487-528` | Start bei `GameStart`/`InProgress`, Reset bei neuer ChampSelect, Finish bei sonstiger Phase; Sonderfall `Reconnect`. |
| `src-tauri/src/lcu_client.rs:292-305` | Disconnect löscht Runtime-/LCU-/Queue-Identität, aber **kein** direktes Loading-Finish, nur Fenster-Sync. |
| `src-tauri/src/live_client.rs:17-54,76-100,232-261,341-344` | Unabhängiger allgamedata-Poll; Generationchecks; positive Uhr terminalisiert Loading; API-Ausfall setzt Startmarker nicht zurück. |
| `src-tauri/src/main.rs:157-273,308-332,439-449,515-534,554-577` | Commands/Persistenz, Replay, Registrierung, Boot, Watcher/Win32-Hook. |
| `WO:164-186,241-324,369-485` | Eigene Fensterhärtung, Vordergrund-/Hintergrundreaktion, FindWindow/ClientRect und Foreground-Hook. |

### 2.2 Laufzeitzustand, Persistenz und Datenquellen

`LoadingState` enthält `generation:u64`, `revision:u64`, `active:bool`, `game_id:i64`, `lcu_port:u16`, `lcu_token:String`, `started_game_id:i64`, `mode:Option<String>`, `map_id:Option<i64>`, `players:Vec<Value>` (`src-tauri/src/state.rs:102-132`). Default ist inaktiv/0/leere Felder über `Default`; die Startfunktion übernimmt nur `started_game_id`, bindet neue Credentials und setzt `active=true` (`LM:219-230`).

`AppState` hält `game_started`, `loadscreen_on`, `loadscreen_live`, `loadscreen_live_only`, `loading`, `gameflow_phase`, `loadscreen_generation`; Defaults sind Startmarker false, natives Feature true, Live false, Live-only false, Generation 0 (`src-tauri/src/state.rs:172-224,246-267`). `in_game` bedeutet Live-Laufzeitzustand, **nicht** Ladephase (`src-tauri/src/game_watcher.rs:71-75`; `src-tauri/src/live_client.rs:84-89`).

`Settings(Mutex<OverlayPos>)` persistiert JSON mit camelCase-Feldern `overlaysEnabled`, `loadscreen`, `loadscreenLive`, `loadscreenLiveOnly`. Defaults: true/true/false/false. Speicherort `app_config_dir()/settings.json`; Laden fällt auf Defaults zurück; Speichern schreibt temporäre eindeutige Datei, `sync_all`, Rename (`src-tauri/src/settings.rs:11-54,56-97`). Boot korrigiert unzulässiges `loadscreenLiveOnly=true && loadscreenLive=false`, speichert und lädt anschließend die drei Atomics (`src-tauri/src/main.rs:515-534`). **Keine zweite Runtime-Wahrheit in AppStorage anlegen** (`src-tauri/src/main.rs:150-183`; `docs/DECISIONS.md:99-101`).

Sessionquellen: `/lol-gameflow/v1/session` mit `gameData.gameId` oder `gameData.game.gameId`, Queue-gameMode, mapId aus gameData oder queue; Current-Summoner liefert PUUID für `self`; Teams aus `teamOne`/`teamTwo` (`LM:255-264,279-348`). Fehlt PUUID, bleiben alle `self=false`; der Renderer lehnt diesen Roster ab (`LM:312-326`; `ui/loadscreen.js:97-98`). Enrichment liest Summoner-/Ranked-/Mastery-/History-Endpunkte; Bot oder leere PUUID liefert leere Stats. Fehlende Daten werden nicht erfunden (`LM:428-533`; `src-tauri/src/profile_parser.rs:13-101`).

### 2.3 Events: beide Enden

| Event | Produzent / Payload | Verbraucher |
|---|---|---|
| `loading-screen` | `LM:17-20,37,44,63,94`: `{active:boolean,generation:u64,revision:u64,mode:string|null,mapId:number|null,players:[]}`. Inaktiv sendet Backend stets leere `players`, mode/mapId bleiben gespeicherter Stand. | Natives `receive()` in `ui/loadscreen.js:132-157`; Live-Tab in `ui/loading-view.js:256-290`; Typ `ui/tauri-types.d.ts:434-441,619`. |
| `gameflow` | `{phase}`; initialer REST und WS: `src-tauri/src/lcu_client.rs:380-381,667-673`; Cache + emit ohne gehaltenen Lock `:19-47`. | Backend `handle_phase`; Hauptfenster `ui/main.js:344-367`. **Kein direkter gameflow-Listener im nativen loadscreen.js** (`ui/loadscreen.js:144-158`). |
| `live` | Bei positiver Uhr ausführliches `{inGame:true,gameTime,…}`; Ende `{inGame:false}` (`src-tauri/src/live_client.rs:199-229,249-253`). | Loading-Ende wird bereits im Backend vor diesem emit entschieden (`:83`). Nicht durch Frontend-`live`-Listener im nativen Loadscreen. |
| `overlay-control` | `{enabled,revision}`, Command emittiert nach Persistenz (`src-tauri/src/main.rs:111-146`). | Gemeinsamer Client lädt Snapshot nach registriertem Listener (`ui/overlay-control.js:7-16,51-55`); `render()` fail-closed solange nicht true (`ui/loadscreen.js:106,147`). |
| `loading-view:enabled-changed` | DOM-CustomEvent `{detail:{enabled}}` nach erfolgreichem Live-Schalter (`ui/main.js:6517-6521`). | Nur Live-Tab (`ui/loading-view.js:292-295`), kein neues Tauri-Event. |

Spieler-Basis: `team` 1/2, `slot` teamlokal, `self`, `championId`, `name`, `bot`, optional `mainRole`. Enrichment: `tier/division/lp/wins/losses`, `masteryPoints/masteryLevel`, History-Stats inkl. `champGames/champWins/champLosses/champKda`, `recentGames/recentWinRate`, `recentResults:[{win,championId}]` (`LM:319-348,445-531`; `src-tauri/src/profile_parser.rs:82-101`). Frontend-Typ ist nur eine Teilmenge dieser Felder (`ui/tauri-types.d.ts:180-196`).

**Dokumentationsabweichungen:** README beschreibt nur `{players:[…]}` statt Session-Envelope (`README.md:263`). `state.rs:107-109` sagt Replay erhöhe Revision; tatsächliches Replay klont/emittiert unverändert (`LM:42-45`). Fixture-Kommentar behauptet ebenfalls Replay-Erhöhung, Mock emittiert dieselben Payloads (`tools/preview/fixtures.js:211-216`; `tools/preview/mock-bootstrap.js:286-299`). Das sind belegte Kommentar-/Dokuabweichungen, kein nachgewiesener Laufzeitfehler.

### 2.4 Commands und Registrierung

Alle sechs Feature-Commands tragen `#[tauri::command]`; registriert `src-tauri/src/main.rs:439-444`, JS-Typen `ui/tauri-types.d.ts:504-509`.

| Command | Rust-Vertrag und Seiteneffekt |
|---|---|
| `set_loadscreen_enabled({enable:bool})` | `Result<(),String>`; Save vor Runtimeupdate, danach `sync_loading_settings` (`src-tauri/src/main.rs:156-174`). |
| `get_loadscreen_enabled()` | `bool` direkt aus `AppState.loadscreen_on`, nicht Datei (`:178-183`). |
| `set_loadscreen_live_enabled({enable})` | `Result<(),String>`; false löscht auch Live-only; Save und beide Runtimeflags unter Settingsserialisierung (`:209-234`). |
| `get_loadscreen_live_enabled()` | `bool`, Runtimeflag (`:202-207`). |
| `get_loadscreen_live_only_enabled()` | `bool`, live AND live-only (`:236-244`). |
| `set_loadscreen_live_only_enabled({enable})` | `Result<(),String>`; true bei Live aus ist Fehler; Speichern vor Atomicupdate (`:246-273`). |
| `replay_runtime_snapshot()` | `Result<(),String>`; Runtimecache und anschließend Loading-Replay; Registrierung `:449` (`:308-332`). |
| `set_overlay_control({enabled})` | Globaler Master, nicht identisch mit Loadscreen-Opt-in; ruft ebenfalls `sync_loading_settings` (`:111-146`). |

`sync_loading_settings`: Datenfunktion aus → Finish; sonst Start nur bei GameStart/InProgress und vorhandenem `current_lcu`; anschließend immer Fenster-Sync und Loading-Replay (`src-tauri/src/main.rs:185-199`). Ein manueller nativer Show-Command ist in dieser Fläche nicht vorhanden (`:439-449`; `LM:118-193`).

### 2.5 Vollständiger Ist-Zustandsautomat

**Notation (abgeleitete Beschreibung, keine bestehenden Enumvarianten):** `Idle/Terminal`: active=false; `Preparing`: active=true, revision=0 vor Roster; `Loading`: active=true mit Roster-Commit; `Started`: game_started=true, Loading terminal. `Visible/Suppressed` ist orthogonal und ändert keine Sessionidentität (`LM:51-95,118-140,219-230,342-349`).

| Zustand | Ereignis | Bedingung | Aktion / Folgezustand | Quelle |
|---|---|---|---|---|
| beliebig | Startanforderung | `!enabled` | `finish_loading`; aktive Session terminalisieren, sonst No-op | `LM:196-201,51-64` |
| aktiv | Startanforderung | gleicher LCU-Port/Token | Nur Fenster-Sync, kein neuer Task/Generation | `LM:203-209` |
| aktiv | Startanforderung | anderer LCU-Port/Token | Alte Generation terminal; neue Generation und Credentials; started_game_id behalten | `LM:210-230` |
| Idle/Terminal | LCU GameStart oder InProgress | Datenfreigabe | `start_loading`: active=true, revision=0, Generation++; Async `run_loading`; hier noch kein emit | `src-tauri/src/lcu_client.rs:506-509`; `LM:219-235` |
| Preparing | Session-REST fehlt | GameRect vorhanden | Fehlerzähler auf 0, nach 500 ms erneut; kein festes Gesamtlimit | `LM:251-275` |
| Preparing | Session-REST fehlt | auch GameRect fehlt, fünfte Probe | `finish_generation` → Terminal | `LM:265-270` |
| Preparing | Session erhalten | vorhandene phase nicht GameStart/InProgress | Terminal; fehlende phase ist ausdrücklich erlaubt | `LM:255-263` |
| Preparing | gameId erkannt | bekannte Start-ID ungleich neuer nichtnull-ID | `game_started=false`; weiter | `LM:279-298` |
| Preparing | gameId erkannt | nichtnull-ID == started_game_id | Terminal, kein Re-Show derselben gestarteten Partie | `LM:299-302` |
| Preparing | Startdetektion | sticky game_started ODER finite gamestats.gameTime>0 | Startmarker true; ggf. started_game_id merken; active=false, revision++, players leeren, emit/sync | `LM:75-95,98-115,305-308` |
| Preparing | Current-Summoner/Roster bereit | keine Spieler | Terminal | `LM:312-340` |
| Preparing | Roster bereit | nicht leer und gleiche aktive Generation | Erster Commit revision++; Loading-event, sync → Loading | `LM:26-39,342-350` |
| Loading | Statsjob fertig | gleiche aktive Generation | Map in passende Spielerzeile mergen, revision++, emit/sync | `LM:351-371` |
| Preparing/Loading | alte Asyncantwort | inactive, andere Generation oder Datenfreigabe weg | `current` stoppt Task; commit weist alte Generation zurück | `LM:26-32,239-242,252-254,276-278,310-315,386-388` |
| Loading | Supervisorprobe | sticky Marker oder positive gamestats-Uhr | mark_started_matching; zweites finish ist danach No-op → Started | `LM:389-398,51-64,75-95` |
| Loading | jede Supervisoriteration nach Startprobe | noch aktuell | Fenster-Sync; alle fünf Ticks Phase-REST | `LM:400-424` |
| Loading | Phase-REST | GameStart/InProgress | missing=0, weiter | `LM:402-408` |
| Loading | Phase-REST | irgendeine andere Phase, auch Reconnect | sofort Terminal | `LM:409-412` |
| Loading | Phase-REST fehlt | kein GameRect | missing++; bei 3 Terminal, sonst weiter | `LM:413-418` |
| Loading | Phase-REST fehlt | GameRect vorhanden | missing=0, weiter | `LM:420` |
| beliebige aktive Session | neue ChampSelect | vorherige Phase nicht ChampSelect | Finish, game_started=false; neue Queuesession | `src-tauri/src/lcu_client.rs:493-504` |
| beliebig | LCU-Phase Reconnect | keine Zusatzbedingung | Handler erhält Loading; nur Queuephase aktualisieren. **Nicht dieselbe Semantik wie Supervisor/initialer Sessionguard** | `src-tauri/src/lcu_client.rs:510-511`; `LM:255-263,407-420` |
| aktiv | sonstige LCU-Phase | nicht obige Cases | Queue invalidieren, Finish | `src-tauri/src/lcu_client.rs:512-528` |
| aktiv | LCU-Disconnect | Spielprozess kann weiterladen | Runtime-/LCU-Daten leeren, nur Fenster-Sync; Supervisor bleibt eigenständig | `src-tauri/src/lcu_client.rs:292-305` |
| beliebig | allgamedata-Antwort | aktuelle Loading-/Queuegeneration; Uhr <=0 oder nicht endlich | Kein Start, nur sync + 250-ms-Pause | `src-tauri/src/live_client.rs:25-54,341-344` |
| beliebig | allgamedata-Antwort | aktuell, finite Uhr >0 | `mark_game_started`; ggf. In-game-Overlay starten; Loading terminal | `src-tauri/src/live_client.rs:76-100`; `LM:71-95` |
| Started | API-Ausfall | gleiche Sitzung | in_game ggf. false, Live-/Hauptoverlay-Ende; **game_started bleibt true** | `src-tauri/src/live_client.rs:232-253` |
| aktiv | Feature-/Masterwechsel | Datenfreigabe bleibt durch Live an | Session weiter; native Ausgabe nach Gates zeigen/verstecken | `src-tauri/src/main.rs:185-199`; `LM:12-15,122-129` |
| aktiv | Feature-/Masterwechsel | keine Datenfreigabe | Finish; Folgeaktivierung benötigt neue Generation | `src-tauri/src/main.rs:185-194`; `LM:196-230` |
| Visible | Foreground verloren | Hook/Synchronisierung liest jetzt nicht League | Native hide, **kein** active=false/Revision/Playerclear; Session bleibt | `WO:291-324`; `LM:122-133` |
| Suppressed | League wieder Vordergrund | alle Sichtbarkeitsgates erfüllt | sync → Show am aktuellen ClientRect | `WO:241-288,441-485`; `LM:122-181` |
| Visible/Suppressed | Replay | beliebige Session | unverändertes Envelope emittieren, kein neuer Task, keine Revisionserhöhung | `LM:42-45` |
| DOM beliebig | loading-screen | ungültiges Envelope, ältere Generation/Revision oder terminale Generation | ignorieren, kein Reaktivieren | `ui/loadscreen.js:132-140` |
| DOM aktiv | terminales akzeptiertes Envelope | neuere Revision | snapshot=null; stage hidden + leeren; erst neue Generation reaktiviert | `ui/loadscreen.js:21-24,135-141` |

### 2.6 Alle nativen Show-/Hide-Pfade und Bindung/Z-Order

**Einziger eigentlicher Show:** `sync_window` → `show_loadscreen` → `w.show()` (`LM:118-140,175-178`). Auslöser des Sync: Roster-/Stats-Commit (`:37-38`), Finish (`:63-64`), Started (`:94-95`), erneuter Start derselben LCU (`:203-208`), Supervisor (`:400-404`), Settings (`src-tauri/src/main.rs:198`), LCU-Disconnect (`src-tauri/src/lcu_client.rs:305`), Live-Antwort während Ladeuhr (`src-tauri/src/live_client.rs:51`), Foreground-Hook/-Poll (`WO:288,429-438,441-485`).

**Eigentlicher Hide:** `hide_loadscreen` ruft `w.hide()` nur wenn Fenster nicht schon unsichtbar (`LM:186-193`). Caller sind false-Zweig des Sync (`:133`), Master-aus-Guard in direktem Show (`:146-148`) und Hintergrundreaktion (`WO:321`). Die Session-Endpfade der Tabelle führen über emit + Sync dorthin. Frontend-`clear()` versteckt nur DOM, **kein HWND** (`ui/loadscreen.js:21-24`). Tauri baut das Fenster zunächst unsichtbar (`src-tauri/tauri.conf.json:42-55`).

**Ziel/Monitor:** `FindWindowW` nach `RiotWindowClass`, kein Titel-/PID-Kandidatenranking in diesem Loadscreenpfad (`WO:50,369-375`). Bounds: minimiert → None; `GetClientRect`, positive Größe, `ClientToScreen(0,0)`, globale physische Koordinaten (`WO:391-412`). Loadscreen folgt genau diesem Rechteck, damit auch dem tatsächlichen Zweitmonitor; **kein Primärmonitor-/Monitorrechteck-Fallback** (`LM:142-181`). `league_monitor_rect`/`MonitorFromWindow` existiert, wird aber von diesem Show nicht aufgerufen (`WO:205-216,419-421`; `LM:150-156`). Keine SetParent-/Owner-HWND-Bindung im gelesenen Showpfad; geometrische/Foreground-Bindung und TOPMOST statt eingebetteter Spielrenderfläche (`LM:150-181`; `WO:369-416`).

**Flags:** transparent, dekorationslos, TOPMOST, skipTaskbar, nicht resizable, kein shadow, `focus=false`, `focusable=false`, initial 800×600/hidden (`src-tauri/tauri.conf.json:42-55`). Position/Größe werden nur bei Abweichung geändert, cursor-ignore=true, danach ggf. show und TOPMOST=true. Bei identischen Bounds + bereits visible erfolgt früher No-op, **auch vor** dem TOPMOST-Aufruf (`LM:157-181`). `sync_window` zieht danach TOOLWINDOW immer erneut nach (`LM:135-139`; `WO:164-186`).

**Wichtige Kommentarabweichung:** `on_league_foreground` behauptet Overlay+Loadscreen an Topmost-Band zu holen; tatsächliches false→true-Toggle betrifft nur Fensterlabel `overlay`; für `loadscreen` folgt bloß `sync_window`, dessen Geometrie-No-op oben gilt (`WO:238-288`; `LM:166-181`). Das ist eine statische Pfadbeobachtung, kein gemessener Sichtbarkeitsnachweis. Hook: `EVENT_SYSTEM_FOREGROUND`, nur Top-Level, OUTOFCONTEXT/SKIPOWNPROCESS; Boot auf UI-Thread (`WO:441-485`; `src-tauri/src/main.rs:568-577`).

### 2.7 Darstellung = tabu, Steuerung = separater Änderungsraum

**Erhalten:** `CARD`, Rollen-/Rangmapping, Statformatierung, `.trk`-Struktur, Lane-Gegner-Markierung, eigenes Team oben, Fonts/Farben/Gradienten/52-px-Spur und Animation (`ui/loadscreen.js:7-11,26-130`; `ui/loadscreen.html:7-38,57-130`). Keine Feld-/CSS-Neugestaltung und kein Fremd-Assettransfer für einen Steuerungsfix.

**Steuerungsflächen:** Snapshot-/Generation-/Revision-/Terminalguards (`ui/loadscreen.js:15-24,132-157`), Mastergate (`:105-109,147`), Listener-vor-Replay (`:152-157`), Resize-rAF (`:148-151`); native Fenster-/Sessionfunktionen oben. Der Renderer schließt weiterhin absichtlich bei unbestätigter Geometrie: ohne Kalibrierung nur 16:9 ±2 px; erlaubte Modi `CLASSIC,ARAM,ARURF,URF,ONEFORALL,JADE`; genau 10 Spieler, 5 eindeutige Slots je Team, genau ein `self` (`:85-102`). Diese Gates sind Darstellungssicherheitsgrenzen, nicht automatisch Timingfehler. Beispiel `KIWI` liegt außerhalb der Liste; Modusfreigabe ist keine stillschweigende Reparatur unter „Design bleibt“.

**i18n/AppStorage:** Native Felder `lsField_rank/champwr/form/kda/role`: an außer String `"0"`; Sprache `uiLang_v1`; Kalibrierung `loadingCalibration_v1` (`ui/loadscreen.js:13-14,55-79,144-146`; `ui/main.js:6531-6539`; `ui/shared.js:12-17`). Loadscreen-Einstellungen sind dagegen native Settings. Scriptkette nach SQLite-init: shared/i18n/dom/overlay-control/loadscreen (`ui/storage.js:9-15,261-286`).

Bestehende Keys in **en/de/es/ko**: `settings.loadscreenLiveHint/Desc` (`ui/i18n.js:83-84`), `loadingView.loss/win/recent` (`:99-101`), `settings.preview.loading` (`:592`), `settings.loadscreen`, `settings.loadscreenLiveOnlyDesc/Hint`, `settings.loadscreenDesc/Hint` (`:607-611`), `settings.ls.rank/champwr/form/kda/role` (`:678-682`), `calibration.title/hint/enable/scale/x/y/preview/reset` (`:685-692`). Neue Steuerungstexte derzeit nicht erforderlich; bei neuem Fehlertext alle vier Sprachen mitziehen statt harte Strings ergänzen (`CLAUDE.md:172-174`).

### 2.8 Timings und Konstanten

| Wert | Verwendung | Quelle |
|---|---|---|
| keine Mindest-/Maximaldauer | echter Start/Abbruch/Opt-out sofort; D-51 statt historischen D-29-Timer | `LM:185-193`; `docs/DECISIONS.md:244-255` |
| 600 ms | Timeout gamestats-Startprobe | `LM:98-115` |
| 2 s | geteilter Loopback-HTTP-Timeout, damit auch LCU-REST und allgamedata | `src-tauri/src/local_http.rs:15-26`; `src-tauri/src/lcu_client.rs:761-774`; `src-tauri/src/live_client.rs:19-29` |
| 500 ms; 5 Fehlproben | Initialsession-Retry; Ende nur wenn zusätzlich Zielrechteck fehlt | `LM:250-274` |
| 200 ms; jeder fünfte Tick; 3 Fehlproben | Supervisor-Sleep, Phaseprobe, Abbruch bei fehlender Antwort+Rect | `LM:382-424` |
| 250 ms | allgamedata antwortet, Uhr <=0/nicht endlich: Sync und Pause | `src-tauri/src/live_client.rs:41-53` |
| 1–5 s, `min(1+min(streak,15)/3,5)` | regulärer Live-Poll/Fehlerbackoff; Erfolg setzt streak=0 | `src-tauri/src/game_watcher.rs:817-830`; `src-tauri/src/live_client.rs:40,242,257` |
| 3 s; 5–30 s | LCU-Reconnectpause; Leerlaufbackoff `min(5*(1+min(streak,60)/3),30)` | `src-tauri/src/lcu_client.rs:319-325`; `src-tauri/src/game_watcher.rs:768-783` |
| 8 s | LCU-WS-Handshake | `src-tauri/src/lcu_client.rs:414-426` |
| 4 Spielerjobs | Enrichment parallel; Requests je Spieler seriell | `LM:351-358,442-499` |
| `begIndex=0&endIndex=19`; letzte 10 | Historyabfrage; recentResults max.10; Formparser zählt max.10 | `LM:496-525`; `src-tauri/src/profile_parser.rs:50-55`; `ui/loadscreen.js:35-43` |
| 0/1 und Generation+1 | unknown gameId=0; Startrevision=0; Commit/Finish jeweils revision+1; Generation per Start +1 | `LM:26-35,58-60,219-230,279-283` |
| finite `gameTime > 0` | beide heutigen Startdetektoren | `LM:115`; `src-tauri/src/live_client.rs:41-54,83` |
| `RiotWindowClass` | Zielklasse; exact HWND-Foregroundvergleich | `WO:50,369-375,415-416` |
| 800×600 | nur initiale Loadscreenfenstergröße, vor ClientRect-Resize | `src-tauri/tauri.conf.json:42-55` |
| 2560×1440; w337/art502/gap58/left316/top91/790 | unverändertes Kartenraster | `ui/loadscreen.js:7` |
| 16:9 ±2 px; 10 Spieler; Teams1/2; Slots0–4; 5 je Team; genau1 self | Layoutgültigkeit | `ui/loadscreen.js:90-98` |
| Skalierung h/1440 bzw. min(w/2560,h/1440) × scale/100; zentriert+Offset% | Client-relative Geometrie | `ui/loadscreen.js:99-102` |
| Kalibrierung 25–200%, Default100; x/y −50…50%, Default0, enabled=false | AppStorage-Normalisierung | `ui/shared.js:13-17` |
| +1 skalierter px links; +4 oben | Spurposition relativ Artwork | `ui/loadscreen.js:120-122` |
| 45 ms pro Reihen-/Slotindex; 420 ms | Staffel und CSS-Einflug, nur initial sichtbare Spur; inkrementelle Updates ohne Animation | `ui/loadscreen.js:123-125`; `ui/loadscreen.html:71-75` |
| 52px; Padding18/20; Translation−10px | Spurgeometrie/Animation, **nicht** Fenstersteuerung | `ui/loadscreen.html:67-75` |
| CSS: Gradient62%, Maske95%, Kante58%; Tick12; Rule16/Margin13; Fonts15/16/14; Glyphspacing2.5 | feste Darstellung; Farben `--ink…--hot`, Rang-/Rollenmapping ebenfalls unverändert | `ui/loadscreen.html:29-38,80-125`; `ui/loadscreen.js:8-11` |
| 320×180; Zentrum160/90; x×3.2/y×1.8; Raster39.5+49.375×col, y11.375/98.75, Karte42.125×62.75, Spur6.5 | rein schematische Settingskalibrierung, keine Spielerstatssimulation | `ui/index.html:993`; `ui/loading-view.js:329-346` |
| 5.000 ms | SQLite-Boottimeout vor Laden der Skriptkette, **kein** Loadscreen-Mindesttimer | `ui/storage.js:15,261-286` |
| 0 ms +250 ms | Preview-Szenario zweimal replayen, **kein** Produktionssupervisor | `tools/preview/mock-bootstrap.js:290-299` |

**Keine Echtzeitgarantie aus „200 ms“ ableiten:** Supervisor awaitet zuerst gamestats und ggf. Phase-REST, schläft erst danach; Preparing awaitet Session, gamestats und Current-Summoner vor erstem Commit (`LM:245-350,382-424`). Die Werte sind Sleeps/Timeouts, nicht gemessene End-to-End-Latenzen.

## 3. Testlandschaft, Manifest, Preview und Fixtures

### 3.1 Vorhandene Rust-Tests

- **Genau ein Test direkt im Manager:** `master_off_preserves_loading_data_for_live_tab_and_individual_opt_ins` prüft Datenfreigabe bei Master aus + Live an, Erhalt von Loading und einzelnen Opt-ins, kein enabled bei Master aus + Live aus und Wiederfreigabe nach Master an (`LM:535-554`). Kein Test für natives Show/Hide, Phasenautomaten, Supervisor-Timings oder Startdetektor in diesem Testmodul.
- `live_client.rs`: `cached_queue_and_loading_require_the_same_actual_game_id` (`src-tauri/src/live_client.rs:981-1032`), `loading_fallback_is_session_bound_even_without_queue_context` (`:1034-1056`), `reply_generation_rejects_reset_during_live_request` (`:1058-1067`). Decken Bindung/Generation, nicht Fensterzeichenbarkeit.
- `queue_reply_keeps_witnessed_final_pick_and_phase_without_loadscreen`: Queue-/Draftkontext unabhängig von beiden Loading-Opt-ins (`src-tauri/src/lcu_client.rs:1018-1042`).
- `legacy_settings_enable_master_and_disabled_master_survives_restart`, `atomic_write_replaces_complete_file`: Deserialisierung/Masterpersistenz und atomarer Dateiersatz, nicht vollständige sechs Loading-Commands (`src-tauri/src/settings.rs:99-138`).
- Pollbackofftests `live_poll_backoff_ramps_and_caps` und `lcu_idle_backoff_ramps_and_caps` (`src-tauri/src/game_watcher.rs:2507-2537`); Win32-Helfertests für Monitorabdeckung, Klassenfilter, Z-Order, OnceLatch und Fullscreen-Indizien (`WO:501-601`). Keine echte HWND-Integration durch diese reinen Helfertests.

### 3.2 `ui/tests/loadscreen.test.mjs`: vollständige Liste

| Anfang | Test / Assertions |
|---|---|
| `:70-83` | **16:9-Fenster rendert zehn Spuren, eigenes Team oben, Lane-Gegner markiert**: stage sichtbar, 10 Tracks, eigenes Team oben, ein Lane-Gegner, --s=1080/1440. |
| `:85-108` | **abweichendes Format zeigt ohne Kalibrierung nichts (fail closed), mit Kalibrierung das zentrierte Raster**: 2560×1080 zunächst hidden, Calibration zeigt, Zentrierung und Clamps scale200/y−50. |
| `:110-127` | **veraltete oder beendete Sessions reaktivieren die Spur nie**: alte Generation/Revision ignorieren; active=false sofort hidden; höheres active derselben terminalen Generation bleibt hidden; nächste Generation sichtbar. |

Harness stubbt Tauri-Listener/Invoke und Master immer true, evaluiert DOM/shared/loadscreen in jsdom (`ui/tests/loadscreen.test.mjs:33-67`). Es beweist DOM, keine echte Fenstersichtbarkeit, keinen OS-Foreground und keinen echten Replay-Handshake.

### 3.3 Browser-/Manifestdeckung

| Quelle | Vorhandene Deckung |
|---|---|
| `tests/preview/preview.spec.js:264-281` | Terminaldesign; Overlay/Loadscreen ohne App-autoscale/zoom. |
| `tests/preview/preview.spec.js:401-412` | Loadscreen bei 1920×1080: stage, 10 Tracks, 5+5, ein Lanegegner, Rangwert; Screenshot `loadscreen.png`. |
| `tests/preview/preview.spec.js:701-763` | Alle Panelrouten; Loadscreentracks; loading-live zeigt 10 Live-Zeilen, loading-roster/ended bei Default-Live-aus verborgen. |
| `tests/preview/overlay-control.spec.js:9-54` | Fensterseiten im selben Browserkontext; Master aus versteckt Loading-DOM, Master an zeigt erneut; Opt-ins bleiben. |
| `tests/preview/overlay-control.spec.js:93-101` | Master aus lässt unabhängigen Live-Tab-Ladebereich nutzbar. |
| `tests/preview/responsive.spec.js:28,154-163` | Loadscreen-Route 1920×1080, Overflowprüfung. |
| `tests/preview/interaction-contract.spec.js:198-214` | axe WCAG A/AA u.a. Loadscreenroute. |
| `tests/preview/settings-previews.spec.js:9-49` | Settingsbilder bei1080/1568, ls-toggle per Space; Settings-Screenshots. |
| `tests/preview/settings-previews.spec.js:123-158` | Vorschaucaptions/-Labels mit bestehenden Sprachen. |
| `tests/preview/interaction-manifest.js:31` | `loadscreen-settings`: #ls-toggle, #ls-live-toggle, #ls-live-only-toggle, .ls-field, count8, coverage node. |
| `tests/preview/interaction-manifest.js:32,35` | `loadscreen-calibration`: fünf Controls; `native-disclosures` enthält .loading-calibration summary. |
| `tests/preview/runtime-contract.spec.js:35-58` | Sourcegescannte invoke/listen-Namen müssen Mock oder deklarierter Native-only-Ausnahme entsprechen; kein echter LCU-Lifecycle. |

Manifestbehauptung „Serialisierung in Storage-Tests“ ist **keine** konkrete Loading-Commandtestzusage. `ui/tests/storage.test.mjs` testet generische AppStorage-I/O; die drei nativen Boolsettings sind eine andere Persistenzschicht (`ui/tests/storage.test.mjs:30-50`; `src-tauri/src/main.rs:157-273`). `ui/tests/released-interactions.test.mjs:196-199` stubbt get_loadscreen/replay nur als Harnesshilfe; keine eigene Loading-Akzeptanzprüfung.

### 3.4 Preview-Route und Fixturezustände

**Präzisierung der Auftragsroute `/?preview=loadscreen`:** Queryparameter wählt nur Fixture, nicht HTML-Einstieg. Der native Renderer wird in `/loadscreen.html?preview=loadscreen` geprüft/verlinkt; `/?preview=loadscreen` lädt das Hauptfenster mit derselben Fixture, Live-Schalter bleibt false. Kein Rewrite zur Loadscreen-HTML (`tools/preview/dev-preview.html:54-55`; `tools/preview/mock-bootstrap.js:7-8`; `vite.config.mjs:45-47,64-79`). Hauptfenster-Ladeansicht separat `/?preview=loading-live` (`tools/preview/dev-preview.html:36-38`).

- `loadingPlayers()` erzeugt 10 geordnete Spieler mit team/slot/self und optionalen Stats; bei zwei Spielern fehlen recentResults absichtlich. `loadingEnvelope` setzt active=true, generation1, modeCLASSIC/map11 (`tools/preview/fixtures.js:154-216`).
- `loadscreen`: Identity + vollständiger Loading-Snapshot revision2, **kein** gameflow/live-Signal (`:562-566`). `loading-live`: verbunden, InProgress, inGame=false + derselbe Stats-Snapshot (`:653-659`). `loading-roster`: revision1 ohne Stats (`:662-664`). `loading-ended`: active=false/gen1/rev3, ohne players (`:666-668`). Letzteres ist weniger vollständig als reales Backend, dessen terminales Envelope players=[] enthält (`LM:17-20`).
- Vite injiziert fixtures+mock nur im serve-Modus (`vite.config.mjs:10-13,64-79`). Replay ruft scheduleScenario und sendet zweimal unveränderte Payloads, nicht neu revisionierte Loading-Events (`tools/preview/mock-bootstrap.js:286-299,367`).
- Mock: natives get_loadscreen immer true, set_loadscreen gibt nur null; Live-/Live-only-Flags werden geführt, Live-aus löscht only, only=true ohne Live ist Fehler (`tools/preview/mock-bootstrap.js:426-443`). Das modelliert **nicht** echte native Persistenz/Session-/Fensternebenwirkungen.
- **Belegter Standalone-Same-shape-Drift:** `lsPlayer` hat kein slot/self; emittiertes Loading-Event enthält nur `{players}` ohne active/generation/revision/mode/mapId (`tools/standalone/backend.js:316-334,555`). Die echten Empfänger lehnen dies ab (`ui/loadscreen.js:132-140`; `ui/loading-view.js:256-271`). Standalone-get_loadscreen ist konstant true, Liveflags vorhanden, kein expliziter set_loadscreen-Fall; generischer default=null (`tools/standalone/backend.js:422-445`). Kein stilles „funktioniert wie Preview“ behaupten.

**Testlücken für spätere Tickets:** native Foreground/Minimize/Monitorbewegung/Z-Order, verzögerte Initialsession und own-PUUID, fehlender/partieller Roster, LCU-Portwechsel, Reconnect vor/nach Started, positive Uhr vs explizites Start-Event, Live-only/Opt-out während laufender Requests, stale Callback nach Terminal, gleiches Rect bei verlorenem Z-Order. Keine dieser Lücken ist hier durch Testausführung verifiziert. Browser-only/native Grenze explizit `docs/LIVE_SUITE.md:18-22`.

## 4. Gemeinsam genutzte Dateien / Konfliktliste

| Datei / exakter Bereich | Feature-4-Berührung / Abgrenzung |
|---|---|
| `src-tauri/src/main.rs:157-273,308-332,439-449,515-534,574-577` | Settings-Sync/Replay/Registrierung/Boot; nur Integrationsowner. Bei identischen Commands keine Registrierungserweiterung nötig. |
| `src-tauri/src/lcu_client.rs:292-305,362-381,487-528,667-674` | Session-/Reconnect-/Phasenadapter, gemeinsam mit Queue-/Ult-/Augmentfeatures. |
| `src-tauri/src/live_client.rs:25-54,76-100,341-344` | Loading-Enddetektor und Generation; viele andere Features konsumieren denselben Poll, keine zweite allgamedata-Schleife einführen. |
| `src-tauri/src/state.rs:98-132,172-224,246-267` | LoadingState/Flags nur falls Vertrag wirklich geändert; keine Sammelmutexumstellung. |
| `src-tauri/src/settings.rs:11-45,85-97` | Persistenzschema nur bei bestätigtem neuen Feld; bestehende Keys erhalten. |
| `src-tauri/src/win_overlay.rs:164-186,241-324,369-485` | Gemeinsame native Foreground/Z-Order-Schicht; mit Fullscreenowner abstimmen, keine parallelen Hookumbauten. |
| `ui/main.js:6473-6539` | Bestehende Settings-/Rollback-/Live-Events; sonst unberührt. |
| `ui/index.html:931-997` | Settingskarte inkl. Vorschau/5 Felder/3 Schalter/Kalibrierung; Darstellung nicht unter Feature4 umbauen. |
| `ui/i18n.js:83-109,592,607-611,678-692` | Nur neue Steuerungsdiagnostik würde Keys erfordern; vorhandene Texte erhalten. |
| `ui/tauri-types.d.ts:180-196,434-441,504-509,619` | Beidseitige Vertragsänderungen nachziehen, wenn bestätigt. |
| `tests/preview/interaction-manifest.js:31-35` | Nur falls Controls/Deckungszuordnung ändern; kein Kappen bestehender Counts. |
| `tools/preview/fixtures.js:154-216,562-566,653-668` | Session-/Lifecyclefixtures; gemeinsame Datei nur Integrationsowner. |
| `tools/preview/mock-bootstrap.js:286-299,367,426-443` | Replay-/Commandsemantik gemeinsam integrieren. |
| `tools/standalone/backend.js:316-334,422-445,547-555` | Vertragscutover muss beobachteten Drift beheben, nicht neue Legacyhülle schaffen. |
| `ui/loading-view.js:256-307,314-359` | Zweiter Payloadkonsument plus Kalibrierung; Datenguards erhalten; kein Live-Tab-Redesign. |
| `ui/overlay.js`, `ui/overlay.html` | **Keine direkte Feature4-Änderung erforderlich**: eigener Renderer/Windowlabel, Loadscreenbindung erfolgt im Manager und WO (`LM:152-153`; `src-tauri/tauri.conf.json:26-55`). |

[INFERENCE / Empfehlung] Ein reiner, unit-testbarer Session-/Präsentationsentscheider passt hinter die bereits schmale Managergrenze (`LM:12-20,118-140,239-242`). Die aktuelle Karte entscheidet nicht, ob dafür ein zusätzliches Modul nötig ist. Fachowner sollte Manager + reine Tests besitzen; ein Integrations-Ticket allein die obigen gemeinsamen Lifecycleadapter ändern. Neue abstrahierte Runtime- oder Hookkonvention ist nicht Teil dieses Ist-Auftrags.

## 5. Clean Cutover / Erhalten

**Erhalten:** Design/Fonts/CSS/Raster; Click-through/kein Fokus/Alt-Tab-Härtung; echte Clientgeometrie ohne Desktopfallback; native/Live/Live-only/Master als getrennte Opt-ins; Sessiongeneration, Revision und Terminal-Latch; unabhängig nutzbare Live-Ansicht; alle bestehenden Controls, Tests und Eventnamen, solange Synthese keinen belegten Ersatzvertrag freigibt (`ui/loadscreen.js:7-157`; `ui/loadscreen.html:19-136`; `LM:12-20,118-193`; `src-tauri/src/main.rs:157-273`).

**Nur falls Synthese Detektoren ersetzt:** alten gamestats-Startpfad und bisherigen allgamedata-Startentscheid gemeinsam ablösen, nicht drei konkurrierende Wahrheiten behalten (`LM:98-115,305-308,389-398`; `src-tauri/src/live_client.rs:41-54,83`). Kein stilles Entfernen ohne beidseitige Callermigration. Reconnectbehandlung in Handler, initialem Sessionguard und Supervisor einheitlich ändern, nicht nur eine Sonderfallliste (`src-tauri/src/lcu_client.rs:510-511`; `LM:255-263,407-420`).

Veraltete Replay-/Monitor-/Z-Order-Kommentare und README-Envelope im Zuge eines permanenten Fixes am zuständigen Ort korrigieren; hier nichts am Code oder an Fremddateien verändert (`src-tauri/src/state.rs:107-109`; `tools/preview/fixtures.js:211-213`; `src-tauri/src/overlay_window.rs:102`; `WO:238-288`; `README.md:263`).

## 6. Risiken und Abgleich mit RE-Spec

1. **Locks:** kurze AppState-Feldlocks, kein Lock über await, emit nach Drop; Settings speichert vor Runtimeänderung. Neue Entscheidungen dürfen diese Reihenfolge nicht umkehren (`LM:26-39,51-95,203-230`; `src-tauri/src/main.rs:163-172,215-233,253-272`; `CLAUDE.md:100-111`).
2. **Terminal irreversible:** Ein einmaliges false löscht Daten und sperrt im Frontend dieselbe Generation; späterer Stats-/Replay-Commit heilt das nicht (`LM:58-60`; `ui/loadscreen.js:135-140`; `ui/tests/loadscreen.test.mjs:110-127`).
3. **Preparing ist nicht sichtbar garantiert:** Erstcommit erst nach Session + Startprobe + current-summoner; frühere Foregroundsyncs können HWND ohne gültige Spuren öffnen. Kein „sofortige Datenanzeige“ aus active=true ableiten (`LM:219-235,245-350`; `ui/loadscreen.js:93-98,106-109`).
4. **Zwei Startdetektoren, sticky Marker:** Beide positive-Uhr-Pfade führen zur Terminalisierung; API-Ausfall setzt Marker nicht zurück. Zeitkorrelation mit sichtbarem Ladeende wurde hier nicht gemessen (`LM:98-115,305-308,389-398`; `src-tauri/src/live_client.rs:41-54,83,249-250`).
5. **Vorschau ≠ Native:** Browser kennt keine HWND-/Foreground-/DWM-Zeichenbarkeitsgarantie. Die Tests belegen DOM, nicht Vollbildstabilität (`docs/LIVE_SUITE.md:18-22`; `tests/preview/preview.spec.js:401-412`).
6. **Testsemantik bei Cutover:** Frühere Generation/Revision/Terminal-Assertions müssen bestehen bleiben; Layoutsnapshots dürfen durch reinen Steuerungsfix nicht neu gestaltet werden (`ui/tests/loadscreen.test.mjs:70-127`; `tests/preview/preview.spec.js:401-412`).

`spec-loadscreen.md` lag beim Abschluss vor. Abgleich: derselbe getrennte Daten-/Präsentationsautomat, Reconnect-Inkonsistenz, späte Initialdaten und Geometrie-No-op werden dort statisch beschrieben; exakte Companion-Quellen stehen oben (`docs/research/overlays/2026-10-16/spec-loadscreen.md:151-167,192-209`). Die Fremd-App-Spec trennt Blitz-Legacy-OSR/Injection-ACK vom Beta-/Shim-Pfad und API-GameStart-Hide für Map11; dies ist **kein** Beleg dafür, dass Tauri-TOPMOST denselben Präsentationsvertrag hat (`spec-loadscreen.md:69-94`). Mindestdauer: Beide Analysen stimmen nach Quellenabgleich überein, dass D-51 den historischen D-29-Vertrag ersetzt: keine Mindest-/Maximaldauer (`docs/DECISIONS.md:244-255`; `spec-loadscreen.md:190,240,342`). Keine eigene Fremdcode-/Binaryuntersuchung durch diesen Ist-Auftrag.

## 7. Ticketentwurf-Skizze für den Orchestrator

**Keine fertigen Implementierungstickets / Anzahl: 0.** Der Auftrag fordert die Ist-Karte; die endgültige Synthese und Ticketnummerierung besitzt der Orchestrator (`docs/research/overlays/2026-10-16/README.md:83`). Vorschlag der späteren Arbeitstrennung:

1. **Sessionentscheidung und deterministische Rusttests:** Owner Manager (`LM:196-426` + Testmodul), keine Rendererdateien. Synthese definiert Start-/Reconnect-/Endbeweise, explizite Übergänge und reale Abbruchbedingungen; tests für Tabellenfälle statt Sleeps. Erhaltungskriterien: keine alte Generation reaktiviert, API-Ausfall kein künstlicher Neustart, echter Start terminal.
2. **Ein Lifecycle-/Win32-Integrationsticket:** Owner main/lcu_client/live_client/state/settings/WO ausschließlich in §4 genannten Flächen. Caller auf denselben Entscheider migrieren; vorhandene HWND-Foreground-/Click-through-/No-focus-Grenzen bewahren; Fullscreenarbeit separat koordinieren. Prüffälle: Alt-Tab zurück, minimiert, fehlendes Ziel, Zweitmonitor, identisches Rect + verlorener Z-Order. Nichtziel: native Fremd-DLLs oder Memoryzugriff.
3. **Vertrags-/Fixture-/Dokuintegration:** Owner gemeinsamer Preview-/Standalone-/Typen-/README-Flächen aus §4 und gezielter Tests; vorhandenes `loading-screen`-Envelope und Live-only-Abhängigkeit abbilden; Standalone driftfrei machen; Replaykommentare korrigieren. Nichtziel: neues Design, neue Felder/Sprachen ohne Bedarf.

**Gezielte spätere Checks, hier nicht ausgeführt:** `node --test ui/tests/loadscreen.test.mjs`; `cargo test master_off_preserves_loading_data_for_live_tab_and_individual_opt_ins`; ergänzte Manager-/Sessiontests; `npm run test:ui -- tests/preview/preview.spec.js tests/preview/overlay-control.spec.js tests/preview/settings-previews.spec.js tests/preview/responsive.spec.js tests/preview/interaction-contract.spec.js`. Integrationowner anschließend volle Repo-Gates nach `CLAUDE.md:28-57,64-88` und `package.json:13-21`; native Rauchtests nur im ausdrücklich autorisierten Umfeld, League weder durch diesen Analyseauftrag starten noch fokussieren.

### Offene Fragen an den Orchestrator

1. Welcher **sessiongebundene Endbeweis** wird aus der RE-Synthese verbindlich: explizites Riot-GameStart-Event, positive Uhr als korrelierter Fallback oder Kombination? Beide heutigen Callstellen und Late-start/Replayfälle müssen im selben Ticketvertrag stehen (`LM:98-115,305-308,389-398`; `src-tauri/src/live_client.rs:41-54,83`; `spec-loadscreen.md:169-186`).
2. Gilt „Design bleibt“ auch als verbindliches Beibehalten aller heutigen Format-/Modusgates, insbesondere KIWI/kleiner Roster/unbekanntes self? Diese liefern absichtlich keine Spuren; ein Steuerungsfix allein kann sie nicht sichtbar machen (`ui/loadscreen.js:85-102`).
3. Welche Ausgabegrenze gehört Feature4, welche Feature9/Fullscreen? Tauri-Loadscreen ist top-level HWND, nicht Blitz-OSR; der gemeinsame WO-Bereich darf nicht von beiden Tickets unkoordiniert geändert werden (`LM:150-181`; `WO:241-324`; `spec-loadscreen.md:69-94`).
4. D-29/D-51: Keine fehlende Timerzahl zu klären — D-51 benennt bereits „keine Mindest-/Maximaldauer“. Nur falls die neue Synthese bewusst eine andere Policy will, ist das eine explizite Entscheidung, keine Wiederherstellung eines angeblich vorhandenen Timers (`docs/DECISIONS.md:131-133,244-255`).
