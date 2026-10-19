# Companion-Ist — Feature 7: Inhibitor-Timer

Stand: 2026-10-16. Read-only-Analyse des aktuellen Arbeitsbaums. Keine Codeänderungen, keine Checks ausgeführt. Quellen sind repo-relativ, externe Vergleichsquellen ausdrücklich markiert. Gemeinsame Geometrie für Feature 1 und 7 steht in §Geometrie. Auftrag/Template: `docs/research/overlays/2026-10-16/README.md:73-83`; Architektur-/Sicherheitsregeln: `CLAUDE.md:7-19,107-122,158-197`.

## 1. Ist-Stand bestätigt

Unabhängige reine Suchbestätigung durch `flash-scout` **ConfirmTimerPremises**: `ui/minimap-timers.js:21-25,55-59,89-93,124-132` bestätigt automatische300s, fehlende generische Map11-Anker und einzige eingebaute Map12-Messung; `ui/tests/minimap-timers.test.mjs:26-36` bestätigt den KIWI-Test. Keine Abweichung zur Grundkartierung, aber „auf der Minimap“ ist ausdrücklich kontext-/ankergängig, nicht allgemein fertig. Erste Suchläufe wurden bei einem Providerfehler abgebrochen; diese Nachbestätigung wurde vollständig geliefert.

- **Automatischer Start existiert bereits:** Live-Client-Filter übernimmt `InhibKilled` mit echter `EventTime`; UI berechnet `event.time + 300 - gameTime`. Kein Klick/Hotkey zum Start notwendig. `src-tauri/src/live_client.rs:265-305`; `ui/minimap-timers.js:12-30,53-58`.
- **Zwei Ausgaben, eine Zeitquelle:** `ui/overlay.js:394-396` delegiert die Daten der seitlichen Zeitachse `#timers` an `MinimapTimers.timerRowsData`; Minimap-Controller verwendet dieselbe Funktion mit `strictMinimap=true`. Zeitachsen-Renderer: `ui/overlay.js:451-506`; Minimap: `ui/minimap-timers.js:154-180`.
- **Nur teilweise Minimap-Parität:** Map11 hat sechs Inhibitor-Ziele `inhib:T1|T2:L|C|R`, aber alle `point:null`. Map12 hat zwei Center-Ziele, ebenfalls ohne generische Koordinate. Nur ein exakt vermessener Map12-HUD-Kontext liefert eingebaute Inhibitoranker. Andere Layouts brauchen gespeicherte Rahmen **und** Inhibitoranker. `ui/minimap-timers.js:87-102,104-133,170-179`.
- Identifikation akzeptiert ausschließlich `/^Barracks_T([12])_([LCR])\d+$/`; Map12 verwirft Nicht-Center. Deduplizierung erfolgt nach vollem Roh-ID-String, nicht nach kanonischem Team/Lane. `ui/minimap-timers.js:18-25,53-58`.
- Minimap-Automatik: Map11 + `CLASSIC` + Queue `[400,420,430,440,490,700]` oder Map12 + `ARAM|KIWI` + Queue `[450,720,2400,3270]`, zusätzlich `mapTerrain === "Default"`. Map14 ist weder Layout noch Ziel noch Automatik. Zeitachse ist weniger streng: nur `CLASSIC|ARAM|KIWI` im Renderer, kein äquivalentes Queue-/Terrain-Gate. `ui/minimap-timers.js:15-17,87-110`; `ui/overlay.js:387,460`.
- Anzeigen werden über Master, `timers_v1`, Hold des **Panels timers**, Dokument-Sichtbarkeit, Sitzungsidentität und 1.200-ms-Frische gegatet. Default-Hold ist Tab. `ui/overlay.js:903-910`; `ui/shared.js:968-982`; `ui/minimap-timers.js:135-161`.

## 2. Dateien, Events, Commands, Settings und Darstellung

### Datenfluss und Payload

`game_watcher::run` startet den Live-Poller (`src-tauri/src/game_watcher.rs:1796-1798`). Poller liest `https://127.0.0.1:2999/liveclientdata/allgamedata`; normaler Takt eine Sekunde (`src-tauri/src/live_client.rs:256-262`; `src-tauri/src/game_watcher.rs:823-830`). `gameTime > 0` ist Spielstart, nicht allein erfolgreiche Verbindung (`src-tauri/src/live_client.rs:40-54`).

