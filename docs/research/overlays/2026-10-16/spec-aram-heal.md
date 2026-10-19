# Feature 1 — `aram-heal`: ARAM-Health-Relic-Timer

Stand 2026-10-16. Ziel: Countdown direkt auf der Minimap am Relikt, UX-Vorbild Blitz **3.0.9.168**, Vergleich OP.GG **3.1.4.0**. Statische Analyse, keine Fremdbinaries geladen/ausgeführt, keine Partie gestartet. Keine Pixelparität ohne Laufzeitbeleg behauptet.

## Quellenkonvention und Umfang

- **B** = `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/Blitz/`.
- **O** = `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/`.
- **N** = `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/native-reports/`.
- **BL** = B`original/resources/binaries/blitz_league.dll`, SHA-256 `beaddc7d2959571cb44dcdcda9b23a3e205db161b165329c61d13bfb16e5d5c3`.
- **BO** = B`original/resources/binaries/blitz-overlay.dll`, SHA-256 `f20f03f72727433d2a8870beb55545c605d39989337f5e81c80ffe6603ae0ddd`.
- **DART** = B`original/resources/binaries/flutter/app.so`, SHA-256 `60454c20f6eeb831534c6e0396dd520bd90cb35b857ee30f77a833b23c8c51e1`.
- **OL** = O`readable/assets/react/LoL.c4a25cd8.bundle.js`; **OM** = O`readable/assets/main/main.js`.
- Native `VA` sind statische virtuelle Adressen bei Imagebase `0x180000000`; `paddr` sind Dezimal-Dateioffsets, **keine** Zeilennummern. Inventar: B`reports/native-inventory.json`, jeweilige Einträge. Native Beobachtungen stammen aus read-only radare2-Disassembly der Kopien und rabin2-Berichten, nicht aus REA-Decompilation.
- REA-JS-Analyse wurde angefordert; MCP antwortete nach 30 s mit Timeout. Retained Ergebnis anschließend gefunden: `ev_4bf45894beb3aa21fef2ac5b018c7afce76d4e726eed987120edc20dad940e00`, Ansicht `ev_4815df3fc9c09aea57ab557f25eb9acbafc0054df1983f813c1ac16330d0adf4`. **Partial**, semantisch truncated, 4318 Limitations; kein Vollständigkeits-/Negativbeweis. Konkrete JS-Aussagen unten daher mit frisch gelesenen 3.0.9-Zeilen.

## 1. Zusammenfassung + Empfehlung Blitz vs. OP.GG

**Beobachtung:** Blitz hat zwei Pfade: ohne Beta `blitz-overlay.dll`, mit `optedIntoBeta === true` `blitz_league.dll` plus Flutter-external. Patchgrenze für Old-DLLs ist `16.17.0` (B`readable/src/gameHandlers/lol/index.js:85-106`; B`readable/src/injection-manager.js:16-20`). „Exakt wie Blitz“ bezeichnet daher ohne Festlegung der Variante kein eindeutiges Renderziel.

**Empfehlung [INFERENCE]:** Blitz-Legacy als **Format-/Positionsvorbild**, OP.GG als **explizit belegten Vier-Relikt-Katalog** verwenden, aber **keine fremde Datenerhebung kopieren**. Blitz liest internen Timer-/Minimap-Zustand; OP.GG konsumiert GEP. Für Companion ist sichtbare, sitzungsgebundene WGC-Erkennung die passende Datenalternative. Exakte Beta-Font-/Kreisparität ist nicht belegt und darf nicht als erfüllt gelten. OP.GG ist leichter rekonstruierbar, trifft den Blitz-Look aber nicht: stets `m:ss`, drei Farbklassen, feste CSS-Anker statt Blitzzahlformat/interner Weltprojektion (OL:5447-5541,5636; BO VA `0x180053880–0x180053a36`).

**Daten-Empfehlung [INFERENCE]:** Beobachtetes Relikt-Verschwinden startet erst nach belastbarer Identitäts-/Sichtbarkeitsprüfung; ein bei Detektorstart bereits fehlendes Icon liefert **keine** Aufsammelzeit. Wenn möglich sichtbaren Scoreboard-Timer lesen und auf die Minimap übertragen. Niemals fehlende Erkennung als „verfügbar“ ausgeben. D-04 braucht eine ausdrückliche quellengestützte Konkretisierung, D-65 erlaubt keine versteckten Daten (Repo `docs/DECISIONS.md:33-36,284-293,499-507`).

## 2. Blitz-Verhalten

### 2.1 Beobachtung — Setting bis Renderer

