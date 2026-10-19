# Feature 3 — Item Value Difference (`item-diff`)

Stand: 2026-10-16. Analyse, keine Implementierung. **Blitz-nahe UX mit Live Client + Data Dragon empfehlen; Blitz' nativen Datenzugriff nicht übernehmen.**

## 1. Zusammenfassung und Empfehlung Blitz vs. OP.GG

**Beobachtung:** Blitz 3.0.9 besitzt weiterhin `isItemDifferenceOverlayEnabled`, native Inventarbewertung und Flutter-Views für Zeilen, Teamtotals und Vergleichspfeile. OP.GG 3.1.4 besitzt sowohl einen älteren Goldvergleich als auch einen Stratum-Goldvergleich mit vollständig lesbarer Berechnung aus Live-Inventaren und Item-Metadaten. [B1, B2, B4, O1, O2]

**Empfehlung / [INFERENCE]:** Blitz liefert die passendere Scoreboard-UX, OP.GG den belegten erlaubten Datenpfad. Companion sollte getragenen **Inventarwert**, nicht verdientes Gesamtgold und nicht ungenutztes `activePlayer.currentGold`, vergleichen. Live-Client-Inventare liefern IDs, Slots und Anzahl; Data Dragon liefert versionierte Gesamtpreise und Bilder. Exakte Gleichheit zu Blitz darf wegen dessen Sonderfällen und nicht vollständig rekonstruierter Flutter-Logik nicht versprochen werden. [B4, O1, O2, R1]

**Wichtige Grenze:** Die Blitz-Produktvorschau zeigt Goldtotals, Differenz, Kills und Inventare im selben Scoreboardausschnitt. Sie beweist nicht, dass Blitz selbst die Kills/Itemleisten zeichnet: diese können zum Spiel-Scoreboard gehören. Die untersuchten Flutter-Namen belegen zusätzliche Gold-/Pfeil-Views, keinen eigenen vollständigen Scoreboard-Nachbau. [V1, B2; Zuordnung der Spielbestandteile: INFERENCE]

### Quellenregister

Alle `B/...`-Pfade sind relativ zu `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/Blitz/`, alle `O/...`-Pfade relativ zu `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/`. `C/...` bezeichnet das aktuelle Companion-Repository. Native Adressen sind **VA** in der unveränderten Kopie, `paddr` bezeichnet Datei-Offset; keine Laufzeitadressen.

