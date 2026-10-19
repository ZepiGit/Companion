# Companion-Ist — overlay-tab

Stand: 2026-10-16. Ziel: Einstellungen → Overlay als zweispaltiges Terminal-Kartengrid mit kleiner Vorschaugrafik, Titel, Ein-Satz-Erklärung, Schalter und optional „Anpassen“. Clean Cutover, keine zweite Bedienoberfläche. Nur diese Analyse wird geändert; keine Tests ausgeführt, kein League-/Fensterzugriff.

## 1. Ist-Stand und Bestätigung

Pflichtkontext gelesen: `BRIEF-IST.md`, `README.md` dieses Verzeichnisses und `CLAUDE.md`. Letztere beschreibt Vanilla-JS ohne ES-Module, drei Zustandsschichten, kurze Locks, i18n und verpflichtende Interaktions-/Preview-Verträge (`CLAUDE.md:86-175`). Der vorhandene Graph ist vom 2026-10-10 und nur Navigation, nicht Beweis für den heutigen Arbeitsbaum (`graphify-out/GRAPH_REPORT.md:1-19`).

- Overlay ist bereits der aktive erste Settings-Subtab. Es gibt eine zweispaltige **Spaltenstruktur**, aber noch kein flaches Raster gleichrangiger Overlay-Karten: links Preflight plus fünf Module, rechts Ladebildschirm plus Hotkeys; Jungle und Hold-Zeilen stehen darunter (`ui/index.html:776-804,925-1068`; `ui/style.css:2358-2376`).
- Sechs `.settings-preview`-Illustrationen existieren bereits: Item-Fortschritt, Skills, Item-Diff, Timer, Augmente und Ladebildschirm (`ui/index.html:805-965`; `tests/preview/settings-previews.spec.js:9-16`). Jungle hat noch keine entsprechende Illustration (`ui/index.html:1019-1061`).
- Terminal ist **nicht eines mehrerer wählbarer Themes**, sondern fest: statische Attribute `data-theme="terminal" data-variant="terminal" data-tight="1"`; alte Auswahlkeys werden entfernt (`ui/index.html:2`; `ui/theme.js:1-7,48-65`).
- `LolData.OVERLAY_PANELS` hat fünf verschiebbare/Hold-fähige IDs: `panel`, `skills`, `itemdiff`, `timers`, `jungler`. Augment-Badges sind bewusst kein sechstes Listenpanel (`ui/shared.js:942-975`; `tests/preview/settings-previews.spec.js:93-105`). Kartendefinitionen dürfen daher NICHT blind aus `OVERLAY_PANELS` erzeugt werden.
- **Per flash-scout bestätigt:** `IstOverlayTab.OverlaySearchConfirm` bestätigte fünf Panel-IDs ohne Mayhem (`ui/shared.js:947-954`), Master=true und Loadscreen=true/Live=false/Live-only=false (`src-tauri/src/settings.rs:38-41`), Jungle aus/Heatmap+Callouts an/lost15 (`src-tauri/src/jungle_tracker.rs:33-40`), identischen Move-Pfad für `ov-move` und `minimap-mode` (`ui/main.js:6387-6388`), fünf Ladefelder und Kalibriercontrols (`ui/index.html:969-995`). Keine Abweichung zum direkt gelesenen Inventar. Erster breiter Suchlauf `IstOverlayTab.ConfirmOverlayControls` brach ohne Endbericht ab; dessen unvollständiges Ergebnis wird nicht als Bestätigung ausgegeben.

## 2. Vollständiges Bedien-/Persistenzinventar

### 2.1 Zustandsschichten und gemeinsame Transporte

**S** = `AppStorage` → SQLite `state.sqlite3`, Tabelle `app_state(key TEXT PRIMARY KEY,value TEXT)`; synchrones Frontend-Abbild, serialisierte Writes, Rollback/Fehlermeldung und Fenster-Echos (`ui/storage.js:1-20,75-145,179-182`; `src-tauri/src/storage.rs:20-24,215-220,311-325`). Lokales `AppStorage.change` ist kein Tauri-Event. Tauri-Spiegel: `app-storage-changed` mit `{key,value:string|null,sourceId}`. **J** = `settings.json` im App-Config-Dir, `settings::Settings(Mutex<OverlayPos>)` nur Persistenz; AppState einzige Laufzeitquelle, Start-Hydration in `main.rs` (`src-tauri/src/settings.rs:11-53`; `src-tauri/src/main.rs:515-535`). **R** = flüchtiger Laufzeitzustand.

Alle folgenden IDs stehen genau einmal im heutigen Markup, außer ausdrücklich als dynamische Gruppe bezeichnet. Die Tabellen nennen die Label-Keys, nicht die teils veralteten englischen HTML-Fallbacktexte.

### 2.2 Hauptschalter und Overlay-Module

| DOM-ID | Label-Key | Setting / Default | Command, Event und Implementierung |
|---|---|---|---|
| `overlay-master-toggle` | `settings.overlay.master`; Hint `settings.overlay.masterHint`, Status `settings.overlay.*` | J `overlaysEnabled=true`; R `AppState.overlay_control={enabled:true,revision:0}` | `get_overlay_control()` / `set_overlay_control({enabled})` → `{enabled,revision}`; `overlay-control` gleicher Payload. Markup `ui/index.html:790-794`; Handler `ui/main.js:6330-6364`; Backend `src-tauri/src/main.rs:90-147`; Defaults `settings.rs:21-43`, `state.rs:33-45`. |
| `item-progress-toggle` | `overlay.panel.items` | S `itemProgress_v1`, an außer `"0"` | `LolData.get/setItemProgressEnabled`; `AppStorage.change`; `ui/index.html:806`; `ui/main.js:6608-6615`; `ui/shared.js:1012-1019`; Konsument `ui/overlay.js:711-717`. |
| `skills-toggle` | `overlay.panel.skills` | S `skills_v1`, an außer `"0"` | `LolData.get/setSkillsEnabled`; `ui/index.html:822`; `ui/main.js:6585-6593`; `ui/shared.js:1027-1033`; Overlay reagiert auch auf `skillOrder_v1` (`ui/overlay.js:714`). |
| `itemdiff-toggle` | `overlay.panel.itemdiff` | S `itemdiff_v1`, an außer `"0"` | `LolData.get/setItemDiffEnabled`; `ui/index.html:855`; `ui/main.js:6596-6604`; `ui/shared.js:1034-1040`. |
| `timers-toggle` | `overlay.panel.timers` | S `timers_v1`, an außer `"0"` | `LolData.get/setTimersEnabled`; steuert Zeitachse **und** Minimap; `ui/index.html:881-882`; `ui/main.js:6575-6583`; `ui/shared.js:1020-1026`; `ui/overlay.js:711-713`. |
| `mayhem-toggle` | `overlay.panel.mayhem` | S `mayhemTier_v1`, aus außer `"1"`; zusätzlich native Capture-Freigabe | `LolData.get/setMayhemEnabled` plus `set_augment_overlay_enabled({enabled})`, auch beim Start synchronisiert. `mayhem-tiers` invalidiert Daten; `augment-picks` aktualisiert passende Partie. `ui/index.html:909-923`; `ui/main.js:6539-6573`; `ui/shared.js:1005-1010`; `src-tauri/src/augment_overlay.rs:937-941`. Kein eigener Hold-Selektor. |