1. `HEALTH.enabledKey = "isHealthRelicOverlayEnabled"` (B`readable/src/gameHandlers/lol/constants.js:3-5`).
2. `getSettings()` erzeugt `overlay.health`; `getHealthRelicTimersSettings()` gibt `{ enable: lolSettings[HEALTH.enabledKey] || false }` (B`readable/src/gameHandlers/lol/overlaySettings.js:122-123,212-215`). Fehlender Wert deaktiviert; kein Respawnwert in dieser JS-Einstellung.
3. Flatbuffer: `FeatureTimer.createFeatureTimer(builder, isActive(overlay.health), true)`; `Configs.addHealthTimers` (B`readable/src/gameHandlers/flatbuffers/index.js:104-105,221`). Zweiter Parameter bedeutet `alwaysVisible`, nicht Pickup-Erkennung (B`readable/src/gameHandlers/flatbuffers/generated/flatbuffers-lol/feature-timer.js:24-49`).
4. `generateOverlaySettings("1001", ...)` wird via `SendIpc(BLITZ_IPC_CHANNELS.producers.game, ...buffer)` an Spielseite gesendet (B`readable/src/gameHandlers/lol/index.js:110-124`). Nach Injection werden dynamische Offsets als JSON-Identifier `1000` gesendet (ebd.:337-358).
5. Rückweg: `SAVE_SETTINGS = "200"`; `parsed.healthTimers()` → `isHealthRelicOverlayEnabled`, anschließend `updateLolSettings(data)` (B`readable/src/gameHandlers/flatbuffers/index.js:28,258-267`; B`readable/src/gameHandlers/lol/index.js:485-487`).
6. **Default/Legacy:** native Timerinstanz unter BO VA `0x1801a42e0`, Konstruktor VA `0x180034713–0x18003480f`, vtable `0x18014ffa8`; Timerzustand VA `0x180051610`, Zeichnen VA `0x180051150`, gemeinsamer Zahlzeichner VA `0x180053880`. Map-12-Health-Toggle wird an Objektfeld `+0xb9` geprüft (VA `0x18005182f–0x180051840`); Settings-Menü nennt auf Map12 „Health Timers“ (VA `0x180055df6–0x180055e46`). **Kein Electron-Offscreen-Health-Renderer in diesem belegten Pfad.** Electron-LoL-Pfad ist im JS als Loading-Screen geschaltet und bei Beta aus (B`readable/src/gameHandlers/lol/index.js:190-219`).
7. **Beta/Flutter:** DART enthält `AramHealthTimersOverlay`, `MinimapTimersDisplay`, Provider und vier `healthRelic`-Namen; das beweist Feature-Implementierungsidentitäten, nicht ausgeführte Darstellung. Konkrete Offsets siehe §8. [INFERENCE] Darstellung ist Flutter, native DLL liefert Snapshot; keine Dart-Quellrekonstruktion aus Dateinamen behauptet.

### 2.2 Beobachtung — wie Daten erhoben werden

BL Camp-Produzent VA `0x18002b740`: Map12/Map11-Gate VA `0x18002b8e0–0x18002b917`; dynamische Offset-Map, Basis plus Offset und Pointer-Dereferenzierungen VA `0x18002b857–0x18002b876`, Campcontainer VA `0x18002b9b7–0x18002b9d6`. Ausgabe enthält `hash`, `isAlive`, `deathTimer`, `respawnTimer`, `position` (VA `0x18002c719–0x18002ca88`), eingebettet als `camps` im Snapshot (VA `0x180032aea–0x180032b33`).

Entscheidend: BL VA `0x180072100` sucht dynamischen Schlüsselhash **`0x4fd0240c`**, dereferenziert den Container und liest den Timerfloat bei gefundener ID (`0x180072137–0x1800721f0`). Dieser Hash ist FNV-1a32 des gelieferten Strings **`NeutralMinionTimers_respawns`** (N`beadd…/strings.json`, paddr **1317752**). Derselbe Zugriff im Legacy BO VA `0x180074010–0x1800741a0`; String dort paddr **1354736**. BO Timerzustand verwendet das Ergebnis bei Map !=11 (VA `0x180051f55–0x180051fa9`), Renderer zeichnet daraus `ceil(respawnAt-gameTime)>0` (VA `0x180051391–0x1800513b6`; Rundungshelper VA `0x180112df0`, SSE-Implementierung `0x18012c290`: `roundss ...,0xa`, aufwärts).

**[INFERENCE, stark]:** Das ist Zugriff auf internen Spielprozesszustand mit gelieferten Offsets, nicht Live Client API und nicht Bilderkennung. Grundlage ist die gesamte Kette aus Injection-Auswahl, Offsets-IPC, dynamischen Pointerzugriffen und identifiziertem NeutralMinionTimers-Feld. Ein bloßer `ReadProcessMemory`-Import ist dafür weder erforderlich (DLL ist injiziert) noch als Beleg benutzt. **Verboten für Companion.**

**Unbekannt:** genaue interne Objekt-/Hashzuordnung aller vier Relikte; wann Riot den Campzustand beim Pickup vs. Beam umstellt; Beta-Provider-Reset-/Reconnect-Regeln. Vorhandene `TFTObjectManager`-Strings alleine beweisen keine LoL-Reliktobjektliste. Keine belastbare OCR-/WGC- oder Live-API-Pickup-Kette im untersuchten Reliktpfad.

## 3. OP.GG-Verhalten

### Beobachtung

