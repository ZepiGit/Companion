# Companion-Ist · Feature 6 `jungle-route`

Stand: 2026-10-16 · Analyse des aktuellen Arbeitsbaums, keine Codeänderung, keine Ausführung von League oder Tests. Pfade sind relativ zur Repo-Wurzel. **Ist**, **[INFERENCE]/Vorschlag** und **offene Voraussetzung** werden getrennt. Grundlage: `BRIEF-IST.md:1-23`, Ist-Template `README.md:74-83` in diesem Ordner sowie `CLAUDE.md:95-183`.

## 1. Ist-Stand bestätigt

- Der bestehende Jungle-Tracker ist **kein Clear-Routen-Overlay**: Der Backendvertrag heißt `jungle-tracker`; er enthält Gegneridentität, Sichtung, MIA-Zustand und Wahrscheinlichkeitsframe, nicht eigene Camp-Reihenfolge (`src-tauri/src/jungle_tracker.rs:18-40,58-99`). Der Estimator beschreibt ausdrücklich einen gegnerischen 61-Knoten-Posterior (`src-tauri/src/jungle_estimator.rs:1-8,69-122`). Feature 6 muss daneben entstehen, nicht diesen Vertrag umdeuten.
- Der Tracker besitzt **kein eigenes Tauri-Fenster**: Das konfigurierte Fenster `overlay` lädt `overlay.html`, transparent, nicht fokussierbar und initial unsichtbar (`src-tauri/tauri.conf.json:25-39`). Darin leben `#jungler` und `#jungler-heatmap` (`ui/overlay.html:333-338`), initialisiert über `createPanelView`/`createHeatmapView` (`ui/overlay.js:926-964`). Die zusätzliche Hauptfenster-Statuskarte ist `#jungle-live-card` (`ui/index.html:190-196`, `ui/main.js:6399-6431`).
- Reale Geometrie und Camp-Daten existieren inzwischen an **zwei unterschiedlichen Stellen**: Scoutr-kompatible Schätzgraph-Bruchteile in `jungle_map.rs:88-199` und Riot-/CommunityDragon-Map11-Locators in `ui/minimap-timers.js:67-94`. Das ist eine wichtige Abweichung zu der alten graphify-Aussage „Jungle camp timing and coordinates unavailable“: Der Graph vom 10.10. ist nur Navigation, nicht aktueller Beleg (`graphify-out/GRAPH_REPORT.md:1,874,907`, aktueller Code wie vorstehend).
- Eigener Champion, Team und Rolle existieren in `live`; echte Smite-Daten werden dagegen bisher **nicht aus dem Live-Roster ins Event normalisiert** (`src-tauri/src/live_client.rs:134-151,199-229,564-583`). LCU-Draft-Snapshots führen belegte `spell1Id`/`spell2Id`, lokale Zelle und Positionen (`src-tauri/src/lcu_client.rs:544-617,203-242`).
- Provider-/Cache-Infrastruktur existiert, ein Jungle-Path-Datenvertrag ist im Recommendation-Schema nicht enthalten: heutige Abschnitte sind Runen, Summoner-Spells, Skills und Items (`src-tauri/src/recommendations.rs:22-33,3339-3361`). Die inzwischen gelandete `spec-jungle-route.md:58-95,124-138` belegt zwei öffentliche Routenantworten und exakte Blitz-Camp-IDs; Companion hat sie noch nicht integriert. Aus `champion_builds_tags` folgt weiterhin keine Route (`src-tauri/src/recommendations.rs:3103-3125`).

### Suchbestätigung

Separater `flash-scout`-Abgleich abgeschlossen (`IstJungleUlt.JungleSearchConfirm`): bestätigt Commands/Registrierungen und `jungleTracker_v1` (`src-tauri/src/jungle_tracker.rs:18-19,254-298,326-349`; `main.rs:453-455`), Draft-`spell1Id/spell2Id` gegenüber reduzierter Liveprojektion (`lcu_client.rs:580-591`; `live_client.rs:567-583`), fehlenden Routevertrag im Buildschema (`recommendations.rs:22-33,3349-3362`) sowie bestehende Tracker-/Minimaptests und Manifest (`ui/tests/jungle-tracker.test.mjs:40-791`; `tests/preview/interaction-manifest.js:29-30`). Keine Abweichung vom hier beschriebenen Companion-Ist gefunden. Suchtreffer belegen Code, nicht aktuelle externe Laufzeit-/APIverfügbarkeit; die neuen öffentlichen Quellen beruhen separat auf der gelandeten RE-Spec (§2.5a).

## 2. Betroffene Dateien, Verträge und wiederverwendbare Daten

### 2.1 Backend-Grenze des bestehenden Gegnersensors