Master AUS erhält die Einzelpräferenzen, beendet Move/Preview/Capture und verbirgt native Overlays, Live-Ansichten bleiben unabhängig (`src-tauri/src/main.rs:111-147`; `tests/preview/overlay-control.spec.js:9-38`). Neues Kartengrid darf den Hauptschalter nicht als Sammlung unabhängiger Modul-Writes implementieren.

### 2.3 Vorschau, Position, Deckkraft, Item-Anzeige, Hotkeys und Hide-Modus

| ID / Gruppe | Label-Key | Persistenz / Default | Wirkung und Quelle |
|---|---|---|---|
| `ov-preview` | `settings.preview` / `settings.previewHide` | R `previewOn=false`, AppState `overlay_preview` | `preview_overlay({show:boolean})`; Guard Master/busy und kein Preview-Umschalten während laufender Partie. `ui/index.html:797`; `ui/main.js:6366-6383,6773`; `src-tauri/src/main.rs:75-88`; `state.rs:304-308`. |
| `ov-move` | `settings.move` / `settings.moveSave` | R `moveOn=false`, `overlay_move_mode` | `set_overlay_move_mode({enable})`; Event `move-mode:{on:boolean}`. `ui/index.html:796`; `ui/main.js:6385-6389`; `src-tauri/src/main.rs:53-73`. |
| `minimap-mode` | `minimap.open` | kein weiterer Setting-Key | Gleicher Move-Command, **kein** eigener Minimap-Ein/Aus-Schalter (`ui/index.html:882`; `ui/main.js:6387-6388`). |
| Panel-Drag im Overlay | Platzhalter via jeweiligem Panel-Label | S `overlayPanelPos_v1:{[panelId]:{x,y}}`, CSS-px; zunächst keine Einträge | Pointerdown/move/up/cancel, Clamp; Speicherung **beim Loslassen**, nicht erst beim Ende des Move-Modus. Defaults über HUD-Anker `PANEL_ANCHOR`, abhängig von Viewport; `ui/overlay.js:43-141`. Alte `OverlayPos.xPx/yPx` sind ungenutzte Alt-Persistenz (`src-tauri/src/settings.rs:14-20`). |
| `ov-alpha` / `ov-alpha-val` | `settings.opacity` | S `overlayOpacity_v1="55"`; Slider 10..100, Schritt 5 | `ui/index.html:807-809`; `ui/main.js:6458-6470`; tatsächliche Overlay-Platte `alpha=clamp(.55+pct/100*.4,.5,.96)` (`ui/overlay.js:32-40`). Regler gilt nicht nur Item-Karte; beim Umordnen als gemeinsame Option kennzeichnen. |
| `input[name=ovitem]`, Werte `name`,`icon` | `settings.itemDisplay`, `settings.itemName`, `settings.itemIcon` | S `overlayItemMode_v1="name"` | `LolData.get/setOverlayItemMode`; `ui/index.html:815-818`; `ui/main.js:6758-6771`; `ui/shared.js:933-940`; `ui/overlay.js:719-722`. |
| `overlay-hold-rows .hold-row` dynamisch pro `panel,skills,itemdiff,timers,jungler`; `.hold-mode`, `.hold-key`, `hold-label-${id}` | jeweiliges `OVERLAY_PANELS.nameKey`; `overlay.hold.always`, `overlay.hold.hold`; `key.tab/shift/ctrl/alt/space/capslock` | S `overlayHold_v1:{[panelId]:{mode:"always"|"hold",key:string}}`; Default **hold+Tab pro Panel** | `ui/index.html:1064-1067`; Erzeugung/Handler `ui/main.js:6657-6716`; Default `ui/shared.js:968-975`. Zulässige UI-Tasten zusätzlich X,C,V,Y. Key-Select nur im Hold-Modus aktiv. |
| `build-hotkey-previous`, `build-hotkey-next` | `settings.hotkeys.previous/next`, Status `settings.hotkeys.*` | S `buildHotkeys_v1:{previous:"",next:""}` | Unbelegt plus benannte Tasten, F1..F12, A..Z; doppelte Richtung entleert andere Belegung. Gemeinsames `set_monitored_keys({keys:string[]})` aus **Vereinigung** Hold+Build; `ui/main.js:6617-6653,6720-6756`; `ui/shared.js:920-930,994-1001`. |
| `hk-cycle-prev`, `hk-cycle-next` | `settings.overlay.diagram.previous/next` | R nur Vorschau, keine Änderung Live-Ziel/Build | `cycleSettingsPreview` nutzt aktuellen Build und zeichnet Inline-Vorschau; `ui/index.html:1009-1014`; `ui/main.js:6190-6218,6749-6750`. |

`global-key:{key:string,down:boolean}` wird vom read-only Poller emittiert (`src-tauri/src/hold_keys.rs:109-118,151-165`); Overlay kombiniert Module-/Daten-`hidden` mit `data-holdhidden`, Move-Modus übergeht Hold-Gating (`ui/overlay.js:144-212`; `ui/overlay.html:21-32`). Kein gesonderter globaler „Hide-Modus“-Setting vorhanden: Master AUS, Module AUS, Hold, Preview AUS und Loadscreen Live-only sind unterschiedliche bestehende Mechanismen. Kein allgemeiner Overlay-Größen-/Font-Slider im Subtab (`ui/index.html:786-1068`); vorhandene Größenoptionen sind Ladegrid-Kalibrierung und Minimap-Rechteck, siehe unten. `uiAutoscale_v1` skaliert ausschließlich Hauptfenster, nicht Overlay/Loadscreen (`ui/theme.js:30-44`; `tests/preview/preview.spec.js:277-282`).

### 2.4 Ladebildschirm einschließlich Live-only und Kalibrierung

| ID / Gruppe | Label-Key | Setting / Default | Vertrag / Quelle |
|---|---|---|---|
| `ls-toggle` | `settings.loadscreenDesc`, Überschrift `settings.loadscreen` | J `loadscreen=true`; R `AppState.loadscreen_on` | `get_loadscreen_enabled()` / `set_loadscreen_enabled({enable})`; `ui/index.html:930-967`; `ui/main.js:6472-6498`; `src-tauri/src/main.rs:149-183`. Frontend setzt bei Initial-Lesefehler Checkbox auf true, Persistenzfehler rollt Toggle zurück. |
| `ls-live-toggle` | `settings.loadscreenLiveDesc/Hint` | J `loadscreenLive=false`; R `loadscreen_live` | `get/set_loadscreen_live_enabled`, Setter `{enable}`. Unabhängig vom Overlay-Fenster; Daten wenn eine Ansicht an. `ui/index.html:975-979`; `ui/main.js:6500-6528`; `src-tauri/src/main.rs:202-233`. |
| `ls-live-only-toggle` | `settings.loadscreenLiveOnlyDesc/Hint` | J `loadscreenLiveOnly=false`; R `loadscreen_live_only` | `get/set_loadscreen_live_only_enabled`; deaktiviert ohne Live-Schalter. Live AUS löscht Live-only, Backend erzwingt Abhängigkeit. `ui/index.html:980-983`; `src-tauri/src/main.rs:236-272`. |
| `.ls-field[data-field=rank]` | `settings.ls.rank` | S `lsField_rank`, an außer `"0"` | `ui/index.html:969`; alle Felder `ui/main.js:6530-6537`. |
| `.ls-field[data-field=champwr]` | `settings.ls.champwr` | S `lsField_champwr`, an außer `"0"` | `ui/index.html:970`. |
| `.ls-field[data-field=form]` | `settings.ls.form` | S `lsField_form`, an außer `"0"` | `ui/index.html:971`. |
| `.ls-field[data-field=kda]` | `settings.ls.kda` | S `lsField_kda`, an außer `"0"` | `ui/index.html:972`. |
| `.ls-field[data-field=role]` | `settings.ls.role` | S `lsField_role`, an außer `"0"` | `ui/index.html:973`. |
| `ls-calibration-on`, `ls-calibration-scale`, `ls-calibration-x`, `ls-calibration-y`, `ls-calibration-reset` | `calibration.enable/scale/x/y/reset`; Disclosure `calibration.title` | S `loadingCalibration_v1:{enabled:false,scale:100,x:0,y:0}`; scale 25..200 Schritt 1, x/y −50..50 Schritt .5 | `ui/index.html:984-995`; `ui/shared.js:12-16`; `ui/loading-view.js:316-359`. Reset entfernt Key. Sofortige Anwendung, SVG nur Schema; `ui/loadscreen.js:88-92,144-145`. |