`app.emit("live", ...)` enthält `inGame,gameTime,gameMode,mode,queueId,mapId,mapTerrain,gameId,gamePatch,modeVariant,contextGeneration,sessionKey,championId,role,gold,champion,items,inventory,team,position,players,events,timerHistoryComplete,abilities,observedAtUnixMs,evidenceBinding,hud`; bei Ende nur `{inGame:false}`. `src-tauri/src/live_client.rs:199-229,243-253`. Typvertrag: `ui/tauri-types.d.ts:252-279`.

Für Timer relevant:

```text
LiveEvent = {id:number|null,name:string,time:number,
             dragon:string,inhib:string,killerTeam:'ORDER'|'CHAOS'|null}
hud = null | {gameClientRectPx:{x,y,width,height},gameForeground:boolean,
              flipMinimap:boolean|null,minimapScaleMilli:number|null,
              globalScaleMilli:number|null}
```

Filter nimmt höchstens 10.000 Events, nur DragonKill/BaronKill/InhibKilled; fehlende, negative, zukünftige/nichtfinite Startzeiten werden verworfen. `src-tauri/src/live_client.rs:282-305`. Queue/Map/Game-ID-Fallback ist an tatsächliche gleiche Game-ID gebunden; Quelle Map ist `mapNumber`, dann `mapId`, dann gebundener Queue-/Loading-Kontext. `src-tauri/src/live_client.rs:353-402`.

`timerRowsData` liefert u.a. `{key,anchorKey,source:'live',rem,val,kind:'obj',markerKind:'inhibitor',expiresAtGameTime}`; Marker daraus `{id,xPx,yPx,kind,source,text,remainingSeconds,expiresAtGameTime}`. `ui/minimap-timers.js:27-30,56-58,164-179`. Reset der Sitzung/Spieluhr verwirft manuelle Daten; automatische Inhibitoren werden aus dem nächsten Live-Snapshot rekonstruiert. `ui/minimap-timers.js:140-146,163-165`.

### Commands und Sichtbarkeit

- Kein eigener Inhibitor-Command/-Event. `global-key` `{key,down}` steuert hier nur Hold, nicht Timerstart (`ui/overlay.js:149-169`). Backend liest `GetAsyncKeyState`, keine Spieleingaben (`src-tauri/src/hold_keys.rs:1-18,155-170`).
- `set_overlay_move_mode(app,enable)` schaltet Interaktivität und emittiert `move-mode:{on}`; Registrierung `src-tauri/src/main.rs:54-72,434-437`. Hauptfenster `#minimap-mode` ruft dieselbe Move-Aktion wie `#ov-move` auf (`ui/main.js:6374,6387-6389`). Abschluss ruft `{enable:false}` auf (`ui/overlay.js:911`).
- Nativer Transport existiert: `publish_native_overlay_minimap({frame:{evidenceBinding,markers}})`, nur Fenster `overlay`; Binding/1.200-ms-TTL stammen aus Backend, nicht UI. `ui/overlay.js:912-923`; `src-tauri/src/native_overlay_bridge.rs:30,54-143,348-367`; Registrierung `src-tauri/src/main.rs:434`.
- Native Marker: `xPx,yPx,text,remainingSeconds,source:'manual'|'live',kind:'jungle'|'heal'|'dragon'|'baron'|'inhibitor'`. Höchstens 32, im gebundenen Client, Text 1–16 Zeichen ohne Controls. `src-tauri/src/native_overlay_bridge.rs:99-143`; `ui/tauri-types.d.ts:99-107`.

### Persistenz und CSS/i18n