| Datei/Funktion | Heutiger Vertrag; Behandlung für Feature 6 |
|---|---|
| `src-tauri/src/jungle_tracker.rs:25-49` `Config` | `enabled` (Default false), `heatmapEnabled`, `calloutsEnabled`, `lostAfterSeconds` (10..300). **Nicht** zu Routenoptionen erweitern oder umbenennen. |
| `src-tauri/src/jungle_tracker.rs:84-115` `Snapshot` | `schemaVersion:1`, `revision`, `sessionKey`, `gameTime`, `status`, `reason`, `config`, `observedAtUnixMs`, `geometry`, `jungler`, `probability`, `sighting`. Unverändert erhalten. |
| `src-tauri/src/jungle_tracker.rs:254-298,326-349` | Commands `get_jungle_tracker_snapshot`, `set_jungle_tracker_config({config})`, `detect_jungle_tracker_calibration`. Letzterer liefert **nur** `{layoutKey,rect,confidence}`; Speichern bleibt explizite Bestätigung. Registrierung `src-tauri/src/main.rs:453-455`; Typen `ui/tauri-types.d.ts:15-81,499-501,614`. |
| `src-tauri/src/jungle_tracker.rs:225-251,263-295` | Backend besitzt SQLite-AppStorage-Key `jungleTracker_v1`, schreibt über `Storage::set_owned` und emittiert erst nach Freigabe der Locks. `config_write` serialisiert Persistenz, ohne den Beobachter während SQLite zu blockieren. |
| `src-tauri/src/jungle_tracker.rs:587-643` `prepare_live` | Strikt `mode=RIFT`, `mapId=11`, `gameMode=CLASSIC`, positive Spieluhr, kein GameEnd; genau fünf Gegner und genau ein Gegner mit `position=JUNGLE`. **Nicht** als Voraussetzung der eigenen Routenempfehlung missbrauchen. |
| `src-tauri/src/jungle_tracker.rs:675-708` | Client-/HUD-Kontext und **gespeicherte** Minimap-Kalibrierung erforderlich; ansonsten `needs_calibration`. |
| `src-tauri/src/jungle_vision.rs:1-23,646-708` | Reine Pixelanalyse sichtbarer gegnerischer Minimap-Icons. Keine eigenen Camp-Kills und kein Clear-Fortschritts-Sensor. |
| `src-tauri/src/jungle_estimator.rs:69-101,130-161,229-287` | Gegner-`JunglerFacts`, Sichtung, Spiel-/Wallclock und Epoch bilden Wahrscheinlichkeiten. Nicht als beste eigene Route oder Camp-Verfügbarkeit ausgeben. |
| `src-tauri/src/jungle_objectives.rs:28-66,204-233` | Nur Drache/Baron/Herald/Grubs `{status,respawn_in}` aus Events/Uhr. **Keine** zwölf normalen Camp-Zustände. Patchabhängige Konstanten liegen bei `:43-57`; nicht als Clear-Zeiten wiederverwenden. |
| `src-tauri/src/live_client.rs:28,188-192,232-255` | Der vorhandene Live-Poll füttert/stoppt den Tracker. Feature 6 darf diesen Aufruf, Ticket-/Generation-Guard und Stop bei Spielende nicht ersetzen. |

### 2.2 Camp-IDs, Farben und Koordinaten (Map 11)

**A: vorhandener Schätzgraph — unveränderliche Referenz für den Tracker.** `Location` enthält `name,region,side,x,y` (`src-tauri/src/jungle_map.rs:74-85`). Ursprung links oben; Blau unten links, Rot oben rechts (`:11-13`). IDs sind hier **Arrayindizes**, keine Riot-Camp-IDs. Tabellenwerte direkt aus `:103-185`:

| Index | Name | Seite | `(x,y)` normiert |
|---:|---|---|---|
| 2 | Blue Red Buff | blue | (0.541, 0.718) |
| 3 | Blue Blue Buff | blue | (0.271, 0.478) |
| 4 | Red Red Buff | red | (0.489, 0.282) |
| 5 | Red Blue Buff | red | (0.756, 0.540) |
| 6 | Blue Raptors | blue | (0.487, 0.636) |
| 7 | Blue Wolves | blue | (0.284, 0.567) |
| 8 | Blue Gromp | blue | (0.179, 0.440) |
| 9 | Blue Krugs | blue | (0.577, 0.811) |
| 10 | Red Raptors | red | (0.539, 0.373) |
| 11 | Red Wolves | red | (0.752, 0.447) |
| 12 | Red Gromp | red | (0.855, 0.560) |
| 13 | Red Krugs | red | (0.444, 0.204) |