Live-Settings bilden eine Transaktion mit busy-Sperre und bestätigtem Zustand; `loading-view:enabled-changed` ist ein lokales DOM-CustomEvent `{detail:{enabled}}`, kein Tauri-Event (`ui/main.js:6500-6528`). Backend aktualisiert nach Speicherung über `sync_loading_settings` und replayt `loading-screen` (`src-tauri/src/main.rs:185-200`), Payload `LoadingScreenSnapshot={active,generation,revision,mode?,mapId?,players}` (`ui/tauri-types.d.ts:434-442`).

### 2.5 Gegner-Jungler und Minimap-Werkzeug

| ID | Label-Key | Setting / Default | Vertrag / Quelle |
|---|---|---|---|
| `jungle-enabled` | `jungle.enable`, Hint `jungle.enableHint` | S backend-eigen `jungleTracker_v1.enabled=false` | Ein explizites Screen-Capture-Opt-in; `ui/index.html:1024-1026`; `src-tauri/src/jungle_tracker.rs:18-39,258-296`. |
| `jungle-heatmap` | `jungle.heatmap/Hint` | `.heatmapEnabled=true` | `ui/index.html:1029-1030`; Config wie oben. |
| `jungle-callouts` | `jungle.callouts/Hint` | `.calloutsEnabled=true` | `ui/index.html:1033-1035`; Sprache nur Overlay-Fenster (`ui/main.js:6391-6428`). |
| `jungle-lost-after` | `jungle.lostAfter/Hint` | `.lostAfterSeconds=15`; UI 10..30 Schritt 5, Backend 10..300 | `ui/index.html:1038-1043`; `ui/jungle-tracker.js:21-23,900-938`; `src-tauri/src/jungle_tracker.rs:44-47`. |
| `jungle-open-minimap` | `jungle.calibration.open` | kein weiterer Key | Dritter Move-Einstieg neben `ov-move`/`minimap-mode`; `ui/index.html:1049`; `ui/main.js:6412-6413`. |
| `jungle-detect`, `jungle-confirm`, `jungle-discard` | `jungle.detect.button/confirm/discard` | S `minimapCalibration_v1`, nur nach Bestätigen; Vorschlag R | `detect_jungle_tracker_calibration()` → `{layoutKey,rect:{x,y,width,height},confidence}`; Confirmation schreibt/flushes, keine automatische Übernahme; Kontext-/Session-Guard. `ui/index.html:1050-1057`; `ui/jungle-tracker.js:825-851,939-976`. |

Config wird ausschließlich über `get_jungle_tracker_snapshot()` und `set_jungle_tracker_config({config})` gelesen/geschrieben; Setter persistiert per `Storage.set_owned`, erst danach Laufzeit/Antwort/Event `jungle-tracker`. JSON hat `{enabled,heatmapEnabled,calloutsEnabled,lostAfterSeconds}`; Snapshot hat `schemaVersion:1,revision,sessionKey,gameTime,status,reason,config,observedAtUnixMs,geometry,jungler,…` (`ui/tauri-types.d.ts:15-70`; `src-tauri/src/jungle_tracker.rs:215-296`; `ui/jungle-tracker.js:990-1014`). Nicht direkt aus neuer Karte `AppStorage.setItem('jungleTracker_v1',…)` schreiben.

Weitere **interaktive Bedienung im Overlay-Fenster**, kein Settings-Duplikat des Enable-Toggles: `minimap-x/y/width/height` (`minimap.x/y/width/height`), `minimap-target` (`minimap.target`), `minimap-duration` (`minimap.duration`), `minimap-save/anchor/start/clear/finish` (`minimap.save/anchor/start/clear/finish`), Resize-Button `minimap.resize`, klickbare Target-Marker (`ui/minimap-timers.js:188-231,262-281`). S `minimapCalibration_v1:{[layoutKey]:{rect,anchors}}`, max. 20 Layouts; S `minimapDuration_v1` default leer, 1..3600 Sekunden; manuelle Starts nur R/sitzungsgebunden (`ui/minimap-timers.js:145-158,189-204,243-256`). `finish` ruft `set_overlay_move_mode({enable:false})`; Master und `timers_v1` müssen an sein (`ui/overlay.js:899-908`). Kein separater Minimap-Enable-Key; neue Karte darf keinen zweiten konkurrierenden Schalter vortäuschen.

### 2.6 Fullscreen, Borderless und weitere Bedienwege

- `overlay-hint:{kind:"exclusive_fullscreen"}` ist ein **Hinweis, kein Nachweis des Präsentationsmodus** (`src-tauri/src/win_overlay.rs:90-96,326-363`). Hauptfenster zeigt Badge `overlay-hint-badge`, Preflight-Warnung und einmalig `fullscreen-warning-modal`; Badge-Klick entfernt Badge, öffnet Modal erneut (`ui/main.js:47-92`; `ui/index.html:1199-1215`). Keine persistierte Unterdrückungsoption. Kommentar in `main.js` behauptet stärkere Erkennung als native Quelle.
- Settings → **App**, nicht Overlay: `check-game-config` (`settings.overlay.checkConfig`), `apply-borderless` (`settings.overlay.applyBorderless`), `restore-config` (`settings.overlay.restoreConfig`), `config-status` (`ui/index.html:1111-1122`). Commands `check_game_config()->bool`, `get_game_window_mode()->0|1|2`, `set_borderless_windowed()->bool`, `restore_game_config()->void`; Implementierung `src-tauri/src/main.rs:273-306`; Handler `ui/main.js:7411-7462`. Letzte beide schreiben explizit nutzerausgelöst game.cfg/Backup, keine passive Darstellungseinstellung und kein persistierter Opt-in-Schalter. Nicht beim Card-Render ausführen.
- Live `live-act-overlay` und Champs `rec-act-overlay` sind **Navigationsduplikate**, keine zweiten Toggle-Quellen: beide rufen `openOverlaySettings()` → Settings und Overlay-Subtab auf (`ui/index.html:336,599`; `ui/main.js:2454-2461`). Manifesttext „Settings→General“ ist veraltet (`tests/preview/interaction-manifest.js:14`).
- `ui/overlay-control.js` enthält **keinen sichtbaren Schalter**, sondern gemeinsamen revisionssicheren Consumer; Hydration subscribt vor Snapshot, startet fail-closed, ältere Antworten werden ignoriert (`ui/overlay-control.js:3-55`; `ui/tests/overlay-control.test.mjs:14-76`). Drei Fenster laden ihn (`ui/storage.js:9-12`).
- `#consum-toggle` taucht im Manifest auf, im heutigen Markup/Handlerbereich nicht: toter Selektor, **kein heutiges Modul** (`tests/preview/interaction-manifest.js:29` gegenüber `ui/index.html:786-1068`). Keine Wiederbelebung als Karte. `overlay-status-pill` ist ebenfalls bewusst entfernt, obwohl Preflight-Kommentar ihn noch erwähnt (`ui/main.js:6777-6781`; `ui/tests/feature-regressions.test.mjs:82-85`).