| Kürzel | Quelle / Identität |
|---|---|
| B1 | `B/readable/src/gameHandlers/lol/overlaySettings.js:84-87,133-135,150-166,423-425,466-468`; `B/readable/src/gameHandlers/flatbuffers/index.js:127-131,196-235,280-283`; `B/readable/src/gameHandlers/flatbuffers/generated/flatbuffers-lol/item-difference.js:24-41` |
| B2 | `B/original/resources/binaries/flutter/app.so`, SHA-256 `60454c20f6eeb831534c6e0396dd520bd90cb35b857ee30f77a833b23c8c51e1`; Stringinventar `../native-reports/<SHA>/strings.json`, Datei-Offsets unten. Keine Dart-Quelldateien vorhanden. |
| B3 | `B/readable/src/gameHandlers/lol/index.js:84-125,231-235,346-355,410-420` |
| B4 | `B/original/resources/binaries/blitz_league.dll`, SHA-256 `beaddc7d2959571cb44dcdcda9b23a3e205db161b165329c61d13bfb16e5d5c3`; direkte statische radare2-6.2.4-Disassembly, VA unten; Stringinventar `../native-reports/<SHA>/strings.json` |
| O1 | `O/readable/assets/react/9634.a1adb646.bundle.js:695-1256`, exportierte Goldvergleichskomponente, Webpack-Modul 82944 |
| O2 | `O/readable/assets/react/stratum.ef0c5379.js:14413-14920,15280-15315`, moderne Goldvergleichskomponente |
| O3 | `O/readable/assets/main/main.js:12420-12472,12595-12620`; Polling und Veröffentlichung von Live-Spielern |
| V1 | `C:/Users/miche/Documents/Companion-Overlay-Research-2026-10-10/blitz-overlays-1.png`, Karte Item Value Difference; vom Auftrag erneut bereitgestellter Screenshot. Historische **Produktvorschau**, kein Live-Spielbeleg 3.0.9. |
| R1 | [Riot Game Client / Live Client Data / Data Dragon](https://developer.riotgames.com/docs/lol#game-client-api_live-client-data-api), abgerufen 2026-10-16; [offizielles allgamedata-Beispiel](https://static.developer.riotgames.com/docs/lol/liveclientdata_sample.json) |
| C1 | `C/ui/overlay.js:144-176,387,631-669`; `C/ui/overlay.html:186-208`; `C/src-tauri/src/live_client.rs:583-608` |

REA-JavaScript-Analyse auf dem echten extrahierten LoL-Unterbaum: Parent `ev_7762a639fd8c118ba99498426611a90f24434df80332743233673fbf0faa51cc`, Zusammenfassung `ev_d25a19e2cadd180cb9cc736a12a7fb62c770de04234f1f7126a51e851006a41d`: 14 relevante Dateien, 13 geparste JS-Dateien, kein Parsefehler; semantische Abdeckung **unknown**, 2185 semantische Unbekannte. Initialer MCP-Timeout wurde über retained Evidence aufgefangen, nicht durch identische Neuanalyse. Stringtrace `ev_f7cbc0a36238df49d0e9668aaeca70189904d532988877179baf888b12ba5711` findet den Settingnamen nicht im Graphen; das ist ausdrücklich kein Abwesenheitsbeweis. Konkrete Settingsclaims beruhen auf den direkt gelesenen B1-Zeilen. Native Claims beruhen auf statischer Disassembly/Offsets, **nicht** auf erfundenen REA-Dossiers. Kein Fremdprogramm oder League gestartet; keine Installation/Snapshot verändert, keine Extraktion.

## 2. Blitz-Verhalten

### 2.1 Setting bis zur Darstellung

**Beobachtung:** `getSettings()` bildet `itemDifference.enable` aus `getSetting(lolSettings, "isItemDifferenceOverlayEnabled", true)`. Der FlatBuffer erzeugt `ItemDifference.createItemDifference(builder, overlay.itemDifference.enable)` und hängt ihn mit `Configs.addItemDifference` ein. Das Schema enthält nur `enabled`, Standard `true`. Rückrichtung: `parsed.itemDifference()` wird wieder als `isItemDifferenceOverlayEnabled` gespeichert. `[B1]`

**Beobachtung:** Settings werden als Kennung `1001` an den Game-Producer gesendet. Die Native-Auswahl hängt von Gameversion und `optedIntoBeta` ab; Flutter wird über `flutter_external` aktiviert. Dynamische Offsets werden separat als `1000` gesendet. Dies ist eine statische Erreichbarkeitskette, kein Nachweis des aktuell aktiven Nutzerpfades. `[B3]`

**Beobachtung:** Flutter enthält:

| String | Datei-Offset `app.so` |
|---|---:|
| `.../item_value_difference/item_value_difference_overlay.dart` | 4,964,464 |
| `.../widgets/item_value_difference_row_view.dart` | 5,136,976 |
| `.../widgets/item_value_difference_team_totals_view.dart` | **6,746,656 = 0x66f220** |
| `.../providers/live_item_value_difference_state.dart` | 5,931,328 |
| `LiveItemValueDifferenceState(totals:` | 5,335,728 |
| `LiveItemValueDifferenceStateTotals(leftGold:` / `, rightGold:` | 5,159,632 / 6,017,808 |
| `ItemValueDifferenceArrowState.direction(side:` / `.equal()` | 5,884,448 / 6,000,160 |
| `ItemValueDifferenceArrowSide`, `...Color`, `...Type` | 5,100,656 / 6,553,904 / 5,679,248 |
| `ScoreboardInterfaceSnapshotColumn(leftPlayerId:` / `, rightPlayerId:` | 5,684,176 / 5,273,888 |
| `.../providers/live_scoreboard_ui.dart` | 5,590,592 |
| `LiveHeroSnapshot`, `LiveHeroItemSnapshot(id:`, `goldInvested` | 5,585,632 / 5,999,408 / 6,011,552 |

Alle `[B2]`. Die alte Vorarbeitsadresse **0x66eeb0 gehört nicht zur hier analysierten 3.0.9-Datei**. Der Pfadstring ist Metadaten-Evidenz, keine Funktionsadresse und keine dekompilierte View.

### 2.2 Sichtbarkeit / Sortierung

**Beobachtung:** Der native UI-Snapshot liest Scoreboardzustand und schreibt `is_visible`, `columns`, `left`, `right`, `main.rect`, `container`. `SB_BG` wird an VA `0x18003bd10` referenziert; Sichtbarkeitsabfrage und Rechteckabfrage folgen `0x18003bd5b–0x18003bd88`, Serialisierung `is_visible` `0x18003bdd0–0x18003be07`, `rect` `0x18003be7d–0x18003bea1`. Der Dragtarget-Pfad `SB_T1P0_DragTarget_Swap` wird `0x18003bfa3` gelesen. Die Funktion beginnt mit Statusvergleich `==2` und Mapvergleich `==11` (`0x18003b898–0x18003b8bb`). `[B4]`

**[INFERENCE]:** Itemdiff ist scoreboardbezogen und an dessen Geometrie/Spielerzuordnung orientiert, statt eine feste Lane-Tabelle vorauszusetzen. Grundlage: native UI-Rechtecke/Spalten und Dart-`leftPlayerId/rightPlayerId`-Modell. Eine Sortierung TOP→JUNGLE→MID→ADC→SUPPORT ist **nicht bewiesen**; eine manuelle Scoreboardumsortierung darf nicht stillschweigend als Lanewechsel interpretiert werden. `[B2,B4]`

**Unbekannt:** Der konkrete Flutter-Gateausdruck `enabled && scoreboardVisible`, Verhalten bei gepinntem Scoreboard, Schalterwirkung im Legacy-Pfad, andere Maps, Linke-Seite=ORDER versus eigene Mannschaft, Doppel-/Einzelpfeilschwellen. Diese Einzelheiten wurden nicht aus bloßen Klassennamen erfunden.

### 2.3 Berechnung im nativen Pfad

**Beobachtung:** In der Hero-Snapshot-Funktion VA `0x180027570` wird ein Akkumulator initialisiert (`xorps xmm7,xmm7`, `0x180027915`) und später unter `goldInvested` serialisiert (`0x180028631`, String paddr 1,324,160). Die sechs Inventarpointer werden durchlaufen (`+0x30` Endpointer, Schritt 8: `0x180028565–0x1800285df`). Spezialfälle:

| Regel im analysierten nativen Zweig | Beleg VA |
|---|---|
| IDs **2419, 2421, 2424** überspringen | `id-0x973`, Bereich `<=5`, Bitmaske `0x25`: `0x1800285ab–0x1800285ba` |
| ID **2423** trägt **650.0** bei | `0x1800285bc–0x1800285c7`; Floatbits `0x44228000` an `0x180144b58` |
| Sonst Helperergebnis addieren | `0x1800285c9–0x1800285d5`, Aufruf `0x1800717e0` |
| Helper: Byte aus Inventoryslot × Float aus indirekt ermitteltem Resourcefeld | `0x180071885–0x180071890`; Nullprüfung gibt 0 bei `0x180071897` |
| Nachfolgender bedingter Zweig kann `goldInvested` auf **500.0** setzen | Konstante doublebits `0x407f400000000000` an `0x180144b48`, Laden `0x1800286be`, Hashvergleiche `0x180028a62–0x180028a75`, Schreiben `0x180028a86–0x180028b0d` |

**[INFERENCE]:** Helperprodukt ist Anzahl × Itempreis aus Spielressource, nicht JSON-`items[].price` und nicht JavaScript-Data-Dragon-Lookup. Basis: benannte dynamische Offsets `InventorySlot_count`, `InventorySlot_item`, `ItemData_resource` (paddr 1,318,096 / 1,318,120 / 1,321,000), Pointerdereferenzen und Ressource-Floatmultiplikation. Exakte Bedeutung des Floatfelds (Kaufgesamtpreis, speziell angepasster Wert) bleibt ohne Offsetschema unbekannt. `[B4]`

**Unbekannt / wichtig:** Die nachgelagerte 500er-Bedingung liest weitere dynamische Objekte und prüft Hashes `0xd183bd35`, `0x3b89f44d`, `0x607786f4`; deren benannte Bedeutung und vollständige Spielmodusbedingungen sind nicht rekonstruiert. Deshalb obige Grundsumme **nicht** als vollständige Blitzformel ausgeben. Keine belastbare Regel gefunden, dass allgemeine Verbrauchsgüter, Komponenten oder Kontrollwards ausgeschlossen werden; sie passieren den normalen Helper, sofern in diesen sechs Slots. Trinket-Slot 6 liegt außerhalb der sechs betrachteten Slotpointer. Gegner-Fog-/Sichtbarkeitsfilter und Aktualisierungsstaleness sind in diesem Ausschnitt nicht geklärt. `[B4]`

## 3. OP.GG-Verhalten und Vergleich

### 3.1 Belegte Datenkette

**Beobachtung:** Main pollt `GET liveclientdata /playerlist`, übernimmt `response.data` und veröffentlicht `game:live:player_list`; der Renderer konsumiert `lol:game:live:player_list`. Nächstes Polling nach **2000 ms**, zusätzlich zur Laufzeit der sequenziellen Requests. `[O3:12454-12468,12595-12620; O1:750-753]`

**Beobachtung:** Älterer Renderer berechnet exakt `Σ(metaItems.data.find(id===itemID)?.gold.total ?? 0) * count`, gruppiert ORDER/CHAOS und summiert Teams. Kein Filter nach `consumable`, Ward, Trinket oder Komponenten; kein Hinzurechnen von `currentGold`. Fehlende Metadaten-ID trägt 0 bei. `[O1:774-824]`

**Beobachtung:** Moderner Stratum-Renderer baut eine Map ID→`gold.total`, normalisiert Zahlen, verwendet `max(0,count)`, fehlende ID/Metadaten=0. Metadaten werden über `https://lol-api-champion.op.gg/api/meta/versions` und `/api/meta/items?hl=...` geladen, nicht hier direkt von Data Dragon. Bei `EndOfGame` oder leerer Spielerliste leere Teams; bei fehlenden nötigen Daten Anzeige „syncing“. `[O2:14413,14450-14565,14615-14706]`

**Beobachtung:** Beide Renderer bilden fünf Paare nach **Eingangsindex je Team**, ohne Rollenvergleich/-sortierung. Die Stratum-Beschriftung „Lane Gold“ beweist daher keine tatsächliche Lanezuordnung. `[O1:1063-1078; O2:14693-14703]`

### 3.2 Exakt lesbares OP.GG-Layout (nicht als Blitz ausgeben)

Alt: Goldtotals links/rechts, absoluter Betrag mittig; Pfeil zum wertreicheren Team; bei Gleichstand kein Pfeil. Blau `#5383E8`, Rot `#E84057`; SVG 16×16, Pfad `M6 12L11 8L6 4L6 12Z`, bei Blau-Führung 180° gedreht. Teamfelder je 72px plus 8px Padding, Mittelspalte 44px. Fünf Zeilen: links Portrait + Wert, Mitte Pfeil, rechts Wert + Portrait; keine eigenen Itemicons/Kills im untersuchten Goldmodul. `[O1:700-727,890-1078,1120-1249]`

Stratum: Blau `#6DA8FF`, Rot `#FF7E97`; Totals, absoluter Delta-Pfeil, proportionaler Teambalken; im expandierten Modus fünf Paare mit Portraits, Werten und individuellem Delta, bei Gleichstand 0 ohne Pfeil. Mini-Modus verbirgt Paarbereich (`!c`). Zahlen ab 1000 in K-Notation, ab 10000 ohne Nachkommastelle. `[O2:14421-14433,14687-14703,14707-14866]`

Stratum-Container: Mini **264×128**, initial expandiert **264×372**, Minimum 264×128, Maximum 320×440, skalierbar über `sizeScale`, kein Resize, Defaultposition `{x:24,y:420}`, Mini standardmäßig an. Aufrufer kann Position überschreiben. Alter Editor default 216×268, simple 216×224, Default oben links 20/20. `[O2:15283-15315; O/readable/assets/react/Home.81087c3f.bundle.js:839; O/readable/assets/react/LoL.c4a25cd8.bundle.js:3372,3429]`

**Vergleich / [INFERENCE]:** OP.GG eignet sich zur erlaubten Bewertung und als eigenständiges kompaktes Panel, ist aber kein Beweis für Blitz' Scoreboardgeometrie oder Doppel-Pfeilregeln. Aktive Auswahl alt/Stratum und tatsächliches TAB-Verhalten nicht zur Laufzeit geprüft.

## 4. Datenquellen und Auslöser — Einstufungsvorschlag

| Quelle | Einstufung | Begründung |
|---|---|---|
| Riot Live Client `/allgamedata` bzw. `/playerlist`, `items`, `scores.kills`, `team`, `position` | **erlaubt** | Lokale Riot-Live-Daten nach D-01. R1 dokumentiert alle benötigten Basiselemente; keine Sichtbarkeit/Vollständigkeit hinzuerfinden. |
| Data Dragon versioniertes Item-JSON `gold.total`, Itembilder | **erlaubt** | Öffentliche statische Daten; R1 Data-Dragon-Abschnitt. Patchzuordnung nötig, keine Live-Info aus Statistikmetadaten ableiten. |
| OP.GG öffentliche `/api/meta/items` | **erlaubt** als statische Alternative | Im Paket O2 belegt; Providerabhängigkeit ohne Not vermeiden. Kein privater Endpoint abgerufen. |
| Eigener konfigurierter Hold-Key / vorhandener `global-key`-Pfad | **erlaubt** | Lokale Eingabebeobachtung, keine Eingabeautomation. Kein sicherer Nachweis, dass wirklich ein Scoreboard offen ist. C1. |
| Sichtbares Scoreboard per WGC + lokale Erkennung von Rechteck/Zeilen/Items | **erlaubt** im D-55-Rahmen | Nur sichtbare Pixel, sitzungs-/fenstergebunden; keine unsichtbaren Einkäufe erraten. D-55 `C/docs/DECISIONS.md:284-293`. |
| Eigener nativer Fullscreen-Renderer, nur Darstellungssnapshots | **erlaubt-mit-D-65** | Eigener DX11-Test zuerst, dann autorisierte Custom Games; keine Ausweitung der Datenrechte. D-65 `C/docs/DECISIONS.md:499-511`. |
| Blitz' dynamische Offsets / direktes Lesen von Hero-, Inventar- oder UI-Strukturen | **verboten** | Pointer-/Resourcezugriff B4, dynamischer Offsettransport B3; D-65 erlaubt Darstellung, keine verborgenen Spieldaten. |

Riot warnt wörtlich: **“Products may not provide any game-session-specific information that would be previously unknown to the player.”** ([R1, Game Policy](https://developer.riotgames.com/docs/lol#game-policy)). API-Verfügbarkeit ist keine pauschale Freigabe für unbekannte Gegnerdaten. Sichtbarkeits-/Aktualisierungssemantik der Gegnerinventare separat abnehmen, keine Fog-Käufe extrapolieren.

**Triggerbefund:** Blitz Haupt-Hotkey Fallback TAB/9, `isAlwaysVisible` Fallback false (B1:423-425,466-468), aber diese globalen Werte beweisen **nicht** den Itemdiff-Gate. Das ItemDifference-Schema hat keinen eigenen Hotkey/Always-Visible-Schalter. Das belegte native Scoreboard-Snapshot ist stärkerer Hinweis auf ein Scoreboardtrigger als der globale Hotkey. [B1,B4; Verknüpfung zur Itemview: INFERENCE]

## 5. Zustandsautomat

Die Tabelle ist ein **empfohlenes Companion-Modell**, keine rekonstruierte Flutter-Ausführung. Grundlage: B1 Enabled, B2/B4 Scoreboardsnapshot, R1 Liveinventare, D-04 keine erfundenen Daten.

| Zustand | Bedingung / Übergang | Anzeige |
|---|---|---|
| AUS | Master/Feature aus oder Spiel beendet | Alles weg; alte Sitzung verwerfen |
| WARTET_DATEN | Spiel aktiv, Inventare/Team-/Preisbelege fehlen | Kein plausibler 0-Gold-Ersatz |
| BEREIT_VERBORGEN | Daten verfügbar, Scoreboard nicht sichtbar / Hold nicht erfüllt | Keine Scoreboard-Erweiterung |
| SICHTBAR | Einstellung an + gültige Daten + sichtbares Scoreboard belegt | Totals und zeilengenaue Goldwerte/Pfeile |
| TEILWEISE | Einzelner Spieler/Itempreis unbekannt | Betroffene Zahl unbekannt, keine vollständige Teamtotal behaupten |
| GEOMETRIE_UNKLAR | Scoreboard-Rect/Spielerpaar nicht sicher erkennbar | Zeilenoverlay verbergen, niemals Lanegegner raten |

Bei Key-only-Modus muss die UI „bei gedrückter Taste“ statt „Scoreboard erkannt“ sagen. Neukalibrierung/DPI-/Fensterwechsel invalidiert Geometrie. Zeitgrenzen sind Produktentscheidung, nicht aus Blitz bewiesen.

## 6. Konstanten und Timings

| Wert | Beobachteter Geltungsbereich / Quelle |
|---|---|
| ItemDifference default true | B1 Schema:24-32 und Getter:133-135; kein Beweis des aktuell gespeicherten Nutzerwerts |
| TAB VK 9; global always-visible false | B1:423-425,466-468; nicht automatisch Itemdiff-Kontrakt |
| Global UI scale 1.0; Hintergrund 85, Hover 0 | B1:150-153; Itemview-Anwendung unbekannt |
| 6 normale Inventarslots; Spezial-IDs 2419/2421/2424→0, 2423→650 | B4 `0x180028565–0x1800285df` |
| Zusätzlicher bedingter Wert 500 | B4 `0x1800286be`, `0x180028a86–0x180028b0d`; Prädikat nicht identifiziert |
| Scoreboard-Snapshot hier Map-ID 11 / Status 2 | B4 `0x18003b898–0x18003b8bb`; Statusname unbekannt |
| OP.GG Poll-Nachlauf 2000 ms | O3:12603-12620; kein exakt 2-Hz-/Echtzeitversprechen |
| OP.GG 5 Paarzeilen | O1:1065, O2:14693 |
| Blitz Refreshinterval, Fadezeit, Single/Double-Schwelle, Pixelmaße | **Unbekannt**, keine Zahl erfinden |

## 7. Geometrie und exaktes Layoutmodell

### 7.1 Belegbares Blitz-Kompositionsmodell

```text
                    Spiel-Scoreboard / Header
  [linkes Team Inventarwert] [Richtung + |Differenz|] [rechtes Team Inventarwert]
             20125                 3825                     23950
                    Spiel-Killanzeige 8 / 16
  ------------------------------------------------------------------------
  linke Spielzeile 0 / Items  | Gold links / Pfeil / Gold rechts | rechte Zeile 0
  linke Spielzeile 1 / Items  | Gold links / Pfeil / Gold rechts | rechte Zeile 1
                           ... weitere Scoreboard-Zeilen ...
```

**Status der Skizze:** Top-Level links→Differenz→rechts und Beispielzahlen stammen aus der **vom Auftrag beschriebenen V1-Vorschau**, nicht aus einem beobachteten Spiel. Zeilen-/Totals-/Pfeilkomponenten und linke/rechte Spieler-ID sind statisch belegt (B2). Exakte Anordnung der individuellen Zahlen, Itemleiste pro Spieler und Killanzeige gehören zum gewünschten Gesamtbild; ihre exakten relativen Pixel und Zeichenverantwortung sind **nicht** durch Dart-Disassembly verifiziert. Daher keine fingierte „pixelgenau rekonstruierte Blitz-View“.

**Modell für den Nachbau / [INFERENCE]:**

1. Erkanntes Scoreboardrechteck `R=(x,y,w,h)` bildet den Anker, nicht Minimap oder pauschal Bildschirmmitte.
2. Aus sichtbaren Scoreboardzeilen Paare `row[i]={leftPlayerId,rightPlayerId,rect}` bilden. Ihre Reihenfolge folgt dem **aktuellen Scoreboard**, nicht einer erfundenen Lane-Sortierung. Falls Erkennung nur Rollen liefert, eigene Rolle nicht als eindeutigen Scoreboardslot ausgeben.
3. Goldtotals mit drei Spalten `[L, D, R]`, `D=abs(sumLeft-sumRight)`. Richtung zum größeren Wert; Gleichstand eigenes Equal-Asset. Farben Blau/Rot, Single/Double-Varianten vorhanden, genaue Vorzeichen-/Perspektivzuordnung und Schwellen unbekannt (B2).
4. Kills aus `Σ scores.kills` je sichtbarer Mannschaft nur dann selbst rendern, wenn Companion ein eigenes Vergleichspanel statt einer Spiel-Scoreboard-Erweiterung baut (R1). Sonst vorhandene Spielanzeige nicht doppeln.
5. Falls eine eigene Itemleiste erforderlich: IDs aus Live-Client, nach belegtem `slot` geordnet, nicht nach Kaufpreis oder Kategorie. Fehlende Slots nicht mit geratenen Items füllen. R1 dokumentiert `slot:6` beim Trinket; native sechs Bewertungsslots sind davon zu unterscheiden.
6. Auflösung/DPI/HUD-Scale ändern `R` und die sichtbaren Zeilenrects. In Clientpixel umrechnen über tatsächliche Capturegröße/Fenstergeometrie; keine unbelegte feste Blitz-Skalierungsformel. Minimap-Seite/-Skalierung ist für dieses Feature sachlich nicht der Anker.

**Exakte Blitz-Geometrie offen:** Außenposition, Breite/Höhe, Abstände, Font, Textausrichtung, Paarspaltenposition, Teamumschaltung, Scoreboarddrag-Reaktion. Die vorhandene native Quelle für `main.rect/container` ist direkt spielintern und darf nicht übernommen werden (B4). OP.GG-Maße aus §3 sind exakt belegt, aber **kein Ersatzbeweis für Blitz**.

### 7.2 Companion-Ist und Abweichungsliste

| Ist im aktuellen Code | Abweichung zu gewünschter Blitz-naher UX |
|---|---|
| `player_summary`: `Σ items[].price * count`, Defaults price=0/count=1 | Kein versionierter Gesamtpreislookup; Blitz-Spezialfälle fehlen; tatsächliche `price`-Semantik muss geprüft werden. `C/src-tauri/src/live_client.rs:583-608` |
| Payload nur Champion/Team/Position/Level/Respawn/itemGold | Keine Item-ID-/Slot-Leiste, keine Namen/IDs zum sicheren Pairing, keine Kills. gleiche Quelle |
| `renderItemValue` aggregiert Team/Gegner; drei Textzeilen Team/Gegner/Δ | Keine Zeilenwerte, kein Richtungs-/Equal-/Double-Pfeil, keine Kills/Inventare. `C/ui/overlay.js:631-669` |
| Signatur nur `${ally}|${enemy}` | Spieler-/Slotwechsel bei gleichen Totals aktualisiert keinen Paarinhalt. gleiche Quelle |
| Beide Totals 0 → Panel unsichtbar | Gültiger Nullwert und fehlender Beleg werden nicht unterschieden. gleiche Quelle |
| Eigene Team-Perspektive statt nachgewiesener Scoreboard links/rechts | Seitenmapping nicht als Blitzgleichheit behaupten. gleiche Quelle |
| Hold-Modus pro Panel vorhanden, `global-key` | Nicht behaupten, dass kein Hold existiert; tatsächlich vorhanden, aber kein Scoreboard-Visibilitätsdetektor. `C/ui/overlay.js:144-176` |
| Defaultanker 62/1920,168/1080, gespeicherte Position gewinnt | Frei schwebend statt nachgewiesenem Scoreboard-Rect. `C/ui/overlay.js:70-97` |
| `TIMER_MODES={CLASSIC,ARAM,KIWI}` | Explizite aktuelle Modusgrenze; nicht unbesehen auf alle Rift-Normalisierungen/Arena ausweiten. `C/ui/overlay.js:387,634` |
| Gegnerwert rot, drei flex rows 11.5px | Kein Scoreboard-ähnliches mehrspaltiges Vergleichsbild. `C/ui/overlay.html:186-208` |

## 8. Assets

**Beobachtung:** `app.so` enthält die folgenden relativen PNG-Assetnamen (B2 Datei-Offsets):

| Pfad | paddr |
|---|---:|
| `images/item-value-difference/base.png` | 6,015,968 |
| `images/item-value-difference/gold.png` | 6,475,648 |
| `images/item-value-difference/equal.png` | 4,991,568 |
| `.../left-blue-single.png` | 5,769,936 |
| `.../left-blue-double.png` | 5,743,904 |
| `.../right-blue-single.png` | 7,031,360 |
| `.../right-blue-double.png` | 5,132,272 |
| `.../left-red-single.png` | 5,066,304 |
| `.../left-red-double.png` | 6,886,432 |
| `.../right-red-single.png` | 5,939,120 |
| `.../right-red-double.png` | 5,145,136 |

Bei einzelnen rabin2-ASCII-Läufen steht ein angehängtes `r`; dieses ist nicht als sicherer Dateinamenbestandteil übernommen. Die tatsächlichen PNG-Dateien wurden im aktuellen Blitz-Snapshot nicht gefunden; `assets/AssetManifest.json` ist `{}`, `FontManifest.json` ist `[]`. Byteinhalt, Dimensionen, Hashes und tatsächliche Fetch-URL der PNGs daher unbekannt. App-Strings enthalten CDN-Basen, aber deren Verknüpfung zu diesen Pfaden wurde nicht bewiesen. **Kopierbar nach Auftrag sind belegte Struktur/Algorithmen; diese Bilder sind noch keine verfügbaren kopierbaren Dateien.** Keine Assets aus der Installation extrahiert.

Für erlaubte Companion-Itembilder Data Dragon verwenden (R1); OP.GG-Pfeil ist inline SVG mit vollständigem Pfad in O1:700-727 bzw. O2:14891-14912. Font der Blitz-Itemview unbekannt.

## 9. UI / Animation / Interaktion

**Beobachtung:** Vergleichspfeile besitzen Richtung, Farbe, Typ und Gleichstandzustand; eigene PNGs für Single/Double (B2/§8). Native Quelle besitzt Scoreboarddrag-Container und Rect (B4). Produktvorschau zeigt schmale ergänzende Goldinformation statt großer eigener Tabellen-App (V1).

**[INFERENCE] für Companion:** Statische, durchklickbare Scoreboardergänzung; nur sichere Zuordnung darstellen, gültigen Nullwert von unbekannt trennen; weder Gegnerkäufe im Fog extrapolieren noch letzte unbekannt alte Werte als frisch ausgeben. Bestehende Move-/Hold-/Mastersteuerung erhalten, nicht zweite unabhängige Konfiguration schaffen (C1).

**Unbekannt:** Animationskurven, Fade, Crossfade bei Kauf, Hover, Tooltip, Draginteraktion der Itemview, Pfeilschwellen, Tickfrequenz. Diese Untersuchung hat nichts davon live beobachtet.

## 10. Übernehmbare Code-Stellen

Wörtlich, mit Ursprung; nicht als vollständige Implementierung geliefert.

Blitz Enabled-Fallback (`B/readable/src/gameHandlers/lol/overlaySettings.js:133-135`):

```js
itemDifference: {
  enable: getSetting(lolSettings, "isItemDifferenceOverlayEnabled", true),
},
```

OP.GG Slotbeiträge (alt, `O1:809-819`, Ausdruck über mehrere verschachtelte Optionalzugriffe): **belegte mathematische Normalform**, nicht wörtliches Original:

```text
V(player) = Σ [ metaItems[id=item.itemID].gold.total ?? 0 ] × item.count
Team = Σ V(player)
Delta = TeamBlue - TeamRed
```

OP.GG moderne indexbasierte Paarbildung, **wörtlich** (`O2:14693-14696`):

```js
C = Array.from({ length: 5 }, function (e, n) {
  return { blue: b.aTeam.playerList[n], red: b.bTeam.playerList[n] };
}).filter(function (e) {
  return e.blue || e.red;
}),
```

Diese Paarbildung zeigt gerade die Grenze: Label „Lane“ ist keine echte Lanegegnerlogik.

OP.GG Pfeilpfad, **wörtlich** (`O1:713`):

```js
n.createElement("path", { d: "M6 12L11 8L6 4L6 12Z" }),
```

Blitz-native Berechnungsregeln in §2.3 sind semantisch nachvollziehbar, aber der Memory-/Offsetzugriff ist **nicht übernehmbarer Companion-Code**.

## 11. Erlaubte Alternativen bei verbotener Fremdquelle

| Alternative | Genauigkeit | Latenz | Fehlerbilder / Aufwand |
|---|---|---|---|
| Live-Inventar + Data Dragon `gold.total` | Exakt für vollständig gelieferte IDs/Anzahlen und passendes Katalog-/Modusmapping; nicht automatisch gleich Blitz-Spezialwert | Bestehender Live-Poll plus Verarbeitung; kein Fremd-Timingversprechen | Patch-/Modus-IDs fehlen, Gegnerwerte möglicherweise nicht aktuell, Count/Slot unvollständig. Mittlerer Aufwand; Daten bereits grundsätzlich vorhanden. [R1,C1,O1/O2] |
| Live-`price*count` wie Ist | Direkt vorhandener API-Wert, aber Gesamtpreis-Semantik nicht aus Dokumentation bewiesen | Bestehender Poll | Unterschiede bei Gesamt- vs. Kombinations-/Sonderpreisen; nicht still als Blitzgleichheit ausgeben. Niedriger Aufwand. [R1,C1] |
| WGC sichtbar: Scoreboard-Rect + Zeilen-/Spieler-/Slotzuordnung | Näher an tatsächlicher Scoreboardreihenfolge; keine verborgenen Daten | Capture-/Erkennungszeit, hier nicht gemessen | HUD-Scale, Sprache, umsortierte Zeilen, Portrait-/Itemverwechslung; bei Unsicherheit ausblenden. Höherer Aufwand. [D-55,B4 als Strukturvorbild] |
| Key-only-TAB-Einblendung | Sicher nur Taste, nicht Spielzustand | Vorhandene globale Keyflanken | Remapping, gepinntes Scoreboard, Fokus-/Chatkontext. Niedrig; transparent benennen. [C1] |

**Empfohlene Bewertungsregeln / Produktvorschlag, nicht Blitz-Beobachtung:** Alle aktuell belegten Inventaritems nach Kataloggesamtwert × nichtnegativer Anzahl; Komponenten zählen als das tatsächlich getragene Item, nicht zusätzlich ihre Rezepte. Kontrollwards/Verbrauchsgüter zählen, solange vorhanden; verwendete/verlassene Items zählen nicht weiter. Trinket mit katalogisch 0 trägt 0 bei. Unbekannte IDs/Preise sind unbekannt, nicht heimlich 0. Keine historische Kauf-Gesamtsumme. Keine harte Übernahme von Blitz' Sonder-ID-Liste ohne Modus-/Patchbeleg. Kills separat aus `scores.kills`, nicht aus Gold ableiten. [Grundlage R1,O1/O2; Entscheidungen ausdrücklich Vorschlag]

## 12. Beobachtung / [INFERENCE] / Unbekannt — Abschlussledger

| Analysefrage | Status und Ergebnis |
|---|---|
| Setting bis Transport | **Beantwortet:** default true, FlatBuffer hin/zurück, IPC1001. B1/B3 |
| Setting bis Flutter-Widget | **Teilweise:** Klassen/Modelle belegt, kein dekompilierter Dart-Callgraph. B2 |
| Exaktes Layout, Pfeile/Farben, Kills/Itemleisten | **Teilweise:** links/mitte/rechts aus Vorschau; Assetvarianten und Views vorhanden. Pixel und Renderverantwortung offen. OP.GG exakt lesbar, nicht mit Blitz gleichgesetzt. |
| Lanegegner oder Scoreboardpaar | **Teilweise:** Blitz Snapshot hat links/rechts IDs; Scoreboardreihenfolge ist begründete INFERENCE. OP.GG verwendet nachweislich Teamindex, keine Lanesortierung. |
| Trigger/Hotkey | **Teilweise:** TAB global, Scoreboardvisibility/Rects nativ; konkreter Flutter-Gate und dauerhaftes Anzeigen offen. |
| Berechnung | **Teilweise:** nativer 6-Slot-Grundzweig, Sonder-IDs und 500er-Override belegt; Prädikate/Resourcefeldsemantik nicht vollständig. OP.GG-Formel vollständig lesbar. |
| Gegneritems nur sichtbar | **Unbekannt:** keine Vollständigkeits-/Foggarantie durch Quellen oder Laufzeit bewiesen. |
| Datenquelle/Einstufung | **Beantwortet:** Blitz-Grundpfad Memory/Offsets verboten; Live Client + statische Preise erlaubt, Renderer nur D-65. |
| Companion-Abgleich | **Beantwortet:** Texttotals, price×count, keine Kills/Itemslots/Pairing; Hold bereits vorhanden. C1 |

## 13. Offene Fragen an den Orchestrator

1. Für echte Pixelparität fehlt eine hinreichend große Blitz-Itemdiff-Ansicht und sichere Zuordnung von Spiel- vs. Overlaybestandteilen. Ist eine autorisierte **spätere** sichtbare Aufnahme/Geometriemessung freigegeben? Hier bewusst nicht ausgeführt.
2. Ohne Dart-AOT-Rekonstruktion fehlen Pfeil-Schwellen, konkrete Flutter-Gates und exakte Viewgrößen. Verfügbare statische Belege reichen für die Struktur, nicht für eine „ohne Raten pixelgleiche“ Freigabe. Eine kontrollierte Aufnahme oder passender AOT-Symbol-/Sourceartefakt würde die Lücke schließen.
3. Für Nachbau sollte der Orchestrator den vorgeschlagenen **Inventargesamtwert** per Live-ID→Data-Dragon festlegen und Sonderfälle/Frische unbekannter Gegnerinventare explizit abnehmen; nicht versehentlich „Teamgesamtgold“ oder unverifiziertes `price` gleichsetzen.
4. Key-only-Hold ist mit vorhandenem Code möglich, echte Scoreboard-/Zeilensynchronität benötigt erlaubte sichtbare Erkennung. Bei fehlender Erkennung lieber kompakte transparente Vergleichsansicht als eine erfundene Paar-/Pixelzuordnung.

Arbeitsordner: bestehende Snapshots 2026-10-16/Blitz und 2026-10-10/OP.GG, **read-only**. Keine Extraktion, keine zusätzlichen Artefakte, keine Tests/Builds oder Fremd-App-/League-Ausführung. Geschrieben wurde ausschließlich diese Spec.