Scuttler: Index 14 `(0.312,0.358)`, Index 15 `(0.714,0.642)` (`src-tauri/src/jungle_map.rs:187-199`). `Side::parse` mappt ORDER→Blue, CHAOS→Red (`:53-63`). Die zwölf Camp-Indizes sind ausdrücklich 2..13, Scuttler ausgeschlossen (`:889-897`). Reihenfolge und 88 Kanten sind Teil der numerischen Parität; nicht ändern (`:1-11,519-520,864-887`). `graph()` enthält Nachbarn und all-pairs `travel_times`, einmalig aufgebaut via `OnceLock` (`:675-693,738-826`). **[INFERENCE]** Diese Wege können eine Darstellung unterstützen, aber die festen Sekunden (Herkunftsformel mit 370 Bewegungstempo, `:9-11`) sind keine champion-, skill- oder patchspezifischen Clear-Dauern und beweisen nicht „effektivste Route“.

**B: öffentliche Riot-/CDragon-Locators — vorhandene UI-IDs wiederverwenden.** Quelle im Code: CDragon 16.20, `map11.bin.json`, `MapLocatorArray {a250382e}` (`ui/minimap-timers.js:67-69`). Weltkoordinaten X/Z werden über `worldPoint(x,z) = {x:x/14850, y:1-z/14850}` normiert (`:86`); `targets()` setzt das Präfix `jungle:` und markiert Camps als `manual:true` (`:88-94`).

| UI-ID ohne `jungle:`-Präfix | Seite | Camp | Welt `(x,z)` | Quelle |
|---|---|---|---|---|
| OrderBlueBuff1 | blue | blueBuff | (3821.488525,7901.054199) | `ui/minimap-timers.js:71` |
| OrderWolves1 | blue | wolves | (3780.627930,6443.983887) | `:72` |
| OrderVultures1 | blue | raptors | (6706.678223,5521.043945) | `:73` |
| OrderRedBuff1 | blue | redBuff | (7765.244141,4020.187012) | `:74` |
| OrderGolems1 | blue | krugs | (8482.470703,2705.947998) | `:75` |
| OrderOwlBear | blue | gromp | (2110.627930,8450.984375) | `:76` |
| ChaosBlueBuff1 | red | blueBuff | (11031.728516,6990.844238) | `:77` |
| ChaosWolves1 | red | wolves | (11008.152344,8387.408203) | `:78` |
| ChaosVultures1 | red | raptors | (7986.997070,9471.388672) | `:79` |
| ChaosRedBuff1 | red | redBuff | (7101.869141,10900.546875) | `:80` |
| ChaosGolems1 | red | krugs | (6317.092285,12146.458008) | `:81` |
| ChaosOwlBear | red | gromp | (12703.628906,6443.983887) | `:82` |
| DragonEelCamp | neutral | riverCamp | (10500,5170) | `:83` |
| BaronEelCamp | neutral | riverCamp | (4400,9600) | `:84` |

**Keine stillschweigende Vermischung:** Tabelle A nutzt andere historische Bruchteile als Tabelle B. [INFERENCE] Für eine neue auf der echten Minimap gezeichnete Route sind B und der vorhandene Kalibriervertrag die naheliegende Wiederverwendung; A bleibt für den Gegner-Estimator unverändert. Fremdprovider-Camp-IDs müssen explizit auf B gemappt werden; ein scheinbar passender Name ist noch kein belegtes Mapping.

### 2.3 Minimap-Geometrie / Fenster / Skalierung

- `live_client::minimap_hud` liefert `hud.gameClientRectPx` in globalen physischen Pixeln sowie `gameForeground`, `flipMinimap`, `minimapScaleMilli`, `globalScaleMilli`; aus Win32-Clientbounds und read-only game.cfg, nicht aus geratenen Standardabmessungen (`src-tauri/src/live_client.rs:325-339`).
- Gemeinsamer persistenter Key `minimapCalibration_v1`: Objekt nach Layout-Key `mapId:mapTerrain:width:height:minimapScaleMilli:globalScaleMilli:flip`. Wert `{rect:{x,y,width,height},anchors:{[targetId]:{x,y}}}`; Rechteck clientrelativ in physischen Pixeln, Anker normiert (`ui/minimap-timers.js:104-133`). Keine allgemeine automatische SR-Kalibrierung; ein einzelner eingebauter Messbeleg gilt nur für Map12/2560×1440 (`:121-132`). Backend-Tracker liest denselben Layout-Key, benötigt aber nur `rect` (`src-tauri/src/jungle_tracker.rs:691-708`).
- `jungle_capture::compute_side`: `round_ties_even(clientHeight*(0.1651+0.0739*max(scale,0.37)))`, Defaultscale 1.3; `compute_bounds` legt einen Kandidaten links/rechts unten (`src-tauri/src/jungle_capture.rs:17-20,65-102`). Das ist ein **Kalibrier-Vorschlag**, kein belegtes endgültiges Rectangle; Kantensuche/Bestätigung bleibt getrennt (`:104-117`, `src-tauri/src/jungle_tracker.rs:324-349`).
- Vorhandene Projektion: Welt/Anker→physisch `client.x+rect.x+anchor.x*rect.width` und analog Y (`ui/minimap-timers.js:173-175`). Physisch→Overlay-CSS: `(client.x+rect.x-origin.x)/scale`, Größe `rect.width/scale` (`ui/jungle-tracker.js:401-407`). `overlayOrigin` kommt aus Tauri-Fensterposition/DPI; Move-/Scale-Events statt Snapshot-Poll (`ui/overlay.js:732-748,893-899`). `flipMinimap` verschiebt die Karte, rotiert aber nicht automatisch Camp-Koordinaten (`src-tauri/src/jungle_capture.rs:78-102`).
- [INFERENCE] Neues eigenständiges **Panel/Layer im vorhandenen Fenster** vermeiden Doppel-Fokus-/Monitor-/Masterlogik. Ein eigenes natives Fenster ist für Feature 6 bisher nirgends angelegt; falls die Spec es verlangt, wäre das ein zusätzlicher Orchestratorentscheid und kein kleiner Tracker-Umbau (`src-tauri/tauri.conf.json:14-55`, `src-tauri/src/overlay_window.rs:101-110,124-126,154-158`).