### 2.7 Command-Registrierung und Typ-Abweichungen

Alle oben genannten nativen Commands sind im heutigen `invoke_handler!` registriert: Master/Move/Hotkey/Preview/Loadscreen/Game-Config `src-tauri/src/main.rs:431-448`; Augmente/Jungle `main.rs:451-456`. Das Kartenpaket braucht **keinen neuen Backend-Command, kein neues Event und keine DB-Migration**. `ui/tauri-types.d.ts:495-515` dokumentiert Command-Signaturen; die Eventdeklarationen `key-edge` und `storage-change` dort (`:627-635`) sind gegenüber tatsächlichen `global-key`/`app-storage-changed` veraltet. Nicht als Vertrag kopieren (`hold_keys.rs:151-165`; `storage.rs:215-220,322`).

## 3. CSS-, Komponenten- und Token-Inventar

Stylesheet-Reihenfolge ist relevant: `tokens.css`, `style.css`, `themes.css`, `variants.css`, `settings.css`, `profile.css`, `terminal.css`, `draft.css`, `loading-view.css`, `jungle-tracker.css` (`ui/index.html:7-16`). Neue Kartenregeln eng auf `#subtab-overlay` scopen; keine Styles für echte Overlayfenster überschreiben.

| Datei / Bereich | Vorhandene Grundlage und Konsequenz |
|---|---|
| `ui/style.css:925-940` | `.card`: Rahmen `--line`, Oberfläche `--card`, Spacing/Radii; als `section.card` wiederverwenden, damit Settings-Suche funktioniert. |
| `ui/style.css:2344-2394` | `.settings-grid` ist Label/Control-Raster `1fr 110px`; `.settings-actions` wrappt Buttons. `.settings-overlay-grid` bereits 2 Spalten mit 12px Gap, unter 900px 1 Spalte; `.settings-col` sind Stapelcontainer. Für Ziel-Grid die Stapel entfernen und Karten direkte Grid-Kinder machen. |
| `ui/style.css:2409-2422,2470-2480` | `.switch-row`, `.toggle-grid`, `.hold-rows/.hold-row`: Label-/Grid-/Select-Grundregeln; Hold-Modus und Taste haben bereits native Selects. |
| `ui/settings.css:7-69` | Native `input[type=checkbox][role=switch]`: 30×16 quadratisch, Thumb 12×12; `.sub` 26×14. Checked, disabled und `:focus-visible` vorhanden. Label-Hitfläche im neuen Kartentitel mindestens 24 CSS-px hoch planen; nicht auf dekorativen Div-Switch umstellen. |
| `ui/settings.css:108-151` | `#overlay-module-toggles` wird ausdrücklich auf **eine** Spalte gesetzt; Folge-Module bekommen Top-Hairline statt eigener Karte. Diese Regeln müssen beim Cutover entfallen, nicht durch höhere Spezifität überdeckt werden. `.settings-preview` SVG max. 400px, responsive; Caption/Illustrativ-Hinweis erhalten. |
| `ui/settings.css:187-228` und `ui/main.js:7053-7101` | Suchleiste filtert `section.card` im aktiven Subtab per Text. Einzelkarten statt Gruppenkarten machen Treffer granularer; „Anpassen“-Inhalte müssen im Karten-Textindex bleiben, sonst verschwinden Suchbegriffe. |
| `ui/themes.css:7-29` | Terminal-Palette: `--bg/--bg2 #000000`, `--card #0A0A0A`, `--line #222222`, `--line-soft #181818`, `--line-strong #2A2A2A`, Text weiß, muted `#8c8c8c`, off `#848484`, Akzent `#FF4444`, Akzent2 `#FF6B6B`; Karten/Chrome nutzen später `--bg`. |
| `ui/variants.css:6-44` | Lokale JetBrains-Mono-TTF (400/500 und 600/700); `--font-sans` und `--font-mono` beide JetBrains Mono/Fira Code/Consolas/monospace; alle Radien 0; Hairline 1px; 14px-Punktraster. |
| `ui/terminal.css:1-27` | Terminal-tight setzt Karten schwarz/transparent, keine farbigen Fills. Tier-Skala `--tier-s #FF4444`, A `#e6e6e6`, B `#b4b4b4`, C `#8a8a8a`, D `#767676`; gleiche `--tier-m*`. Neue Augment-Illustrationen diese Tokens statt zweiter Palette nutzen. |
| `ui/tokens.css:36-96,104-128,188-202` | Basistokens und Aliase, Spacing 4/8/12/16/24/32, Fontgrößen 11/12/13/15/18/22. `--state-success/warning/danger/live/heuristic/stale/disabled` für Zustände, nicht Rohrot. Basis-Palette ist nicht die effektive feste Terminal-Palette. |
| `ui/loading-view.css:35-39`; `ui/jungle-tracker.css` | Spezialisierte Kalibrier-/Trackerdarstellung getrennt lassen; Loading-Preview hat bereits eigene SVG-Rahmung (`loading-view.css:39`). Keine Theme-Neuauswahl einführen. |

Bestehende Assets: `ui/previews/skills.svg`, `itemdiff.svg`, `timers.svg`, `augments.svg`. Das tatsächliche Settings-Markup verwendet inline lokalisierbare SVGs (`ui/index.html:823-919`); Item-Preview ist dynamisches CSS/DOM (`ui/main.js:6114-6188`), Ladebildschirm hat inline Raster (`ui/index.html:937-964`). Neue Karte sollte keine Live-Quelle behaupten: Illustration markieren; Beispielwerte sind kein Spielzustand (`ui/i18n.js:585-599`).

Kontrastverträge: `ui/tests/theme-tokens.test.mjs:76-145` fixiert Terminalfarben, prüft off/muted ≥4.5:1 auf Flächen und reduced motion; Tierwerte werden in `terminal.css:20-22` als ≥4.5:1 kommentiert, dort nicht durch denselben Token-Test einzeln berechnet. Laufendes axe ist zusätzlich notwendig; dünne dekorative Trenner sind nicht automatisch geeignete Control-/Fokusränder. Kein bestandener Check wird hier behauptet.

## 4. Tests, Manifest, Szenarien und Mocks

### 4.1 Betroffene vorhandene Tests

