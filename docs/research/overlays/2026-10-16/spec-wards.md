# Feature 8 — `wards`: Wardcounter wie OP.GG

Stand: 2026-10-16. **Statische Zähllogik belegt; kein In-Game-Laufzeitnachweis.**

## 1. Zusammenfassung und Empfehlung

**Beobachtung:** OP.GG 3.1.4 zählt hier keine auf der Karte aktiven Wards. Die Legacy-Komponente `xn` summiert je Spieler des **eigenen Teams** ausschließlich Rückgänge des Inventarbestands von Item **2055**. Formel: `useCount += max(0, previousCount - currentCount)`. Bei einer fest kodierten Supportitemliste wird der Spieler dauerhaft innerhalb dieser Komponenteninstanz als nicht trackbar markiert; die Anzeige wird `—`. Quelle: [O1] 4431–4557, 4651–4683.

**[INFERENCE / Empfehlung]:** Layout und Teamdarstellung von OP.GG übernehmen, die deutsche Produktbehauptung „gesetzt“ ausdrücklich **nicht** übernehmen. Ehrliche Standardbenennung: **„Kontrollaugen-Inventarrückgänge“**, Erklärung „Seit Beginn der Beobachtung; kein Nachweis gesetzter oder noch aktiver Wards“. Optionaler Produktname **„Kontrollaugen genutzt (geschätzt)“** benötigt eine bewusste D-04-Entscheidung. „Wards gesetzt (geschätzt aus Inventar)“ bleibt ungenauer und suggeriert ein nicht beobachtetes Kartenereignis. Eine exakte, erlaubte Alternative ist **„Kontrollaugen im Inventar“** (aktueller Bestand). `wardScore` ist eine andere Metrik und muss **„Sichtwertung“** heißen, niemals Wardanzahl. Grundlage: [O1] 4490–4557; D-04 `docs/DECISIONS.md:33–36`.

## Quellen und Suchgrenzen

Alle folgenden lokalen Quellen sind read-only Snapshots. Kurzpfade:

- **[O]** `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/`.
- **[O1]** `[O]readable/assets/react/LoL.c4a25cd8.bundle.js`.
- **[O2]** `[O]readable/assets/main/main.js`.
- **[O3]** `[O]readable/assets/react/4618.e9e00c01.bundle.js`.
- **[O4]** `[O]readable/assets/i18n/v3/de/app.json`.
- **[B]** `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/Blitz/readable/`.
- **[B1]** `[B]src/gameHandlers/lol/liveClient.js`.
- **[B2]** `[B]src/gameHandlers/lol/overlaySettings.js`.
- **[B3]** `[B]src/gameHandlers/lol/constants.js`.
- **[B4]** `[B]src/gameHandlers/flatbuffers/index.js`.
- **[R]** [Riot Developer Portal, Live Client Data API](https://developer.riotgames.com/docs/lol#game-client-api).
- **[I]** [Riot Data Dragon 16.20.1, englische Itemdaten](https://ddragon.leagueoflegends.com/cdn/16.20.1/data/en_US/item.json), einzelne IDs unter `data[ID]`.

Identität: `[O]reports/summary.json:2–4` nennt Version 3.1.4 und Einstieg `assets/main/main.js`; `[O]reports/original-manifest.json` enthält `resources/app.asar`, SHA-256 `ea7f2377cb01558bbf76e51959211e36c3a57afc937b4a43cf70f821f3d462d5`. `readability-verification.json:1` belegt 367 formatierte und 144 unabhängig geprüfte gzip-Dateien, keine Formatfehler. Zeilenangaben beziehen sich auf `readable`, nicht auf die einzeiligen Originalbundles.

REA wurde benutzt: Analyse des ASAR lief in einen 30-s-Transporttimeout, Ergebnisstatus unbekannt, daher nicht als Beleg einer vollständigen Analyse gewertet. Bereits vorhandene passende REA-Analyse des OP.GG-`decoded`-Snapshots: `ev_06cc3cd891a040d82795dcdf9cfbd8e5aa7efc85f762aeaece35ce78aa9297c4`, shipped-artifact/derived, 266 Einschränkungen. Modulansicht LoL: `ev_6a366500f2606a34bbb7e571bb7924f75ef54208ce09e7538870f84937ef1dc0`; die große Ansicht ist transportseitig gekürzt und belegt **nicht** vollständige semantische Abdeckung. Die genaue Counterlogik unten ist deshalb unmittelbar durch lesbare Paketquellen belegt, nicht durch eine behauptete vollständige Graphanalyse. Keine Fremdbinaries ausgeführt, keine native Sitzung umgebunden, League nicht angesprochen.

## 2. Blitz-Verhalten und Abgrenzung

**Beobachtung:** Im aktuellen Blitz-3.0.9-JavaScript ist ein anderer Wert belegt:

```js
// [B1]:349–351
//NOTE(Liz3): vision score was being divided by the minute, but i removed that as it did not seam to make sense,
// re add if needed
const visionMin = currentPlayer.scores.wardScore;
```

`visionMin` wird zurückgegeben ([B1] 353–361) und als `BenchmarkData.addCurVision(builder, playerData.visionMin)` serialisiert ([B4] 66–67). Das ist ein Sichtwert-Benchmark, kein Beleg für Control-Ward-Nutzungen. Außerdem hat Blitz `warding_location` mit `enable`, `standard`, `distance` ([B2] 289–294), Keys `isWardingMaps`, `wardingLocation.isStandardLocation`, `wardingLocation.distance` ([B3] 17–20). Das sind Ward-Ort-Einstellungen, keine Counterformel.

**Begrenzter Negativbefund:** Suche in `[B]` nach `wardCount`, `wardsPlaced`, `ward_placed`, `controlWard`, `control_ward`, `ward_counter`, `wardCounter`, `visionMin`, `isWardingMaps`, `warding_location` fand keinen eigenständigen OP.GG-artigen Inventardifferenz-Counter. Nicht gleichbedeutend mit Abwesenheit in sämtlichem nativen/Flutter-Code. Native Strings aus Blitz `app.so` SHA-256 `60454c20f6eeb831534c6e0396dd520bd90cb35b857ee30f77a833b23c8c51e1` enthalten `wardsPlaced`, `wardsPurchased`, `controlWardsPlaced`, `wardScore`; diese Strings beweisen keinen Livecounter. Ein Postmatch-Kontext ist explizit im String `BlitzApiChampionStatsPostmatchStats(wardsKilled:` am Datei-Offset 6125136 vorhanden. Quelle: `2026-10-16/native-reports/<sha>/strings.json`, Offsets 4586512, 7043552, 6984848, 6949040, 6125136. Empfehlung: OP.GG für Counter-UX, Blitz nur als Beleg einer getrennten Sichtwertung heranziehen.

## 3. OP.GG-Verhalten: exakt belegte Semantik

### Registrierung und UI-Versprechen

- Feature-/Koordinatenname `control-ward`, Setting **`overlaySettings["lol-control-ward"]`**. Registry [O3] 361–378; zusammengesetzte Keys [O3] 386–401; Aufrufer [O1] 13241, 13278, 14258–14265.
- Settings-Kategorie Information: `OverlayLoLSettings.1938cf44.bundle.js:622–623`.
- Deutsch: „Wardzahl“, Beschreibung „Sieh nach, wie viele Kontrollwards dein Team gesetzt hat.“ [O4] 1691–1692. Englisch nennt „control wards used by your team“, `[O]readable/assets/i18n/v3/en/app.json:1691–1692`. **Die Übersetzung „gesetzt“ geht über den Codebeweis hinaus.**
- Initialisierung bei komplett leerem Settingstore schaltet `control-ward` **aus** ([O3] 465–488). Migration eines vorhandenen Stores ergänzt fehlende normale Keys **an** ([O3] 380–408). Daher kein pauschales „immer Default aus“.

### Auswahl und Berechnung

1. Stream `lol:game:live:player_list`; eigener `lol:game.summoner.gameName` ([O1] 4439–4440).
2. Eigenes Team durch `d.find(n => n.riotIdGameName === p).team`; alle Spieler mit derselben `team` werden verarbeitet ([O1] 4455–4471). **Kein Gegnercounter, kein einzelner Teamgesamtwert.** Ausgabe folgt Listenreihenfolge, keine Rollensortierung in `xn`.
3. Vorzustand je Spieler über `riotIdGameName`, nicht vollständige Riot-ID inklusive Tagline ([O1] 4484–4489).
4. Bestand `x` ist Summe `count` aller Items mit **exakt** `itemID === 2055`; fehlendes `items` wird `[]`, fehlendes `count` wird 0 ([O1] 4490–4500).
5. Vorbestand `y = previous.count ?? 0`, Rückgang `w = Math.max(0, y - x)` ([O1] 4513–4514). Akkumulation `useCount = (previous.useCount ?? 0) + w`, aktueller Bestand wird `count: x` ([O1] 4551–4557).
6. `trackable = previous.trackable !== false && !items.some(item => hn.includes(item.itemID))`. **Sticky false:** Entfernen/Verkaufen des Supportitems stellt Tracking in derselben Komponenteninstanz nicht wieder her ([O1] 4431, 4515–4521).
7. Selbst bei `trackable === false` läuft die interne Berechnung weiter; nur Ausgabe wechselt auf `—`. Zahl wird nicht zusätzlich auf Teamniveau summiert ([O1] 4551–4557, 4630–4687).

**Nicht gezählt:** Trinket 3340, Farsight 3363, Oracle 3364, Supportwardladungen, aktive Kartenobjekte, Wardkills, Gegnerwards, `wardScore`, GEP `ward_placed`. Diese Daten werden in `xn` überhaupt nicht gelesen ([O1] 4432–4698, vollständiger Funktionskörper).

### Reset, Ausfälle und Genauigkeitsgrenzen

**Beobachtung:** `useState([])` initialisiert den gesamten Verlauf bei Komponentenmount ([O1] 4446–4448). Effekt hängt an `[d, s, u]` (Spielerliste, Champion-/Itemmetadaten), nicht an Spiel-ID oder Zeit ([O1] 4561–4562). Bei fehlendem Namen/leerer Liste wird nichts ersetzt; vorhandener Zustand bleibt. Es gibt in `xn` keinen expliziten Spielende-/Game-ID-/Reconnectreset, keine Persistenz und keinen Wardtimer. Parent blendet bei EndOfGame/PreEndOfGame aus ([O1] 13296–13317), aber `xn` wird im normalen Komponentenmapping unabhängig von `visible` erzeugt ([O1] 14258–14265). Ausblenden ist nicht gleich Unmount.

**[INFERENCE]:** Sichtbarkeit aus/ein setzt den Counter nicht automatisch zurück. Navigationsbedingter Unmount setzt zurück; exakte Laufzeit-Lebensdauer über mehrere Partien ist ohne Runtimebeleg unbekannt. Ein Companion-Nachbau muss daher bewusst auf Spielwechsel resetten, nicht einen gesicherten OP.GG-Spielreset behaupten.

**[INFERENCE aus der Formel]:** Inventarverkauf, verschwundene/fehlende Itemdaten und echte Verwendung sind aus diesen Feldern nicht unterscheidbar. Kauf plus Nutzung zwischen zwei Polls kann netto 0 ergeben und wird dann verpasst. Unterbrechungen erfassen nur den Nettoabfall. Erstbeobachtung mit Bestand >0 ergibt 0 Nutzungen; historische Nutzungen vor Start fehlen. Ein Spieler, der nicht mehr in der nächsten Teamliste steht, verliert seinen Verlauf, weil eine neue Zustandsliste aufgebaut wird. Beispiele, analytisch aus [O1] 4490–4557, nicht ausgeführt: Bestand `2→1`: +1; `1→2`: +0; `2→0`: +2; `0→0` trotz Kauf+Nutzung: +0; `1→fehlende items`: +1. Daher keine exakte Platzierungsstatistik.

## 4. Datenquellen, Auslöser und D-01/D-04/D-65-Einstufung

| Quelle / Aussage | Tatsächliche Verbindung | Einstufungsvorschlag |
|---|---|---|
| Live Client `/playerlist`, `items[].itemID/count`, `team`, `riotIdGameName` | OP.GG pollt `/playerlist` [O2] 12455–12465; Antwort `f` → `broadcastStatus("game:live:player_list", f)` 12599 → `xn` [O1] 4439 | **erlaubt**, direkter Riot-Livebestand. Nur Bestand bzw. beobachteten Rückgang behaupten. |
| `/allgamedata`, `allPlayers[].items[]` | Gleichartige Sammelantwort laut [R]; OP.GG regulärer Counterpfad nutzt die Teilroute `/playerlist`, nicht eine `allPlayers`-Berechnung | **erlaubt**, Feldverfügbarkeit pro Snapshot prüfen. Es ist derselbe Informationstyp, kein besserer Platzierungsbeweis. |
| `/eventdata` | Parallel gepollt [O2] 12469–12478, Broadcast 12600, **nicht** von `xn` konsumiert | **erlaubt** für tatsächlich vorhandene Events; kein WardPlaced-Event erfinden. [R]-Sampleliste enthält keine Ward-Platzierung. |
| `/playerscores?riotId=`, `scores.wardScore` | OP.GG Scoreabfrage alle ≥60 Spielsekunden [O2] 12555–12587 gehört zum Benchmark, nicht `xn`; Blitz [B1] 351 verwendet Sichtwertung | **erlaubt**, als Sichtwertung; nicht in Wardanzahl umrechnen. |
| GEP `ward_placed` / native verborgene Warddaten | Kein Anschluss an `xn`. OP.GG LoL-GEP registriert `jungle_camps`, `augments` [O2] 28882–28885; Dispatcher 29087–29119 verarbeitet Augmente/Jungle; `new-game-event` hat keinen LoL-Wardzweig 29172–29193 | **verboten als ungeprüfte Companion-Quelle**; D-65 legalisiert nur Renderer, nicht beliebige Fremd-Telemetrie/Memory. Keinen tatsächlich existierenden OP.GG-Ward-GEP-Pfad behaupten. |
| `owutility.dll` | Datei ist PE64, SHA-256 `8a209e4a0381171f621166284beb0a726cb44a0c6969cc6cba750134438a891f`, `[O]reports/native-inventory.json:123–135`; kein Counteraufruf in `xn` | Herkunft interner Daten unbekannt; **kein belegter Wardfeldvertrag**. Nicht für diesen Counter notwendig. |
| Sichtbare HUD-/Kartenaufnahme WGC/OCR | Keine solche Quelle im untersuchten OP.GG-Countercode | **erlaubt** nur sichtbare Beobachtung, als alternative Companion-Quelle; konkrete Erkennungsqualität/Zuordnung unbelegt. |
| Eigener nativer Fullscreen-Renderer | Reine Ausgabe derselben erlaubten Daten | **erlaubt-mit-D-65**, ausschließlich Renderergrenze, eigener DX11-Testprozess zuerst; keine erweiterte Datenerlaubnis. |

Grundlage: `docs/DECISIONS.md:14–19` D-01, 33–36 D-04, 499–510 D-65. Einstufungen sind Projektvorschläge, keine Riot-Produktfreigabe. Offizielle Game-Integrity-Grenzen zusätzlich unter [R] beachten.

**Polling:** OP.GG setzt den nächsten Live-Poll mit `setTimeout(..., d)` nach Abschluss des Requests, `d = 2e3` ([O2] 12596–12617). Es ist nominell 2 s **plus Requestdauer**, keine Framegenauigkeit. `/allgamedata` wird im untersuchten regulären Pfad zusätzlich für einen Debugdump aufgerufen ([O2] 12475–12504). Weitere Start-/Spectatepfade benutzen `/allgamedata` als Verfügbarkeitsprobe und `/playerlist` zum initialen Broadcast ([O2] 12810–12856, 13777–13830).

## 5. Zustandsautomat

| Zustand | Übergang / Bedingung | Effekt | Beleg |
|---|---|---|---|
| Gemountet, leer | `useState([])` | Keine Spielerzeilen | [O1] 4446–4448 |
| Wartet | Name fehlt oder Liste fehlt/leer | Alter Zustand bleibt; kein Nullen | [O1] 4452–4454, 4558–4562 |
| Trackbar | Gültige Liste, Team ermittelt, kein Ausschlussitem und Vorzustand nicht false | Bestand aktualisieren; positiven Rückgang addieren | [O1] 4455–4557 |
| Nicht trackbar | Mindestens ein Ausschlussitem oder bereits false | Sticky `trackable=false`; UI `—`, interne Werte weiterberechnet | [O1] 4515–4521, 4651–4667 |
| Verborgen | `!visible` oder `lolFocus` | `display:none`, kein lokaler Reset | [O1] 4569–4575 |
| Unmount | Parentnavigation/Komponentenabbau | Reactlokaler Zustand verworfen [INFERENCE]; konkretes Partienverhalten ungetestet | [O1] 4446, 14258–14265 |

Sichtbarkeit: nur `InProgress`; TFT/Arena-/Jadezweige ausgeschlossen; Rift-Bedingung `400,420,430,440,480,490,3140` oder Queue `-1` mit `CLASSIC/PRACTICETOOL`; zusätzlich kein Swarm und `lol-control-ward` aktiv ([O1] 13218–13280). Settingskarte markiert Ranked ([O3] 1670–1671), das ist enger beschriftet als die tatsächliche Queuebedingung. `lolFocus` ist der übergebene Parentzustand `J`; seine genaue Benutzeraktivierung hier nicht als Alt-Tab oder Gamefokus interpretiert.

## 6. Konstanten und Timings

| Wert | Bedeutung / Grenze | Quelle |
|---|---|---|
| `2055` | Einzige gezählte Item-ID, Control Ward | [O1] 4491–4492, 4546–4547; [I] `data["2055"]` |
| `[3865,3866,3867,3869,3870,3871,3876,3877]` | Exakte **Ausschlussliste**, keine gezählten Ladungs-IDs | [O1] 4431, 4515–4521 |
| `3868` | **Nicht** in OP.GG-Liste; auch im abgefragten Data Dragon 16.20.1 nicht vorhanden. Keine generische Range 3865–3869 bilden | [O1] 4431; [I] |
| `3865/3866/3867` | World Atlas / Runic Compass / Bounty of Worlds; 3866 beschreibt 3 aktive Wardladungen, 3867 4 | [I], jeweiliger `name/description` |
| `3869/3870/3871/3876/3877` | Celestial Opposition / Dream Maker / Zaz'Zak's Realmspike / Solstice Sleigh / Bloodsong; Beschreibungen nennen 4 aktive Wardladungen | [I] |
| `3340` | Stealth Ward; Itembeschreibung: 90–120 s Vision, 210–90 s Aktiv-Cooldown, max. 2 Ladungen. **Keine OP.GG-Counterkonstante** | [I] `data["3340"].description`; [R] Itembeispiel nennt `count:1`, nicht automatisch Ladungszähler |
| `3363` | Farsight Alteration; 198–99 s Cooldown, 2 s Reveal, zurückgelassene Ward endet laut Beschreibung bei Sichtung eines gegnerischen Champions. Nicht gezählt | [I] `data["3363"].description` |
| `3364` | Oracle Lens; 160–100 s Cooldown, max. 2 Ladungen, 8 s Reveal; keine eigene gesetzte Ward in dieser Beschreibung. Nicht gezählt | [I] `data["3364"].description` |
| `2055` Lebensdauer | Keine Lebensdauer-/Expirykonstante in `xn`; Data Dragon nennt Verbrauch/Platzierung, aber keine Lebensdauer. „Unbegrenzt“ nicht aus diesem Code belegen | [O1] 4432–4698; [I] `data["2055"].description` |
| `0`, `max(0,prev-current)` | Fehlender Vorbestand/Nutzungswert 0; nur positive Rückgänge | [O1] 4494–4500, 4513–4514, 4553–4557 |
| `2000 ms` | Nächster regulärer Livepoll nach Requestende | [O2] 12596–12617 |
| Kein Wardtimer | Kein Objekt pro Ward, kein Levelbezug, keine Koordinate, keine Wardablaufzeit und keine Löschung nach 90/120 s | [O1] vollständiger Funktionskörper 4432–4698 |

Data-Dragon-Werte sind ein getrenntes, versioniertes Itemlexikon und **nicht** beobachtete OP.GG-Timerlogik. Insbesondere ist Live-API-Item-`count` nicht ohne Feldvertrag gleich Trinketladung.

## 7. Geometrie

**Beobachtung:** Defaultrect `width:140`, `height:336`, `x:220`, `y:mn-336-20-20-20` = Bildschirm-/Overlayhöhe minus 396 ([O1] 13170–13176; zweiter Default 13549–13555). Kein Minimapanker. Bei 1080 ergibt die Formel y=684 [INFERENCE, reine Arithmetik]. Die Höhe 336 ist im Registryrect, `xn` selbst setzt keine feste Höhe, sondern rendert seine Zeilen.

Persistenz über `overlayCoordinates` ([O1] 13203–13214). Generischer Wrapper: absolute Position `n.x/n.y`, Draggrid `[20,20]`, `disabled:!isDraggable`, `zoom:p` ([O1] 14211–14236). `p = (mn / 1080) * (overlayUiSettings.scale ?? 1) / yn`, `yn` entspricht der verarbeiteten Scale-Factor-Größe; Parentfläche `dn/yn × mn/yn` ([O1] 14012–14040). **Keine** spezielle Minimapgrößen-/Minimapseiten-/HUD-Scale-Berechnung in `xn`. Nicht ungeprüft als Minimapkoordinaten nachbauen.

## 8. Assets

- Header: URL `https://desktop-app-data.op.gg/desktop/app/assets/images/overlay/icons/overlay-control-ward.svg`, 20×20 ([O1] 4592–4595). Im Paketcode URL belegt, Assetinhalt hier nicht abgerufen; keine Behauptung eines lokal kopierten SVG.
- Championportrait: `common.metaChampions.data` nach normalisiertem `rawChampionName`, `.image_url`; Bild 32×32 ([O1] 4501–4512, 4525–4540, 4640–4647).
- Control-Ward-Bild: `common.metaItems.data.find(id===2055).image_url`, 32×32 ([O1] 4541–4550, 4672–4674). Alternativ für Companion eigenes bestehendes Itemasset bzw. versioniertes Riotbild `https://ddragon.leagueoflegends.com/cdn/16.20.1/img/item/2055.png` gemäß [I] `image.full`.
- Herkunft übernehmen, keine Metadaten-URL als eingebettete Binärdatei ausgeben. Eigene UI-Schrift statt ungeklärtem Fontkopieren: `xn` definiert keine eigene `fontFamily` ([O1] 4432–4698).

## 9. UI, Animation und Interaktion

**Beobachtung:** Eine vertikale Reihe je eigenem Teammitglied, Champion links, ein Control-Ward-Feld rechts. Kein Teamtotal, keine gegnerische Hälfte, keine Karte. Container: minWidth 140 bei Default, Radius 8, hidden overflow, schwarz mit Alpha `0.4*(opacity??1)`; Text weiß ([O1] 4566–4575). Optionaler Header: 20×20 Icon, 14px fett weiß, 4px rechter Abstand ([O1] 4578–4611).

Body `padding:12px 0 4px 0`; zentrierte Flexzeilen, `marginBottom:12px`; Champion 32×32, Radius 4, rechter Abstand 8. Itemfeld 32×32, Radius 4, Hintergrund `#282830` ([O1] 4617–4650). Bei `trackable=false` grauer Strich `rgba(255,255,255,0.4)`. Bei trackbar und `useCount===0` bleibt das dunkle Feld **leer**, kein Icon/keine „0“. Erst `useCount>0` zeigt das Itemicon plus unten rechts Ziffernbadge, Hintergrund `#121212`, weiß, `padding:0 4px`, Radius 4 ([O1] 4651–4683). Der gespeicherte aktuelle Inventarbestand `count` wird in `xn` **nicht angezeigt**.

Kein lokaler Klick-/Hoverhandler, keine eigene Animation und kein Countdowntick in `xn`; generisches Verschieben erfolgt im Parent. Ein-/Ausblenden über CSS `display`, nicht Fadeanimation ([O1] 4432–4698, 14211–14236). Die reale In-Gameposition, Zoom-/DPIwirkung und Headerhöhe sind nicht per Screenshot verifiziert.

## 10. Übernehmbare Code-Stellen (wörtlich)

**A — Filter und Bestandsaggregation**, [O1] 4490–4500:

```js
x = (null !== (e = null == n ? void 0 : n.items) && void 0 !== e ? e : [])
  .filter(function (n) {
    return 2055 === n.itemID;
  })
  .reduce(function (n, e) {
    var t;
    return (
      n + (null !== (t = null == e ? void 0 : e.count) && void 0 !== t ? t : 0)
    );
  }, 0),
```

**B — Rückgang und Trackbarkeit**, [O1] 4513–4521:

```js
y = null !== (i = null == h ? void 0 : h.count) && void 0 !== i ? i : 0,
w = Math.max(0, y - x),
k =
  !1 !== (null == h ? void 0 : h.trackable) &&
  !(null !== (a = null == n ? void 0 : n.items) && void 0 !== a ? a : []).some(
    function (n) {
      return hn.includes(n.itemID);
    },
  );
```

**C — Akkumulation**, [O1] 4551–4557:

```js
count: x,
useCount:
  (null !== (f = null == h ? void 0 : h.useCount) && void 0 !== f ? f : 0) + w,
trackable: k,
```

**D — Ausschlusskonstante**, [O1] 4431:

```js
hn = [3865, 3866, 3867, 3869, 3870, 3871, 3876, 3877];
```

Diese Paketlogik ist rekonstruierbar; ihre Fehlannahme „Inventarrückgang = Platzierung“ ist nicht als Fakt zu übernehmen. Für vollständige Team-/Bildzuordnung siehe [O1] 4455–4557, für UI 4566–4698.

## 11. Erlaubte Alternativen / Umsetzungsempfehlung

**[INFERENCE / Designentscheidung, nicht beobachtetes OP.GG-Verhalten]:**

1. D-04-konformer Default: **aktueller Kontrollaugenbestand je eigenem Teamspieler**, Label „Kontrollaugen im Inventar“, nur bei tatsächlich vorhandenem Item-/Teamdatensatz. Kein Lebensdauertimer. Das entspricht der direkt beobachtbaren Größe `x`, nicht der OP.GG-Ausgabe `useCount`.
2. Falls explizit die OP.GG-Deltaansicht gewünscht bleibt: Label **„Kontrollaugen-Inventarrückgänge“**; seit Beobachtungsbeginn zählen; Datenlücken nicht als 0 behandeln; vollständigen Riot-ID-Schlüssel und Spiel-ID verwenden; bei neuem Spiel resetten. Diese Korrekturen sind bewusste Companion-Abweichungen, keine behauptete OP.GG-Parität. Tooltip muss Verkauf, Nettopolling und verpassten Spielbeginn erklären.
3. „Kontrollaugen genutzt (geschätzt aus Inventar)“ nur nach Produktentscheidung gegen D-04. Keine Bezeichnung „aktive Wards“, kein Positionstracker, kein Countdown, keine unmarkierte Platzierungszahl. Eine reine Sichtwertung ist erlaubt, aber ein anderes Feature ([B1] 351; [R] playerscores).
4. Sichtbares HUD-/Karten-OCR wäre ein anderer Beobachtungspfad. Es löst ohne beobachtete Platzierung/Entfernung weder Eigentümer- noch Lebensdauerfragen; diese Analyse belegt keine fertige Erkennung.

Companion-Ist: laut Auftrag nicht vorhanden; die separate Ist-Analyse ist maßgeblich für konkrete Events/Dateien. Dieser RE-Bericht implementiert keine Companionfunktion und ändert keine Produktionsdateien.

## 12. Beobachtung / [INFERENCE] / Unbekannt — Abschlussledger

| Frage | Ergebnis / Evidenzstatus |
|---|---|
| OP.GG-Key, Komponente, gezählte Spieler/Items, Formel | **Beantwortet**, [O1] 4431–4557; [O3] Registry |
| aktive Wardzahl / eigene oder gegnerische Kartenwards | **Nicht die implementierte Semantik**, vollständiger `xn`-Körper |
| Datenquelle Live API vs. GEP/OCR | **Beantwortet für Legacycounter**, `/playerlist` → Stream → `xn`; kein GEP/OCR-Anschluss |
| Timings, Icons, Farben, Position | **Statisch beantwortet**, [O1] 4566–4698, 13170–13176, 14012–14040; Laufzeit ungetestet |
| Reset pro Ward / Stealth-/Control-Lebensdauer | **Kein solcher Countermechanismus**; allgemeine 3340-Lebensdauer nur getrennt aus [I]; Control-Lebensdauer nicht durch untersuchten Code belegt |
| exakter Spielwechsel-/Reconnectreset | **Unbekannt zur Laufzeit**; kein lokaler Reset außer Mount, Parentausblenden belegt |
| Supportitem-Ausschlussgrund | **Unbekannt**. Liste und sticky Verhalten beobachtet; warum Supportitems den Control-Ward-Counter unzuverlässig machen sollen, erklärt der Code nicht |
| Blitz-Äquivalent | **Nur Sichtwertung/Ward-Orte belegt**; kein eigenständiger Delta-Counter im durchsuchten JS; native Gesamt-Abwesenheit nicht bewiesen |
| Stratum-Variante | **Kein Wardcounter in der untersuchten Stratum-LoL-Registry:** `[O]readable/assets/react/stratum.ef0c5379.js:229–235` registriert ausschließlich Benchmark, Goldvergleich, Itembuild, Skill und Mayhem-Augmente. Dieselben fünf Toggles stehen in 21414–21419 bzw. 21655–21697. Suche im gesamten Bundle nach `control-ward`, `lol-control-ward`, `wardScore`, `2055`, `3865`, `ward_placed`, `wardCount`, `controlWard` ohne Treffer. Begrenzter Negativbefund für dieses ausgelieferte Bundle, kein Beweis gegen später remote ausgelieferte Implementierungen. Legacy-`xn` nicht als Stratum-Funktion ausgeben. |

## 13. Offene Fragen an den Orchestrator

- Soll D-04 strikt beim Bestandslabel bleiben, oder ist die **explizit benannte Inventarrückgangsstatistik** gewünscht? Kein fehlendes Reverse-Engineering-Detail: dies ist eine Produktentscheidung über die ehrliche Benennung.
- Spielwechsel-/Reconnectverhalten und tatsächliche DPI-/Fullscreen-Darstellung können erst in einem autorisierten späteren Runtimeversuch belegt werden; hier wurden weder League noch Fremdinjektoren gestartet.
- Keine offene Abhängigkeit von `owutility.dll`: für die belegte Legacyzähllogik ist keine native Wardtelemetrie erforderlich.