### 2.4 Eigene Rolle, Champion, Smite

| Quelle | Heute erreichbar | Einschränkung |
|---|---|---|
| Live `active_player` + ChampMap | Eigene Champion-ID vor Spielstartbereinigung ermittelt; `live.championId`, `champion`, `team`, `role/position` und `sessionKey` emittiert (`src-tauri/src/live_client.rs:56-82,134-151,199-229`) | Rolle nur bei RIFT normalisiert; fehlend bleibt null. |
| Live-Roster | Backend besitzt komplettes `Arc<Value>` von allgamedata, Tracker bekommt es direkt (`src-tauri/src/live_client.rs:31-32,191`) | Der normale Frontend-`player_summary` reduziert auf Champion/Team/Position/Level/Respawn/ItemGold; keine `summonerSpells` (`:564-583`). Ein neuer Smite-Extractor wäre eine echte Vertragsänderung, kein bereits vorhandener Event-Key. |
| LCU Champ Select | `myTeam[].isLocal`, `championId`, `championPickIntent`, `spell1Id`, `spell2Id`, raw Positionen (`src-tauri/src/lcu_client.rs:544-617`) und normalisierte `assignedPosition`/`selectedPosition`, `role/position`, Kontextgeneration (`:203-242`) | `champ-select` wird emittiert bei `:697-698`; historische Auswahl nicht ohne Sitzungsbindung in Live übernehmen. Hover/PickIntent ist kein finaler Champion. |
| Provider-Spells | Recommendation-`spells` sind statistische Empfehlungen (`src-tauri/src/recommendations.rs:29,3352`) | Beweisen nicht, dass der Nutzer Smite gewählt hat. |
| Preview | Generische `livePayload` enthält `summonerSpells:[4,32]` (`tools/preview/fixtures.js:51-69`) | **Abweichung zum Produktpayload**: dieses Feld existiert im aktuellen Backend-Event nicht. Nicht als Produktionsfähigkeit dokumentieren; Same-shape bei neuer Smite-Unterstützung bewusst reparieren. |

Offene Datenprüfung: Welche stabilen ID-/Rawname-Felder `allPlayers[].summonerSpells` im erlaubten aktuellen Riot-Schema tatsächlich anbietet, ist in dieser Ist-Analyse nicht durch eine reale Antwort belegt. Kein lokalisiertes „Smite“-Stringmatching festschreiben, solange dieser Quellenvertrag fehlt.

### 2.5 Provider und Cache

- `RecCache` ist Tauri-managed und persistiert in `rec_cache.json` (`src-tauri/src/main.rs:424,539-540`). Standard-TTL 3600 s, maximale Aufbewahrung 86400 s, Schreibkoaleszierung 30 s (`src-tauri/src/recommendations.rs:59-81`). Crateweit verfügbar: `cache_get_ttl`, `cache_get_stale`, `cache_put`, `http`, `now_secs` (`:84-90,179-189,390-425`).
- `source_lock` ist **modulprivat**, koalesziert pro Request-Key; ebenso `get_json`/`get_with_retry` sind keine automatisch importierbare Adapter-API (`src-tauri/src/recommendations.rs:336-338,375-377,1299-1314`). [INFERENCE] Separater Jungle-Provider kann Cache/HTTP wiederverwenden; volle identische Transportsemantik erfordert gezielte gemeinsame API oder einen Adapter im bisherigen Modul. Kein pauschales „alles vorhanden“.
- Heutiger Blitz-Flow: optional Rollenstatistik `champion_postmatch_stats`, danach globale `champion_builds_tags`, gefiltert auf Champion, SoloQ und Position; tatsächlich globale/all Builds werden nicht als Rang-/Region-gefiltert ausgegeben (`src-tauri/src/recommendations.rs:3059-3125`).
- `fetch_recommendations` bekommt `{slug,championId,position,tier?,region?,modeVariant?}` und liefert den heutigen gemeinsamen Buildvertrag (`src-tauri/src/recommendations.rs:1419-1439`, Registrierung `src-tauri/src/main.rs:472`). **Kein vorhandener Jungle-Path-Command/Response wird behauptet.** Ein neuer Adapter braucht eigenen versionierten Cache-Namespace, belegte Champion-/Seitenidentität, explizites Queuegate und ehrlichen Status für nicht belegte Provider-Patchprovenienz; Route nicht als `skills` oder Item-`core` verstecken.