| Datei | Heutiger Vertrag / Anpassung beim Kartengrid |
|---|---|
| `tests/preview/settings-previews.spec.js:4-54` | 1080×720 und 1568×1029; genau sechs Figures; Tastatur-Space aller fünf S-Toggles plus Loadscreen; Minimap-Button vor Timer-Figure; axe auf ganzem Overlay-Subtab; Screenshot `.settings-overlay-grid`. Auf sieben heutige Feature-Karten inkl. Jungle und deren Layout erweitern, keine bestehende Bedienprüfung streichen. |
| `tests/preview/settings-previews.spec.js:93-148` | Alle fünf Hold-Panel-IDs, **kein** Mayhem-Hold, Augment-Opt-in und drei horizontale Badges, keine WR-/Prozent-Scheinwerte; Sprachwechsel de/es/ko/fr/en aller Caption-/SVG-Keys. Bei neuer Modulmontage auf echtes Runtime-DOM prüfen. |
| `tests/preview/settings-previews.spec.js-snapshots/settings-graphics-1080-chromium-win32.png` und `settings-graphics-1568-chromium-win32.png` | Bestehende Baselines für beabsichtigte Layoutänderung regenerieren, danach stabilen zweiten Lauf; nicht löschen. Snapshot-Call `settings-previews.spec.js:53`. |
| `ui/tests/settings-previews.test.mjs:9-75` | Liest **nur index.html** mit JSDOM, prüft sechs Modul-Illustrationen, beschriebene Figure im gleichen `.settings-module-preview`, keine interaktiven Elemente in Figure, alle Sprachen und Augment-Layout. Wenn Karten dynamisch aus Modul entstehen, Test auf Modulmontage umstellen; leeres statisches HTML wäre kein Test des Produkts. |
| `tests/preview/preview.spec.js:43-63,93-150,257-282` | `MAIN_TABS=[live,recs,builds,profile,settings]`; Overlay-Subtab darf keine rohen i18n-Keys zeigen; Opacity und Inline-Preview gleiche `.card`; echte Target-Cycle-Vorschau; keine entfernten Theme-Toggles; Auxiliary-Fenster unskaliert. MAIN_TABS unverändert lassen, neuen Subtab-Inhalt zusätzlich prüfen. |
| `tests/preview/interaction-contract.spec.js:20-55,57-78,193-224` | Jeder Touchpoint `button,a,input,select,textarea,summary` exakt einmal klassifiziert, auch verborgene Controls; Counts und Überschneidungen exakt. Roving Haupt-/Subtab-Fokus; axe WCAG2/2.1/2.2 A/AA auf Main/Overlay/Loadscreen. „Anpassen“/Close/Disclosures vollständig registrieren. |
| `tests/preview/overlay-control.spec.js:9-38` und `ui/tests/overlay-control.test.mjs:14-115` | Master-Fenster-Sync, Präferenzen bleiben, alte Revisionen/Fehler/Dispose. Unverändert erhalten; bei Umsiedlung Controller nicht ersetzen. |
| `tests/preview/minimap-timers.spec.js`; `ui/tests/minimap-timers.test.mjs`; `ui/tests/jungle-tracker.test.mjs` | Bestehende Tool-/Controllerverträge nicht duplizieren; Inventorygrundlage Manifest `interaction-manifest.js:3,30`. Neue Card-Aktion muss vorhandenes Tool öffnen. |
| `ui/tests/feature-regressions.test.mjs:82-85,184-215` | Entfernte Status-Pill, Companion-only-Hotkeys, `set_monitored_keys` derzeit textuell in main.js erwartet, Item-Progress-Gating. Bei echter Extraktion Dateibezug anpassen, Verhalten nicht abschwächen. |
| `ui/tests/storage.test.mjs:94-143,157-205`; `ui/tests/loadscreen.test.mjs:88-105`; `ui/tests/theme-tokens.test.mjs:76-145` | Fenster-Sync/Fehlerrollback, Ladegrid-Fail-closed/Bounds, Kontrast/Palette. Nur ändern, falls deren Vertrag tatsächlich berührt; zusätzliche Kartenmontage-/Single-Writer-Tests ergänzen. |
| `src-tauri/src/settings.rs:104-140`, `src-tauri/src/main.rs:647-671`, `src-tauri/src/win_overlay.rs:578-602` | Vorhandene native Persistenz-/Master-/Fullscreen-Heuristiktests; reines Kartengrid braucht keine Ruständerung. |

### 4.2 Manifestinventar

`tests/preview/interaction-manifest.js`: `overlay-master` Zeile 2 (1), `minimap-mode` Zeile 3 (1), `status-actions` Zeile 6 (2), `rec-actions/live-actions` Zeilen 13/14 (3/2), `settings-navigation/search` Zeilen 23/24 (3/2), `overlay-settings` Zeile 29 (24), `jungle-settings` Zeile 30 (8), `loadscreen-settings` Zeile 31 (8), `loadscreen-calibration` Zeile 32 (5), `general-settings` Zeile 33 (5), `native-disclosures` Zeile 35 (3). `overlay-settings` enthält zehn dynamische Hold-Selects, nicht zwölf (fünf Panels, kein Mayhem). Toten `#consum-toggle` entfernen; daraus ergibt sich **kein** Count-Abzug, weil er schon nichts matched. Keine pauschale Neueinstufung als static statt Test.

### 4.3 Preview-Szenarien

Kein eigenes heutiges `/?preview=settings` erforderlich oder im Settings-Test verwendet: `/?preview=dashboard&pet=off`, dann `.tab[data-tab=settings]` und bei Bedarf `#subtab-btn-overlay` (`settings-previews.spec.js:12-14,94-97`; `preview.spec.js:55-57`). Settings-Subtabpersistenz: `settingsSubtab_v3`, Default Overlay (`ui/main.js:7106-7115`).

- Echte Fensterdarstellung: `/overlay.html?preview=overlay-visible`, `overlay-hidden`, `ingame-early/mid/late/gold-short/full-build/jungler`; `/loadscreen.html?preview=loadscreen` (`tests/preview/responsive.spec.js:27-36`). Fixtures `tools/preview/fixtures.js:562-595`.
- Augmente: `ingame-augment-choice`, `ingame-aram-mayhem` schalten im Mock `mayhemTier_v1` bewusst an; Jungle hat `ingame-jungler` (`tools/preview/mock-bootstrap.js:217-218`; `fixtures.js:594-595`).
- 1080×720 und 1568×1029 sind verbindliche Main-Größen; `LayoutScale` kann auch die verfügbare CSS-Breite ändern (`tests/preview/responsive.spec.js:3-13`; `ui/index.html:26-43`). Card-Grid bei beiden mit Autoscale prüfen, nicht nur Browserbreite ≥900 annehmen.

### 4.4 Mocks same-shape

`tools/preview/mock-bootstrap.js:14-22,325-355,426-448,584-586`: revisionsbasierter Master, Jungle-Snapshot/Config/Detect, storage_initialize/set/remove, Loadscreen booleans, Move/Preview, Augment-Freigabe. Preview setzt Hold aller Panels auf always, damit Screenshots sichtbar sind (`:230-236`), **nicht** Produktdefault hold+Tab.

`tools/standalone/backend.js:50-71,364-399,422-445`: gleiche wesentliche Commandformen; Preview öffnet eigenes Overlay-Popup; Loadscreen-Getter für Overlay liefert derzeit konstant true, Live/Live-only veränderbar. Keine neuen Transportformen fürs Kartengrid erforderlich. Bei künftigem Feature beide Mocks und `fixtures.js` zusammen nachziehen; nicht Produkt-Defaults anhand Mockzustand ableiten. Reine neue UI-Karte kann bestehende Responses konsumieren, ohne Mocks zu ändern.

## 5. i18n-Inventar und geplanter Key-Satz

Fünf Auswahlsprachen `en,de,fr,ko,es`; fachliche DICT-Spalten **en/de/es/ko**, Französisch wird aus EN per Baguette-Transformation erzeugt. EN ist Default/Fallback (`ui/i18n.js:14-46`). Statisch `data-i18n`, `-ph`, `-title`, `-aria`; dynamische Refresh-Hook `onI18nApply` (`i18n.js:48-64`; `ui/main.js:6954-7023`). `const I18N` ist nicht `window.I18N` (`CLAUDE.md:169-172`).

