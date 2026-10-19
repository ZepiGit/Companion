# Companion-Ist — Feature 1: automatische ARAM-Heal-Relic-Timer

Stand: 2026-10-16. Read-only-Kartierung des aktuellen Arbeitsbaums; keine Codeänderungen, keine Checks ausgeführt. Quellen repo-relativ. **Beobachtung** = gelesener Code; **Vorschlag** = noch nicht implementierter Ticketvertrag. Gemeinsame Koordinaten-/Kalibrierungsanalyse: [ist-inhib.md §Geometrie](ist-inhib.md#geometrie). Template/Regeln: `docs/research/overlays/2026-10-16/README.md:73-83`; `CLAUDE.md:7-19,107-122,158-197`.

## 1. Ist-Stand bestätigt

Unabhängige reine Suchbestätigung durch `flash-scout` **ConfirmTimerPremises**: `ui/minimap-timers.js:97-101,147-152` bestätigt vier manuelle Map12-Reliktziele und frei eingegebene Dauer; `ui/tests/minimap-timers.test.mjs:38-47` bestätigt den manuellen Session-Test. Keine Abweichung von der Auftragshypothese; die Details zu Source-/Map-Gates unten präzisieren sie. Die ersten zwei Suchläufe wurden bei einem Providerfehler abgebrochen; die genannte Nachbestätigung wurde vollständig geliefert.

- `heal:1..4` existieren auf Map12 bei Rohmodus `ARAM|KIWI`; jedes Ziel ist `kind:'heal',manual:true,point:null`. Keine Ziele für Map14. `ui/minimap-timers.js:96-102`.
- Ein Timer startet ausschließlich durch Klick auf `#minimap-start` oder einen manuellen Zielmarker im eigenen Move-Modus. Dauer kommt aus freiem Nutzereingabefeld, integer1..3600; es gibt **keine fest eingebaute Heal-Respawn-Dauer**. `ui/minimap-timers.js:199-218,241-244,259-262`; Controller `:147-153`.
- Anzeige ist ausdrücklich manuell: `source:'manual'`, Textpräfix `M `, Tooltip `minimap.manual`, Warnfarbrand. Sitzungsgebunden, nicht als Countdown persistiert. `ui/minimap-timers.js:137-153,166-179,316-319`; `ui/overlay.html:304-306`.
- Live-API kann das aktuell nicht automatisch starten: Backend übernimmt nur `DragonKill|BaronKill|InhibKilled`; keine Reliktverbrauchs-/Respawn-Evidenz im weitergereichten Eventvertrag. Kommentar verbietet Ableitung aus CS/Heilung/Fog. `src-tauri/src/live_client.rs:265-305`; `ui/minimap-timers.js:1-2,20-21`.
- Kalibrierte Reliktanker kommen nur aus Nutzerkalibrierung oder einem einzigen gemessenen Map12-HUD-Profil. Physische Bounds und HUD-Config sind bereits im `live`-Event. `ui/minimap-timers.js:104-133`; `src-tauri/src/live_client.rs:187-228,328-338`.
- Minimap hängt derzeit am gemeinsamen Timer-Schalter und dessen Hold (Default Tab), nicht an eigenem Heal-Schalter. `ui/overlay.js:903-910`; `ui/shared.js:968-982,1020-1025`.

## 2. Betroffene Dateien, Datenverträge und UI

### Aktuelle Start-/Renderkette

Hauptfenster `#minimap-mode` ruft die gemeinsame Move-Aktion auf (`ui/main.js:6374,6387-6389`, Markup `ui/index.html:881-882`). Command `set_overlay_move_mode(enable)` schaltet Interaktivität und emittiert `move-mode:{on}` (`src-tauri/src/main.rs:54-72`, Registrierung `:436`). Overlay setzt `moving`, Kalibrierwerkzeug wird sichtbar (`ui/overlay.js:186-216`; `ui/minimap-timers.js:294-310`). Klick `startTarget(id)` ruft `controller.start(id,seconds,calibrations)` auf. Marker im normalen Spiel sind nicht anklickbar (`ui/minimap-timers.js:241-244,259-262`; `ui/overlay.html:303-306`).

`global-key:{key,down}` setzt nur gehaltene Tasten für Sichtbarkeit; kein Heal-Start per Hotkey. `ui/overlay.js:149-169`. `hold_keys` verwendet lesendes GetAsyncKeyState, 30ms aktiv/250ms idle, emittiert nur Flanken; keine Eingabeautomation. `src-tauri/src/hold_keys.rs:1-24,155-170`; Registrierung `src-tauri/src/main.rs:437,560`.

`MinimapTimers.create()` besitzt `observe`, `start`, `frame`, `clearManual`. `observe` braucht positives sicheres `gameId`, nichtleeren `sessionKey`, gültige Spielzeit und `inGame:true`; ungültig/neue Sitzung/rückläufige Spieluhr leert manuelle Daten. `fresh()` prüft monotones Empfangsalter **und** Unix-Beobachtungsalter <1200ms, keine Zukunft. `frame` prüft enabled/hold/visible und gültige Referenz; Marker laufen gegen `live.gameTime`, nicht wallclock. `ui/minimap-timers.js:135-180`. Overlay setzt je Live-Eingang zusätzlichen Hide-Deadline und beobachtet auch bei unsichtbarem Dokument (`ui/overlay.js:682-705`).

### Events / Commands / Typen

Bestehendes `live` wird in `src-tauri/src/live_client.rs:199-229` emittiert; typisiert `ui/tauri-types.d.ts:252-279`. Für Heal relevant:

```text
{inGame:true,gameTime,gameMode,mode,queueId,mapId,mapTerrain,
 gameId,sessionKey,gamePatch,contextGeneration,observedAtUnixMs,
 hud:{gameClientRectPx:{x,y,width,height},gameForeground,
      flipMinimap,minimapScaleMilli,globalScaleMilli}|null,
 events:[{id,name,time,dragon,inhib,killerTeam}],evidenceBinding,...}
```

Bei Ende `{inGame:false}` (`src-tauri/src/live_client.rs:243-253`). Context-Fallback ist an echte Game-ID gebunden, kein synthetischer Match-ID-Ersatz (`:353-402`). Normaler Live-Takt1s (`src-tauri/src/game_watcher.rs:823-830`), gestartet `:1796-1798`.

Frontend-Marker `{id,xPx,yPx,kind:'heal',source:'manual',text,remainingSeconds,expiresAtGameTime}` (`ui/minimap-timers.js:175-179`). Nativer Transport `publish_native_overlay_minimap({frame:{evidenceBinding,markers}})` über `ui/overlay.js:912-923`, Command `src-tauri/src/native_overlay_bridge.rs:348-367`, Registrierung `src-tauri/src/main.rs:434`. Aktuelle Source-Enum **nur manual/live**, keine `capture`-Quelle. Native Markervertrag und Grenzen: `src-tauri/src/native_overlay_bridge.rs:99-143`; TypeScript `ui/tauri-types.d.ts:99-107`; C++-Whitelist `native-overlay/src/model.h:249-267`. Eine automatische Bildschirmquelle darf nicht bloß als `live` ausgegeben werden; bei neuem Source-Wert sind alle drei Grenzen gemeinsam zu ändern.

### Settings, i18n, CSS

- `minimapCalibration_v1`: `{[layoutKey]:{rect:{x,y,width,height},anchors:{'heal:1'..'heal:4':{x,y},...}}}`; `minimapDuration_v1`: letzte manuelle Dauer, kein Quellenbeleg. `ui/minimap-timers.js:186-187,234-244`.
- `timers_v1`: Default an; `overlayHold_v1.timers:{mode,key}`: Default hold/Tab; `overlayPanelPos_v1` nur seitliche Panels. `ui/shared.js:968-982,1020-1025`; `ui/overlay.js:47-57,903-910`.
- `Settings/OverlayPos` hat keine Heal-Felder, sondern Master/Loadscreen/historische Positionen (`src-tauri/src/settings.rs:11-48`). Keine parallele Runtime-Wahrheit in Settings und AppState etablieren (`CLAUDE.md:107-122`).
- Bestehende Keys en/de/es/ko: `minimap.open,title,help,target,duration,x,y,width,height,save,anchor,start,clear,finish,frame,resize,ready,needCalibration,needGame,saved,invalid,pickAnchor,startMissing,manual,observed,blue,red,inhibitor,heal` sowie weitere Jungle-/Objective-Namen (`ui/i18n.js:1120-1158`). `minimap.help` erklärt explizit manuelle Reliktstarts; bei Automatik muss dieser Text geändert werden, nicht nur intern Timerquelle austauschen.
- CSS und Container `ui/overlay.html:303-325,334-340`: `#minimap-timers`, `.minimap-timer` zentriert, `[data-source=manual]` mit Warnfarbrand; Tool340px linksoben, kalibrierbarer Rahmen und Zielmarker. Zusätzliche Auto-Status-/Opt-in-Texte brauchen neue eigene i18n-Keys in **allen en/de/es/ko**, Vorgabe `CLAUDE.md:176-179`.

### Mode-Gates — nicht vermischen

| Bereich | Heutiges Gate | Quelle |
|---|---|---|
| Heal-Zielauswahl/manual start | Map12 + Rohmodus ARAM oder KIWI; kein Queue-/Terrain-Test in targets/start selbst | `ui/minimap-timers.js:96-102,147-153` |
| Layout | nur Map11/12, Terrain muss String sein, HUD-Felder vollständig | `ui/minimap-timers.js:104-110` |
| Automatische Objectives | Default-Terrain und Map12 + ARAM/KIWI + Queues450/720/2400/3270 | `ui/minimap-timers.js:15-17,163` |
| Normalisierter Modus |450/720 ARAM;2400/3270 MAYHEM;KIWI MAYHEM; unbekannte Queue UNKNOWN | `src-tauri/src/game_context.rs:5-43` |
| Screenshot-Jungle-Worker | ausschließlich RIFT, Map11, CLASSIC | `src-tauri/src/jungle_tracker.rs:592-605,729-739` |

**Konsequenz [INFERENCE]:** neue Heal-Automatik braucht eigenes belegtes Modus-/Map-/Terrain-/Queue-Gate; Ziele allein erlauben noch keine automatische Quelle. Map14 kann nicht durch Alias zu12 eingeschaltet werden.

## Bildaufnahme und Wiederverwendung

**Vorhanden:** `augment_capture::Capture` startet WGC des verifizierten League-Fensters und liefert jüngste ROI als BGRA in wiederverwendbaren Vec. Fensterprüfung Klasse/Titel/Prozesspfad, Client vs DWM-Rahmen und Vordergrund sind vorhanden (`src-tauri/src/augment_capture.rs:99-176,210-216,276-307`). Kein Lesen von Spielspeicher; Prozessquery nur zur Pfadprüfung (`:108-132`).

`jungle_capture.rs` nimmt nur Rechtecke/BGRA entgegen, **macht selbst keine Aufnahme**. `capture_roi(frame,client,minimap)` transformiert clientrelative Kalibrierung in Capture-Pixel und verwirft außerhalb liegende ROI (`src-tauri/src/jungle_capture.rs:1-8,40-63`). Kandidatenformel/Kantenkalibrierung siehe gemeinsame §Geometrie; diese ist Vorschlag, kein bestätigter ARAM-Rahmen (`:65-117`).

Runtime-Jungle besitzt `View{window,geometry,roi,capture,pixels}` und startet mit kalibrierter Minimap. Vor jeder Detektion prüft er Generation/Vordergrund; nur frisches Bild wird ausgewertet (`src-tauri/src/jungle_tracker.rs:1296-1320,1507-1545`). **Nicht direkt für ARAM aktivierbar:** Vorbereitung verlangt RIFT/Map11/CLASSIC sowie eindeutigen gegnerischen Jungler/5er-Roster; auch Kalibrier-Command ist Rift-gebunden (`:592-605,625-648,729-739`).

`jungle_vision` ist Champion-Erkennung: BGRA + öffentliche Champion-PNGs, Rotringmaske und Template-Zuordnung; keine Reliktzustandsmaschine. `src-tauri/src/jungle_vision.rs:1-7,418-438,607-635,732-751`. Die neue Aufgabe ist **nicht** durch Austausch eines Championnamens gelöst.

**Vorschlag:** WGC-/ROI-Primitiven und bestätigte gemeinsame Geometrie wiederverwenden, Relikt-Bildklassifikation/Zustandsautomat als eigenes Modul. Kein ARAM-Umbau im Jungle-Estimator und keine Abhängigkeit von dessen Opt-in/Roster. Neue Erkennung darf nur sichtbare Bildübergänge belegen; aus fehlendem Icon/verdeckt/Fog/Healing allein entsteht kein Verbrauchszeitpunkt. Die tatsächlich detektierbare Reliktgrafik, Übergänge und Dauer müssen die parallele Fremd-App-Spec/autoritative Quelle bzw. freigegebene Aufnahmen liefern; hier ist kein Bilddetektor als vorhanden behauptet.

Sicherheit: D-04 verbietet erfundene Relikttimer, D-55 erlaubt sichtbare Kartenaufnahme für Augments, D-65 öffnet nur native **Ausgabe**, keine neuen verborgenen Datenquellen (`docs/DECISIONS.md:33-36,284-293,499-509`). Orchestrator muss Sichtaufnahme-Opt-in/Geltungsbereich für Relikte explizit festlegen; kein Vanguard-Bypass, kein Spielstart durch Implementer.

## 3. Tests, Preview, Standalone und Manifest

**Vorhanden, hier nicht ausgeführt:** `ui/tests/minimap-timers.test.mjs:38-47` startet heal1 manuell90s, prüft source/manual und Löschung bei Matchwechsel; `:50-58` Master/Hold/hidden/1201ms/HUD-null; `:60-68` Kalibrierung getrennt nach Scale/Seite/Größe. `tests/preview/minimap-timers.spec.js:31-55` startet über echte UI, erwartet `M 1:30`, pointer-events:none, Hold X, Master-Aus und neue Sitzung. `:57-81` prüft Rahmen-/Ankerkalibrierung anhand Inhibitor; für alle vier Reliktanker noch keine entsprechende Matrix.

Preview-Setup ersetzt `ingame-augment-choice` (tatsächlich Arena Map30 in `tools/preview/fixtures.js:606-609`) durch lokalen Map12/KIWI-Snapshot und refresht alle250ms (`tests/preview/minimap-timers.spec.js:13-28`). Das beweist keine automatische Erkennung. `ingame-jungler` hat Map11-HUD (`tools/preview/fixtures.js:595-599`), nicht Relikte. Neue Automatik braucht getrennte deterministische Fixture mit Quellenzuständen statt Überschreiben eines Arena-Szenarios.

Native Veröffentlichung ist in beiden Mocks nur no-op: `tools/preview/mock-bootstrap.js:324`; `tools/standalone/backend.js:368`. Standalone-Live hat HUD und InhibKilled, keine Reliktbeobachtung (`tools/standalone/backend.js:509-519`). Neue Backend-Snapshots/Commands müssen Preview und Standalone same-shape pflegen; Mock-Daten nie Produkt-Fallback.

Manifest `tests/preview/interaction-manifest.js:3` klassifiziert nur Main-Button minimap-mode; `:29` enthält Timer-Toggle/Hold, `:30` Jungle-Kalibrierung. Dashboard-Scan erfasst nicht dynamische Overlay-Tools (`tests/preview/interaction-contract.spec.js:21-50`). Neue Main-Opt-ins separat klassifizieren, dynamische Toolcontrols durch gezielte Overlay-Tests abdecken; bestehende Tests nicht als nun automatisch umetikettieren.

## 4. Gemeinsame Dateien / Konfliktliste

**Vorschlag:** Featureworker implementiert nur neue fachliche Module; genau ein Integrationsticket besitzt alle folgenden gemeinsamen Stellen. Vollständiger gemeinsamer Geometry-Cutover in [ist-inhib.md §Geometrie](ist-inhib.md#geometrie).

| Datei/Bereich | Integrationsgrund |
|---|---|
| `ui/minimap-timers.js:96-102,135-180,199-218,241-244,259-262` | manual heal entfernen, automatische Quelle einbinden, Dauer-/Startcontrols nur für verbleibende manuelle Ziele |
| `ui/overlay.js:682-686,712-713,903-923` | neue Quellenbeobachtung/Frische und native Source-Veröffentlichung; kollidiert mit Inhib |
| `ui/overlay.html:303-325,334-340` | Quellendarstellung/Tool und Layer |
| `ui/main.js:6348,6374-6413,6577-6583`, `ui/index.html:881-882` | Toolcopy, ggf. eigenes Capture-Opt-in; gemeinsames Overlay-Settings-Ticket |
| `ui/i18n.js:1120-1158` | manuelle Relikthilfe ersetzen, automatische Quelle/Fehler/Opt-in in en/de/es/ko |
| `ui/storage.js:9-12`, `scripts/build-standalone.mjs:28-32,184,191` | neue klassische Feature-/Geometry-Dateien laden |
| `ui/jungle-tracker.js:402-408,823-850` | Geometry-Cutover, keine fachliche Reliktänderung im Tracker |
| `src-tauri/src/live_client.rs:187-228,265-338` | nur wenn neue Beobachtung im bestehenden Live-Snapshot transportiert wird; sonst eigener Snapshot nach Orchestratorvertrag |
| `src-tauri/src/main.rs:429-437,558-562` | neues Backendmodul/Command/Worker nur über Integrator registrieren |
| `src-tauri/src/native_overlay_bridge.rs:99-143`, `native-overlay/src/model.h:249-267`, `ui/tauri-types.d.ts:99-107,252-279` | neue capture-Provenienz erfordert gemeinsamen beidseitigen Vertrag |
| `tests/preview/interaction-manifest.js:3,29-30`, `tools/preview/fixtures.js:595-609`, `tools/preview/mock-bootstrap.js:324-351`, `tools/standalone/backend.js:368-384,509-519` | Opt-in/Source-Fixtures/Mock-Parität |
| `README.md:262,388`, `CHANGELOG.md` | neue Commands/Events und Verhalten dokumentieren |

`settings.rs`/`state.rs` besitzen aktuell keine Heal-Konfiguration (`src-tauri/src/settings.rs:11-48`; `src-tauri/src/state.rs:159-160,229-244`). Nicht vorsorglich neue Persistenzschicht hinzufügen; Backend-Capture-Opt-in braucht explizit gewählte einzige Runtime-Quelle.

## 5. Clean Cutover und notwendiger Erhalt

**Vorschlag:** Nach vollständiger automatischer Quelle manuelle `heal:*`-Startzuständigkeit entfernen; kein versteckter manueller Fallback, der bei fehlender Bilderkennung als Automatik erscheint. Dauerfeld, `minimapDuration_v1`, Start/Clear-Mechanik bleiben für vorhandene manuelle Jungle-Camps erhalten (`ui/minimap-timers.js:94-95,147-153,186-217,241-244`). Keine pauschale Löschung des ganzen Timerwerkzeugs. Geteilte Geometrie aus beiden Consumern migrieren, keine alte Alias-API zurücklassen.

Erhalten: Kalibrierungs-Storage und vorhandene Anker, Quellenwahrheit (kein M für echte Automatik, kein live für bloße Schätzung), Master/Hold/hidden/stale-Grenzen, Sitzungs-/Spieluhr-Reset, click-through, Inhib-/Dragon-/Baron-/Death-Pfade. Bestehende Contracts: `ui/minimap-timers.js:12-65,104-180`; `ui/overlay.js:903-923`; `ui/overlay.html:303-306`.

## 6. Risiken und Fremd-App-Abgleich

Eine fertige `spec-aram-heal.md` war beim letzten Dateifund noch nicht vorhanden; deshalb kein angeblicher Vollabgleich. Die unten genannten OP.GG-Konstanten wurden direkt im lesbaren Bundle nachgesehen. Vom parallel arbeitenden RE-Analysten gemeldete Blitz-Native-Innenzustände sind hier bewusst nicht als eigene verifizierte Quelle wiederholt. Die finale Quell-/Startreferenzentscheidung bleibt beim Orchestrator.

- **Keine erkennbare Quelle ist noch kein brauchbarer Automat.** Champion-Detektor arbeitet mit Rotringen/Portraits, nicht Relikten (`src-tauri/src/jungle_vision.rs:1-7,732-751`). Sichtbare Icons können verdeckt sein; ein bloßes Verschwinden ist ohne klassifizierten Zustands-/Sichtbarkeitsvertrag kein Pickup-Beleg [INFERENCE].
- Unterschiedliche Zeitbasis beachten: manueller Ablauf gegen Spielzeit (`ui/minimap-timers.js:151,167`), Evidenzalter gegen wallclock+monoton (`:138-139`). Verdeckte/stale Frames dürfen weder Countdown starten noch dessen Beweiszeit verlängern. Backend braucht kurze Locks und Emission nach Freigabe (`CLAUDE.md:109-113`).
- Gespeichertes Layout ohne heal-Anker überschreibt die eingebaute Referenz; neuer Jungle-Rahmen löscht Anker bei geänderter Geometrie (`ui/minimap-timers.js:124`; `ui/jungle-tracker.js:835-850`). Deshalb bei neuer Geometrie Quelle invalidieren, nicht alte Bildkoordinaten weiterverwenden.
- **Bestätigte externe Konstanten, noch keine Companion-Quelle:** OP.GG listet `jungle_camp_1 red front`, `_3 red back`, `_2 blue front`, `_0 blue back`; respawn90s, firstSpawn105s vorne/150s hinten. Externe Quelle: `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/readable/assets/react/LoL.c4a25cd8.bundle.js:5447-5477`. Companion `heal:1..4` sind ausschließlich geometrische Indizes ohne red/front-Semantik (`ui/minimap-timers.js:100,132`). Mapping der IDs nicht aus gleicher Zahl herleiten.
- Kein Map14-Beleg im Companion-Gate (`ui/minimap-timers.js:97-110`). Aktuelle parallele RE-Ergebnisse zu Blitz/OP.GG dürfen nicht als Erlaubnis für interne Spielzustandsabfrage umgedeutet werden; Datenquellengrenze bleibt D-65 (`docs/DECISIONS.md:499-509`).

## 7. Ticketentwurf-Skizzen

Drei Skizzen; finale Tickets erst nach Quell-/Timingentscheidung durch Orchestrator. G-01 als gemeinsamer Vorgänger steht in `ist-inhib.md`.

### H-01 Relikt-Bildquelle und Zustandsautomat

**Exklusiver Besitzvorschlag:** neue `src-tauri/src/relic_vision.rs`, `src-tauri/src/relic_tracker.rs` und neue dedizierte Relikt-Bildfixtures/Tests; keine shared Dateien. Öffentliche Aufnahme-/ROI-Funktionen nur konsumieren. Datenvertrag vor Ticketfreigabe festlegen: pro session/gameId und layoutKey/Ziel-ID beobachteter Zustand mit echter Aufnahmezeit, Spielzeit, Quellenart und optional belegtem nextSpawnAtGameTime. Unbekannt/verdeckt ist eigener Zustand, keine implizite Zerstörung. **Nicht-Ziel:** Jungle-Estimator, Memory-Read, Eingabeautomation, Native-Hook.

Akzeptanz: (1) vier Relikte getrennt; (2) Start nur am definierten sichtbaren Übergang; (3) keine Starts aus HP/CS/Fog/unsupported/fehlender Geometrie; (4) stale/foreground-/session-/layout-Wechsel invalidieren; (5) Reconnect ohne beobachteten Übergang erfindet keinen vergangenen Pickup; (6) Timingreferenz Pickup vs Beam vs Empfang explizit getestet; (7) ARAM/Mayhem-Matrix mit erlaubten Maps/Varianten; (8) keine Bildspeicherung/Uploads im Produktpfad. Fehlende reale Bildklassifikationsbelege sind Prerequisite, kein Auftrag einen Dummy-Detektor zu liefern.

### H-02 Frontend-Reliktmodell

**Exklusiver Besitzvorschlag:** neue `ui/aram-heal-timers.js`, neue `ui/tests/aram-heal-timers.test.mjs`. Verwendet `MinimapGeometry`, konsumiert H-01-Vertrag und liefert nur eigene heal-Marker an den gemeinsamen Renderer; keine Spielevents selbst erfinden. Akzeptanz: (1) automatische Marker ohne Klick/Dauerfeld; (2) Quelle und genauigkeitsrelevanter Status unterscheidbar; (3) relative Restzeit nur aus zugelassener Quellenzeit; (4) fehlende Quelle liefert keine Zahl; (5) stabile getrennte vierIDs; (6) Reset/frische Snapshot-Reihenfolge getestet. Nicht-Ziele: eigene Geometry, Capture oder Änderungen an Inhibitor300s.

### H-03 Integration, i18n, Preview und Clean Cutover

**Einziger Besitz** gemeinsamer Flächen aus §4, bestehende `ui/tests/minimap-timers.test.mjs`, `tests/preview/minimap-timers.spec.js` und Dokumentation. Entscheidet nicht mehr selbst API/Settings: Orchestrator muss die Source-Enum (`capture` oder expliziter gleichwertiger Name), Opt-in-Storage/Runtimequelle, Snapshot-/Command-Namen und i18n-Keyliste vorher festlegen. Falls eigener Snapshot, Typ plus Subscribe-/Hydrate-Pfad beidseitig einbauen; falls im `live`, alle drei Live-Fixtures/Typen nachziehen. Neue sichtbare Keys mindestens `aramHeal.enable`, `aramHeal.captureHint`, `aramHeal.waiting`, `aramHeal.unavailable`, `aramHeal.observed`, `aramHeal.needsCalibration` als **Vorschlag** en/de/es/ko; genaue Texte vor Implementierung aus finaler UX-Spec.

Akzeptanz: (1) automatische4-Relikt-Quelle produktiv verdrahtet; (2) alte manuelle Heal-Starts und irreführende Hilfe vollständig entfernt; (3) manuelle Camps bleiben; (4) native Source-Whitelist/Typen/Preview/Standalone konsistent; (5) Master/Hold/visibility/Frische erhalten; (6) unabhängiger Capture-Opt-in und Widerruf beenden Worker; (7) neue Main-Controls im Manifest, dynamische Tools gezielt getestet; (8) vollständige Commands-/Eventdoku und Changelog. Nicht-Ziel: neue Fullscreen-Technik oder League starten.

**Gezielte Checks für Implementer, hier nicht ausgeführt:** neue Rust-Relikt-Vision/-Tracker-Tests; `node --test ui/tests/minimap-timers.test.mjs` plus neue Relikt-/Geometry-Tests; `npm run test:ui -- tests/preview/minimap-timers.spec.js`; nach kompletter Integration `npm run verify`, bei Ruständerung cargo check/fmt-check/clippy/tests entsprechend `CLAUDE.md:31-47`. Keine Bild-/Leagueaufnahme ohne explizit freigegebenen Test; kein Push.

## Offene Fragen an den Orchestrator

1. Welche erlaubte **automatische** Quelle trägt das finale Produkt? WGC belegt derzeit nur Infrastruktur, kein Relikt-Erkennungsergebnis. Blitz-Interna dürfen nicht still übernommen werden.
2. Was ist die autoritative Zeitreferenz (Pickup, sichtbarer Beam nach Pickup, GEP-Empfang)? OP.GG90s ist keine alleinige Begründung für jeden Startzeitpunkt. Initial105/150s separat von wiederholtem Respawn freigeben.
3. Welches Mapping der Companion-Anker heal1..4 zu rot/blau und vorne/hinten gilt? Erst durch Bild-/Map-Beleg festlegen.
4. ARAM450/720 und Mayhem2400/3270 beide? Welche Terrain-/Map12-Varianten; Map14 nur bei neuer Evidenz? Keine automatische Aliasbildung.
5. Eigener Capture-Opt-in und eigenes Hold oder gemeinsames timers-Hold? Der heutige Default Tab ist zu bewahren, solange nicht ausdrücklich geändert.
6. Neuer Beobachtungs-Snapshot oder Erweiterung live; wie heißen Commands/Events/Source und welche einzige Runtime-/Persistenzquelle besitzt Opt-in? Finales Integrations-Ticket muss diese Verträge vorgeben.