### 2.5a Abgleich mit gelandeter RE-Spec: öffentliche Routequellen

Belegquelle dieser neuen Fremd-App-Fakten ist `spec-jungle-route.md`, nicht ein ausgeführter Companion-Provider:

- Blitz: `GET https://utils.iesdev.com/static/json/lol/junglePaths`, Champion-String → `blue|red` → geordnetes Array `{index:number,expected_time:number}`. Keine Query-/Patch-/Rangfelder in der Antwort; Drittclient-RAMcache 30 s. Beispiel LeeSin blau `4@105,3@119,13@152`; auch Dreierrouten, nicht immer sechs Camps. `expected_time` ist ein Sollwert, kein beobachteter Abschluss (`spec-jungle-route.md:58-74`).
- Belegtes Mapping Blitz-ID → bestehender Locator ohne Präfix: `1→OrderBlueBuff1`, `2→OrderWolves1`, `3→OrderVultures1`, `4→OrderRedBuff1`, `5→OrderGolems1`, `7→ChaosBlueBuff1`, `8→ChaosWolves1`, `9→ChaosVultures1`, `10→ChaosRedBuff1`, `11→ChaosGolems1`, `13→OrderOwlBear`, `14→ChaosOwlBear`. [INFERENCE] Diese reine Adaptertabelle verbindet die in der Spec belegten Campnamen/Seiten mit den vorhandenen Locators; Trackerindizes bleiben eigene IDs (`spec-jungle-route.md:76-95,220-237`; `ui/minimap-timers.js:70-94`).
- OP.GG: `GET https://desktop-api.op.gg/timer/route/rank/64/blue`, Beispiel `{"Raptors|Red|Krug|Wolves|Blue|Gromp":72665,...}`; Client wählt den höchsten Wert. Numerische Champion-ID und Seite, keine belegten Rang-/Patchparameter; Campnamensequenz auf die eigene Teamhälfte abbilden, nicht Blitz-ID-Schema anlegen (`spec-jungle-route.md:124-138`).
- [INFERENCE] Finale Antwort braucht Herkunft/Provider, Champion, Teamhälfte, geordnete normalisierte Camp-IDs und ausdrücklich **nicht belegte Patchaktualität**. Sollzeiten nur bei ausgewählter Blitzquelle und klarer Kennzeichnung; keine `done`-/`stolen`-/Ahead-Behind-Felder aus Spielzeit erzeugen (`spec-jungle-route.md:7-11,178-191`). Endgültige API und Keynamen entscheidet Main.

### 2.6 Settings, i18n und CSS

- Einzelne Panels sind über `LolData.OVERLAY_PANELS` registriert (`ui/shared.js:947-954`); Positionen in `overlayPanelPos_v1`, Hold-Modi in `overlayHold_v1` (`ui/overlay.js:45-48,108-159`); Default Hold = Tab (`ui/shared.js:968-989`). Das ist unabhängig von altem `OverlayPos.x_px/y_px`; diese Legacy-Felder werden nicht mehr als Panelposition gelesen/geschrieben (`src-tauri/src/settings.rs:13-22`).
- Master-Laufzeitquelle ist `AppState.overlay_control`, `overlay_snapshot()`; Einzelmoduloptionen bleiben erhalten (`src-tauri/src/state.rs:157-160,275-285`). Master-Aus stoppt den Tracker und emittiert seinen bereinigten Snapshot (`src-tauri/src/main.rs:126-135`). Neues Routenmodul benötigt eigene Aktivierung; Tracker-Opt-in nicht implizit aktivieren.
- Vorhandene Camp-Texte: `minimap.blueBuff/redBuff/wolves/raptors/krugs/gromp/riverCamp` (`ui/i18n.js:1151-1157`). Tracker-Domain `jungle.*` ist semantisch gegnerbezogen (`:1159-1222`). **[Vorschlag]** Neue Domain `jungleRoute.*` für Titel/Enable/Empfehlung/Quelle/Patch/Unavailable/Seite; vollständige en/de/es/ko-Texte und `onI18nApply`-Refresh gemäß `CLAUDE.md:173-177`, finale Keyliste erst mit Spec/UX-Ticket.
- `jungle-tracker.css` besitzt Trackerpanel/Heatmap/MIA-Puls/Livekarte; die Heatmap ist pointer-events:none und z-index 15, im Move-Modus verborgen (`ui/jungle-tracker.css:5-24,41-70`). **[Vorschlag]** Eigene `ui/jungle-route.js/.css` statt Umnutzung dieser Klassen; Layer-Reihenfolge mit bestehender Heatmap explizit abnehmen.