Bestehende Titel/Erklärungen wiederverwenden: `overlay.panel.items/skills/itemdiff/timers/mayhem` (`ui/i18n.js:644-650`), `settings.loadscreen` (`:607`), `jungle.settings.title/intro` (`:1198-1199`), `settings.preview.*` (`:585-599`), Hold-Labels (`:653ff`), `calibration.*` (`:685-692`). `champions.customize` existiert (`:82`), ist aber fachlich Champs-spezifisch.

**Vorschlag, noch nicht vorhandene Keys:** `settings.overlay.cards.customize` (EN Customize, DE Anpassen, ES Personalizar, KO 사용자 지정), `settings.overlay.cards.itemsDescription`, `skillsDescription`, `itemdiffDescription`, `timersDescription`, `augmentsDescription`, `loadscreenDescription`, `junglerDescription`, `settings.overlay.cards.junglerIllustration`. Pro Key en/de/es/ko; fr automatisch testen. Für Ein-Satz-Erklärungen keine Beispielzahlen als Funktionserklärung verwenden. Jungler-Satz muss Capture-Opt-in/Schätzung klar benennen; ausführlicher bestehender Consent bleibt beim Schalter zugänglich. Alle übrigen Detail-Labels unverändert wiederverwenden. Neue Translationtexte sind Implementierungsinhalt, keine behaupteten heutigen Strings.

## 6. Modulschnitt-Vorschlag und Clean Cutover

Dies ist ein **Vorschlag**, keine Beschreibung bereits existierender APIs. Ziel: `ui/overlay-cards.js` als klassisches IIFE mit `window.OverlayCards`, daneben `ui/overlay-cards.css`, keine Dependency und kein ES-Modul. Die Controller `OverlayControl`, `JungleTracker`, `LolData` bleiben die fachlichen Quellen (`ui/storage.js:9-12`; `CLAUDE.md:142-151`).

### 6.1 Kartendefinitionsvertrag

Eine geordnete `CARD_DEFINITIONS`-Liste besitzt pro Eintrag:

```js
// Entwurf, nicht heutiger Code
{
  id,              // stabil: items | skills | itemdiff | timers | augments | loadscreen | jungler
  titleKey, descriptionKey,
  toggleId,        // heutige ID beibehalten
  previewId, captionId,
  holdPanelId,     // panel | skills | itemdiff | timers | jungler; null bei Augments/Loadscreen
  renderPreview,   // (host, {el, svgEl, t}) => void; Illustration ohne Capture/Backend-Work
  renderDetails,   // optional; baut heutige Detail-IDs genau einmal
  readEnabled,     // () => boolean | null; null = unbekannt, nicht enabled
  writeEnabled,   // async boolean => bestätigter Zustand; vorhandener fachlicher Adapter
  subscribe       // callback => dispose, sofern Adapter Änderungen meldet
}
```

`section.card.overlay-card` ist direktes Kind des Grids; Titel via `h2`, Erklärung `p`, Switch natives `input role=switch` mit Label und `aria-describedby`, Illustration `figure`/`figcaption`, dekoratives SVG `aria-hidden=true focusable=false`. Ein optionaler „Anpassen“-Button steuert **ein eingebettetes, initial verborgenes Detailpanel** mit `aria-expanded`/`aria-controls`; keine zusätzlichen Fenster, keine neue Drawer-/Modal-Abhängigkeit. Beim Schließen Fokus zum Button, keine versteckten fokussierbaren Ziele. Details-IDs und existierende Setting-Keys bleiben erhalten. Globale Optionen (Master, Preflight, Preview/Move, gemeinsame Deckkraft) stehen **einmal** über dem Grid, nicht pro Karte. Zwei Spalten `repeat(2,minmax(0,1fr))`, Gap `--s-3`, unter bisheriger 900px-Grenze eine Spalte. Vorhandene Search-Matching-Logik muss auch Detailtexte enthalten (`ui/main.js:7058-7089`).

Initiale sieben Karten:

| Karte | Schalter | Details / bestehende Zuordnung |
|---|---|---|
| Items | `item-progress-toggle` | Item-Display, Build-Hotkeys, Target-Cycle-Vorschau und Hold `panel`; dynamische Inline-Preview erhalten. |
| Skills | `skills-toggle` | Hold `skills`. |
| Item-Diff | `itemdiff-toggle` | Hold `itemdiff`. |
| Timer | `timers-toggle` | Hold `timers`, `minimap-mode` öffnet vorhandenes Tool; **keine zusätzliche unabhängige Minimap-Freigabe**. |
| Augmente | `mayhem-toggle` | drei horizontale Badges und bestehender Status; keine Hold-Konfiguration, keine entfernte Auswahlliste. |
| Ladebildschirm | `ls-toggle` | fünf Felder, Live/Live-only, Kalibrierung; abhängige Controls bleiben transaktional. |
| Jungler | `jungle-enabled` | Consent, Heatmap, Callouts, lost-after, Detect/Confirm/Discard, Hold `jungler`. Bestehenden `bindSettings` wiederverwenden, kein zweiter Writer. |

Die fünf `.hold-row` wandern jeweils in das Detailpanel ihrer Karte; der alte gemeinsame Host `#overlay-hold-rows` entfällt. Damit müssen delegierte Change-Hooks auf den Kartenhost und der Count-Selektor in `tests/preview/settings-previews.spec.js:99` auf kartengescope `.hold-row` statt den entfernten Host umgestellt werden; der neue Karten-Node-Test prüft zusätzlich die Verteilung auf fünf Detailpanels. ID `hold-label-${panelId}` und Klassen `.hold-mode/.hold-key` bleiben. Keine zusätzlichen versteckten Hold-Zeilen zur Rettung alter Selektoren.

Ein späteres Feature mit bestehendem Toggle-Adapter ergänzt eine Definition plus eigene Vorschau/Strings. **Nicht** behaupten, ein neuer nativer Datentyp/Command benötige keinerlei Integration: dafür bleiben dessen Feature-Modul, Typen, Mocks und Tests zuständig. `LolData.OVERLAY_PANELS` bleibt nur die Registry für echte verschiebbare Panels; nicht zur Registry aller Settings-Karten umdeuten (`ui/shared.js:942-960`).

### 6.2 Boot-Reihenfolge: wichtiger Integrationspunkt

`loading-view.js` bindet die Kalibriercontrols beim Skriptladen und bricht ohne `ls-calibration-on` sofort ab (`ui/loading-view.js:316-320`). Deshalb bei dynamischer Kartenerzeugung:

1. `overlay-cards.js` in `ui/storage.js:10` **nach dom.js, vor overlay-control.js und loading-view.js** laden; `shared/i18n/dom` sind dann verfügbar.
2. Das Modul montiert beim Laden synchron das Karten-Markup inklusive aller Details-IDs, **ohne** Commands auszuführen oder Listener der späteren Controller vorauszusetzen.
3. Fachliche Bindung erst am heutigen Settings-Initialisierungspunkt `ui/main.js:6330` mit `OverlayCards.bind({invoke,listen,getInGame,getFullscreenHint,renderInlinePreview,cycleSettingsPreview,log,onControlStateChanged})`. Callbacks lesen den echten main-Zustand; onControlStateChanged refresht den vorhandenen Jungle-Binder. Keine Backend-/Spielarbeit in `renderPreview`.
4. `loading-view.js` findet schon sein Markup und bleibt Eigentümer der Ladegrid-Listener. Jungle `bindSettings` bleibt Eigentümer der vier Config-Controls; das neue Kartenmodul darf diese nicht zusätzlich verdrahten.