- `timers_v1`: Default an, `"0"` aus; UI-Schalter `#timers-toggle`. `ui/shared.js:1020-1025`; `ui/main.js:6577-6583`; `ui/index.html:881-882`.
- `minimapCalibration_v1`: JSON `{[layoutKey]:{rect:{x,y,width,height},anchors:{[targetId]:{x,y}}}}`; max.20 Einträge; `minimapDuration_v1`: zuletzt eingegebene manuelle Sekunden als String. Kein persistierter Inhibitor-Countdown. `ui/minimap-timers.js:186-187,234-244`.
- `overlayHold_v1` mit `timers:{mode:'always'|'hold',key:string}`; `overlayPanelPos_v1` betrifft seitliche Panels, nicht die Minimap. `ui/overlay.js:47-57,149-159,908-910`; `ui/shared.js:971-982`.
- Diese Feature-Settings sind AppStorage/SQLite, **nicht** `settings::OverlayPos`: dort nur historische x/y, globaler Master und Loadscreen-Felder. `src-tauri/src/settings.rs:11-48`; Zustandsschichten `CLAUDE.md:107-122`.
- DOM/CSS: `#minimap-timers`, `#minimap-tool`; Badge zentriert mit `translate(-50%,-50%)`, 12px Monospace, nicht anklickbar. Derzeit kein expliziter „über dem Inhibitor“-Offset. `ui/overlay.html:303-325,332-342`; `ui/minimap-timers.js:313-323`.
- Bestehende i18n-Keys: `minimap.open,title,help,target,duration,x,y,width,height,save,anchor,start,clear,finish,frame,resize,ready,needCalibration,needGame,saved,invalid,pickAnchor,startMissing,manual,observed,blue,red,dragon,baron,inhibitor,heal,blueBuff,redBuff,wolves,raptors,krugs,gromp,riverCamp` in en/de/es/ko (`ui/i18n.js:1120-1158`). Zeitachsen-Inhibitorlabel `Inhib Blau|Rot Top|Mid|Bot` ist hingegen fest im JS deutsch (`ui/minimap-timers.js:56-58`); `overlay.timers.now` wird übersetzt (`ui/overlay.js:511`). Neue/angepasste sichtbare Texte in allen vier Sprachen, kein neuer Sprach-Sonderweg (`CLAUDE.md:176-179`).

## Geometrie

### Heutige Koordinatenkette

1. **Physischer Client statt Config-Auflösung:** `league_game_client_bounds()` verwendet `GetClientRect` + `ClientToScreen`, verwirft minimiertes/leeres Fenster. `src-tauri/src/win_overlay.rs:391-413`. `game.cfg` Width/Height werden geparst, bestimmen aber **nicht** dieses Rechteck (`src-tauri/src/game_config.rs:71-79,268-269`; `src-tauri/src/live_client.rs:328-338`).
2. **HUD-Metadaten:** `[HUD] FlipMiniMap` nur 0/1; MinimapScale/GlobalScale finite, >0 bis4, gerundet ×1000. Fehlend/ungültig bleibt null. Parser-Cache 5s; `WindowMode` muss vorhanden sein. `src-tauri/src/game_config.rs:26-28,270-302`. `minimap_hud()` liefert bei fehlenden Bounds/Config null; `gameForeground` kommt aus Win32 (`src-tauri/src/live_client.rs:328-338`).
3. **Schlüssel:** `mapId:mapTerrain:client.width:client.height:minimapScaleMilli:globalScaleMilli:flip(0|1)`. Unterstützt Map11/12, Client mindestens640×480, alle HUD-Felder nötig. Clientursprung x/y, DPI, Queue, Patch und Mode sind nicht Teil des Schlüssels. `ui/minimap-timers.js:104-110`.
4. **Referenz:** Vorrang gespeicherter Eintrag; ungültiger vorhandener Eintrag liefert null statt Built-in-Fallback. Rahmen clientrelativ in physischen Pixeln, 64–1200 pro Seite, vollständig im Client. Anker normiert0..1, Ursprung links oben. `ui/minimap-timers.js:112-124`.
5. **Einzige eingebaute Messung:** Schlüssel `12:Default:2560:1440:1470:550:0`; Rahmen `{x:2164,y:1042,width:381,height:383}`. Anker werden über `at(x,y)={(x-44)/381,(y-42)/383}` gebildet: Inhib T1C `(136,326)`, T2C `(330,138)`, heal1 `(186,304)`,2 `(219,267.5)`,3 `(268,219)`,4 `(306,187)`. Code nennt `b25-game.png`/`b25-reroll-proof.png` als Messgrundlage; diese Analyse behauptet keine neue Bildverifikation. `ui/minimap-timers.js:125-133`.
6. **Keine allgemeine Minimapformel in der Timerdarstellung:** andere Größe/Seite/HUD-Scale benötigen Kalibrierung. Flip ist Schlüsselbestandteil, keine automatische Spiegelung von Welt-/Ankerpunkten. Config-GlobalScale wird zur Kontexttrennung verwendet, nicht als zusätzlicher Multiplikator. `ui/minimap-timers.js:104-133,170-174`.
7. **Interaktives Werkzeug:** Move-Modus zeigt Rahmen; ungespeicherter380×380-Vorschlag bei Client-Unterkante ist kein Rendering-Fallback. Eingabefelder, Drag/Resize, Zielauswahl, „Position setzen“ + Klick im Rahmen speichern normierten Zielanker. `ui/minimap-timers.js:199-218,234-239,265-310`. Inhibitorziele sind nicht `manual`, Start-Schaltfläche dafür deaktiviert (`ui/minimap-timers.js:263`).
8. **Projektion:** globaler Marker `xPx=client.x+rect.x+anchor.x*rect.width`, analog y. Overlay-CSS `(xPx-origin.x)/origin.scale`. Ursprung aus Tauri `innerPosition`, Skalierung bevorzugt `window.devicePixelRatio`, sonst `scaleFactor`; Seq-Guard und Resize/Move/Scale/Visibility-Events. `ui/minimap-timers.js:173-174,229-232`; `ui/overlay.js:735-752,873-899`.
9. **Overlayfläche ist ganzer Zielmonitor**, nicht Client und nicht Hauptfenster. `target_monitor_bounds` nutzt LoL-Monitor, sonst Primärmonitor; `show_overlay` setzt physische Position und Größe. `src-tauri/src/overlay_window.rs:44-64,92-111`. Deshalb Monitor- und Clientursprung nicht gleichsetzen; Mehrmonitorursprung kann negativ sein.
10. **Native Ausgabe:** global physische Koordinaten werden auf Swapchain-Ausgabemaße transformiert; keine CSS-Skalierung weiterreichen (`native-overlay/src/model.h:187-190`). Aktueller nativer Renderer zeichnet Text y-abwärts ab Marker-y, Browser zentriert vertikal: sichtbare Parität ist damit nicht bewiesen (`native-overlay/src/game_hook.cpp:179-182`; `ui/overlay.html:304-305`).