## 3. Tests, Manifest und Preview

**Vorhanden, nur gelesen; kein Gate ausgeführt:**

- `ui/tests/jungle-tracker.test.mjs:40-109` pinnt native Hydrierung/Commands, Schema und Statuspräzedenz; `:167-172` Geometrie/DPI; `:477-549` Frische/Hydrierung; `:577-615` Sprach-/Dedupvertrag; `:772-787` kein Fakezustand ohne Kalibrierung. Feature 6 darf diese Tests nicht umdeuten.
- `tests/preview/jungle-pulse.spec.js:29-68`: 1-s opacity-only `::after` mit festem Glow, Reduced Motion, Hauptfenster `.no-anim`; kein Routen-Test. `tests/preview/responsive.spec.js:25,34` enthält Hauptfenster-/Overlay-Tracker-Routen.
- `ui/tests/minimap-timers.test.mjs:49-68` Frische/Master/Hold/Geometrie und Layout-Isolation; `:82-94` **manuelle** SR-Camp-Timer nur mit Kalibrierung und Nutzer-Dauer. Route darf daraus keinen automatischen Camp-Clear ableiten.
- Rust-Parität: `jungle_map.rs:829-905`, `jungle_capture.rs:348-483`, `jungle_estimator.rs:938-1060`, `jungle_vision.rs:1144-1145,1750-1852`, `jungle_objectives.rs:236-334`, Runtime-Tests `jungle_tracker.rs:1710-1800`. Besonders Knotenreihenfolge/Travelmatrix nicht für die Route anpassen.
- Manifest `tests/preview/interaction-manifest.js:29-30`: generische Overlaycontrols (`count:24`) und separate acht Trackercontrols. Neue Routecontrols und zusätzliche Hold-Selektoren ergänzen, vorhandene Einträge erhalten; zentraler Integrationsbesitzer zählt Dashboard-DOM neu.
- Preview `tools/preview/fixtures.js:469-523,594-603` baut Tracker-Snapshots/Geometrie; `mock-bootstrap.js:249-276,341-354` Commands und Event, Varianten inkl. Frozen-Frames. Standalone `tools/standalone/backend.js:334-384,564-565` hat eigenen same-shape Vertrag. **Neue** Routefixtures dürfen keine alten Trackerbeobachtungen austauschen.

**Für Implementierung ergänzen [Vorschlag]:** reine Provider-Normalisierung (ungültige/unbekannte Camps, Seiten, leerer Pfad, falscher Champion/Patch), Rolle/Smite unklar, beide Teams, Tracker an/aus × Route an/aus, Sessionwechsel/Disconnect, keine Route aus stale Antwort, Frische ohne Poll-Spam, Minimap links/rechts/DPI/Monitor, Kalibrierung invalidiert, neue Hold-/Master-/Move-Modi, Sprachwechsel und gleichzeitige Heatmap. Neue dedizierte Node-/Playwright-Dateien statt Kürzung bestehender Suiten.

## 4. Konfliktliste gemeinsamer Dateien / Ownership

Nur **ein** Integrations-Ticket darf die gemeinsamen Dateien zusammenführen. Separate Feature-Tickets besitzen vorzugsweise neue Route-Provider-/Modul-/Testdateien. Folgende Bereiche sind die heute belegten Einhängepunkte, keine Freigabe für beliebige Dateiumbauten:

