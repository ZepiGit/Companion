# Feature 6 — Jungle Route / Jungle Pathing

Stand: 2026-10-16. **Analyse, keine Implementierung.** Blitz 3.0.9, OP.GG 3.1.4. Pflichtbrief, README, Repository-CLAUDE und D-01/D-04/D-55/D-65 gelesen. Keine Fremd-App/League gestartet, keine DLL geladen, keine Installation/Snapshots verändert. Öffentliche GET-Abfragen sind unten ausdrücklich von der statischen Paketanalyse getrennt.

## 1. Zusammenfassung und Empfehlung

**Empfehlung [INFERENCE / Produktentwurf]:** Eigenes, opt-in **Route-Overlay** für den eigenen Jungler: Blitz-nahe nummerierte Camp-Marker mit Verbindungslinien auf der kalibrierten Minimap; optional kompakte Campfolge daneben. OP.GG liefert das besser verständliche öffentliche Reihenfolgenschema, Blitz liefert zusätzlich Sollzeiten, aber keine Patchprovenienz. Keine der beiden Quellen belegt mathematisch die „effektivste“ Route: OP.GG wählt den höchsten Häufigkeitswert, Blitz lädt eine statische Champion-/Seitentabelle. Daher „empfohlene Clearroute“ bzw. „beliebteste Route“, nicht „garantiert optimal“. Quellen: B1:40–103, B2:88–94, O1:5731–5750; öffentliche Antworten P1/P2.

**Wichtige Trennung:** Statische Route ist ohne Spielspeicher erreichbar; echter Campabschluss/Killer und somit Ahead/Behind/Stolen-Vergleich nicht aus `gameTime` ableitbar. Blitz benutzt native Campobjekte und dynamische Offsets, OP.GG GEP-`jungle_camps`. Diese Fortschrittsquellen **nicht übernehmen**. Spielzeit darf nur einen ausdrücklich als Soll-/Zeitplan bezeichneten Hinweis bewegen, niemals einen Haken „Camp erledigt“ erzeugen. D-04:33–36; B3:311–320; N2/N3; O1:5908–5973, O2:28885,29114–29125.

**Tracker bleibt getrennt:** `jungleTracker_v1`, Event `jungle-tracker`, Gegnerdetektor, 61-Knoten-Reihenfolge und Posterior bleiben unverändert. Gemeinsame kalibrierte Geometrie ist wiederverwendbar, Gegnerwahrscheinlichkeiten sind keine eigenen Campabschlüsse. Quellen C1–C5 unten.

## Quellenkonvention und belastbare Identität

Alle `B…`-Pfade sind relativ zu `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/Blitz/readable/`; `O…` zu `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/readable/`. `C…` bezeichnet Dateien dieses Companion-Arbeitsbaums. Zeilen beziehen sich auf **readable**, nicht die minifizierten Originale.

| Kürzel | Datei |
|---|---|
| B1 | `src/gameHandlers/lol/jungle-paths.js` |
| B2 | `src/gameHandlers/lol/overlaySettings.js` |
| B3 | `src/gameHandlers/flatbuffers/index.js` |
| B4 | `src/gameHandlers/lol/index.js` |
| B5 | `src/gameHandlers/lol/liveClient.js` |
| B6 | `src/gameHandlers/lol/constants.js` |
| B7 | `src/gameHandlers/flatbuffers/generated/flatbuffers-lol/jungle-path-data.js` |
| B8 | `src/gameHandlers/flatbuffers/generated/flatbuffers-lol/jungle-path-notify-camp.js` |
| B9 | `src/gameHandlers/flatbuffers/generated/flatbuffers-lol/jungle-path-display-type.js` |
| O1 | `assets/react/LoL.c4a25cd8.bundle.js` |
| O2 | `assets/main/main.js` |
| C1 | `src-tauri/src/jungle_tracker.rs` |
| C2 | `src-tauri/src/jungle_map.rs` |
| C3 | `src-tauri/src/jungle_vision.rs` |
| C4 | `src-tauri/src/jungle_estimator.rs` |
| C5 | `ui/jungle-tracker.js` |
| C6 | `ui/minimap-timers.js` |
| C7 | `src-tauri/src/jungle_capture.rs` |

**Native Quellen N:** `…/2026-10-16/Blitz/original/resources/binaries/blitz-overlay.dll`, SHA-256 `f20f03f72727433d2a8870beb55545c605d39989337f5e81c80ffe6603ae0ddd`. Abbildung `.text`: Datei-Offset = RVA − `0xc00`; Basis `0x180000000`. Eigene isolierte radare2-6.2.4-Disassembly, read-only, kein Ghidra-Sessionwechsel. Metadaten: `…/2026-10-16/native-reports/<sha256>/metadata.json:2–11`; Identität `Blitz/reports/native-inventory.json:243–255`.

| N | Funktion/Beleg, VA; Datei-Offset |
|---|---|
| N1 | Initialisierung `0x18004ebd0–0x18004eec8`; `0x4dfd0–0x4e2c8` |
| N2 | Update/Zustände `0x18004f9b0–0x18005026a`; `0x4edb0–0x4f66a` |
| N3 | Minimap-Render `0x18004eed0–0x18004f9ad`; `0x4e2d0–0x4edad` |
| N4 | First-Clear-Panel `0x180050650–0x18005095f`; `0x4fa50–0x4fd5f` |
| N5 | Camp-Detailzeile `0x180050960–0x180050d7f`; `0x4fd60–0x5017f` |
| N6 | ID→Campnamen-Registrierung `0x180004490–0x1800049b6`; `0x3890–0x3db6` |
| N7 | Minimap-Projektion `0x180075d80–0x180076169`; `0x75180–0x75569` |
| N8 | Route-Style-Konstruktion `0x180034847–0x180034914`; `0x33c47–0x33d14` |
| N9 | Native Campmeldung/FlatBuffer100 `0x18004e680–0x18004ebc8`; `0x4da80–0x4dfc8` |