### Bereits geteilt mit Jungle — wichtiger Konflikt

`ui/jungle-tracker.js:20` nutzt denselben `minimapCalibration_v1`; `mergeCalibration` erhält Anker nur bei praktisch unverändertem Rahmen, sonst werden sie geleert (`:835-850`). Heatmap hat eigene physisch→CSS-Transformation (`:402-408`). Backend liest identischen Schlüssel/Storage, aber für **Map11/RIFT/CLASSIC** und nur bestätigten gespeicherten Rahmen (`src-tauri/src/jungle_tracker.rs:592-605,670-708`). Kein Built-in-Map12-Fallback dort.

Zusätzlich gibt es eine **Kandidatenformel**, nicht automatisch bestätigte Timergeometrie: `side=round_ties_even(height*(0.1651+0.0739*max(scale,0.37)))`, Default1.3, unten links/rechts (`src-tauri/src/jungle_capture.rs:17-20,65-101`). Kantenerkennung liefert bei fehlenden Belegen Kandidat mit confidence0 (`:111-117`). WGC-Kalibrier-Command ist aktuell nur klassische Rift-Partie, liefert Vorschlag und speichert nicht (`src-tauri/src/jungle_tracker.rs:324-329,350-421,729-773`). **Nicht** als belegte allgemeine ARAM-Formel übernehmen.

### Vorschlag: eigenes gemeinsames Modul, keine zweite Geometriekonvention

**Geometrie-Integrationsticket besitzt allein** neues klassisches `ui/minimap-geometry.js`, den Cutover in `ui/minimap-timers.js:104-133,229-232`, `ui/jungle-tracker.js:402-408,823-850`, `ui/main.js:6406-6412`, Bootlisten `ui/storage.js:9-12` und `scripts/build-standalone.mjs:28-32,184,191`. Keine ES-Module; Ladereihenfolge vor Timer/Jungle in main und overlay. Aktuelle Reihenfolge: `ui/storage.js:9-12`; explizite Standalone-Listen dürfen nicht vergessen werden.