| Gemeinsame Datei | Enger Bereich / Eingriff nach Spezifikation |
|---|---|
| `src-tauri/src/main.rs:14,423-455,472,510-511` | Neues Modul/State/Commands und Initialisierung; bestehende Trackerregistrierung erhalten. Master-Hook `:126-135` nur falls neues Runtime-Modul Cleanup braucht. |
| `src-tauri/src/live_client.rs:56-82,134-151,179-229,232-255` | Eigene Champion-/Rolle-/Spellsnormalisierung und ggf. neues Modul füttern/stoppen; Poll und Tracker bleiben. Konflikt mit Ult/Minimap. |
| `src-tauri/src/state.rs:157-160,275-285`; `settings.rs:13-48` | Im bevorzugten eigenen Managed-State/Backend-AppStorage-Ansatz **keine neuen Tracker-/Panel-Felder nötig**; nur anfassen, wenn Synthese bewusst einen neuen zentralen Vertrag festlegt. |
| `src-tauri/src/recommendations.rs:179-189,375-425,1299-1314` | Nur bei erforderlicher gemeinsamer HTTP-/Single-flight-API; neuer Jungleadapter möglichst eigenes Modul. Keine Build-Normalizer-Umbauten ohne Not. |
| `ui/shared.js:947-954,968-1007` | Neues Panel in Registry, Hold/Position-System wiederverwenden; getrennte Enable-Persistenz, wenn Frontend-owned. |
| `ui/storage.js:9-12` | Klassisches Route-Skript vor Integrations-Renderer in main/overlay Entrychain. |
| `ui/overlay.html:7-8,330-340`; `overlay.js:69-75,153-161,672-717,732-748,893-964` | Styles/Panel-/Minimaplayer, Anchor, render/lifecycle/storage/master/hold, Origin-Reflow. Keine neue Loop pro Feature. |
| `ui/index.html:880-900,1019-1067`; `ui/main.js:6399-6431,6633-6703,6782-6793,6957+` | Neue Route-Karte/Settings-Binding getrennt vom Tracker; dynamische Holdrows, Modulzählung und i18n-Refresh. Layout der Overlay-Karten koordiniert Feature D. |
| `ui/i18n.js:1151-1222`; `ui/tauri-types.d.ts:15-106,251-278,499-501,613-614` | Neue Keys/Typen/Event-Command-Verträge, ohne Bedeutungsänderung vorhandener Trackerkeys. |
| `ui/minimap-timers.js:67-133,173-175`; `ui/jungle-tracker.js:404-407,835-850` | Gemeinsame Geometrie. Mit IstMinimap abgestimmt: falls neues `minimap-geometry.js`, **ein** Cutover aller Frontendconsumer im Integrationsticket; Backend-Leser `jungle_tracker.rs:691-708` erhalten. Nicht parallel zwei Hilfsmodule etablieren. |
| `tools/preview/fixtures.js:51-69,469-523,594-603`; `mock-bootstrap.js:249-276,341-354`; `tools/standalone/backend.js:334-384,505-530` | Neue same-shape Route-/Liveverträge plus bestehende Trackerfixtures erhalten. |
| `tests/preview/interaction-manifest.js:29-30`; `settings-previews.spec.js:92-96`; `responsive.spec.js:25,34` | Karten/Holdcounts/Route-Abdeckung ergänzen, nicht alte Szenarien entfernen. |

Fullscreen-Abgrenzung: Die derzeitige native Brücke transportiert **Timer-Marker**, keine Pfad-Polyline: `Marker` enthält x/y/text/remainingSeconds/source/kind; `MarkerSource=Manual|Live`, `MarkerKind=Jungle|Heal|Dragon|Baron|Inhibitor` (`src-tauri/src/native_overlay_bridge.rs:98-143`). `ui/overlay.js:909-920` sendet nur diese Marker. Ein Routensegment als angeblichen Jungle-Countdown zu tarnen wäre Vertragsbruch. Native Ausgabe gehört in den gemeinsamen Fullscreen-Integrationsvertrag, nicht heimlich in dieses Feature. Abgleich mit der inzwischen vorliegenden `spec-fullscreen.md:3-11`: Ein eigener Harness beweist keinen League-Zugriff; D-64-Fensterpfad und ehrlicher Fullscreen-Hinweis/Borderless-Opt-in bleiben die Produktgrenze. Diese Route begründet keine Freigabe für einen neuen Native-League-Pfad.

## 5. Clean Cutover / ausdrücklich erhalten

- Kein alter Routenrenderer oder Routenendpoint ist hier zu ersetzen: Route ist neu; bestehende Gegnerfunktion, manuelle Camp-Timer und Objektiv-/Death-Timer bleiben erhalten (Verträge `jungle_tracker.rs:84-99`, `ui/minimap-timers.js:87-94`, `ui/overlay.js:451-459`).
- Keine Umbenennung von `jungleTracker_v1`, `jungler`, `jungle-tracker`, `.ov-jungler*`, Kalibrierkeys oder Graphindizes. Keine neue Pflicht zur Trackeraktivierung, bloß um eigene Routen zu sehen.
- Falls Geometrie ausgelagert wird: alle betroffenen Frontendconsumer in einem Schritt migrieren, alte Helperimplementierungen entfernen, aber öffentliche Funktionalität/Tests und persistierte IDs behalten. A/B-Koordinaten nicht numerisch vereinheitlichen.

## 6. Risiken / offene Fragen