### 6.3 Exakte Umsiedlung und zu erhaltende Bereiche

| Heutiger Bereich | Änderung im Integrations-Ticket |
|---|---|
| `ui/index.html:786-1069` | Subtab-Semantik/ID erhalten; heutige `.settings-col`, Modul-Sammelkarte, Hardcoded-Figures, Loadscreen-/Hotkey-/Jungle-/Hold-Sammelsektionen durch globale Toolbar/Preflight-Hosts und leeren Kartenhost ersetzen. Alle in Tabellen genannten Controls werden **einmal** vom Modul montiert, keine versteckten Legacy-Kopien. |
| `ui/main.js:6330-6389` | Master/Move/Preview-Zustand, Sequence-/Revisionguards und Binding ins Modul verlagern; `changeOverlayAction`-Aufrufe im Jungle-Adapter `:6412-6413` direkt auf `OverlayCards.changeAction/canChangeAction` umstellen. |
| `ui/main.js:6391-6428` | Jungle-Status-/Settingsintegration nicht löschen; genau die Action-Callbacks an neue API anschließen. Live-Statuskarte bleibt Live-Ansicht, kein Zweit-Toggle. |
| `ui/main.js:6430-6455` | `next-skip` ist Live-Buildfortschritt und bleibt **unangetastet**. Keine Blocklöschung 6330..6873 über diese Funktion hinweg. |
| `ui/main.js:6458-6615` | Opacity, Loadscreen, Felder, fünf Module in Karten-Binding verlagern. Augment-Tier-/Picks-Listener und `refreshMayhemData/renderLiveMayhem` bleiben fachliche main-Integration oder werden über explizite Callbacks übergeben; nicht versehentlich entfernen. |
| `ui/main.js:6617-6773` | Key-Options, Hold-Erzeugung, gemeinsame Monitoring-Vereinigung, Build-Hotkey-Settings und Item-Display ins Modul; keine zweite `set_monitored_keys`-Quelle. `syncModeRadios()` `:6775` bleibt unrelated. |
| `ui/main.js:6777-6872` | Preflight-/Button-Adoption und Control-Subscriptions durch modulinterne statische Toolbar/Refresh ersetzen; kein DOM-Adoptieren zwischen Karten. Fünf-Hardcoded-Modulzählung `:6782-6790` aus tatsächlich definierten Featureadaptern ableiten, sodass Jungler/Loadscreen nicht unsichtbar bleiben. |
| `ui/main.js:69,86,6958` | Direkt `OverlayCards.refresh()` statt alter Preflight/Paint-Funktionen; keine Legacy-Wrapper zurücklassen. |
| `ui/main.js:6114-6218` | Build-/Gold-Inline-Renderer und Cycle bleiben fachlich hier; `readOverlayHold()`-Abhängigkeit `:6183` direkt über `LolData.readJSON`/holdConfigFor lesen oder über explizite Karten-Read-API, damit extrahierte Funktion kein globales Reststück bleibt. Bestehende Fußnote liest heute flach `hold.key` statt per `panel` (`:6182-6185`); als Vorbefund separat halten, nicht Grundlage eines neuen Schemas. |
| `ui/settings.css:108-151`; `ui/style.css:2358-2376,2470-2480` | Alte einspaltige Modul-Sonderregeln und obsolete Spaltenwrapper-Regeln nach Umstellung entfernen; gemeinsam genutzte Switch-/Select-/Caption-Basics erhalten. Kartenlayout nur in neuer CSS-Datei, keine zweite Tokenpalette. |
| `ui/main.js:7053-7101` | Suche weiter auf `section.card`; wenn neue Detaildisclosures Text-/hidden-Verhalten ändern, Matching explizit testen. Navigation `:7106ff` und Aufrufer `:2454-2461` erhalten. |

## 7. Konfliktliste gemeinsam genutzter Dateien

**Ein Integrationsbesitzer** muss die folgenden Bereiche ändern, Feature-Tickets liefern nur eigene Module/Definitionsdaten:

- `ui/index.html:7-16,786-1069`: CSS-Link und Subtab-Mount; Überschneidung mit jedem Overlay-Feature, Jungle/Loadscreen am stärksten.
- `ui/main.js:6330-6389,6398-6428,6458-6872,69,86,6183,6958`: gemeinsames Binding/Cutover. Nicht gleichzeitig von Timer/Augment/Jungle-Features editieren lassen.
- `ui/storage.js:10`: Bootreihenfolge für strukturelles Mount vor loading-view; Konflikt mit neuen Feature-Skripten.
- `ui/i18n.js:585-599,644-650,1198-1205` plus neue `settings.overlay.cards.*`-Keys: ein Merge-/Integrationsowner.
- `ui/settings.css:108-151`, `ui/style.css:2358-2376`: bestehende Layoutregeln zurückbauen; Switch-Basics nicht entfernen.
- `tests/preview/interaction-manifest.js:2-3,23-35` und `tests/preview/settings-previews.spec.js:4-54,93-148` plus zwei PNGs: dynamische Counts/IDs/Illustrationen abgleichen, keine parallelen Snapshotupdates.
- `ui/tests/settings-previews.test.mjs:9-75`, `ui/tests/feature-regressions.test.mjs:184-215`: statische Index-/Main-Dateiannahmen an echten Modulschnitt anpassen.
- `ui/loading-view.js:316-359`, `ui/jungle-tracker.js:860-981`: **intentionally unchanged**, sofern synchrones Mount früh genug erfolgt. Bindings nicht kopieren.
- `ui/overlay.js`, `ui/overlay.html`, `src-tauri/src/main.rs/state.rs/settings.rs/live_client.rs`, `tools/preview/fixtures.js/mock-bootstrap.js`, `tools/standalone/backend.js`: für reines Layout **intentionally unchanged**; Quellen-/Fenster-/Eventverträge bleiben. Nur echte neue Featureverträge rechtfertigen weitere Änderungen.

## 8. Risiken und verbindliche Erhaltensregeln

1. Drei Zustandsschichten nicht zusammenziehen; Master/Loadscreen persist-first, Jungle backend-owned, SQLite-Controls mit AppStorage-Rollback. Locks nicht erweitern, `app.emit` nach Drop (`src-tauri/src/main.rs:111-147,157-200`; `jungle_tracker.rs:259-296`; `CLAUDE.md:102-120`).
2. Asynchrone Antwortreihenfolge ist Sicherheitsvertrag: unbekannter Master bleibt aus, alte Revision darf keine Fenster reaktivieren (`ui/overlay-control.js:3-45`; `ui/main.js:6366-6381`). Kein optimistisches „an“ in Kartendefinition.
3. Nur einmal binden/montieren: Sprachwechsel übersetzt/refreshte bestehende Knoten, baut nicht blind alle aktiven Inputs neu; Fokus und busy-Zustände erhalten (`ui/i18n.js:48-64`; `ui/main.js:6957-7023`).
4. Augment-Schalter steuert **Capture-Opt-in**, nicht nur Badge-CSS; Jungle-Schalter ebenfalls Capture-Einwilligung. Illustrierte Vorschau startet keine Aufnahme (`ui/main.js:6542-6551`; `ui/index.html:1021-1025`).
5. Hold ist per Panel, Default Tab, Key-Monitoring union mit Build-Hotkeys; Augmente nicht einfügen und Loadscreen nicht ans Hold koppeln (`ui/shared.js:947-1001`; `ui/main.js:6633-6641`).
6. Echte Spielinfos bleiben backend-/live-getrieben; kein Memory-Read, keine Inputs, keine neue Borderless-Automatik. Fullscreen-Hinweis nicht als sichere Diagnose formulieren (`CLAUDE.md:7-15`; `src-tauri/src/win_overlay.rs:90-96`).
7. Dynamisches Mount würde vorhandene **statische** JSDOM-Tests rot machen und Loading-Calibration still ungebunden lassen, wenn Reihenfolge falsch ist (`ui/tests/settings-previews.test.mjs:39-49`; `ui/loading-view.js:316-320`). Dies ist Integrationsarbeit, kein Grund Coverage zu entfernen.