**Vorgeschlagener API-Vertrag** (kein bestehender Code): `window.MinimapGeometry` mit `layoutKey(live)`, `validateReference(value,live)`, `resolveReference(live,calibrations)`, `pointToScreen(client,rect,anchor)`, `pointToCss(screenPoint,origin)`, `rectToCss(client,rect,origin)`, `mergeCalibration(previous,proposal)`. Rückgabe null bei fehlender/inkonsistenter Evidenz. Rect/Anchor-/Storage-Schema und Built-in-Messung unverändert übernehmen; `targets`, Timerquellen und Respawn-Regeln bleiben Featurecode. `mergeCalibration` muss jetzige Ankerlösch-/20-Einträge-Semantik erhalten. Alle bisherigen Aufrufer migrieren, alte Geometrie-Exports/duplizierte Rechnungen entfernen. Backend-Jungle-Layoutparser wird nicht blind mit JS zusammengelegt; gemeinsame Testvektoren sichern gleiche Schlüssel/Bounds ab. `jungle_map.rs` bleibt unverändert: seine Scoutr-Graphkoordinaten und Reihenfolge sind Estimatorvertrag (`src-tauri/src/jungle_map.rs:1-13`).

**Abgrenzung:** Eigene Geometry-Komponente löst keine Inhibitor-Position oder Relikt-Erkennung von selbst. Map11-Inhibitoranker benötigen vermessene/autoritative Kartenkoordinaten oder bestätigte Nutzeranker; Map12/14 müssen separat belegt werden. OP.GG-280px-Labelposition ist keine bewiesene Weltposition.

## 3. Tests, Manifest und Preview-Fixtures

### Vorhandene, hier nicht ausgeführte Tests

- `ui/tests/minimap-timers.test.mjs:26-36`: KIWI-Inhibitor time540 bei gameTime600 →240s und physische Position2256/1326. `:60-68`: andere Seite/MinimapScale/Clientbreite übernehmen Kalibrierung nicht. `:70-79`: future/NaN/ungültige Inhib-ID erzeugen keine automatische Zeile. `:50-58`: Master/Hold/hidden/stale/fehlendes HUD fail-closed. `:94-115`: Objective-Queue/Terrain/History-Schutz; seitliche Zeitachse bleibt kompatibel.
- `tests/preview/minimap-timers.spec.js:3-11`: Settings öffnet/schließt Move-Modus. `:57-81`: neues HUD-Profil, Rahmen speichern, Inhibitoranker per echtem Pointer-Klick setzen, `4:00` am gesetzten Punkt, Flip entfernt Badge. Setup injiziert eigenen KIWI-Live-Snapshot statt fertiger Timerfixture, 250-ms-Refresh (`:13-28`).
- Rust: `src-tauri/src/live_client.rs:590-633` prüft Eventzeit-Filter, mehrdeutige Spielernamen und vollständige GameStart-Historie. Native Bridge schützt alte Bindings/ungültige Marker (`src-tauri/src/native_overlay_bridge.rs:724-758`).
- **Ergänzungsbedarf [INFERENCE]:** sechs Map11-Lanes, zwei Center-IDs Map12, Alias-ID-Normalisierung, erneute Zerstörung gleicher Lane, abgelaufene300s/250s nach Fachentscheidung, negative Monitorursprünge und DPI1/1.25/1.5/2, gleiche physische Lage Browser/native, GameTime-Rücklauf und stale/foreground/Resize während aktiver Timer. Vorhandene oben genannte Fälle ersetzen diese Matrix nicht.

### Preview und Standalone

- `tools/preview/fixtures.js:606-609` enthält `ingame-augment-choice`, **Arena Map30**. Minimap-Test ersetzt ihn zur Laufzeit durch Map12/KIWI (`tests/preview/minimap-timers.spec.js:15-25`). Nicht als ARAM-Testfixture ausgeben.
- `ingame-jungler` liefert Map11-HUD, Jungle-Geometrie und eigene Snapshots (`tools/preview/fixtures.js:472-475,595-599`). Kein Nachweis automatischer Inhibitoranker.
- Standalone erzeugt getrennten Live-Payload mit HUD und `InhibKilled/Barracks_T1_C1` (`tools/standalone/backend.js:509-519`). Native publish ist in Preview und Standalone nur Mock/no-op (`tools/preview/mock-bootstrap.js:324`; `tools/standalone/backend.js:368`); das ist **kein** nativer Rendernachweis.
- Manifest `tests/preview/interaction-manifest.js:3`: `minimap-mode` count1; `:29`: bestehende Overlay-Settings inkl. Timer-Toggle; `:30`: Jungle-Kalibrierung. Hauptscan erfasst ausschließlich initiales Dashboard (`tests/preview/interaction-contract.spec.js:21-50`), nicht dynamische In-Overlay-Tools. Neue Bedienelemente dort brauchen gezielte Overlay-Tests, neue Main-Controls zusätzlich Manifestklassifikation; bestehende Einträge nicht kappen.
- Neue Geometrie-/Featuredateien müssen sowohl die Runtime-Bootliste als auch Standalone-Inventar/Chains erreichen (`ui/storage.js:9-12`; `scripts/build-standalone.mjs:28-32,184,191`). Generierte HTML-Dateien nicht von Hand editieren (`scripts/build-standalone.mjs:1-10`).