Tooltranskripte dieser Untersuchung: `artifact://75` (N3/N4), `artifact://117` (N1/N2), weitere radare2-Ausgaben in dieser Agent-Session. Dauerhaft nachprüfbare Anker sind Binary-SHA + VA/Datei-Offset, nicht die Sitzungslaufzeit der Artefakt-URLs.

**REA:** Fokussierte shipped-artifact-Analyse des extrahierten `src/gameHandlers/lol`: Parent `ev_7762a639fd8c118ba99498426611a90f24434df80332743233673fbf0faa51cc`, Summary `ev_d25a19e2cadd180cb9cc736a12a7fb62c770de04234f1f7126a51e851006a41d`. 14 Dateien, 13 JS geparst, keine Parsefehler; semantische Abdeckung unknown/2185 Unknowns. Gesamte Extraktion lief zunächst in 30-s-MCP-Timeout; es war kein Ergebnis gespeichert. Anschließend kleineres Teilverzeichnis erfolgreich. Endpoint-Trace `ev_c1d82616813e08a697c673c983f0b3e116182363b066fe28f0949a34df7d3d4a` hat **no-match**, beweist keine Abwesenheit; konkrete Funktionsaussagen deshalb aus B1/B2 statt aus vermeintlich vollständigem Trace.

## 2. Blitz 3.0.9 — Endpoint, Auswahl und Serializer

### Beobachtung: Request und Cache

`GET https://utils.iesdev.com/static/json/lol/junglePaths`, **keine Queryparameter**, keine Champion-/Rollen-/Rang-/Patch-/Seiten-/Start-Camp-Parameter im Request. `axios.get(URL)` lädt alles. Champion und Seite werden danach lokal mit `junglePaths[championInfo.championKey][championInfo.team]` gewählt. Rangkorrektur benutzt bemerkenswerterweise **`csBenchmarks.leagueDivision`**, nicht `junglePathingBenchmarks.leagueDivision`. Quellen B1:40,52–71; B2:88–94. Keine serverseitige Rolle-/Patchfilterung behaupten.

Cache ist ein einzelner **Prozess-RAM-Slot**, nach `Date.now() > lastFetch + 1000*30` neu geladen; kein Intervallpoller, nur bei Aufruf. `lastFetch` wird **vor** await gesetzt; kein Inflight-Dedupe. Nach Fetchfehler bleibt vorhandener Cache erhalten (ohne maximale Stale-Grenze), beim ersten Fehlschlag `null`. Das ist 30 s Abrufdrosselung, kein Beweis für 30 s Datenaktualität. Debugflag `--debug-jungle-paths` liest `userData/jungle_paths.json`; bei Lesefehler fällt der Debugzweig nicht auf HTTP zurück. B1:42–71.

### Beobachtung: Antwortformat und echte öffentliche Antwort