## 9. Ticketentwurf-Skizze für den Orchestrator

**Zwei implementierbare, sequenzierte Tickets; keine fertigen Orchestrator-Tickets in dieser Phase.** Besitz und Nicht-Ziele müssen bei Synthese verbindlich bleiben.

### OT-1 — Kartenrenderer und lokale Terminal-Darstellung

- **Besitz ausschließlich:** neue `ui/overlay-cards.js`, `ui/overlay-cards.css`, neue `ui/tests/overlay-cards.test.mjs`. Keine shared Dateien.
- Umsetzung: Vertrag §6.1, sieben Definitionen, synchrones strukturelles Mount, Getter/Setter-/Controlleradapter, Detailsdisclosure, readonly Illustrationen, globaler Master/Toolbar; DOM nur `el/svgEl` (`CLAUDE.md:162-165`). Callbackvertrag §6.2 fest übernehmen, keine direkte main-Global-Abhängigkeit. Bestehende Config-/Transportformen aus §2, keine neuen Commands oder Keys außer i18n.
- Tests: sieben Karten, stabile IDs genau einmal, alle Details vollständig, Tastatur/aria-expanded, keine Capture-/Write-Aufrufe beim Render, Controller unknown/busy/error, unveränderte Persistenzwerte, fünf Hold-Sätze, kein Mayhem-Hold, Key-Union.
- Gezielter erlaubter Check nach Implementierung: `node --test ui/tests/overlay-cards.test.mjs`; keine Gates während paralleler Änderungen.
- **Akzeptanz:** (1) sieben eindeutige Karten; (2) zwei/bei schmaler Breite eine Spalte via CSS; (3) jeder Switch fachlichen Adapter, keine eigene Zustandsspiegelquelle; (4) Titel/Erklärung/Vorschau/Schalter, Details optional; (5) keine Backendarbeit bei Illustration; (6) keine Produkt-/Snapshotänderung außerhalb Besitz.
- Nicht-Ziele: neue Overlay-Funktionen, Timer-/Capturealgorithmen, League-Fenstermodus, Themeauswahl.

### OT-2 — Einmalige Integration, Cutover und vollständige Testnachführung

- **Besitz:** `ui/index.html`, `ui/main.js`, `ui/storage.js`, `ui/settings.css`, `ui/style.css`, `ui/i18n.js`, `ui/tests/settings-previews.test.mjs`, `ui/tests/feature-regressions.test.mjs`, `tests/preview/settings-previews.spec.js`, `tests/preview/interaction-manifest.js`, beide `settings-graphics-*`-Snapshots, `CHANGELOG.md`; `tests/preview/preview.spec.js` nur für explizite Kartengrid-Erweiterung. Alle sonstigen Dateien tabu, insbesondere Backend und echte Overlayfenster.
- Voraussetzung OT-1. Exakte Austauschbereiche §6.3; synchrones Mount vor loading-view; shared-Owner integriert spätere Featurekarteneinträge und besitzt alle Counts. i18n-Keys §5 in en/de/es/ko; fr Transform. Keine alten Listener/Markupkopien/Modulezählung behalten; externe Navigation auf Overlay erhalten.
- Gezielte erlaubte Checks: `node --test ui/tests/overlay-cards.test.mjs ui/tests/settings-previews.test.mjs ui/tests/feature-regressions.test.mjs ui/tests/overlay-control.test.mjs`; `npm run test:ui -- tests/preview/settings-previews.spec.js tests/preview/overlay-control.spec.js tests/preview/interaction-contract.spec.js`. Beabsichtigte Snapshotaktualisierung gezielt mit `--update-snapshots`, danach normaler Wiederholungslauf. Abschließendes Projektgate einmal durch Main: `npm run verify` (`CLAUDE.md:31-35,50-67`). Rustchecks nicht für dieses reine Frontendpaket nötig.
- **Akzeptanz:** (1) bestehende Checkbox-/Radio-/Selectpräferenzen unverändert; (2) fünf Hold-Panels und Loadscreenabhängigkeit funktionsgleich; (3) Master wirkt in allen Fenstern mit Fehler-/Revisionvertrag; (4) jedes Touchpoint exakt im Manifest, auch versteckte Details; (5) alle fünf Sprachauswahlen ohne Rohkeys; (6) Grid und alle Vorschauen ohne Overflow an beiden verbindlichen Größen, AA/Keyboard; (7) keine Legacy-Doppelbedienung, keine toten Selektoren; (8) bewusst erneuerte stabile Snapshots; (9) Suche findet einzelne Karten samt Details; (10) Kalibriercontrols tatsächlich gebunden; (11) Docs/Changelog benennt Cutover und tatsächlich ausgeführte Gates.
- Nicht-Ziele: neue Ward-/Ult-/Route-/Heal-/Inhibitor-/Fullscreenfähigkeiten; diese erscheinen erst nach zugehörigen Featureentscheidungen. Keine neuen Fake-/Disabled-Placeholderkarten für noch nicht implementierte Features.

## 10. Offene Fragen an den Orchestrator

1. **Featureumfang des finalen Kartenkatalogs:** Dieser Ist schlägt sieben heutige Featurekarten vor. Minimap ist derzeit Unterfunktion von Timer ohne eigenen Enable-Key. Soll die Synthese bewusst einen unabhängigen Minimap-Schalter schaffen? Das wäre eine separate Verhaltensänderung mit Daten-/Backendvertrag, nicht Layout-Cutover (`ui/main.js:6387-6388`; `ui/overlay.js:899-908`). Bis zur Entscheidung keine achte scheinbar unabhängige Karte.
2. **Grenze App/Overlay:** Borderless-Aktion heute App-Subtab. Empfehlung: dort belassen, Preflight darf dorthin navigieren; eine Verschiebung muss Fullscreen-Ticketowner koordinieren (`ui/index.html:1111-1122`; `ui/main.js:7411-7462`).
3. **Fremd-App-Spec:** `spec-overlay-tab.md` lag bei Recherche nicht vor. Keine Aussage über Blitz-UI-Geometrie oder Assets wird als Beobachtung behauptet; finale visuelle Synthese durch Orchestrator.
4. Vorbefunde außerhalb reinem Layout: alte Eventnamen in d.ts, toter consum-Manifestselektor, zu starke Fullscreen-Texte, flacher hold.key-Footnotezugriff. Welche davon werden bewusst in eigenen Tickets behoben? Evidence §2.6/2.7/6.3; keine Codeänderungen hier.

## 11. Lieferumfang und Evidenzgrenze

Geschrieben ausschließlich `docs/research/overlays/2026-10-16/ist-overlay-tab.md`. Zwei Ticketentwurf-Skizzen, keine weiteren Dateien. Quelltext-/Schemaanalyse, keine Laufzeitbeobachtung, keine Tests/Gates ausgeführt; Tests oben sind vorhandene Verträge bzw. explizit vorgeschlagene Akzeptanzprüfungen.