## 4. Konfliktliste / Integrationsbesitz

Alle hier genannten Änderungsflächen sind **Vorschläge**, keine bereits geänderten Dateien.

| Gemeinsame Datei/Bereich | Warum betroffen | Einziger vorgeschlagener Besitzer |
|---|---|---|
| `ui/minimap-timers.js:12-65,87-133,154-180,229-232` | Timerdaten/Ziele/Inhibitoranker und Geometrie-Cutover; kollidiert direkt mit Heal | gemeinsames Minimap-Integrations-Ticket nach separaten Fachmodulen |
| `ui/overlay.js:394-396,682-686,712-713,735-752,903-923` | Quelle, Frische, Origin, native Veröffentlichung | Overlay-Integration, nicht zwei Featureworker |
| `ui/overlay.html:303-325,334-340` | Layer/CSS/Tooltip-/Offset-Anpassung | Overlay-Integration |
| `ui/main.js:6348,6374-6389,6406-6412,6577-6583` | Tool-Einstieg, Geometry-Aufrufer, ggf. unabhängige Schalter | Settings-/Overlay-Integration |
| `ui/index.html:881-882` | Timerkarte/Toolcopy, ggf. eigener Inhibitor-Schalter | Settings-/Overlay-Integration |
| `ui/i18n.js:1120-1158` | gemeinsame Toolcopy/Source-/Positionslabels | i18n-Integration in en/de/es/ko |
| `ui/shared.js:968-982,1020-1025` | nur falls getrennte Schalter/Hold-Regeln beschlossen | Settings-Integration |
| `ui/storage.js:9-12`, `scripts/build-standalone.mjs:28-32,184,191` | neues klassisches Modul laden | Geometry-/Boot-Integration |
| `ui/jungle-tracker.js:402-408,823-850` | gemeinsame Projektion/Ankererhalt | Geometry-Integration; Estimator unangetastet |
| `src-tauri/src/live_client.rs:265-338` | nur falls Backend-ID-Normalisierung oder neue gemeinsame Evidenz beschlossen | Live-Vertragsintegration |
| `src-tauri/src/main.rs:429-437`, `ui/tauri-types.d.ts:99-107,252-279`, `README.md:262,388` | nur bei neuen Commands/Payloads; README-live fehlt aktuell timerHistoryComplete/evidenceBinding gegenüber Runtime | Command-/Typintegration |
| `src-tauri/src/native_overlay_bridge.rs:99-143,348-367`, `native-overlay/src/model.h:249-267` | wenn Heal neue Source-Enum braucht; Inhibitor benötigt keine neue Source | Native-Vertragsintegration |
| `tests/preview/interaction-manifest.js:3,29-30`, `tools/preview/fixtures.js:595-609`, `tools/preview/mock-bootstrap.js:324-351`, `tools/standalone/backend.js:368-384,509-519` | Controls/Fixtures/Mocksame-shape | Test-/Preview-Integration |

`settings.rs`/`state.rs` müssen für reine Inhibitoranker/Rendering **nicht** geändert werden; vorhandene Master-/Runtime-Verträge erhalten (`src-tauri/src/settings.rs:11-48`; `src-tauri/src/state.rs:34-37,297-321`). Neue State-Felder nur durch ausdrücklich eigenes Backendticket, nicht vorsorglich.

## 5. Clean Cutover / Erhalten

**Vorschlag:** gemeinsame Geometrie aus Timer/Jungle extrahieren und jeden Aufrufer migrieren; keine Alias-Exports alter Geometry-API behalten. Inhibitor-Regeln in eigenes `ui/inhibitor-timers.js` auslagern, welches kanonische Ziele und gemeinsame Timerdaten liefert. Bestehenden Seitentimer als Konsument erhalten, keine zweite300s-Rechnung daneben. Manuelle Camp-Timer/Reliktpfad nur nach Feature1-Cutover entfernen, nicht pauschal die ganze Minimapsteuerung löschen. Grundlage bestehender gemeinsamer Konsumenten: `ui/overlay.js:394-396`; `ui/minimap-timers.js:163-169`.