P1 = [öffentlicher GET](https://utils.iesdev.com/static/json/lol/junglePaths), in dieser Untersuchung am 2026-10-16 erfolgreich gelesen, **kein Ingame-Mitschnitt**. JSON: Champion-String → `blue`/`red` → geordnetes Array `{index:number, expected_time:number}`. Kein `patch`, `updated_at`, `timestamp`, `role`, `rank`, `startCamp`, geometrisches x/y oder Konfidenzfeld in der untersuchten Antwort. `expected_time` ist Soll-Abschluss-Spielzeit in Sekunden [INFERENCE], gestützt durch native Soll-minus-Ist-Rechnung und Minutenformat in N4/N5, nicht eine Unixzeit.

Wörtliches Datenbeispiel aus P1:

```json
{"LeeSin":{"blue":[{"index":4,"expected_time":105},{"index":3,"expected_time":119},{"index":13,"expected_time":152}],"red":[{"index":10,"expected_time":105},{"index":9,"expected_time":119},{"index":14,"expected_time":152}]}}
```

P1 enthält auch Fullclears, z. B. Diana blau `4@105,5@124,3@143,2@163,1@183,13@193`, rot `7@105,14@126,8@146,9@158,10@178,11@188`. **Nicht auf sechs Schritte festlegen**: LeeSin/Ekko/Shaco besitzen Dreierserien. **Keine automatische Spiegelung**: Diana beginnt auf Blau bei Red, auf Rot bei Blue. Kein Startcamp-Selector in B1/B2, die Reihenfolge ist bereits die Empfehlung. Championkeys etwa `Belveth`, `LeeSin`, `Khazix`, `MasterYi`, nicht numerische Riot-IDs. P1; B2:88–94.

### Beobachtung: Camp-IDs exakt, keine Verwechslung mit OP.GG/Tracker

N6 schreibt ID vor den zugehörigen Campnamen; unter anderem `1→OrderBlue` bei VA `0x1800044cb–0x180004500`, `4→OrderRed` bei `0x180004577–0x18000459d`, `13→OrderGromp` bei `0x18000478b–0x1800047cd`, `14→ChaosGromp` bei `0x1800047d4–0x180004813`.

| Blitz-ID | Campname | Bedeutung | Companion-Tracker-Index |
|---:|---|---|---:|
| 1 | OrderBlue | Bluebuff blaue Teamhälfte | 3 |
| 2 | OrderWolf | Wölfe blau | 7 |
| 3 | OrderRazorbeak | Raptors blau | 6 |
| 4 | OrderRed | Redbuff blau | 2 |
| 5 | OrderGolem | Krugs blau | 9 |
| 7 | ChaosBlue | Bluebuff rote Teamhälfte | 5 |
| 8 | ChaosWolf | Wölfe rot | 11 |
| 9 | ChaosRazorbeak | Raptors rot | 10 |
| 10 | ChaosRed | Redbuff rot | 4 |
| 11 | ChaosGolem | Krugs rot | 13 |
| 13 | OrderGromp | Gromp blau | 8 |
| 14 | ChaosGromp | Gromp rot | 12 |

Weitere N6-IDs: 6 Dragon, 12 Baron, 15 BotScuttleCrab, 16 TopScuttleCrab, 17 Herald. Diese nicht in einen eigenen First-Clear hineinphantasieren. Tracker-Zuordnung aus C2:87–198. Riot-Locator `OrderBlueBuff1` ist nochmals ein eigener Namensraum (C6:68–85).

### Beobachtung: Rangkorrektur

B1:7–37,87–101: `rank.toUpperCase().replace("+", "")`; kein Rank/Diamond/unbekannt = unverändert. Schrittindex `i=0` unverändert, danach `Math.round(expected_time + delta*i)`. Langroute = **mehr als 3 Punkte**.

| Rang | delta Sekunden pro Schritt | Langroute-Override |
|---|---:|---:|
| Challenger | −0.5 | −1.5 |
| Grandmaster | −0.5 | −1 |
| Master | −0.5 | keiner |
| Diamond | 0 | keiner |
| Emerald / Platinum | +0.5 | keiner |
| Gold | +1.5 | keiner |
| Silver | +2.5 | keiner |
| Bronze | +3.5 | keiner |
| Iron | +3.5 | +4.5 |

[INFERENCE] Heuristische Benchmarkverschiebung, kein rangspezifisch neu berechneter Pfad. Keine Qualitätsbehauptung ohne Messdaten.

### Beobachtung: Settings, Legacy- und Flutter-Pfade

* Route: `isJunglePathingOverlayEnabled2023`, Fallback false; `junglePathingDisplayOptionManuallySet`; `isJunglePathingDisplayOptionsSimpleEnabled`. Ohne Pro immer Simple(0); Pro ohne manuelle Wahl Detailed(1); Pro manuell Simplebool → 0, sonst 1. B2:114–119,217–225; B9:7–10. Nicht als Companion-Paywall übernehmen.
* `JUNGLE` in B6:7–11 ist **Jungle-Respawntimer**, nicht der Route-Hauptschalter: `isSummonersRiftJungleOverlayEnabled`, `isJunglePathingDisplayOptionsSimpleEnabled`, `isSummonersRiftJungleOverlayAlwaysVisible`. B2:281–286 liest diese getrennt. Kein Schluss „AlwaysVisible steuert Route“.
* B3:132–142 serialisiert Route in FlatBuffers `JunglePath(enable,path,displayType)` und jedes Element als `JunglePathData(index,expected_time,0,0)`. B7:24–69: `campIndex` uint8; `campExpectedTime` float32 Default90; `campDoneTime` float32 Default0; `campKiller` uint32 Default0. Vorab keine tatsächlichen Abschlüsse.
* B4:346–355 sendet dynamische Offsets als `1000`; B4:410–418 sendet Einstellungen als `1001` über `blitzCore.SendIpc(...producers.game,buffer)`. Rückweg `100` liefert `{index,state,done,killerNetwork}` (B3:27,311–320; B8:34–62); B4:488–489 legt in B5:26–55 eine Historie an. B5:37–50 verpackt später `elo` aus `junglePathingBenchmarks.leagueDivision` — **anderer Settingkey als die Sollzeitkorrektur**.
* B4:85–100 entscheidet Legacy/Flutter nach Beta-Opt-in und Spielversion `<16.17.0`; deshalb Legacy-Disassembly nicht als pixelgleicher Nachweis der Flutter-Ansicht ausgeben.
* Flutter AOT `app.so`, SHA `60454c20f6eeb831534c6e0396dd520bd90cb35b857ee30f77a833b23c8c51e1`, rabin2-Stringdatei `…/2026-10-16/native-reports/<sha>/strings.json`, Datei-Offsets: `junglePaths` 4754976, Modell `jungle_path_data.dart` 5236896, Provider `jungle_paths.dart` 5500064, `JunglePathingOverlay` 5540160, Overlaydatei 5976000, Minimapdisplaydatei 6351600; `JunglePathEntryPending` 6914960, `Spawned` 5987184, `Done` 6486672; `expected_time` 4613552, `LiveCampSnapshot` 7040272. Beobachtung: eigener Flutter-Minimaprenderer und Live-Campmodelle vorhanden. **Unbekannt:** genauer Flutter-Callgraph, Animation/Abschaltgrenzen und Verhältnis zum Legacy-FlatBuffer zur Laufzeit; Stringnamen allein beweisen das nicht.

## 3. OP.GG — belegte Alternative und Datenformat

### Beobachtung: Auswahl und Endpoint

O1:5710–5756 findet aktiven Spieler im Live-Roster, dessen Team `ORDER→blue`, sonst red, und einen eigenen Smite-Spieler über `GeneratedTip_SummonerSpell_SummonerSmite_Description`. Fetch nur, wenn dieser Smite-Spieler der aktive Spieler ist. `rawChampionName` wird auf Championkey und über Metakatalog auf numerische ID abgebildet. Request:

`GET https://desktop-api.op.gg/timer/route/rank/{championId}/{blue|red}`

**Keine Queryparameter**, insbesondere weder Patch, tatsächlicher Spielerrang, Rolle noch Startcamp. Das Wort `rank` im URL-Pfad bedeutet hier nicht, dass Clientcode einen Rang übermittelt. Dedupe über `q.current = championId/side`, kein explizites TTL; Fehler setzt Key für erneute Versuche zurück. `Object.entries(response).reduce((a,b)=>b[1]>a[1]?b:a)` wählt größten Wert, nicht geringste Clearzeit. O1:5727–5755.

P2 = [öffentlicher Beispiel-GET für Lee Sin/64/blue](https://desktop-api.op.gg/timer/route/rank/64/blue), in dieser Untersuchung erfolgreich: Topwerte `"Raptors|Red|Krug|Wolves|Blue|Gromp":72665`, `"Blue|Gromp|Wolves|Raptors|Red|Krug":58790`, `"Raptors|Krug|Red|Wolves|Blue|Gromp":27199`. Das sind beobachtete Zahlenwerte; **[INFERENCE] Häufigkeitszählungen**, passend zu Argmax und UI-Text „most commonly used“. Population/Zeitraum/Patch/Einheit serverseitig unbekannt. Antwort ist `Record<pipe-separierte Campnamen,number>`, keine Zeiten/Koordinaten. Gültige Tokens der beobachteten Antwort: `Blue,Gromp,Wolves,Raptors,Red,Krug` (Singular Krug).

### Beobachtung: Darstellung, Fortschritt und 240 s

O1:6100–6148: Route nur bei `lol-jungle-path`, Rift-Modus `CLASSIC|PRACTICETOOL|SWIFTPLAY`, Live-Stats vorhanden und **`gameTime <= 240`**. Genau 240 inklusive; danach weg. Elternrenderer wartet außerdem auf erste positive Uhr (`y !== -1`) und `visible`. O1:6030–6077. **Kein belegtes 240-s-Gate bei Blitz!**

Die Folge liegt **neben**, nicht als Pfad über den Camps: 32-px-breite vertikale Bildleiste, `top:56px,left:-31px`; bei Minimap links wird sie rechts (`right:-31,left:auto`). Je 32×32 Icon, schwarze 1-px-Border, weiße 14-px-Nummer `e+1`; abgeschlossene Camps: `grayscale(50)` und `x`. Tooltip übersetzter Campname, Animation false, duration0/delay[0,0]. O1:5640–5653,6106–6145. Keine Verbindungslinie oder Pfeil im untersuchten Route-Renderzweig.

Minimapcontainer 280×280 Referenzpixel, bottom0, Seite links/rechts; zoom `(((minimapScale/6+0.5)*(0.3888888888888889*height))/280)/scaleFactor`. O1:5632–5639,6020–6029,6060–6075. Das ist OP.GG-spezifische Skalierung, nicht als Companion-Kalibrierung übernehmen.

Progress kommt aus `window.api.on("jungle-camps")`, nicht aus Live-Client Camp-Events. Bei `alive===false && icon_status==="0"` wird eigenes West-/East-Camp einmal in `V.current` aufgenommen: `{camp:name,time:round(Date.now()-matchStartEpoch)}`; Epoche = `Date.now()-1000*gameTime`. Blaue Seite West, rote East. O1:5883–5973. O2:28885 registriert Overwolf GEP `jungle_camps`; O2:29114–29125 reicht Providerdaten an Renderer weiter. **Beobachtung:** GEP-Abhängigkeit. **Unbekannt:** interner Capture-/Memorymechanismus von GEP; nicht aus diesem JS als konkretes Memory-Read bewiesen. Für Companion jedenfalls keine freigegebene Quelle.

O1:5760–5870 sammelt sechs Camps, verwirft Trainingsmeldung bei benachbarten Zeiten ≤8000 ms und POSTet `timer/jungle-fullcamp` mit Campzeiten/Champion/Team/Queue/Profilfeldern. Das erklärt einen möglichen Statistikzulauf, beweist aber nicht die Serveraggregation hinter `/route/rank`. Keine Telemetrie kopieren und keine Accounts/Identitäten ausgeben.

OP.GG-Eventkeys und Blitz-IDs sind verschieden: O1:5330–5418 nennt `Blue West=jungle_camp_8`, `Red West=6`, `Gromp West=1`, `Wolves West=11`, `Raptors West=12`; East entsprechend `14,15,9,16,13`. Nie den Zahlenteil direkt in Blitz-ID oder Trackerindex umdeuten.

## 4. Datenquellen und Auslöser — Einstufungsvorschlag

Einstufung ist Repository-Policy, **keine behauptete Riot-/Vanguard-Freigabe**. Belege: `docs/DECISIONS.md:14–36,284–292,499–510`; [Riot Dokumentation](https://developer.riotgames.com/docs/lol) nennt statische Vorabdaten als Overlay-Usecase, verbietet unzugängliches Zusatzwissen/Entscheidungsdiktat.

| Quelle | Einstufung | Nutzbarer Umfang / Grenze |
|---|---|---|
| Öffentliche P1/P2 GETs | erlaubt | Statische Empfehlung; Anbieterrechte/Verfügbarkeit/Patchfrische bleiben ungeklärt. Keine Tokens erforderlich in untersuchten GETs. B1/O1/P1/P2. |
| LCU gameflow/Champion/Rolle/Team | erlaubt | Eigene Identität, Map/Session; nicht Campstatus. B4:235–267. |
| Live Client `gamestats` / `allgamedata.gameData.gameTime` | erlaubt | Spielzeit, Modus, mapNumber; Uhr ist kein Campabschluss. [Riot Game API](https://developer.riotgames.com/docs/lol#game-client-api). |
| Live roster/activeplayer, sichtbare Smite-Angabe | erlaubt | Eigener Jungler und Team/Champion, wie OP.GG; O1:5710–5734. |
| Sichtbare WGC-Minimap/HUD, lokales Template-Match/OCR | erlaubt | Nur sichtbare Beobachtung, kein Fog-of-War-Rückschluss als Fakt; bestehendes C3 erkennt Gegnerportraits, **keine Campabschlüsse**. C3:1–26,80–87; D-55. |
| Native Fullscreen-Ausgabe reiner Darstellungssnapshots | erlaubt-mit-D-65 | Nur Darstellung nach separatem DX11-/Custom-Gate. D-65:499–510. |
| Blitz dynamische Spieloffsets, native Camp-/Actorzustände/Killerposition | verboten | B4:346–355; N2 `0x18004fd99–0x180050165`, N7, N9: keine lokale Riot-API. Nicht mit Rendererfreigabe legitimieren. |
| OP.GG GEP `jungle_camps` | verboten für Übernahme im aktuellen Vertrag | Nicht als zugelassene Riot-API belegt; O2:28885,29114–29125. Interner Mechanismus unbekannt, deshalb nicht fälschlich detaillierten Memorypfad behaupten. |
| Gegnertracker-Posterior als eigene Clearkontrolle | verboten als Tatsachenquelle | Schätzung des Gegners, semantisch falsch für eigenes Camp. C4:1–8; C5:1–11. |

Offizielle Alternativbelege: [Live-Client Sample](https://static.developer.riotgames.com/docs/lol/liveclientdata_sample.json) enthält `gameData.gameTime/mapNumber`, `allPlayers.team/rawChampionName/summonerSpells/scores.creepScore`; [Event Sample](https://static.developer.riotgames.com/docs/lol/liveclientdata_events.json) enthält Dragon/Herald/Baron, **keine aufgeführten normalen Blue/Red/Gromp/Wolves/Raptors/Krugs-Kills**. Begrenzter negativer Befund der dokumentierten Beispiele, keine Aussage über jede künftige APIversion. CS allein identifiziert weder Camp noch Killer; daraus keine echten Camp-Haken erzeugen.

## 5. Zustandsautomat und Trigger

### Blitz — Beobachtung plus gekennzeichnete Rekonstruktion

N1: `0x18004ed06–0x18004ed8e` verlangt verfügbare interne Spiel-/Spielerstrukturen, boolesche Gates, ein internes Feld==1, **Map11** und nichtleeren konfigurierten Pfad. Bedeutung des unbenannten Felds `+0x258==1` nicht sicher rekonstruiert; nicht pauschal als Rolle JUNGLE beschriften.

N2 verwendet 40-Byte-Campeinträge mit ID `+0`, Soll `+4`, Ist `+8`, Killer `+0xc`, Zustand `+0x10`. Zustände0→1 bei nativer Campflag, 1→2 nach Campflagwechsel. **[INFERENCE]** Pending→Spawned→Done, gestützt durch N5 und gleichnamige Flutter-Modelle, aber das Legacyflag ist nicht im Binary als `isAlive` symbolisiert. Istzeit wird beim Wechsel aus Spielzeit gespeichert; Killer wird aus nativen Spieler-/Positions-/Score-Vergleichen ermittelt, nicht nur statisch vorhergesagt. N2: `0x18004fd99–0x180050165`. Bei Done kann Identität ungleich aktivem Spieler als „Stolen“ erscheinen (N5: `0x1800509b8–0x180050a11`).

N2: `0x18004fc2a–0x18004fc68` endet/entleert sichtbare Route bei **Spielzeit > letztem Sollwert +45 s** (`0x180152b6c=45.0`). Kein pauschales 240 s. Erledigte Einträge werden nicht erneut als aktive Minimapziele aufgenommen (`0x18004fd3b`). Verfügbarkeits-/Minimap-UI-Gates können ebenfalls ausblenden (N3: `0x18004ef49–0x18004f15c`). Konkrete Fokus-/TAB-/Ende-Semantik und Flutterparität nicht live geprüft.

### Companion — empfohlener eigener Vertrag [INFERENCE / Entwurf]

| Zustand | Eintritt/Übergang | Ausgabe |
|---|---|---|
| disabled | eigener Route-Schalter aus | Keine Route, Tracker unberührt |
| waiting_game | keine aktuelle Map11-Session/eigene Identität | Keine Ingamegeometrie |
| loading | identifizierter eigener Jungler, Champion/Seite fest | Providerabruf an Session binden |
| unavailable | keine passende Route/Providerfehler/unbekannte IDs | Keine erfundene Ersatzroute |
| needs_calibration | Route vorhanden, Minimaplayout unbestätigt | Optionale Liste, keine falsch verankerten Marker |
| visible | Route+aktuelle Session+Kalibrierung+Overlaygate | Nummern/Linien + Quellenlabel |
| timed_out | >240s im OP.GG-Modell; bei Blitz-Zeitplan >lastExpected+45s | Ausblenden gemäß klar gewähltem Modell |
| session_reset | Partie/Seite/Champion wechselt, Uhr rückwärts, Ende | Route/Progress verwerfen, verspätete Antwort ignorieren |

240s ist Empfehlung bei OP.GG-Daten, nicht behaupteter allgemeiner Spielmechanismus. Ohne Sollzeiten statische Route bis Limit, ohne Haken/aktuelles Camp. Mit belegten Sollzeiten Option „Zeitplan“: Highlights zeitbezogen, **nicht** „gerade am Camp“. Tatsächliche Bestätigung nur durch explizite Nutzereingabe oder später separat belegten sichtbaren Beobachter. Keine eigene Eingabeautomation.

## 6. Konstanten und Timings

| Wert | Bedeutung | Quelle |
|---|---|---|
| 30 s | Blitz Fetchcache nach Aufruf, stale unbegrenzt | B1:62–71 |
| >3 Punkte | Langroutenkorrektur | B1:93–99 |
| 90 s | FlatBuffer-Sollzeitdefault, nicht tatsächlicher erster Spawn | B7:28–31 |
| lastExpected+45 s | Legacy-Blitz Abschaltgrenze, strikt > | N2:0x18004fc3a–0x18004fc56; Konstante0x180152b6c |
| 1200 Welt-Einheiten | Grenzwert im nativen positionsbasierten Killervergleich [INFERENCE: Distanz] | N2:0x18004fd19,0x18004fe21–0x18004ff30 |
| 5 s | Zeitfenster zum Verwerfen interner Kandidaten | N2:0x18004fd21,0x180050139–0x180050154 |
| <=240 s | OP.GG Route sichtbar | O1:6100–6103 |
| 8000 ms | OP.GG Trainingsupload-Ausschluss bei zu kurzer Campfolge | O1:5762–5775 |
| 32×32 /14px | OP.GG Campicons/Nummer | O1:5647,6128–6138 |
| 0.0031 | Blitz Markergröße relativ zur projizierten Minimapbreite, weitere Stylefaktoren unten | N3:0x18004f2aa; N7:0x180075eb7–0x180075eff |

## 7. Geometrie, Koordinaten und Skalierung

### Beobachtung Blitz

N3 löst `ClientStates/Gameplay/UX/LoL/LoLMinimap/UIBase/Minimap/MinimapContent` auf (`0x18004efa2–0x18004f110`). Campposition wird vom nativen Campobjekt geholt (`0x18004f1fe–0x18004f2a6`), über N7 in Minimapkoordinaten umgesetzt. N7 rechnet x/worldWidth*minimapWidth+left und y=top+height−z/worldHeight*height [INFERENCE aus Fließkommarechnung `0x180075e23–0x180075eb7`]. Keine feste 1920×1080-Pixeltabelle. Interne Spieladressen/Offsets der Projektion nicht übernehmen.

N3 zeigt nummerierte Campkreise, Verbindung **Linie** zwischen aufeinanderfolgenden Campmarkern und einen expandierenden Kreis am ersten aktiven Ziel. Geometrische Aufrufe: gefüllter Kreis `0x18004f329→0x1800cb440`, Kreisoutline `0x18004f371/0x18004f3d4→0x1800cb350`, Verbindung `0x18004f4b2→0x1800cc950`. Kreisfunktionen wurden separat disassembliert (Kreis-PathArc/Fill bzw. Stroke). **Pfeilspitzen sind in diesem Legacyzweig nicht belegt**, nicht aus Marketingvorschau erfinden. Schrift weiß, Schatten schwarz (`0x18004f6b5–0x18004f6e7`), zentriert mit0.5/0.5. Nicht-erster Marker skaliert0.9 (VA0x18004f1aa), erster1.0; erster Ringfortschritt ist `(phase + frameDelta*1) modulo1` (`0x18004f391–0x18004f3fc`).

N8-Defaults: Schriftfaktor16, Verbindungsbreite3.5, Kreisradius13, Pulsradius-Zusatz5, Pulsgeschwindigkeit1; Farbe erstes Ziel RGBA **(255,148,23,120)**, weitere Ziele **(255,255,255,120)**. Schwarze Outline RGBA(0,0,0,1) wird aus Initialisierung `+0xac…+0xb8` genutzt. Diese Größen werden mit dem von N7 erzeugten Maßstab `minimapWidth*0.0031` multipliziert; z.B. Radius13*S, Schrift16*S, Verbindung3.5*S. Quellen N8:0x180034851–0x1800348d5; N3:0x18004f19d–0x18004f1f8,0x18004f2dc–0x18004f2eb,0x18004f42b,0x18004f666–0x18004f675. Beispiel 300px-Minimap → S0.93, Radius12.09px (berechnet, keine Live-Messung).

### Companion: vorhandene 12 Campanker, NICHT miteinander vermischen

C2:87–198 hat stabile **Scoutr-/Estimator-Minimapfraktionen**; C6:68–85 hat **Riot/CDragon-Map11-Locators** mit Welt-x/z, normiert `u=x/14850,v=1-z/14850`. Die Fraktionen unterscheiden sich. Beide wiederverwendbar entsprechend ihrem Kontext, aber kein Umsortieren von `LOCATIONS` oder stilles Mischschema.

| Camp | C2 Index: u,v | C6 Locator: Welt-x,z |
|---|---|---|
| Blau Red | 2: .541,.718 | OrderRedBuff1: 7765.244141,4020.187012 |
| Blau Blue | 3: .271,.478 | OrderBlueBuff1: 3821.488525,7901.054199 |
| Rot Red | 4: .489,.282 | ChaosRedBuff1: 7101.869141,10900.546875 |
| Rot Blue | 5: .756,.540 | ChaosBlueBuff1: 11031.728516,6990.844238 |
| Blau Raptors | 6: .487,.636 | OrderVultures1: 6706.678223,5521.043945 |
| Blau Wolves | 7: .284,.567 | OrderWolves1: 3780.627930,6443.983887 |
| Blau Gromp | 8: .179,.440 | OrderOwlBear: 2110.627930,8450.984375 |
| Blau Krugs | 9: .577,.811 | OrderGolems1: 8482.470703,2705.947998 |
| Rot Raptors | 10: .539,.373 | ChaosVultures1: 7986.997070,9471.388672 |
| Rot Wolves | 11: .752,.447 | ChaosWolves1: 11008.152344,8387.408203 |
| Rot Gromp | 12: .855,.560 | ChaosOwlBear: 12703.628906,6443.983887 |
| Rot Krugs | 13: .444,.204 | ChaosGolems1: 6317.092285,12146.458008 |

C2:11–13: Ursprung links oben, blaue Basis links unten. C6 nennt öffentlichen [Map11-Datensatz16.20](https://raw.communitydragon.org/16.20/game/data/maps/shipping/map11/map11.bin.json), MapLocatorArray `{a250382e}`; die lokalen Zahlen oben sind direkt in C6 belegt. [INFERENCE / Entwurf] Route auf Locatoranker C6 stützen, Gegnerposterior auf C2 belassen. Beide projizieren in dasselbe bestätigte Minimaprechteck, nicht ihre Punktkoordinaten gleichsetzen.

Empfohlene Projektion [INFERENCE]: in physischen Clientpixeln `px=rect.x+u*rect.width`, `py=rect.y+v*rect.height`, danach bestehende Client→Overlay/CSS-DPI-Transformation; Linien zwischen Markerzentren, an Kreisradius gekürzt. `flipMinimap` verschiebt **das Rechteck** an die andere Bildschirmseite, rotiert nicht eigenmächtig die Weltkoordinaten. Maßstab, HUD, Clientgröße, Terrain und Flip gehören zum Kalibrierungsschlüssel (C6:100–125). Kein globales HUD-scaling doppelt anwenden. C7:67–103 berechnet nur Kalibrierungskandidaten, Header:5–8 verlangt Nutzerbestätigung; C6:120–130 hat keinen universellen Map11-Pixelpreset. Ohne bestätigtes Rect keine Minimapmarker; Liste darf getrennt verfügbar sein.

## 8. Assets und Kopierbarkeit

* Blitz-Championbild: `https://blitz-cdn.blitz.gg/blitz/lol/champion/{championKey}.png`, binär via axios, Single-image-RAMcache B1:74–85; B2:79–82,189–190; B3:170–173. Das ist kein Campicon-Schema.
* Legacy Route benutzt programmatisch gezeichnete Kreise/Lines/Text; **keine nachgewiesene separate Pfeil-/Camp-Bitmap nötig** (N3/N8). RobotoBold-String paddr1383920 im Native-Report ist nur Fontname, kein Lizenznachweis.
* OP.GG baut Bild-URL `https://desktop-app-data.op.gg/desktop/app/assets/images/{token}.webp`, 32×32 im UI (O1:6128–6133). `Gromp.webp` öffentlich GET erfolgreich, tatsächliche Datei128×128. Weitere aus dem Code ableitbare Namen `Blue.webp,Red.webp,Wolves.webp,Raptors.webp,Krug.webp`; **nicht alle einzeln abgerufen**. Keine lokalen Campdateien im namensbasiert durchsuchten Snapshotbaum gefunden; das ist keine Vollinventur eingebetteter Ressourcen.
* Flutter `AssetManifest.json` im Snapshot ist `{}`; das beweist nicht, dass `resources.dat`/Code keine Bilder enthält. Gefundene Strings `icons/roles/jungle.svg` Datei-Offset6528816, `icons/arrow-right.svg`6261312 haben keinen belegten Bezug zum Jungle-Route-Pfeil; nicht als kopierbare Routeassets deklarieren.
* **Rechtliche Grenze:** Blitz `readable/package.json:12` ist `UNLICENSED`. Fremdcode/Grafiken daher **nicht zur unveränderten Übernahme freigegeben**. Öffentliche URL ist kein Copyrightgrant. Empfohlen: eigene SVG-/Canvas-Kreise, Linien, Nummern und vorhandene rechtlich eingeordnete Riot-/CDragon-Ressourcen. Technisch herunterladbar ≠ rechtlich kopierbar.

## 9. UI, Animation und Simple/Detailed

**Beobachtung:** Blitz kombiniert Minimaproute mit Benchmarkpanel, nicht entweder/oder. N3: Minimaproute; N4: „1st Clear“ als Gesamtziel und Zeitdifferenz; N5: einzelne Campzeilen mit Sollzeit/Differenz oder „Stolen“. N4:0x180050882 vergleicht Displaytyp1 vor Detailzeilen — **Simple** behält Gesamtzeile, **Detailed** zeigt Campdetails. N4:0x1800508e2–0x180050914 begrenzt abhängig vom weiteren Gate die Zeilen; vollständige globale Panel-/Collapsed-Semantik nicht rekonstruiert. Schrift- und Minimapdaten sind Legacybeleg, nicht Flutter-Screenshot.

**[INFERENCE / Entwurf]:** Companion Simple = Nummern/Linien + knappe Quellen-/Routenkennung; Detailed = zusätzliche Sollzeiten/Herkunft und Campfolge. Keine Pro-Gates. Bei OP.GG fehlen Sollzeiten: Detailed zeigt Reihenfolge und beobachtete Häufigkeitszahlen, nicht erfundene Zeiten. Farben/Nummern müssen auch ohne Animation verständlich bleiben. Puls am empfohlenen Start/zeitplanbezogenen Ziel ist kosmetisch, nicht Behauptung tatsächlichen Aufenthalts. Tooltip/Settings dürfen klicken, Ingame-Layer durchklickbar. Keine Riot-Eingaben, kein Auto-Pathing.

## 10. Wörtlich belegte Code-Stellen

Die Ausschnitte sind **Belege**, keine Lizenzfreigabe zur Quellcodekopie.

B1:62–66:
```js
if (!cache || Date.now() > lastFetch + 1000 * 30) {
  lastFetch = Date.now();
  const result = await axios.get(URL);
  cache = result.data;
}
```

B2:88–94:
```js
jungle_paths:
  championInfo && junglePaths && junglePaths[championInfo.championKey]
    ? mapTimesToRank(
        get(lolSettings, "csBenchmarks.leagueDivision", ""),
        junglePaths[championInfo.championKey][championInfo.team],
      )
    : [],
```

B3:132–135:
```js
const flatJunglePathArray = overlay.jungle_paths.map((entry) =>
  JunglePathData.createJunglePathData(builder, entry.index, entry.expected_time, 0, 0),
);
```

O1:6100–6103:
```js
c["lol-jungle-path"] &&
  ("CLASSIC" === f || "PRACTICETOOL" === f || "SWIFTPLAY" === f) &&
  s &&
  (null == s ? void 0 : s.gameTime) <= 240 &&
```

C6:85 (bestehender eigener Code, wiederverwendbar):
```js
const worldPoint = (x, z) => ({ x: x / 14850, y: 1 - z / 14850 });
```

## 11. Erlaubte Alternativen und Companion-Ist

**Minimal vollständiges zulässiges Verhalten [INFERENCE / Entwurf]:** eigener Jungler über vorhandenen LCU/Live-Kontext; statische Route abrufen; expliziter eigener Enable-/Simple-/Detailed-Schalter; Marker in kalibriertem Minimaprechteck und optional Liste; Session-/Ende-/Zeitgrenze räumt auf. Keine künstliche Echtzeitmessung. Route kann bereits vor Spielstart gewählt werden; kein Aufruf von Replay-API/Spielsteuerung erforderlich. Quellen B1/B2, O1 und Riotlinks §4.

**Fortschritt ohne Memory:**
1. `gameTime` für globale Sichtbarkeitsgrenze und optional **Sollzeit**. Kein „erledigt“ bei Erreichen einer erwarteten Sekunde.
2. Explizite Nutzerbestätigung als `manual`, nicht als gemessener Kill; damit keine automatisch erkannte stolen-/Zeitdifferenz behaupten.
3. Optional später eigener sichtbarer Campdetektor: belegte Aufnahme des sichtbaren eigenen Camps/HUDs; Nähe eines Championicons, verschwundenes Minimapicon, Fog oder CS-Differenz sind allein **kein** Beweis eines eigenen Kills. Fehlende Aufnahme → unknown, kein Nachholen aus verborgenem Zustand.

**Ist, direkt gelesen:** C1:1–23 opt-in read-only WGC-Observer, eigenes Event/Config, LiveTTL1200ms/FrameTTL3500ms/ClockTTL15s/CV6Hz; C1:91–113 Snapshot `geometry,jungler,probability,sighting` — keine Route. C3:1–26 arbeitet rein auf BGRA-Minimappixeln und Gegnericon-Templates, kein Campmodell. C4:1–8 modelliert deterministische **gegnerische** Wahrscheinlichkeiten; C2:1–7 warnt ausdrücklich vor Änderung der 61-Knotenreihenfolge. C5:1–24 besitzt `get_jungle_tracker_snapshot`, `set_jungle_tracker_config`, Event `jungle-tracker`, `jungleTracker_v1`, Panel `jungler`; Heatmap/Panel separat C5:716–775. C6:68–97 besitzt eigene statische Campanker; normale Camp-Timer sind dort manuell, keine automatische Route.

**Abgrenzung [INFERENCE / Umsetzungsvorgabe]:** eigenes Route-State/Setting/Event/Overlayelement; keine Umdeutung des Junglerpanels, kein Reset des Gegnerestimators, keine Ergänzung/Sortierung des C2-Arrays. Gemeinsame reine Geometrie darf übernommen werden, Observer-/Backendwechsel darf nicht aus Abschalten des Trackers die statische Route abschalten. Route und Heatmap müssen gleichzeitig darstellbar sein; Route nutzt ruhige dünne Linien/Nummern, Heatmap behält „Schätzung“-Kennzeichnung. Diese Spec ändert keinen dieser Verträge.

## 12. Beobachtungen, Folgerungen, Unbekannte / Abdeckungsmatrix

| Analysefrage | Ergebnis | Grenze |
|---|---|---|
| Blitz URL/Parameter/Schema/TTL | beantwortet, B1/B2/P1 | Antwortänderung künftig möglich; kein Patch-/Updatefeld |
| Camp-IDs und Reihenfolge | beantwortet, N6/P1 | Nur tatsächlich gelieferten Pfad verwenden, keine automatisch erfundenen Varianten |
| Rang-/Simple-/Detailed | beantwortet für JS/Legacy, B1/B2/N4 | OTA-/Flutter-UX nicht live bestätigt |
| Minimap vs Panel, Marker, Linie, Puls, Farbe | beantwortet für Legacy, N3/N4/N8 | Keine belegten Pfeilspitzen, Flutter-Pixelparität offen |
| Map11 Koordinaten/Projektion | vorhandene Companionanker und native Projektion belegt | Native Runtime-Camppositionen nicht ausgelesen; Geometrie vor Anzeige kalibrieren |
| Echter Campfortschritt | nativer Pfad/GEP belegt, nicht übernehmen | Exakter Legacy-Campflagname/GEP-interne Erfassung offen |
| Blitz/OP.GG Timing | Blitz lastExpected+45, OP.GG<=240 belegt | Flutter-Timegate offen |
| OP.GG Endpoint/Felder/Auswahl | beantwortet, O1/P2 | Patch, Rangpopulation, Statistikfenster nicht geliefert |
| Assets | OP.GG-Pfad und Grompdatei belegt; primitives Blitzrendering | Rechte/weitere eingebettete Assets offen |
| Companion-Tracker kompatibel halten | direkte Ist-Grenze belegt, §11 | Keine Programmänderung/Tests in dieser Recherche |

**Unbekannt und Klärungsweg:** Exakte aktive Flutterdarstellung/Timing und Pixelabnahme benötigen autorisierte passive Beobachtung bzw. Screenshots **durch Orchestrator**, nicht Start der Fremd-App durch diesen Auftrag. Vollständiger Dart-AOT-Callgraph wäre separater Offlinepass; vorhandene Strings wurden nicht als dekompilierter Code ausgegeben. Anbieterpatchfrische/Lizenz/Statistikpopulation benötigt dokumentierten Anbieter-Vertrag oder Metadaten, nicht Ableitung aus erfolgreichem GET. Legacy-Campflagname kann durch weiteres Offsetregistry-Xrefen geklärt werden; für den zulässigen Entwurf ist die native Quelle ohnehin ausgeschlossen.

## 13. Offene Fragen an den Orchestrator

1. **Providerentscheidung:** OP.GG-Häufigkeitsroute als Standard (keine Sollzeiten, klare Semantik) oder Blitz-Route mit deutlich ungepatchten historischen Sollwerten? Empfehlung OP.GG-Reihenfolge, Blitz-nahe Darstellung; keine stillschweigende Kombination von OP.GG-Reihenfolge mit Blitz-Zeiten.
2. **UI-Abnahme:** Soll eigenes Overlay Simple/Detailed zusätzlich eine verschiebbare Campfolge besitzen? Belegt sind beide Darstellungsmodelle, keine zwingende Pixelkopie.
3. **Progressvertrag:** Statische Empfehlung/optional Sollplan jetzt zulässig; automatische echte Abschlussmessung benötigt eigene sichtbare Evidenz. Keine Freigabe für GEP/Memory unter D-65 ableiten.
4. **Freigabe von Anbieterressourcen:** öffentliche Erreichbarkeit ist belegt, Nutzungsrechte/Verteilung und aktuelle Patchpopulation nicht. Vor Auslieferung klären; eigenes Vektor-UI braucht keine fremden Camp-/Pfeilassets.

### Übergabe

Geschrieben: `docs/research/overlays/2026-10-16/spec-jungle-route.md`.
RE-Arbeitsquellen: vorhandene Snapshots `…/2026-10-16/Blitz/` und `…/2026-10-10/OP.GG/`; keine neue Extraktion. Nur die benannte Spec erstellt. Keine Builds/Tests/Formatter oder Ingamechecks ausgeführt; diese Recherche behauptet keine Laufzeitparität oder Riot-Freigabe.