- Overwolf-Appobjekt und GEP-Paket: OM:28420-28422 (`A=5426`),28482-28483 (`GEPPackageName="gep"`, `app=c.overwolf`),28850-28885 (`t.gep`, RequiredFeatures `jungle_camps`,`augments`).
- GEP-Update `feature === "jungle_camps"` wird als `{key:e.key,data:r}` nach JSON-Konvertierung an Renderer `jungle-camps` und Store `lol:jungleCamps` gegeben (OM:29112-29125).
- Renderer hört `jungle-camps` (OL:5923-6021). Nur `data.alive === false` löst Änderung aus: icon_status `"1"` setzt für Nicht-Scuttle 30 s, `"2"` 10 s, `"0"` reguläre `respawnTime` ab **Empfangs-Wanduhr**. ARAM-Namen sind keine Scuttles; Sonderpfad `jungle_camp_5` betrifft die vier Relikte nicht (OL:5927-6012).
- ARAM oder KIWI wählen denselben `Ln`-Katalog; Toggle `lol-aram-heal-timer` und diese Modusstrings gaten Ausgabe (OL:5685-5688,6023-6027,6075-6080). Das Storefeld heißt `lol:game.mapId`, hier werden aber **Modusstrings**, nicht numerische Riot-Map-IDs verglichen.
- Erster positiver Live-Spielzeitwert wird gerundet; Zielzeit = `Date.now()+1000*(firstSpawn-parseInt(y))` (OL:6040-6063). Pro Zielzeit sofortiges Update und dann 1000-ms-Intervall, Rest `max(0,round((target-now)/1000))`; bei Null kein Text (OL:5480-5541).
- Bei `alive:true` gibt es in diesem Listener keinen expliziten Clear. Duplikate mit `alive:false` können denselben Timer erneut ab Empfang setzen; keine Event-ID-/Pickup-Deduplizierung hier. Beim Remount erfolgt FirstSpawn-Initialisierung statt nachgewiesenem historischen Pickup-Replay. Das sind Codebefunde, keine beobachteten Laufzeitfehler (OL:5923-6063).

**owutility-Abgrenzung:** O`reports/native-inventory.json:123-134` belegt `original/owutility.dll` (SHA `8a209e4a0381171f621166284beb0a726cb44a0c6969cc6cba750134438a891f`, PDB overlay-new). Der nachgewiesene Feature-Datenweg ist **GEP**, nicht ein JS-Aufruf „owutility liest Relikt“. Dessen Rolle als tatsächlicher Erheber ist **Unbekannt**, nicht aufgrund des Dateinamens gleichzusetzen. Öffentliche GEP-Doku beschreibt alive/vision/icon_status, aber keine belastbare ARAM-Pickup-Erhebungsmethode; siehe §11.

**Darstellung:** React-DOM im Legacy-Overlay. Offscreen `paint`-Frames werden `sendFrameBuffer()` übergeben (OM:91364-91384). Das belegt Renderer/Frameausgabe, keine Freigabe für Companion-Injection. Ob neuere Stratum-Pfade genau diese Timer rendern, ist hier nicht belegt.

## 4. Datenquellen und Auslöser — Einstufungsvorschläge