Erhalten: `minimapCalibration_v1`-Keys/-Werte einschließlich Nutzeranker, Kontexttrennung und vorhandene Messung; Master/Hold und Frischegrenzen; EventTime/GameTime statt receipt wallclock; click-through im Normalmodus; sitzungsgebundene Live-ID; Dragon-/Baron-/Death-Zeitachsenverhalten. Quellen der Verträge: `ui/minimap-timers.js:12-65,104-180`; `ui/overlay.js:903-923`; `ui/overlay.html:303-306`.

## 6. Risiken und Vergleich zur Fremd-App

Abgleich mit inzwischen vorliegender `spec-inhib.md:7-26,87-160`: gleiche Empfehlung — OP.GG für Position/Stil, bestehende Riot-Live-Eventquelle und EventTime/GameTime behalten. Die Spec trennt 250s-ARAM-Beobachtung ausdrücklich von einer bestätigten heutigen Riot-Regel; das bleibt unten offene Entscheidung. Deren 280er-Labelkoordinaten sind **Labelcenter/oberer Textrand**, keine bewiesenen Objektzentren. Die in dieser Ist-Datei vorgeschlagene getrennte Geometry-/Fachmodell-/Integrationsaufteilung bleibt damit kompatibel. Kein stilles Übernehmen von OP.GGs Empfangswanduhr oder Erstlade-Guard.

**Aktuell bestätigte Abweichung:** OP.GG akzeptiert andere Inhibitor-Roh-IDs und nutzt 300s für CLASSIC, aber250s bei ARAM/KIWI. Quelle extern: `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/readable/assets/react/LoL.c4a25cd8.bundle.js:4996-5021`. Aliase `Inhib_TOrder_L2_P1_2669080337`, `L1_2786523670`, `L0_2971077479`; Chaos `L2_2351107073`, `L1_1931666598`, `L0_2116220407`; zusätzliche Map-Varianten Center `2432143522`/`196971597`. Bestehende Companion-Barracks-RegEx passt darauf nicht (`ui/minimap-timers.js:22`). **Offen:** welche IDs liefert der aktuelle Riot-Endpunkt je Map tatsächlich? Fremd-App-Akzeptanz ist kein eigener Riot-Live-Beleg.

OP.GG startet anhand Empfangswanduhr (`LoL.c4a25cd8.bundle.js:5000-5003`); Companion nutzt korrekt vorhandene Eventzeit, was bei Replay/Reconnect erhalten bleiben soll. OP.GG-Container280px/CSS-Labelpositionen (`:4917-4926`) plus Zoomformel MinimapScale/Clienthöhe und Flip (`:5034-5059`) sind Vergleichsevidenz, keine bestätigte Companion-Geometrie. Kein GlobalScale dort. Layout darf nicht blind auf heutige nichtquadratische381×383-Referenz übertragen werden.

Weitere Risiken: identische Lane mit verschiedenen Rohalias-IDs kann doppelte Marker erzeugen (Dedupe nach Roh-ID `ui/minimap-timers.js:24`); bestätigte Kalibrierung ohne Anker kann Built-in-Anker absichtlich verdrängen (`:124`); Jungle-Rahmenwechsel löscht Anker (`ui/jungle-tracker.js:835-850`); Config-Änderung wird durch5s-Cache zeitverzögert sichtbar (`src-tauri/src/game_config.rs:26-28`). Backend neue Locks kurz halten, nie über await, emittieren nach Snapshot/Lockfreigabe (`CLAUDE.md:109-113`). Kein Umbau von `win_overlay.rs` zu fachlichem Modul (`CLAUDE.md:141-143`).

## 7. Ticketentwurf-Skizzen und offene Fragen

Dies sind drei **Skizzen**, keine final freigegebenen Implementierungstickets; Endfassung beim Orchestrator.

### G-01 Gemeinsame Geometrie (Prerequisite beider Features)