1. **Quelle belegt, Auswahl/Provenienz offen:** `spec-jungle-route.md:58-95,124-138` belegt Blitz-`junglePaths` und OP.GG-`timer/route/rank/{championId}/{side}` samt Schema. Keine der Antworten liefert Patchprovenienz; öffentliche Erreichbarkeit beweist keine Nutzungsrechte (`spec-jungle-route.md:327-334`). Entscheidung „höchste Winrate“, „häufigste“ oder „schnellste“ ist nicht austauschbar: OP.GG nimmt den höchsten Häufigkeitswert, Blitz eine statische geordnete Tabelle. Kein erfundener Pfad bei Providerfehler und keine Behauptung patchaktueller Optimalität.
2. **Empfehlung ≠ Echtzustand:** Sichtung/CS-Delta des Gegners und manuelle Camp-Timer sind kein eigener Clear-Fortschritt; die bestehende Trennung ist belegt (`jungle_estimator.rs:69-82`, `ui/tests/minimap-timers.test.mjs:82-94`). Endzeit/Auto-Advance der Route müssen in der Spec definiert werden.
3. **Smite/Position:** Rollenlose Custom-/Blind-Szenarien sind möglich (`live_client.rs:138-151`); Preview allein belegt Summoner-Spells nicht. Welche fehlenden Felder sperren die Route, und ob manuelle Rollenauswahl erlaubt wird, ist Orchestratorentscheidung. Die gelandete Spec belegt unterschiedliche Fremd-App-Modusgates (`spec-jungle-route.md:130-138,178-191`); daraus kein ungeprüftes eigenes Universalqueuegate ableiten.
4. **Lock-/Session-Regeln:** Keine Locks über await/emit, getrennte Runtime/Persistenz, Seq-/Generation-Guards (`CLAUDE.md:110-124,179-182`); neue Providerantwort darf nach Champion-/Sessionwechsel nicht die alte Route einblenden. Tracker hat separate Generation, Live-TTL 1200 ms und Frame-TTL 3500 ms (`jungle_tracker.rs:18-23,155-204`); seine TTL nicht als Cache-TTL der Empfehlung missverstehen.
5. **Regressionsfläche:** Routenlayer und vorhandene Heatmap liegen auf derselben Karte; Master/Hold/Move/DPI, i18n und Manipulierbarkeit müssen getrennt bleiben (`ui/jungle-tracker.css:55-70`, `ui/overlay.js:108-179`).
6. **Politik:** Read-only und keine verborgenen Daten bleiben bestehen. D-04 verbietet erfundene Camp-Timer (`docs/DECISIONS.md:33-36`), D-65 betrifft Ausgabe und keine neuen versteckten Spielinformationen (`CLAUDE.md:17-24`). Eine statische statistische Empfehlung ist nicht automatisch ein Live-Camp-Timer.
7. **Abgleich abgeschlossen:** `spec-jungle-route.md:7-11,58-95,130-142,176-191,220-237` bestätigt die Trennung vom Gegnertracker, beide Camp-Geometrien und fehlenden echten Fortschritt. Offen bleiben die konkrete Providerwahl, eigene Rolle/Smite-Gates, Ende der Anzeige (Blitz Legacy letzter Sollwert+45 s vs. OP.GG bis 240 s), optionale explizite Sollzeitdarstellung und Quellenrechte/Patchfrische. Unterschiedliche Fremd-App-Endregeln nicht still kombinieren.

## 7. Ticketentwurf-Skizze (keine finalen Tickets)

1. **JR-Daten/Provider:** eigener Routeadapter + reine Normalisierung/Fixtures; genaue öffentliche Quelle und Responsefelder aus Spec übernehmen. Cache-/Provenancevertrag festlegen, nicht vorhandene Patchmetadaten als unbekannt kennzeichnen; keine Änderung des Buildschemas und kein Touch des Gegner-Estimators. Akzeptanz: belegte Reihenfolge für beide Seiten, unbekannte IDs/falscher Kontext liefern keine Route.
2. **JR-Modul/UI:** eigenes klassisches `ui/jungle-route.js/.css`, eigene Tests; Darstellung einer statistischen Empfehlung und eigene Aktivierung. Akzeptanz: unabhängig von Tracker/Heatmap, keine erfundenen Clears/Timer, alle Sprachen.
3. **Gemeinsame Integration:** exakt die Tabelle in §4, mit Minimap-/Overlay-Tab-/Ult-/Fullscreen-Ownern zusammenführen. Datenvertrag beidseitig in Typen und Nutzer-README, Manifest/Preview/Standalone und Changelog nachziehen. Akzeptanz: beide Junglefunktionen gleichzeitig, Position/Hold/Master/Sitzungsende/DPI funktionieren ohne Trackerverlust.

**Gezielte spätere Checks (hier nicht ausgeführt):** `node --test ui/tests/jungle-tracker.test.mjs ui/tests/minimap-timers.test.mjs` plus neue Routentests; `npm run test:ui -- tests/preview/jungle-pulse.spec.js tests/preview/settings-previews.spec.js` plus neue Routen-/Responsivefälle. Backend nach Änderung `cargo test jungle_` und dedizierte Provider-Tests; abschließend zentrale Gates gemäß `CLAUDE.md:28-50,60-81` durch den Integrationsbesitzer. Kein League-Start, kein reales Spiel-/Capture-Smoketesting in diesem Analyseauftrag.