| Quelle / Zweck | Einstufungsvorschlag | Begründung / Beleg |
|---|---|---|
| Blitz interner NeutralMinionTimers-/TacticalMap-Zugriff | **verboten** | Injektions-/Offsetkette §2; D-01/D-04; D-65 erweitert nur Darstellung. |
| OP.GG GEP `jungle_camps` ungeprüft übernehmen | **verboten als ungeprüfter Ersatz** | Kein genehmigter Companion-Datenweg; interne Erhebung/Hidden-State-Grenze unbewiesen. GEP-Doku nennt Zustand auch enemy/ally, separat vision; §11. Nicht behaupten, GEP sei generell von Riot verboten. |
| Riot Live Client `gameData.gameTime`, `mapNumber`, `gameMode` | **erlaubt** | Offizielle API, Kontext-/Uhrquelle; liefert keinen belegten Reliktpickup. [Riot Live Client Doku](https://developer.riotgames.com/docs/lol#live-client-data-api). |
| LCU Gameflow/Queue/Map, lokale Minimap-/HUD-Konfiguration | **erlaubt** | Read-only Kontext/Geometrie nach D-01, keine Reliktzustandsquelle. Unbekannte Map nicht aus Modus erraten. |
| WGC sichtbare Minimap/Scoreboard + lokale Erkennung | **erlaubt**, kein automatisches Riot-Approval | D-55 erlaubt sichtbare Fensteraufnahme; nur sichtbare Daten, kein Memory/Hidden-State. Neue semantische Timerableitung ausdrücklich nach D-04 entscheiden. |
| Öffentliche statische Spawnzeiten/Anker | **erlaubt** | Keine aktuellen Hidden-State-Daten; FirstSpawn ist statisch, Wiederkehr braucht beobachtetes Ereignis. |
| Eigene native Fullscreen-Ausgabe | **erlaubt-mit-D-65** | Ausschließlich eigener DX11-Testprozess zuerst; League nur autorisierte Custom Games, keine Schutzumgehung. Keine Erlaubnis für Fremd-DLLs oder Prozessdaten. |
| Nutzerbestätigter manueller Start | **erlaubt als explizit manuell** | Nicht als automatisch erkannter Pickup ausgeben; D-04-Konflikt transparent entscheiden. |

## 5. Zustandsautomat

### Beobachtung — rekonstruierbarer OP.GG-Zustand

| Zustand | Auslöser | Folgezustand / Ausgabe | Quelle |
|---|---|---|---|
| Nicht initialisiert | kein positiver gameTime, `y=-1` | kein Timercontainer | OL:6051-6066 |
| FirstSpawn | erster positiver gameTime | target = wallNow + firstSpawn - round(gameTime) | OL:6040-6063 |
| Laufend | false alive + status0 | target = receiptNow +90s für Relikt | OL:5927-6012,5447-5476 |
| Laufend/korrigiert | false alive + status1/2 | target = receiptNow +30/+10s | OL:5927-5963 |
| Abgelaufen | Rest <=0 | kein Zahltext; Intervall beendet | OL:5499-5514,5540-5541 |
| Unverändert | alive=true | kein expliziter Transitionhandler | OL:5927 |
| Ausgeblendet | Toggle aus / anderer Modus / visible=false | keine Reliktzahlen | OL:6067-6080 |

### [INFERENCE] Empfehlung Companion (kein als Fremdcode ausgegebener Entwurf)

`unsupported` bei unbelegter Map/Variante; `unknown` ohne frischen Frame; `available-observed` erst bei erkanntem Relikticon; `pickup-pending` beim validierten sichtbaren Verschwinden; `countdown-observed` erst bei bestätigtem Timer/Beam oder eindeutig kalibrierter Transition; `due-unconfirmed` bei rechnerischem Nullpunkt ohne Wiedererscheinensbeleg. Reappearance korrigiert auf `available-observed`. Captureverlust/Alt-Tab/überdeckte ROI ist **nicht Pickup**. Neuer Matchkontext verwirft alle Ziele; Reconnect ohne sichtbaren Timer darf keinen historischen Countdown erfinden. Pro Relikt dieselbe Flanke nur einmal zählen. Zeitziele an Spielzeit statt `Date.now()` anbinden, damit Pause/Clockänderung nicht willkürlich abläuft. Das folgt D-04/D-55 und beseitigt die im OP.GG-Code sichtbaren Empfangszeit-/Duplikatrisiken (§3).

## 6. Konstanten und Timings

### Beobachtung — vollständiger OP.GG-Reliktkatalog

Quelle für **jede Zelle**: OL:5447-5476 (`Ln`), Auswahl ARAM/KIWI OL:5685-5688,6023-6027.

| GEP-Key im Paket | Name | Respawn | Erstspawn / initial countdown |
|---|---|---:|---:|
| `jungle_camp_1` | `red front` | 90 s | 105 s =1:45 |
| `jungle_camp_3` | `red back` | 90 s | 150 s =2:30 |
| `jungle_camp_2` | `blue front` | 90 s | 105 s =1:45 |
| `jungle_camp_0` | `blue back` | 90 s | 150 s =2:30 |

Weitere belegte Werte: status1→30 s (Nicht-Scuttle), status2→10 s (OL:5927-5963); Tick1000 ms, Rundung nächste Sekunde, clamp0 (OL:5480-5519); rot ≤10 s, blau ≤30 s, sonst normal (OL:5537-5541).

**Wichtige Semantik:** [LoL-Wiki Health Relic](https://wiki.leagueoflegends.com/en-us/Health_Relic) nennt vier Pads, äußere1:45/innere2:30, Respawn90 s **ab Beam**, Beam2.5 s nach Pickup. Das ist eine sekundäre Gameplayquelle, kein Blitz-Verhaltensbeweis. OP.GG setzt90 s **ab GEP-Empfang**; ob dieses Event Pickup oder Beam entspricht, bleibt unbekannt. Daher nicht pauschal „sichtbares Icon weg →90 s“ als exakt übernehmen; sonst möglicher systematischer2.5-s-Fehler. [Riot Patch26.9](https://www.leagueoflegends.com/en-us/news/game-updates/league-of-legends-patch-26-9-notes/#patch-aram-mayhem) bestätigt Mayhem-Pickup8% missing HP/Mana und AoE16→22%, **keine** Respawnregeländerung. Keine universelle Heal-Sprungschwelle daraus ableiten.

**Blitz:** Anzahl vier benannte DART-Enums belegt (§8); native Quelle benutzt bereits berechnete Respawnzeit statt hier belegter fixer90s-Konstante. Erste Spawnzeiten, ID↔Enum↔Pad-Mapping und abweichende Mapvarianten sind **Unbekannt im Blitz-Pfad**. OP.GG-Werte nicht als aus Blitz dekompiliert deklarieren.

## 7. Geometrie

### 7.1 Beobachtung — OP.GG feste CSS-Anker

Quelle **aller Pixelwerte** OL:5636 (kompletter styled-component-String; identisch5639). Basiscontainer280×280, `bottom:0`, `position:absolute`. Werte sind **left/bottom für die Timerbox**, keine nachgewiesenen Reliktmittelpunkte.

| Relikt | left | bottom | u=left/280 | vBottom=bottom/280 | top-Kante in top-down Koordinate |
|---|---:|---:|---:|---:|---|
| blue front |118 px|97 px|0.4214286|0.3464286|`280-97-labelHeight` |
| blue back |96 px|72 px|0.3428571|0.2571429|`280-72-labelHeight` |
| red front |152 px|129 px|0.5428571|0.4607143|`280-129-labelHeight` |
| red back |177 px|151 px|0.6321429|0.5392857|`280-151-labelHeight` |

Normierungen sind **[INFERENCE: arithmetisch abgeleitet]**, nicht zusätzliche native Konstanten. Boxbreite ist nicht fest; Padding2px4px. Für Pixelparität top nicht fälschlich `280-bottom` setzen und left nicht als Textzentrum lesen.

Beobachtete Formel (OL:6029-6033):

```js
S((((1 / 6) * o + 0.5) * (0.3888888888888889 * l)) / 280 / r);
```

`o=minimapScale`, `l=height`, `r=scaleFactor` (OL:5646-5652). Also CSS-Zoom `z=((m/6+0.5)*(7/18*H))/(280*dpi)`. Containerseite `Lcss=280*z`. Ursprung rechts unten `(Wcss-Lcss,Hcss-Lcss)` oder links unten `(0,Hcss-Lcss)`, wenn `flipMiniMap === "1"` (OL:6035-6039,6067-6074). **[INFERENCE]** physische Seite bei korrekter DPI-Kette `Lphys=(m/6+0.5)*(7/18)*H`. Beispiel H1080,m1,dpi1 ergibt280px; das ist Rechenbeispiel, keine Messung. Karteninhalt wird beim Seitenwechsel nicht zusätzlich rotiert. HUD-Scale-Korrektur für diese Reliktlabels ist in diesem Effekt nicht vorhanden; unbekannte HUD-/Skin-Abweichungen nicht als unterstützt behaupten.

### 7.2 Beobachtung / [INFERENCE] — Blitz Weltprojektion statt Ankertabelle

BO Zahlzeichner liest Objektposition X und Z über VA `0x18004a070` und ruft Projektor `0x180075d80` auf (VA `0x180053953–0x180053985`). Projektor verwendet dynamische Felder, identifiziert per FNV-1a32 gegen gelieferte Offsetnamen:

| Feld | Hash | BO String-paddr |
|---|---|---:|
| TacticalMap_x |0xbd54c445|1356720|
| TacticalMap_y |0xbc54c2b2|1356736|
| TacticalMap_width |0xd2f39511|1356752|
| TacticalMap_height |0xef46aae0|1356776|
| TacticalMap_world_scale_x |0x313a95db|1356656|
| TacticalMap_world_scale_y |0x303a9448|1356688|

Disassembly BO `0x180075e23–0x180075eff` ergibt **[INFERENCE, algebraisch aus Instruktionen]**:

`screenX = minimapX + worldX/worldScaleX * minimapWidth`

`screenY = minimapY + minimapHeight - worldZ/worldScaleY * minimapHeight`

`fontSize = round(0.05 * minimapWidth)` (0.05-Bits `0x3d4ccccd` bei BO `0x180053965`; Projektor Ausgabe drittes Float `0x180075ebc–0x180075eff`, Rundung `0x1800539ad`). Bei280px Karte folglich14px, **abgeleitet**, nicht fotografiert. Text zentriert durch Alignment(.5,.5), anschließend Textmaßabzug (BO `0x18005399d–0x180053a36`, `0x180092f2a–0x180092f5c`).

**Unbekannt:** echte vier Weltkoordinaten und worldScale-Werte zur Laufzeit; Beta-Formel/Fontgröße; Map14-, Koeshi-/Butcher's-Bridge-spezifische Anker. Keine Companion-Anker als Blitzwerte ausgegeben. Für Companion erlaubte WGC/Config-Kalibrierung verwenden, nicht TacticalMap-Speicherzugriffe.

## 8. Assets

### Beobachtung — DART-Dateinamen und Symbolstrings

Quelle N`60454…/strings.json`; DART ist ELF-AOT-Snapshot, hier paddr=vaddr der Strings. Dateinamen sind Herkunftshinweise, **kein verfügbarer Dart-Quelltext**.

| String / Datei im Paket | paddr |
|---|---:|
| `package:game_league_of_legends/src/overlay/minimap_timers/aram_health_timers_overlay.dart` |7002656|
| `AramHealthTimersOverlay` |6230352|
| `league_of_legends_aram_health_timers` |5505248|
| `ARAM Health Timers` |4752432|
| `Health Relic` |6095760|
| `healthRelic1` / `healthRelic2` |6797552 /6942576|
| `healthRelic3` / `healthRelic4` |5768160 /6272800|
| `…/overlay/minimap_timers/minimap_timers_overlay.dart` |4720480|
| `…/overlay/minimap_timers/widgets/minimap_timers_display.dart` |5354560|
| `…/overlay/minimap_timers/providers/live_minimap_timers.dart` |5489152|
| `…/data/live_game_data/models/live_camps_snapshot.dart` |6798096|
| `…/data/live_game_data/providers/live_camps.dart` |5963056|
| `…/data/live_game_data/models/live_minimap_position.dart` |6714912|
| `…/data/live_game_data/models/minimap_interface_snapshot.dart` |5972368|
| `…/data/live_game_data/providers/live_minimap_ui.dart` |5629888|
| `LiveCampSnapshot(isAlive:` / `respawnTimer` / `respawnAt` |4770464 /6907984 /6695728|

B`original/resources/binaries/flutter/assets/AssetManifest.json` ist `{}`. Daher keine lokale Relikt-SVG-/Fontdatei aus diesem Manifest belegbar. OP.GG-Reliktzahlen in OL:5447-6088 benötigen kein Reliktbild, sondern Text/CSS. **Übernehmbar:** belegte Logik/Koordinaten/Farbwerte (Auftragsfreigabe); nicht blind das gesamte Bundle oder fremde native Runtime. Fontfamilie Blitz-Legacy aus pointerbasierter Fontauflösung hier **Unbekannt**; Systemfont als „Blitzfont“ wäre erfunden.

## 9. UI / Animation

### Beobachtung — Blitz-Legacy

BO `0x180053880–0x180053a36`: Rest unter60s → `"%.0f"`, ab60s → `"%.0f:%02.0f"`; Voraufruf verwendet ceil. Farbe bei Rest **<30s** aus Feld+0x78, sonst+0x88. Konstruktor BO `0x18003474f–0x18003478f`: nah `(0.94,0.74,0.41,1)`, normal `(0.886,0.894,0.913,1)`. Als8-bit ungefähr **#F0BD69** und **#E2E4E9** [INFERENCE: Rundung Float×255]. Schwarzer Outlinewert `0xff000000`; vier diagonale1px-Versatz-Textzeichnungen plus Vordergrund in BO `0x180092f65–0x1800930d4`. Timerzahl zentriert auf projektiertem Objektpunkt, Größe5% Kartenbreite (§7).

Im belegten Zahlzeichner keine Kreisgeometrie, kein Fortschrittsring, kein pulsierender Effekt. **Nicht** daraus folgern, Flutter habe keinen Kreis. Diese Aussagen gelten nur für den untersuchten nativen Zahlaufruf. Null/negativer Rest wird nicht gezeichnet (BO `0x180051391–0x1800513b6`). Einstellungen liefern alwaysVisible=true; das bedeutet keine Nutzerklickpflicht (§2), nicht unbegrenzte Sichtbarkeit bei fehlendem Spielkontext.

### Beobachtung — OP.GG

OL:5636: `font-weight:bold`,10px im280er Basiskoordinatensystem; Padding2px4px; normal rgba(255,255,255,.6), ≤30s **#006DE2**, ≤10s **#D31A45** (Schwellen OL:5537). Acht1px-Textschatten **rgb(28,28,31)**; Border/Background/Radius sind dort **auskommentiert**, kein belegter Kreis. Ausgabe immer `m:ss` und bei0 kein span (OL:5540-5541). Kein Reliktklickhandler oder Countdown-Animation im Komponentenpfad OL:6078-6098. Variante ist daher kein „exakter Blitz“-Stil.

## 10. Übernehmbare Code-Stellen

Wörtliche Ausschnitte, Quelle jeweils vorher. Kein fremdes Binary ausgeführt.

B`readable/src/gameHandlers/lol/overlaySettings.js:212-215`:

```js
function getHealthRelicTimersSettings(lolSettings) {
  return {
    enable: lolSettings[HEALTH.enabledKey] || false,
  };
```

OL:5450-5454 (red front, eingerahmt im `Ln`-Objekt):

```js
name: "red front",
respawnTime: 90,
firstSpawn: 105,
countdown: 105,
```

OL:5480-5484:

```js
function Rn(n) {
  var e = new Date(),
    t = new Date(n).getTime() - e.getTime();
  return Math.max(0, Math.round(t / 1e3));
}
```

OL:5636 (CSS-String dekodiert, Zeilenumbrüche aus `\n`):

```css
.blue-front { left: 118px; bottom: 97px; }
.blue-back { left: 96px; bottom: 72px; }
.red-front { left: 152px; bottom: 129px; }
.red-back { left: 177px; bottom: 151px; }
```

Native BO Formatstrings `"%.0f"`, `"%.0f:%02.0f"` an VA `0x1801521c8`,`0x180152b38`, Aufrufer `0x1800538b4–0x18005391c`. Kompakte eigene Reimplementierung von Format/Projektion ist [INFERENCE] aus §7/9, kein rekonstruiertes Original-C++ behauptet. OP.GG-`Date.now()`-Reset nicht ungeprüft als Produktkonvention übernehmen (§3).

## 11. Erlaubte Alternativen, Genauigkeit, Fehlerbilder und Riot-Policy

### A. Sichtbare Minimap per WGC — Empfehlung [INFERENCE]

Grundlage: D-55 (`docs/DECISIONS.md:284-293`) autorisiert genaues League-Fenster, lokale OCR, keine Bildspeicherung/-Uploads, keine Eingaben. Auftrag benennt vorhandene `jungle_vision.rs`/`jungle_capture.rs`/`augment_capture.rs` als Infrastruktur; diese Spec analysiert Companion bewusst nicht erneut. **Kein Nachweis**, dass der bestehende Jungle-Worker Map12 schon unterstützt.

Erkennung pro kalibrierter Relikt-ROI: normalisierte Icon-/Pad-Merkmale vor/nach sichtbarem Pickup; Hintergrund-/Helligkeitswechsel alleine unzureichend. Erforderlich ist eine Folge aus zuvor sicher verfügbarem Relikt, bestätigtem Verschwinden bei weiter sichtbarer Karte und anschließendem passenden Timer-/Beamzustand. **Unbekannt:** exakte Pixeltemplates/Schwellen, weil keine genehmigten Laufzeitbilder vorliegen. Nicht als bereits validierten Detektor bezeichnen.

- Genauigkeit: räumlich gut bei gültiger Kalibrierung; zeitlich begrenzt durch Captureintervall und Flankenbestätigung. Bei Intervall Δt und n notwendigen Folgebildern [INFERENCE] Erkennungslatenz grob bis nΔt plus Verarbeitung; keine erfundenen Messwerte.
- Fehler: Champion-/Pingicons, Cursor, VFX, eigene Zahl verdeckt Quelle, Minimapseite/-größe, DPI, Colorblind-/Skinvarianten, Scoreboard/Overlay, minimiertes/verdecktes Fenster, Capturestale, FOW. Fehlende Sicht ist unbekannt, nicht sicher aufgepickt. Die Wiki markiert FOW-Interaktionen selbst als unvollständig; kein globaler Enemy-Pickup-Anspruch.
- Beamoffset:90s ab Beam vs. Pickup prüfen (§6). Bei 2.5s Wartephase nicht denselben Countdown zweimal starten.
- Aufwand: mittlerer bis hoher Detektor-/Kalibrieraufwand; bekannte WGC-Transportschicht wiederverwenden. Kein Benchmark/Fehlerratentest durchgeführt.

### B. Sichtbarer Scoreboard-Timer per WGC/OCR — bevorzugte Synchronisierung [INFERENCE]

Wiki belegt Relikt-Respawntimer oben auf dem Scoreboard. Nur wenn Nutzer es **selbst** öffnet, die vier sichtbaren Werte mit ihren belegten Pads korrelieren; keine automatische Taste. Vorteil: spätes Einschalten/erfasster Pickup verpasst kann korrigiert werden; source is actual displayed countdown rather than inferred pickup. Nachteil: nur gelegentlich sichtbar, Font/OCR und Pad-Zuordnung brauchen Screenshotbeleg; gleiche Farb-/DPI-/Captureprobleme. Keine Erlaubnis, verborgene Scoreboard-Daten aus Speicher zu lesen. Zeitunsicherheit entsprechend angezeigter Sekundengenauigkeit, nicht als millisekundengenau ausgeben.

### C. Live Client `allgamedata` / HP-Sprung — als Pickupquelle ablehnen

**Beobachtung:** Offizielles [Sample](https://static.developer.riotgames.com/docs/lol/liveclientdata_sample.json) hat `activePlayer.championStats.currentHealth`, `maxHealth`, `healthRegenRate`, aber die `allPlayers`-Einträge haben keine HP-/Koordinatenfelder; deren `position` ist Rollenfeld, keine Weltposition. `events.Events` zeigt Ereignisse, kein Reliktpickup-Vertrag; `gameData` hat Spielzeit/Modus/Mapnummer. Das Sample ist kein aktuelles vollständiges JSON-Schema, deshalb präzise: **kein dokumentierter Pickup-/Reliktzustand belegt**, nicht „API kann nie erweitert werden“.

**[INFERENCE]:** HP-Sprung des eigenen Spielers identifiziert weder welches von vier Pads noch ob Pickup oder AoE noch ob Heilquelle Relikt/Skill/Item/Regeneration/Levelup/Respawn ist. Damage im selben Poll kaschiert Heilung, volle HP erzeugt evtl. keinen Sprung, fremder Pickup ohne eigenes Heilereignis bleibt unsichtbar. Mayhem verändert AoE-Heal (Riot26.9), Antiheal-/Heilmodifikatoren variieren. Daher keine plausible genaue Automatik; höchstens schwacher Plausibilitätsindikator hinter visueller Identität, nicht Countdownstart. Aufwand hoch, Genauigkeit strukturell unzureichend.

### D. Öffentliche Daten / manuell

Statische105/150s FirstSpawn sind nachvollziehbar (§6), benötigen keinen Pickup. Öffentliche Matchdaten sind kein Live-Pad-Event. Manueller Start ist präzise nur bis zum Reaktions-/Zuordnungsfehler und muss ausdrücklich manuell bleiben. Keine automatische90s-Schleife: Relikte werden nicht bei Spawn automatisch konsumiert.

### E. GEP-Vertrag und Policygrenzen

[Overwolf `jungle_camps`](https://dev.overwolf.com/ow-native/live-game-data-gep/supported-games/league-of-legends/#jungle_camps) erklärt `alive`, `vision`, `icon_status`:0 kein Indikator,1 silber,2 gold. Wörtlich: **“Note that the jungle camps IDs are no longer static and may change from time to time.”** OP.GG bindet dagegen die vier oben genannten Keys fest. [INFERENCE] Patchfragilität; Paketkey ist keine stabile Riot-Pad-ID. Doku sagt alive gilt unabhängig enemy/ally, `vision` separat; OP.GG-Listener prüft `vision` nicht (OL:5927). Das beweist nicht, wie GEP intern erhebt, und nicht, dass alle ARAM-Zustände freigegeben sind.

[Riot Game Integrity / Game Policy](https://developer.riotgames.com/docs/lol) (abgerufen2026-10-16), wörtlich:

> “Products must not use or incorporate information not present in the game client that would give players a competitive edge (e.g., automatically or manually allowing tracking enemy ultimate cooldowns), especially when such data is not already accessible through regular gameplay.”

> “Products may not provide any game-session-specific information that would be previously unknown to the player.”

> “Products cannot create an unfair advantage for players, like a cheating program or giving some players an advantage that others would not otherwise have.”

**[INFERENCE]:** Sichtbare Relikt-/Scoreboardzustände lokal umzupositionieren ist wesentlich besser begründbar als globale versteckte Aufsammelzeiten. Keine dort gefundene explizite generelle „Health-Relic-Timer sind genehmigt“-Ausnahme; auch die Existenz von Blitz/OP.GG beweist keine übertragbare Riot-Freigabe. Sichtbare Quelle und offizielle Registrierung/Abnahme für Companion getrennt behandeln; Vanguardsicherheit nicht versprechen. Nicht aus dem Enemy-Ult-Beispiel allein ein universelles Verbot aller Reliktcountdowns ableiten.

## 12. Beobachtung / [INFERENCE] / Unbekannt — Abschlussledger

| Analysefrage | Status | Evidenzgrenze |
|---|---|---|
| Blitz Setting→native/Beta-Auswahl | **beantwortet** | §2 JS3.0.9, native vtable/Map12gate |
| Welches Modul zeichnet? | **Legacy beantwortet; Beta partiell** | Native BO Zahlzeichner sicher; Flutter Dartidentitäten sicher, Beta tatsächliche Widgetausführung nicht beobachtet |
| Pickupquelle | **interner Timerzugriff belegt; exakte Pickupflanke partiell** | NeutralMinionTimers-Offsetzugriff, keine API/OCR; Riot-internes Beam-Timing unbekannt |
| Respawn/Erstspawn/Anzahl/IDs | **OP.GG beantwortet; Blitz partiell** |4×90s,front105/back150, Paketkeys; keine stabilen Riot-IDs behauptet |
| Map12/Mayhem/weitere ARAM-Maps | **partiell** | BlitzMap12gate, OP.GGARAM/KIWI; Map14/Koeshi/Butcher-Geometrie/abgewandelte Zeiten unbewiesen |
| Geometrie/Stil | **Legacy und OP.GG statisch weitgehend beantwortet** | Weltprojektor,5%-Textgröße,Farben,Formate; echte Weltpunkte/Fonts/Beta-Kreis unbekannt |
| GEP vs owutility | **GEP beantwortet; Erhebungsengine unbekannt** | JS RequiredFeatures/Eventweitergabe; DLL-Inventar ≠ featurecall |
| zulässige Alternativen/HP/Policy | **bewertet, nicht live validiert** | §11 öffentliches API-Sample/Policy,D-55,keine Fehlerraten behauptet |

**Kein Anspruch auf vollständige pixelgenaue Blitz-Parität:** Dafür fehlen insbesondere Beta-Widgetstil und tatsächliche vier Welt-/Screenpunkte über Mapvarianten. Diese Lücken wurden nicht durch Companion-Istwerte oder OP.GG-Anker als „Blitzdaten“ aufgefüllt.

## 13. Offene Fragen an den Orchestrator

1. Ist **Default-Legacy Blitz** oder **Beta-Flutter Blitz** der verbindliche visuelle Referenzmodus? Diese Varianten sind im3.0.9-Paket getrennt; vorhandene statische Evidenz genügt nicht für beliebige Pixelgleichheit.
2. Für statisch nicht beweisbare Beta-Schrift/Kreis/Anker: benötigtes autorisiertes Material sind Aufnahmen beim Spieler (Minimap + Scoreboard, bekannte Auflösung/DPI/Minimapgröße/-seite, Pickup bis Reappearance). Auftrag untersagt eigenes Starten; deshalb hier gestoppt, keine Partie als Ersatz ausgeführt.
3. D-04 quellenbasiert präzisieren: sichtbarer Scoreboardtimer / bestätigtes WGC-Pickup sind andere Quellen als alte nicht vorhandene Live-API-Felder. Unbekannt-Zustände erhalten; kein stilles Ausweiten auf Memory/GEP.
4. Map12 zunächst als belegten Kontext führen; weitere tatsächlich auftretende Karten-/Terrainvarianten ausdrücklich kalibrieren und Freigabekriterien festlegen. **Keine Map14-Unterstützung aus dem Namen ARAM folgern.**

Arbeitsordner: vorhandene read-only Snapshots **B/O/N** oben. Nichts extrahiert, keine zusätzlichen Arbeitsdateien erzeugt. Geschrieben ausschließlich diese Spec. Keine Builds/Tests/Formatter oder Live-Smokes: reine Untersuchung; visuelle Abnahme und Detektormessung sind nicht ausgeführt.