Besitz ausschließlich: neues `ui/minimap-geometry.js`, `ui/minimap-timers.js` Geometriebereiche104-133/229-232, `ui/jungle-tracker.js`402-408/823-850, `ui/main.js`6406-6412, `ui/storage.js`9-12, `scripts/build-standalone.mjs`28-32/184/191, neue `ui/tests/minimap-geometry.test.mjs`, bestehende Geometry-Consumer-Tests. API/Schema siehe §Geometrie. Akzeptanz: (1) alte gespeicherte Keys/Rechtecke/Anker bleiben wirksam; (2) gleiche Punkte erhalten bei DPI1/1.25/1.5/2 und negativem Monitorursprung gleiche physische Lage; (3) unbekannter Kontext liefert null; (4) beide Features/Jungle verwenden denselben Transform; (5) Boot und Standalone laden ohne Shims. Nicht-Ziel: neue Capture-/Timerregeln oder Junglegraph-Änderung.

### I-01 Inhibitor-Fachmodell

Besitz ausschließlich: neues `ui/inhibitor-timers.js`, neue `ui/tests/inhibitor-timers.test.mjs`; spätere Integration separat. Eingabe bestehender Live-Eventvertrag, Ausgabe kanonischer `{id,anchorKey,source:'live',kind:'inhibitor',expiresAtGameTime,remainingSeconds}`; Dauer-/ID-Matrix vor Umsetzung durch Orchestrator aus Quellen entscheiden. Akzeptanz: (1) ein Countdown je kanonischer Team/Lane; (2) späteste gültige beobachtete Zerstörung gewinnt; (3) kein fehlendes/future/invalid Event erzeugt Timer; (4) Ende blendet aus; (5) unsupported Map/Mode liefert leer; (6) getrennte Map11/12-Namens-/Dauertests. Nicht-Ziele: Bildaufnahme, manuelle Inhibitorstarts, Map14 ohne Evidenz.

### I-02 Integrations-/Paritätsticket

Einziger Besitzer aller gemeinsamen Dateien aus §4, plus `ui/tests/minimap-timers.test.mjs`, `tests/preview/minimap-timers.spec.js`, `CHANGELOG.md`, ggf. `README.md`. Entfernt alte Inhibitor-RegEx/300s-Doppelzuständigkeit nach Cutover; erhält eine Zeitquelle für Achse+Minimap; verantwortet autoritative Anker/über-Inhibitor-Offset und Browser/native-Parität. Akzeptanz: (1) sechs SR-/zwei Bridge-Marker korrekt; (2) kein unbekanntes Layout wird geraten; (3) Master/Hold/session/stale/resize entfernen sofort; (4) gleiche Live-Fixture Preview/Standalone; (5) alle neuen Touchpoints klassifiziert; (6) keine Regression Dragon/Baron/Death/manuelle Camps. Nicht-Ziel: Fullscreen-Renderer-Hook ändern; nötigen Offsetvertrag mit dessen Integrator abstimmen.

**Gezielte erlaubte Checks für Implementer, hier nicht ausgeführt:** `node --test ui/tests/minimap-timers.test.mjs ui/tests/jungle-tracker.test.mjs` plus neue Fach-/Geometry-Tests; `npm run test:ui -- tests/preview/minimap-timers.spec.js`; nach aller Integration projektweites `npm run verify`. Bei Backendänderung cargo check/fmt-check/clippy/tests gemäß `CLAUDE.md:31-47`, Toolchain des konkreten Ordners beachten. Keine League-Starts, keine GitHub-Pushes; native Vollbildtests nur gemäß D-65 im eigenen Harness.

**Offene Entscheidungen an Orchestrator:**
1. Soll Timer-Hold weiterhin mit seitlicher Zeitachse gekoppelt bleiben oder werden Inhib-/Heal-Anzeigen eigene Schalter/Hold-Gruppen? Der Ist ist gekoppelt; kein stilles Umdeuten auf always-on.
2. Ist ARAM/KIWI250s autoritativ bestätigt oder nur OP.GG-Implementierung? Vor Ticketfreigabe Dauer/Mode-Matrix entscheiden.
3. Welche realen Riot-ID-Aliase sind heute zu unterstützen; welches Mapping für Map14 ist belegt? Keine guessed alias-Normalisierung.
4. Sind OP.GG-Labelanker/Offset als UX-Ziel zu übernehmen oder physische eigene Inhibitoranker zu messen? Browser/native-y-Anker müssen dabei vereinheitlicht werden.
5. Geometrie-Schema bewusst patch-/modeunabhängig lassen oder spätere Variante als getrennten Vertrag versionieren? Aktuellen Key nicht ohne Migration verändern.

