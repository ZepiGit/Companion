# Feature 2 — Augments Stats Overlay (ARAM Mayhem / Arena)

Stand: 2026-10-16. Auftrag: Darstellung beim Pick, Daten, Platzierung und Timing möglichst **wie Blitz**, aber Angebotserkennung ausschließlich WGC + lokale OCR gemäß D-55. Dies ist eine **statische Feature-Spec**, keine ausgeführte Spiel-/Overlay-Abnahme.

## 1. Zusammenfassung und Empfehlung

**Empfehlung:** Blitz-Championdaten und ein kleines, an der jeweiligen sichtbaren Karte verankertes Tierfeld verwenden; in Arena zusätzlich die echte `pick_rate` als Prozentzahl, in Mayhem **keine erfundene Pickrate**. Keine Winrate und keinen Rang ergänzen, nur weil OP.GG solche oder ähnlich benannte Statistikfelder besitzt. Blitz' untersuchter Transport liefert `{tier,pick_rate}`, Mayhem setzt `pick_rate:0`; der native Legacy-Renderer unterscheidet Tier-only (Kiwi) und Tier/Pick Rate (Cherry). Die aktuelle Flutter-Binary enthält ebenfalls beide Textvarianten. [B-J1, B-W1, B-N2, B-F1]

**Nicht verwechseln:**

- `tier` ist die Anbieterbewertung S/A/B/C/D; `rarity` ist Silber/Gold/Prismatisch, nicht Stärke. `data.tier` bewertet den Champion, nicht ein angebotenes Augment. [B-W2, API1, API2]
- Champion- und Modusstatistik sind verschiedene Populationen. Blitz' aktueller Ingame-Producer nimmt Championstatistik; ein allgemeiner Fallback ist im Producer nicht vorhanden. Companion hat einen ausdrücklich ausgewiesenen allgemeinen Fallback. [B-W1; C1]
- Blitz' native Spiel-UI-Auslesung ist **keine erlaubte Companion-Datenquelle**. D-65 erlaubt begrenzte eigene Rendering-Injection, nicht die Übernahme dieses Erkennungswegs. [B-N1/N2; `docs/DECISIONS.md:284-291,499-509`]
- Exakte **Flutter**-Kartenoffsets, aktuelle Tier-SVG-Farben im Flutter-Renderer und Animationszeiten sind mit den vorhandenen Strings nicht bewiesen. Die unten exakt rekonstruierte Geometrie ist ausdrücklich die in 3.0.9 mitgelieferte **Legacy-C++-Darstellung**, nicht fälschlich die aktuelle Flutter-Ansicht. Für visuelle 1:1-Abnahme ist eine separat autorisierte passive Aufnahme nötig; hier wurde keine Fremd-App oder League gestartet. [B-F1; B-N2]

OP.GG-Stratum ist umfangreicher (Icon, Name, qualitative Empfehlung, optional BEST), aber viewportbasiert statt an echten Spielkartenrechtecken ausgerichtet und nutzt GEP für das Angebot. Das ist weder die nähere UX-Vorlage noch ein zulässiger Ersatz für WGC/OCR in diesem Auftrag. Öffentliche OP.GG-Statistik bleibt eine getrennt zu bewertende Datenalternative. [O1–O3]

## 2. Untersuchungsgrenze, Versionen und 3.0.7 → 3.0.9

### 2.1 Quellenwurzeln und Belegnotation

Alle `B/...`-Pfade beziehen sich auf `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-16/Blitz/`. `B07/...` bezeichnet denselben Blitz-Snapshot vom 2026-10-10. `O/...` bezeichnet `C:/Users/miche/ReverseEngineering/GameCompanions/2026-10-10/OP.GG/`. Companion-Pfade sind relativ zur Repositorywurzel. Native Adressen sind **RVA**, Imagebasis der beiden PE-DLLs `0x180000000`; keine Liveprozessadressen. Für die hier zitierten Codebereiche ist der Dateioffset `RVA - 0xC00` (PE-Section-Mapping gelesen). Strings im Flutter-ELF werden mit **Dateioffset** zitiert.

| Paketbestand | SHA-256 am 16.10. | Quelle |
|---|---|---|
| `resources/app.asar` | `8e2439c6cd0e79b81a935615a76920571c1b2280c8d9cb4e39cd12dd1607e228` | `B/reports/original-manifest.json`, Eintrag gleicher Pfad |
| `resources/binaries/blitz_league.dll` | `beaddc7d2959571cb44dcdcda9b23a3e205db161b165329c61d13bfb16e5d5c3` | `B/reports/native-inventory.json:333-345` |
| `resources/binaries/blitz-overlay.dll` | `f20f03f72727433d2a8870beb55545c605d39989337f5e81c80ffe6603ae0ddd` | `B/reports/native-inventory.json:243-255` |
| `resources/binaries/flutter/app.so` | `60454c20f6eeb831534c6e0396dd520bd90cb35b857ee30f77a833b23c8c51e1` | `B/reports/native-inventory.json:693-705` |

**Beobachtung:** `diff-vs-3.0.7.txt:1-28` nennt geänderte DLLs, Flutter und ASAR, unter `# readable changes` aber **nur `package.json`**. Die README-Aussage „912 formatierte Dateien geändert“ ist für diese Liste kein Beleg eines Augment-Codewechsels. Direkter Bytevergleich der tatsächlich gelesenen Augment-Coredateien bestätigt identische Inhalte:

| Datei unter `readable/` | SHA-256, in beiden Snapshots gleich |
|---|---|
| `src/gameHandlers/lol/index.js` | `21d8473e81b6af5ba257ca5299691c3fea2d1ff22e04f80b65dbb562cd84e9cb` |
| `src/gameHandlers/lol/overlaySettings.js` | `54ce48b11756f4d0856e2982de26428bf2d1e4f43301ae0de97fe2a918767dd9` |
| `src/gameHandlers/lol/messageHandler.js` | `f03d7d590993cd8454b50c12fb040477cd229e65a7063b6e1dbba22dd3b12451` |
| `src/gameHandlers/flatbuffers/generated/flatbuffers-lol/arena-augments.js` | `da8ca24c2bd06ff3a2aa5dd06f69ef750ccca94ee045c8cac61ae131f3014ff6` |

**Native Vergleich:** Mit isoliertem, lesendem radare2 6.2.4 wurden 3.0.7 und 3.0.9 untersucht. Nach Ausblenden von NOPs und Adress-/Jump-Table-Relokationen ist die aufrufende Instruktionsfolge in diesen drei fokussierten Funktionen gleich:

- League-UI-Snapshot: 3.0.7 RVA `0x3A0F0` → 3.0.9 `0x3A100` (je 834 vom Disassembler gelistete Instruktionen einschließlich NOPs).
- Legacy `arena_v2::virtual_64`: `0x3B140` → `0x3B150`.
- Legacy `get_augment_stats`: `0x3A420` → `0x3A430`.

Das ist **kein Nachweis ganzer Binary-/Callee-Äquivalenz**, aber kein nachgewiesener Wechsel von Layoutarithmetik oder Tier/Pickratevertrag in diesen Callern. Neue RVAs werden in dieser Spec benutzt; alte RVAs der Vorarbeit sind nicht als aktuelle Fundstellen übernommen. [B-N1/N2]

**Flutter-Stringdiff:** Beide Versionen enthalten `ArenaAugmentsOverlay`, `ArenaAugmentCard`, `LiveArenaAugmentTierConverter`, UI-/Rect-/Hashprovider, `augmentTier`, `augmentTierAndPickRate` und beide sichtbaren Textvorlagen. Im begrenzten Filter `arena.?augment|augmenttier|tier <tier|augment.*dart` ändern sich drei generierte `_MixinApplication1266/1267/1269`-Namen zu `1267/1268/1270`; kein neuer fachlicher Augmentname oder Text. Stringgleichheit beweist keine gleiche Flutter-Implementierung. [B-F1; entsprechender B07-Report SHA `d4edc1298211737b1f6511fa246beee9636c5a6b60df15d8ab0e731557982093`]

### 2.2 Auch das aktuelle Webfrontend neu gelesen

Das Paket liefert den Statistikproducer nicht vollständig lokal aus: `getBaseURL.js:6-14` baut `https://<domain>/v<version>`, `ota.js:20-33` wählt ggf. OTA. Am Untersuchungstag liefert die öffentliche [OTA-Tabelle](https://utils.iesdev.com/static/json/app/ota) nur `3.0.7 → 3.0.8-ota.0`, keinen 3.0.9-Override. Die öffentliche [3.0.9-Einstiegsseite](https://blitzapp.gg/v3.0.9/lol) wurde ohne Ausführung ihres JS gelesen; ihre echten Importpfade wurden zu den folgenden Bundles verfolgt. **Nicht** einfach 3.0.8 als 3.0.9 ausgegeben. [B-J4]

- **B-W1:** [BGIOl8wL.js](https://blitz-desktop.blitz.gg/3.0.9/_app/immutable/chunks/BGIOl8wL.js), SHA `e524d753b7c284329757a59c5c5f7cee04d6ecf7a6330bb0593002b235b94ae7`. Einzeiliges UTF-8-JS, nullbasierte Textoffsets: Producer vor `LOL_SET_ARENA_AUGMENTS_DATA` bei **18354**, Augmentjoin im unmittelbar vorangehenden Bereich ca. **16250–18390**. Der entsprechende 3.0.8-Producer ist `DBVrec0_.js`, Ereignisoffset18352. Inhaltlicher Vertrag unverändert: Championstatistik, Metadatenaliases, Tier/PR, Mayhem PR0, Logo.
- **B-W2:** [DOjNWOKg2.js](https://blitz-desktop.blitz.gg/3.0.9/_app/immutable/chunks/DOjNWOKg2.js), Query-URL-Builder Offset **12033**, Arena-Metadaten **12988**, Mayhem-Metadaten **13474**, Modusfetcher Mayhem **14648**, Champion Mayhem **15060**, Modus Arena **21133**, Champion Arena **21820**. UTF-8-Textoffsets, nicht ASAR-Dateioffsets.
- **B-W3:** [CfHlvDU-.js](https://blitz-desktop.blitz.gg/3.0.9/_app/immutable/chunks/CfHlvDU-.js), gesamte einzeilige Datei: `['s','a','b','c','d','none'][tier-1]`, öffentliche Tier-SVG-URL, Defaultgröße24.
- **B-W4:** [BamEZYSh.js](https://blitz-desktop.blitz.gg/3.0.9/_app/immutable/chunks/BamEZYSh.js), Dateibeginn `var a=8e3`, Defaulttimeout, Cache-/Staleverhalten.

Ein REA-JS-Aufruf auf `B/extracted/src/gameHandlers/lol` lief in den Clienttimeout30s; kein verwertbares Evidence-Ergebnis empfangen, Ausgang unbekannt, **keine Evidence-ID erfunden**. Keine identische Wiederholung. Unterstützte Arbeit wurde mit echten Paketdateien, rabin2-Reports und isolierter radare2-Disassembly fortgesetzt. Ghidra war nach Rückmeldung des Native-Owners ebenfalls nicht verfügbar; keine native REA-Session durch diesen Auftrag geöffnet/umgebunden. Alle nativen Aussagen unten sind entsprechend radare2-/Bytebelege, keine vorgetäuschten REA-Dossiers.

## 3. Blitz-Verhalten und Datenkette

### 3.1 Daten vor dem Pick, Angebot separat

1. Queue und eigener Champion wählen `inGameChampionStatsArena[id]` oder `inGameChampionStatsAramMayhem[id]`. Ohne `row.data.augments` bricht der Producer ab. [B-W1]
2. Join **pro Modus und numerischer ID** auf Augmentmetadaten. Ohne `iconLarge` auslassen. Aliasnamen: Iconbasename (Regex unten), `iconLargeHash`, `displayName`; alle zeigen auf dieselbe Bewertung. Arena verarbeitet daneben `data.items` mit Anvilmetadaten. [B-W1]
3. Arena übernimmt nur Objekte mit vorhandenem Feld `pick_rate`; endliche `tier`-/PR-Zahlen werden übernommen, nicht endliche zu0. Mayhem übernimmt Tier und setzt PR0. [B-W1]
4. Portrait als Base64 unter `Logo`, danach Event `lol/SET_ARENA_AUGMENTS_DATA`. Core reicht durch: FlatBuffer-JsonCommand1004 plus UTF-8-JSON auf `league_of_legends/blitz/set_arena_augments`; beim Flutterweg `Logo` entfernen. [B-W1; B-J1]
5. Zweiter Strom: native UI-Slots `{name,hash?,x,y,width,height}`. **Statistik-JSON enthält weder offene Karten noch Auswahlzeitpunkt noch Pixelrechtecke.** [B-N1]

### 3.2 Sichtbare Felder pro Karte — bewiesen vs. nicht bewiesen

| Feld | Arena/Cherry | Mayhem/Kiwi | Sicherheit |
|---|---|---|---|
| Tier-Buchstabe/Icon | ja | ja | Legacy rendert Tiertext + zugeordnetes Tierasset; Flutter enthält `Tier <tier_icon></tier_icon>` und Tierconverter. [B-N2, B-F1, B-W3] |
| Pickrate | `Pick Rate` + `100*pick_rate`, zwei Nachkommastellen und `%` | Tier-only-Zweig; keine echte PR geliefert | Legacy explizit; Flutter hat zweite Vorlage `Tier … Pick Rate: …{pickRateStr}…`. [B-N2, B-F1] |
| Winrate | **nicht im Overlayvertrag** | nicht geliefert | API kann `win_rate:null` enthalten, Producer transportiert sie nicht. Keine WR-UI im untersuchten Legacycaller. [B-W1, API1/2, B-N2] |
| Augment-Gesamtrang / Popularitätsrang | nicht im Vertrag | nicht im Vertrag | nicht mit OP.GG-Rankheuristik verwechseln. [B-W1, B-N2, O2] |
| Championname / „Blitz“-Quellentext | Legacy enthält Championlabel/Logozeile; Fluttertransport entfernt Logo | gleicher Rendererzweig mit Tier-only-Stats | Genaue aktuelle Flutter-Champion-/Quellenanzeige nicht aus Strings beweisbar. Companion-Schriftzug ist nicht als Blitz-Beleg verwendbar. [B-J1, B-N2] |
| BEST / qualitative Empfehlung | nicht im untersuchten Vertrag | nicht im untersuchten Vertrag | OP.GG-spezifisch. [B-W1, O3] |

**Championbezogen:** Im Ingame-Producer werden die drei Karten nicht nach Tier sortiert, sondern über Namen/Hash verbunden. Ein S wird nicht automatisch links gerendert. Kein belegter Synergiebonus aus bereits gewählten Augments. [B-W1, B-N1/N2]

### 3.3 Native Erkennung (analysieren ja, nachbauen nein)

**B-N1:** `B/original/resources/binaries/blitz_league.dll`, Snapshot RVA `0x3A100`, Gates `0x3A242–0x3A2AA`, Cache `0x3A2CE–0x3A6B5`, frischer Scan `0x3A6BA–0x3AA31`, JSON `0x3AA50–0x3AD5D`; Slotreader **`0x389B0`**, Sichtbarkeit/Rect `0x38B19–0x38B3B`.

- Interner Zustandswert2; Kartenwert `{-1,12,30}`;12 wählt Kiwi, andere zugelassene Werte Cherry. Die semantische Benennung dieses internen2 ist nicht unabhängig bewiesen.
- UI-Nodes direkt unter `ClientStates/Gameplay/UX/LoL/Kiwi/KiwiAugmentSelection/.../Augment_Region` bzw. Cherry. Native UI-Namens-/Iconknoten, Sichtbarkeitsbit und Rect werden gelesen; keine OCR-Aufrufe in dieser Folge.
- Nur mit mindestens3 frischen aufgelösten Slots gültige neue Antwort. Bei vorhandenen mindestens3 Cacheeinträgen und vergangener Zeit `<1.0s` wird der Cache erneut serialisiert.
- Cachezweig schreibt `name,x,y,width,height`, **kein `hash`**. Frischer Zweig schreibt zusätzlich Hash (Instruktion `mov …0x68736168` bei RVA`0x3AB13`, Setter`0x3AB2A`). Hash-only-Matching wäre unvollständig.
- Slotreader verlangt nicht leeren Namen und sichtbaren UI-Knoten plus gültiges Rechteck. Geometrie stammt aus Spiel-UI, nicht aus öffentlich abrufbarer Statistik.

**Folgerung [INFERENCE]:** Neue Rerollidentität kann im Blitz-Snapshot bis zur erneuten tatsächlichen Scanrunde auf altem Cache stehen. Das ist eine statische obere Cachezeit von1s, keine gemessene native Reroll-Latenz. Kein eigenständiger Reroll-Timer im untersuchten Snapshotcaller.

## 4. Datenendpunkte, Felder, Population und Zulässigkeit

### 4.1 Blitz-Verträge, am 16.10. frisch gelesen

Basis `https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/`.

| Zweck | URL | Felder / Cache im aktuellen Frontend |
|---|---|---|
| Arena je Champion | [`arena_champion?champion_id=266`](https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/arena_champion?champion_id=266) | `data[0].{champion_id,patch,dt,data}`, `data.augments[id].{tier,pick_rate,num_games,num_duos,avg_placement,top_1_percent,top_2_percent,top_4_percent,win_rate,num_win_games}`; in gelesener Antwort WR/num_win_games null; **1h** Cache. [B-W2, API1] |
| Mayhem je Champion | [`aram_mayhem_champion?champion_id=266`](https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id=266) | gleiche Rowhülle, `data.augments[id].tier`, keine PR/WR in gelesenen Augmentobjekten; **4h** Cache. [B-W2, API2] |
| Arena allgemein | [`arena_augments`](https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/arena_augments) | Rootrows `augment_id,patch,stats`; `stats.tier`, weitere PR/Placement/Top-Champion-Werte; **4h**. Nicht der aktuelle Ingame-Producer. [B-W2, API3] |
| Mayhem allgemein | [`aram_mayhem_augments`](https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_augments) | Rootrows `augment_id,patch,stats.tier,stats.top_champions[]`; **4h**. [B-W2, API4] |
| Arena-Katalog | [`https://utils.iesdev.com/static/json/lol/arena/16.20/augments_en_us`](https://utils.iesdev.com/static/json/lol/arena/16.20/augments_en_us) | ID-keyed Objekt; `id,displayName,name,iconLarge,iconSmall,iconLargeHash,rarity,description,tooltip,enabled,spellDataValues`;309Einträge in aktuellem Abruf. [B-W2, API5] |
| Mayhem-Katalog | [`https://utils.iesdev.com/static/json/lol/mayham/16.20/augments_en_us`](https://utils.iesdev.com/static/json/lol/mayham/16.20/augments_en_us) | gleicher Katalogvertrag;223Einträge; URL tatsächlich **`mayham`**, nicht korrigieren. [B-W2, API6] |
| Arena-Items/Anvil | `https://utils.iesdev.com/static/json/lol/arena/<patch>/anvil_<locale>` | ergänzt nur den Item-/Anvilzweig. Kein Anlass, WGC-Augmentkarte in Item umzudeuten. [B-W1/W2] |

Antwortmeta: `meta.generated_at` (UTC-ISO8601), `query,game,count`. Aktuelle Kontrollbeispiele: API1 Champion266 Patch16.20, `generated_at=2026-10-16T15:01:22.883850Z`,193Augmentobjekte; ID310 Tier1, PR`0.09594457988939763` → **9.59%**. API2 Patch16.20, `2026-10-16T15:00:26.678764Z`,126Objekte; ID1353 Tier1, keine PR. Dies sind **frische GET-Belege**, keine Fixture-/Spielmessungen. Die Werte vom10.10. (z.B.9.73%) sind keine heutigen Konstanten.

**Queryparameter:** In diesen Championaufrufen ausschließlich `champion_id`. Kein `patch`, keine `region`, kein `rank/tier`, keine Rolle, keine ausgewählten Augments. Patch ist **Antwortfeld**, Katalogpatch/Sprache sind URLsegmente. Keine Behauptung „Emerald+ EUW“ oder „alle Ränge weltweit“: serverseitige Aggregation unbekannt. Ein internes `operationName:pbe_prod_aram_mayhem_champion` ändert nicht die reale `/prod/lol/`-URL und beweist keinen PBE-Datensatz. [B-W2]

**Tiermodell:**1=S,2=A,3=B,4=C,5=D;6=`none` im Webrenderer. Im Legacylookup endliche Eingaben auf0..5 clampen, fehlender Lookup rendert nicht. Companion darf unbekannt nicht als D ausgeben. Serverformel/Mindestspiele/Population ungeklärt. [B-W3; B-N2 RVA`0x3A7F3–0x3A842`; C1]

### 4.2 Einstufung je Quelle und Mechanismus

| Quelle / Aktion | Einstufungsvorschlag | Begründung / Grenze |
|---|---|---|
| Öffentliche Blitz-/OP.GG-Stats, Katalog-GETs | **erlaubt** | öffentliche Anbieterstatistik gemäß D-01/D-07/D-63; keine private Sitzung, keine Spielspeicherdaten. Nutzungsbedingungen/Lizenz sind separat zu klären, unauthentifizierter Abruf ist keine pauschale Datenlizenz. |
| LCU-Spielsession, eigener Champion, Queue, Sprache/Patch; Riot-Live-Daten | **erlaubt** | Kontext, kein Angebot herbeifantasieren. `augment_overlay.rs:620-750,795-850`. |
| WGC nur League-Fenster + lokale Windows-OCR + exakter Moduskatalog | **erlaubt (D-55)** | nur sichtbare Auswahl, frische Evidence, Fokusgate, keine Speicherung/Uploads; `augment_capture.rs:214-245`, `augment_vision.rs:21-43,275-295`, `docs/DECISIONS.md:284-291`. |
| Eigenes durchklickbares externes Badgefenster | **erlaubt** | Darstellung vorhandener Evidence, keine zusätzlichen Daten. `ui/overlay.html:260-307`. |
| Eigener nativer Renderer, nur begrenzte Darstellungssnapshots | **erlaubt-mit-D-65** | eigener DX11-Testprozess zuerst; nur autorisierte Custom-Games; keine Vanguard-/Signaturumgehung; D-65 ändert nicht D-55. |
| Blitz UI-Nodes/Prozessspeicher/Hook zur Angebotsidentität übernehmen | **verboten** | andere Datenquelle als sichtbare Aufnahme; D-55/D-65; B-N1/N2. |
| GEP/OP.GG-Angebotsstream als Companion-Auswahlquelle | **verboten für diesen Auftrag** | WGC/OCR ist ausdrücklich gesetzt. OP.GG registriert GEP; Herkunft des GEP-Internals ist hier nicht untersucht, daher keine pauschale Aussage „GEP selbst illegal“. O1 ist kein D-55-Beleg. |
| Timer-/Levelannahme → Angebote erzeugen; unbekannte Karte mit geratenem Tier versehen | **verboten** | D-04: keine erfundenen angebotenen Augments. Ein sichtbarer Countdown darf Zusatzsignal, nicht Identitätsersatz sein. |

## 5. Zustandsautomat und Timing

### 5.1 Beobachteter Blitz-Teilautomat

| Zustand | Eintritt / Übergang | Ausgabe | Beleg |
|---|---|---|---|
| Statistik fehlt | kein passendes `data.augments` | kein neues Stats-Event aus diesem Producerlauf | B-W1 |
| Statistik bereit | Championrow + Moduskatalog vorhanden | Aliasmap → Core → Renderer; unabhängig von offenem Angebot | B-W1; B-J1 |
| UI nicht gültig | Gate Zustand/Map scheitert oder <3 frische Slots | Snapshotoption ungültig | B-N1 RVA3A242–3A294/3AA11–3AA2C |
| UI gecacht | ≥3 Cacheeinträge, Scanabstand<1s | vorhandene Identitäten/Rects, kein Hash | B-N1 RVA3A2D6–3A6B5 |
| UI frisch | aktueller Scan ≥3gültige Slots | Name/Hash/Rects | B-N1 RVA3A8E0–3AD5D |
| Darstellbar | Slotlookup findet Statistik | pro Slot Tier, Arena zusätzlich PR | B-N2 RVA3BE30–3BE5F/3C4F0–3C51F |
| Nicht zugeordnet | Lookup fehlt | betreffenden Legacy-Slot nicht zeichnen | B-N2 gleiche Found-Prüfungen |

Exakte Flutter-Hideverzögerung, Fokusregel, Countdown-/Rundengate und eine „nach Wahl Xms“-Animation sind **unbekannt**.1s ist Cachefrist, nicht Fade-/TTL-Wert.30s in `overlaySettings.js:254-266` betrifft Warten auf Bravery-Statistik beim Settingsaufbau, **nicht** Pickfenster-Lebensdauer. [B-J2]

### 5.2 Erlaubter Companion-Automat (Ist und beizubehaltende Unterschiede)

| Zustand / Übergang | Konkretes bestehendes Verhalten | Quelle |
|---|---|---|
| Idle → beobachtbar | aktives Arena/Mayhem, identifizierte Session/Champion, Opt-in/Master, Katalog | `augment_overlay.rs:620-750,754-795` |
| Frames → Kandidat | 3ausgerichtete Rahmen in ROI, keine geschätzten drei Bildschirmdrittel als Identität | `augment_vision.rs:133-274`, `augment_overlay.rs:1273-1320` |
| Kandidat → frisch sichtbar | zwei stabile Namensbänder, exakte lokale OCR/Katalog-ID; `pending_visible` | `augment_overlay.rs:1360-1443`; `ui/augment-selection.js:89-108` |
| Reroll | Signaturwechsel oder Revalidierung≥1s: alte Identität löschen, nur nach stabiler neuer OCR neu bewerten | `augment_overlay.rs:1370-1440` |
| Einzelfehlframe | ein Miss bleibt toleriert;≥2Misses verbergen | `augment_overlay.rs:39-40,1296-1302` |
| Alt-Tab/minimiert/Evidence abgelaufen | verbergen, nicht aus Statsverfügbarkeit wieder öffnen | `ui/augment-selection.js:57-71,105-115`; Capture-Fokusgate |
| Datenantwort spät | nur passende Generation/Session; erneuert nicht Kartenbeobachtung | `augment_overlay.rs:769-794`; `ui/augment-selection.js:73-111` |
| Session/Master beendet | alte Generation entwerten, Aufnahme stoppen, Badges weg | `ui/augment-selection.js:136-147`; `augment_overlay.rs:1170-1198` |

### 5.3 Konstanten und Timings

| Wert | Bedeutung / kein falscher Beweis | Quelle |
|---:|---|---|
|1.0s|Blitz nativer Snapshot- und Legacy-UI-Cache|B-N1 RVA3A2D6–3A328, float1 bei RVA144B44; B-N2 updateRVA3B1D3–3B21C, float1 RVA150EE8|
|1h /4h|Blitz Arena-Champion / Mayhem-Championcache|B-W2 Offset21820/15060|
|4h|beide allgemeine Listen|B-W2 Offset21133/14648|
|8s|gemeinsamer öffentlicher Blitz-Fetch-Timeout; stale Cache kann weitergereicht werden|B-W4 Dateibeginn|
|30s|Bravery wartet auf Daten, kein Auswahl-/Fade-Timer|`B/readable/src/gameHandlers/lol/overlaySettings.js:254-266`|
|250ms /4Hz|Companion Beobachtungstick, keine garantierte OCR-E2E-Latenz|`augment_overlay.rs:30-38`|
|2Misses|Companion Hidehysterese; bei idealem Tick~500ms, nicht inklusive Capture/OCR-Stalls|`augment_overlay.rs:40,1296-1302`|
|1s /500ms|Companion Namensrevalidierung / OCR-Fehler- und Nulltrefferbackoff|`augment_overlay.rs:1372-1373,1427-1438`|
|1200ms|maximale Evidence-TTL, Alter wird abgezogen; **kein fixes950ms-Literal**|`ui/augment-selection.js:85,107-110`; `native-overlay/src/model.h:14`|
|60s|Companion Tierrefresh; Aufnahme läuft ohne Netzwerkarbeit im Capturetick|`augment_overlay.rs:36-38,769-810`|
|3600s /48h|Companion lokaler Daten-TTL / maximale Quellenzeit, bewusst strenger als Blitz stale-Fallback|`augment_provider.rs:14-15`; `ui/augment-selection.js:28-34`|

## 6. Geometrie, Skalierung und Farben

### 6.1 Exakt rekonstruierter Blitz-Legacypfad (3.0.9)

**B-N2:** `B/original/resources/binaries/blitz-overlay.dll`; KonstruktorRVA`0x30070`, Konfiguration`0x3AE80`, Slotreader`0x396E0`, Datenlookup`0x3A430`, Drawdispatch`0x3B150`, Kiwi-Draw`0x3BBC0–0x3C1F4`, Cherry-Draw`0x3C200–0x3CA56`, Maßstab`0xA4DB0` und Reset`0xA4A00`.

**Wichtige Korrektur gegenüber einer bloßen Karteninterpretation:** Der Legacyreader nimmt das Rechteck von **`Augment_Desc`**, nicht die ganze Karte und nicht `Augment_Name`. KonstruktorRVA`0x301C3–0x3038F`: Felder180/184=Icon_Large,188/18C=Name,190/194=Desc; Reader`0x3983A–0x398C8` wählt190/194 und holt dieses Rect. Daher nicht `desc.bottom` unbesehen durch `card.top` ersetzen.

Definiere `D=(left,top,right,bottom)` als dieses native **Beschreibungsrechteck**, `P_w/P_h` als berechnete Panelgröße. Beide Drawzweige:

```text
panel.left = D.left + 0.5*(D.right-D.left) - 0.5*P_w
panel.top  = D.bottom - 0.2*P_h
panel.right  = panel.left + P_w
panel.bottom = D.bottom + 0.8*P_h
```

Fundstellen KiwiRVA`0x3BE76–0x3BEDE`, Cherry`0x3C5CC–0x3C633`; Konstanten0.5RVA`0x150EE0`,0.2RVA`0x150EDC`. Damit **horizontal50% des Desc-Rechtecks**,20% der eigenen Panelhöhe oberhalb seines unteren Rands und80%darunter. **Kein konstanter Prozentsatz der vollständigen Kartenbreite/-höhe belegt.** Ob das sichtbare Panel vollständig unterhalb der realen Karte liegt, hängt vom DescRect und dessen Abstand zur Kartenkante ab. Die Zusatzdaten sind als untere Beschreibungskantenanzeige rekonstruiert, nicht als bestätigte Flutter-Topbadgeposition.

**Maßstab:** Der Legacyrenderer setzt

```text
resolutionScale = clamp(0.5*(W/3840 + H/2400), 0.4, 1.0)
rendererScale = resolutionScale * uiScale
Tiericon     = trunc(50 * rendererScale) je Seite
Championlogo = trunc(40 * rendererScale) je Seite
```

RVA`0xA4DB0–0xA4E33`; Divisoren als floats beiRVA1580E4=3840,1580E0=2400; Minimum0.4RVA152040, Maximum1RVA150EE8. Konfiguration50RVA3AFA5–3B063,40RVA3AF87–3AF9B; Zeichnung multipliziert und trunciertRVA3BC43–3BCF7/3C287–3C34B. `uiScale` stammt aus Config-Feld bei FlatBuffer-VTable20 (RVA550C1–550F3); JS `ui_scale` default1.0 in `overlaySettings.js:153`.

| Auflösung, uiScale1 | resolutionScale | Tiericon nach Trunkierung | Logo |
|---|---:|---:|---:|
|1280×720|0.4 (Clamp)|20|16|
|1920×1080|0.475|23|19|
|2560×1440|0.633333…|31|25|
|3840×2160|0.95|47|38|
|3840×2400|1.0|50|40|

Diese Werte sind aus beobachteter Formel berechnet, keine gerenderten Pixelmessungen. Wegen float-Rundung ist eine Texturtrunkierung am Integergrenzfall getrennt zu prüfen.

**Panelmaße nicht fix164×36:** Textmessung der aktuellen Fonts, Label, Logo und Tiericon ergibt die Größe; padding horizontal`0.7*height('Tier')` und vertikal ebenfalls0.7dieser Höhe; Zwischenraum`0.5*height('Tier')`. Kiwi nimmt Maximum aus Championzeile und Tierzeile; Cherry addiert zusätzlich gemessene Breiten von`Pick Rate`und Muster`9.00%`. Kein Rank-/WR-Block. FundstellenRVA3BD95–3BE11/3C44D–3C4C5. Panelradius **10.0** DrawkonstanteRVA150EEC und Aufruf3BF05/3C65E.

**Farben, voneinander getrennt:**

| Gegenstand | Werte | Beleg / Grenze |
|---|---|---|
|Legacy Panelfüllung|RGBA floats`(0.09,0.11,0.13,0.95)` ≈`rgba(23,28,33,.95)`|KonstruktorRVA30426–30444, Draw3BEB9/3C60E; keine Flutterfarbe behauptet|
|Legacy Pickratenwert beiTier1/2|`#24E8CC`, alpha1|LookupRVA3A808–3A83D; floatRGBA beiRVA150C00|
|Legacy Pickratenwert beiTier3|`#BCC1C5`, alpha1|RVA150C30|
|Legacy Pickratenwert beiTier4/5|`#FC5C5C`, alpha1|RVA150C20|
|Legacy neutrale Beschriftung|`#BCC1C5`, alpha1; Championlabel alpha≈.686|RVA150C30/150C40; Drawtextaufrufe|
|Öffentliche Web-Tier-SVGs|S`#F4AF25`,A`#30D9D4`,B`#9DD5D7`,C`#C1D4D8`,D`#595D66`; gemeinsame dunkle Füllung`#0E1015`|B-W3 referenziert `/blitz/ui/icons/tier-icon/tier-{s,a,b,c,d}.svg`; diese5SVGs frisch gelesen. **Nicht als Flutter-Tierfarben ausgeben.**|
|Flutter-Overlay Tier-SVGs|Farben **unbekannt**|app.so nennt `icons/tiers/s.svg` etc.; nicht identischer Pfad zur öffentlichen Webdarstellung. B-F1|

### 6.2 Flutterbefund und noch fehlende Pixelgeometrie

**B-F1:** `…/2026-10-16/native-reports/60454c20f6eeb831534c6e0396dd520bd90cb35b857ee30f77a833b23c8c51e1/strings.json` (Objekte tragen `paddr`, nicht brauchbare Markdownzeilen) und Original`flutter/app.so`:

- Dateioffset`0x5005B0`: `Tier <tier_icon></tier_icon> Pick Rate: <pick_rate>{pickRateStr}</pick_rate>`.
- Dateioffset`0x5926E0`: `Tier <tier_icon></tier_icon>`.
- `paddr=4633056`: `.../overlay/arena_augments/arena_augments_overlay.dart`.
- `paddr=7039024`: `.../overlay/arena_augments/widgets/arena_augment_card.dart`.
- `paddr=5874688`: `.../overlay/arena_augments/providers/live_arena_augments_rect.dart`.
- `paddr=6693168`: `LiveArenaAugmentTierConverter`.
- Tierassets: `icons/tiers/s.svg`paddr4796688, a7130496,b6368976,c5121776,d5070624.

Die Dateinamen belegen vorhandene Modelle/Renderer, nicht deren Ausgabegröße/Offset. `flutter/assets/AssetManifest.json` ist `{}`,`FontManifest.json` leer; `resources.dat` ist kein gewöhnliches ZIP (Signatur beginnt ASCII`4012e70c…`), kein Klartext-`<svg`oderTierpfad im gelesenen Container gefunden. Kein Entschlüsselungs-/Entpackungsversuch, keine Assetextraktion, kein fremder Code gestartet. Exact Flutterfarben/-Font/-Spacing daher nicht durch Public-Web-SVGs ersetzen und „rekonstruiert“ nennen.

### 6.3 Sichtbare Bildbereiche für Companion

**Beobachtung Companion:** Analysebereich x20% bis80% der Clientbreite, y12% bis70% der Clienthöhe; drei Rahmen, Titelband je Karte x5%..95%, y38%..62%; größenabhängige OCR-Skalierung. [C3]

Aus den autorisierten historischen Aufnahmen der Vorarbeit:2560×1440, Arena-Außenrahmen links`(592,239,430,710)`/rechts`(1537,230,431,714)`; Mayhem`(583,257,429,684)`/`(1559,251,433,692)`; diese Zahlen sind **historische Spielkarten**, keine Blitz-Badgepixel. [Vorarbeit `augment-companion-diagnosis.md:147-178`]

**Empfehlung [INFERENCE]:** Kartenrahmen und stabiles Titelband bleiben primäre Öffnungs-/Reroll-Evidence. Einen im aufgenommenen Bild sichtbaren Auswahlcountdown oder Rerollbutton kann man zusätzlich nutzen, erst nach lokaler Bildbelegung. In den analysierten Blitz-Snapshotfunktionen wird **kein sichtbarer Countdowntimer** als Eingang nachgewiesen; keine belastbare OCR-Timer-ROI, kein Texttemplate und keine Rundensekundenkonstante vorhanden. Nicht „beiLevelX/RundeY automatisch einblenden“ implementieren. Kein neues Signal darf unbekannte Namen oder fehlende Karten ersetzen. [B-N1; C3; D-04/D-55]

## 7. OP.GG 3.1.4 — Darstellung und Datenvergleich

### 7.1 Angebot/GEP

**O1:** `O/readable/assets/main/main.js:28509-28670,28885,29090-29110`.

Game-ID **5426** registriert `[jungle_camps,augments]`. Ereignisse mit `feature:augments`, Schlüssel `me|augments`: JSON dekodieren, `Object.values`, String oder `.name`; Namensnormalisierung trim/lower/whitespace. Katalog: `https://lol-api-champion.op.gg/api/meta/aram-augments?hl=<gameLocale>`, Timeout **5 s**. Genau drei positive bekannte IDs sind erforderlich. Synthetische Rects `(100*slot,0,100,40)` sind **keine gemessenen Spielkarten**. `picked_augment` setzt den Wahlzustand und leert das Angebot. Unbekannte oder unvollständige Rerollpayloads können das alte Angebot stehen lassen; kein Angebots-TTL in dieser Codefolge.

### 7.2 Statistikvertrag und Empfehlung

**O2:** `O/readable/assets/react/stratum.ef0c5379.js:16895-16965,17050-17135`.

`https://lol-api-champion.op.gg/api/contents/stats/champions/<championId>/aram-augments` wird nur bei KIWI aufgerufen, mit **keinen Patch-/Region-/Rangparametern**. Antwort `.data.data[]` mit `id,tier,performance,popular`. Maximal vier Versuche, Abstände 1.5/3/4.5 s. Tierzuordnung: 0=S, 1=A, 2=B, 3=C, 4=D, 5=E. Popularitäts- und Performancerang stammen aus der gesamten Championantwort, absteigend sortiert, Index+1; Gleichstände werden nicht geteilt. BEST = kleinster Tierwert, dann besserer Performancerang, dann erster Slot. `performance/popular` nicht in WR-/PR-Prozent umbenennen; die serverseitige Einheit ist ungeklärt.

**O3:** gleiche Datei `:16575-16615,17540-17572,17605-17700`. Stratum zeigt Icon, Name, qualitative Zeile, Tier und BEST. Die berechneten Ränge werden in dieser Renderfolge verworfen, nicht als Zahlen gezeichnet. Farbskala: S `#FF8A5B`, A `#6DA8FF`, B `#31D0AA`, C `#F2BE42`, D `#9AA0AA`, E `#756F86`.

Mit `s=1/displayScale`, CSS-Viewport W/H:

```text
width=clamp(.31H,250s,390s)
step=clamp(.327H,width,width+96s)
top=clamp(.128H,108s,226s)-12s
centers=[W/2-step,W/2,W/2+step]
```

Bei 1920×1080 und s=1: Breite 334.8, Abstand 353.16, top 126.24; Mittelpunkte 606.84/960/1313.16. Icon 38s, Tierbadge 30s. Dies ist die exakte **OP.GG-Stratumformel**, nicht Blitz. An anderer Stelle desselben Bundles findet sich für einen **anderen** Layoutpfad `+40s` im Abstand (`:20672-20676`); nicht versehentlich in die Mayhemformel übernehmen. Root `pointer-events:none`, keine echten Kartendetektionskoordinaten. [O3]

### 7.3 Öffentliche Alternative, nicht mit GEP vermengen

Die Vorarbeit `augment-opgg-deep-dive.md:109-166` belegt öffentliche Mayhem-Seiten mit Champion-/Modustiers und einen anderen Arena-Vertrag (`rareity,image_url,pick_rate,win_rate,play`, Top15 je Rarity). Diese GETs vom 10.10. wurden hier **nicht neu abgerufen**; keine heutige Verfügbarkeitsbehauptung. Die dortige Filterprobe zeigte identische Statistiken bei anderen URL-Patch-/Regions-/Rangwerten: Seitenkontext ist kein Quellenfilterbeweis. OP.GG-Arena-WR ist keine Blitz-Overlay-WR und kein Mayhem-Score.

**Empfehlung:** OP.GG nur als separaten öffentlichen Statsprovider erwägen, Identitäten nach `provider+mode+id` trennen. Keine GEP-Anbindung, kein BEST auf einer unbewerteten linken Karte, kein Winrateetikett für Performance, keine viewportfixierte Stratumgeometrie statt Blitz-Kartenanker. [O1–O3; Vorarbeit]

## 8. Companion-Ist und konkrete Abweichungsliste für Tickets

Diese Befunde stammen aus aktuellen Dateien, nicht der überholten Build-23-Diagnose. Champion-JSON undModuskataloge sind **bereits angeschlossen**. `augment_tiers.rs`istweiterhineinHTMLparserfürandereVerbraucher;nichtalsaktuellerIngame-Providerfehlinterpretieren. [C1,C4]

**C1:** `src-tauri/src/augment_provider.rs:18-73,329-420`; `augment_overlay.rs:108-218,720-810`. **C2:** `ui/overlay.js:756-827`;`ui/overlay.html:260-307`;`ui/augment-selection.js:11-44,57-111,124-128`;`ui/tokens.css:89-90,204-208`. **C3:**`augment_capture.rs:214-245`;`augment_vision.rs:21-43,275-295`;`augment_overlay.rs:1264-1440`. **C4:**`augment_tiers.rs:1-73`. **C5:**`native-overlay/src/model.h:171-190`;`game_hook.cpp:160-177`.

| ID / Priorität | Companion heute | Blitz-Beleg / Abweichung | Ticketfähiges Ziel ohne Spekulation |
|---|---|---|---|
| AUG-01 Hoch | Nur Tier; Rating/Envelope ohne PR. WebView: Tier + Championbezug + „Blitz“. | Arena B-W1/B-N2 trägt PR, Mayhem nicht. | Arena-PR als nullable Feld aus derselben verifizierten Championrow über Provider → Selection → beide Renderer führen; 100×PR, zwei Nachkommastellen. Fehlende Mayhem-PR verbergen, nie 0% fabrizieren. Keine WR-/Rangtickets aus diesem Befund. |
| AUG-02 Hoch | WebView `card.top+8`, zentriert, maximal 164×36; vollständiges Kartenrect (C2). | Legacy: Anker Desc.bottom, 20% Panel darüber / 80% darunter (B-N2). Flutteroffset unbekannt. | Top-Badge ist keine belegte Blitz-Parität. Aktuelle Flutterparität zuerst durch separat autorisierte passive Aufnahme belegen. Keine Desc-zu-Card-Prozentzahl erfinden. Legacyalternative ausdrücklich kennzeichnen. |
| AUG-03 Mittel | WebView feste 36px Höhe, 164px Breite, 24px Tier; kompakt 56px bei verfügbarem Platz <112px; keine Blitz-Resolutionsskala (C2). | Legacy auflösungs-/uiScaleabhängig, Bild-/Textmaße (B-N2). | Gemeinsamen Layoutvertrag für WebView/native festlegen. Die Auflösungsbeispiele als Messfälle, nicht als Flutterkonstanten verwenden. |
| AUG-04 Hoch | Eigene Arena-/Mayhemtierfarben; Tiertext neutral, linker Rand 2px farbig (C2). | Legacy Tierasset + separate PR-Wertfarben; öffentliche Web-SVGs verschieden, Flutterfarben offen. | Farben/Assets nach Renderer trennen. Mayhem Gold/Grün/Blau/Orange/Rot nicht als bewiesene Blitzskala ausgeben. Tiericon und PR-Wertfarbe getrennt abnehmen. |
| AUG-05 Hoch | Native Palette: S `#F3B859`, A `#A58BFA`, B `#50B7F2`, C `#62C399`, D `#A9B4C2`; Panel rgba(12,20,32,238/255), Radius8; generische Texte „Champion“/„Allgemein“/„Ohne Daten“ statt Championname + Blitz (C5). | Weder belegte Blitz- noch eigene WebViewparität. | Einen Layout-/Farb-/Textvertrag für beide Renderer verwenden. Renderingänderung ändert nicht die WGC-Datenquelle (D-65). |
| AUG-06 Mittel | Allgemeiner Fallback bei wirklich fehlender Championrow; Scope ausgewiesen; ungültige Championrow blockiert Fallback (C1). | Blitzproducer braucht ein Championobjekt, ohne diesen Fallback (B-W1). | Strikt „wie Blitz“: Champion-only. Andernfalls bewusste Abweichung „Allgemein“ beibehalten, nicht als Championempfehlung tarnen. |
| AUG-07 Mittel | Quelle ≤48h, lokaler Cache ≤1h, Refresh60s, Patch-/Session-/Generationguards (C1). | Blitz: Championcache1h Arena /4h Mayhem, Stalefallback ohne Alter im Augmentpayload (B-W2/W4). | Sicherheitsgrenzen beibehalten, Provenienz nicht für Parität entfernen. Nur Refresh-/Unavailable-UX abstimmen. |
| AUG-08 Hoch | WGC/OCR4Hz, zwei Misses, Namensrevalidierung1s, Evidence1200ms (C3). | Blitz native UI + Cache1s (B-N1). | Erkennungsweg bleibt absichtlich verschieden. Bei Reroll alte ID entwerten und frische OCR abwarten. E2E-Reroll-/Hidezeiten separat belegen; keine Blitzanimation1s behaupten. |
| AUG-09 Mittel | Unbewertet „–“ mit neutralem Statusbadge (C2/C5). | Legacy zeichnet Slot nicht, wenn Lookup fehlt (B-N2). | Bewusste Wahl: neutraler Status oder kein Statsbadge. Kein falscher Tierfallback. Aktuelle Flutter-Unknown-UX noch nicht beobachtet. |
| AUG-10 Mittel | Freigabe Arena1700/1710/1740, Mayhem2400/3270 (`augment_overlay.rs:731-737`). | Blitz-Queuehelper enthält weitere Arena-/Classic-Mayhemkennungen; gleiche Stats-URL beweist keine gleiche Population. | Kein pauschales Queue-Widening. Varianten explizit belegen. Auftrag nicht um Classic Mayhem erweitern. |

## 9. Assets und übernehmbare Code-Stellen

### 9.1 Assets

- **Öffentlich belegt:** Fünf Tier-SVGs unter `https://blitz-cdn-plain.blitz.gg/blitz/ui/icons/tier-icon/tier-{s,a,b,c,d}.svg`. Frisch gelesene SHA-256: S `e8052d67af73df6833e4a41b8f572bfe4b76611b79941b9f3a9313620d92704e`, A `19d5c0310f94d03a5f8223375d2f75f662fb0c60cf8b40b655f279f01250ec58`, B `70cd4495d99653297bccf165446ef691047155cd3b8ed89c3ef9b30e061994fd`, C `78d7cc87c8d51077bb4ff07ed0f76f4ce0057dda621db785f5da8c76847c89ee`, D `2993032e6a3b3bfcd7ce87f9fd07dd612636aa3b11644fee11c366a85aba38cf`. Herkunft B-W3 und SVG-URLs; keine Behauptung identischer Flutterassets.
- **Flutter als Namen belegt:** `icons/tiers/{s,a,b,c,d}.svg`, siehe B-F1. Keine extrahierten Assetbytes, keine exakten Fills oder Fontgrößen.
- **Augmenticons:** Katalogfelder `iconLarge/iconSmall` und `iconLargeHash`. Der Hash ist ein opaker Assetalias, keine numerische Augment-ID und kein FNV-UI-Knotenschlüssel. [B-W1/W2]
- **Championportrait:** `https://blitz-cdn.blitz.gg/blitz/lol/champion/<id>.png`, B-W1; Legacylogo, im Fluttertransport gelöscht. [B-J1]
- **Lizenzgrenze:** Der Nutzerauftrag gestattet technische Übernahme von Logik/Konstanten/UI/Assets, ist aber keine Drittlizenz. Blitzpaket `UNLICENSED` laut Vorarbeit; Statistiknutzung und Assetvertrieb separat klären. Kein Programmcode oder Asset wurde in Companion kopiert.

### 9.2 Wörtliche Vertragsstellen (kleine Ausschnitte)

**Aliasextraktion, aktueller3.0.9ProducerB-W1vorEventoffset18354:**

```js
/(?:Icon_Stat_)?(\w+)(?=\.(tex|dds|png)$)/
```

**BlitzFluttertransport, `B/readable/src/gameHandlers/lol/index.js:172-182`:**

```js
let augmentsData = data ? { ...data } : null;
if (augmentsData !== null && augmentsData["Logo"]) {
  delete augmentsData["Logo"];
}
```

BridgekanalgleicherBlock:`league_of_legends/blitz/set_arena_augments`;payloadJSONohneTierneuberechnung.

**Current public tier mappingB-W3, einzeiligeDatei:**

```js
v=[`s`,`a`,`b`,`c`,`d`,`none`],y=n(()=>v[m.tier-1])
```

**Erlaubter bestehender Companionanker, `ui/augment-selection.js:40-44`:**

```js
left: (client.x + (r.x + r.width / 2) * client.width / g.captureWidthPx - origin.x) / origin.scale,
top: (client.y + r.y * client.height / g.captureHeightPx - origin.y) / origin.scale,
```

Dies ist der physisch→CSS-Koordinatenübergang, nicht die Blitz-Panelposition. Badgeoffsets gehören in die separate Layoutfunktion, nicht in den OCR-Identitätsvertrag.

## 10. UI/Animation und erlaubte Alternativen

- **Slots links/mitte/rechts bewahren.** Keine Sortierung wie in einer Top3-Statistiktabelle; eine Rerollidentität ersetzt den betroffenen Slot. [B-N1/N2; C2/C3]
- **Interaktion:** Companionbadges haben `pointer-events:none`; keine Spieleingaben. Ein Fokusverlust begründet keine erfundene Auswahländerung. [C2; D-55]
- **Ein-/Ausblenden:** Nur frische sichtbare Kartenevidence. Eine Netzwerkantwort allein darf nicht einblenden. Statistik kann vorab geladen werden. [B-W1; C2/C3]
- **Animation:** Kein belegtes Flutter-Fade-/Slide-Millisekundenmodell; keinen eigenen 150-/200ms-Entwurf als RE-Ergebnis ausgeben. Ein Fade rechtfertigt nicht, abgelaufene Evidence weiterzuzeichnen.
- **Erlaubter Ersatz für native UI-Rects:** Gemessener WGC-Kartenrahmen und lokal erkanntes Beschreibungs-/Titelband. Eine benötigte Desc-Unterkante visuell bestimmen, keinen internen Spielnode auslesen. [D-55; C3; B-N2]
- **Fullscreen:** Dieselbe begrenzte WGC-Evidence an den eigenen Renderer (D-65). Keine Fremd-DLL, kein GEP, kein Vanguardworkaround. Kein Fullscreenversuch in diesem Auftrag.

## 11. Offene Unbekannte / Abnahmegrenzen / Fragen an den Orchestrator

| Frage | Status / was fehlt | Konkreter nächster zulässiger Nachweis |
|---|---|---|
| 3.0.9-Core-/DLL-Vertragsänderung? | **Beantwortet, fokussiert:** Coredateien bytegleich; drei native Caller relokationsnormalisiert gleich. Kein Beweis gesamter Binaryäquivalenz. | Kein weiterer Codeauftrag allein aus der Versionsnummer. |
| 3.0.9-Endpunkte/Felder? | **Beantwortet:** Aktuelles Webfrontend und frische öffentliche JSONs; keine Rang-/Regionsfilter. | Produktzugriff und Lizenz separat bewerten. |
| Exakte aktuelle Flutterfarben, Position über/unter der ganzen Karte, Font und DPIformel? | **Teilweise:** Texte/Modelle/Assetnamen belegt; Legacyformeln exakt, Flutter nicht. | Separat autorisierte passive Aufnahme der bereits laufenden Blitzdarstellung mit Auflösungs-/DPIkontext und klarer Layerzuordnung. Kein Appstart durch den RE-Worker. |
| Reroll-/Hide-Latenz, Fade und Fokus im aktuellen Flutterpfad? | **Teilweise:** Nativecache1s belegt; kein Animations-/E2E-Beleg. | Geordnete Screenshots oder Video einer autorisierten Session. Statszeit und Capturezeit trennen. |
| Tierrezept, Mindestspiele, Regionen und Ränge? | **Unbekannt:** Serverseitig; keine Filterparameter im belegten Aufruf. | Anbieterdokumentation oder verifizierter Quellenvertrag. Nicht aus fehlenden URLparametern ableiten. |
| Sichtbarer Countdown als OCR-Zusatzsignal? | **Unbekannt:** Keine bewiesene Timer-ROI/Regel in den Quellen. | Vorhandene autorisierte Bilder gezielt auswerten. Kein Zeitplan ersetzt drei Kartenidentitäten. |
| Allgemeiner Fallback weiterhin erlaubt? | **Produktentscheidung:** Companion weist ihn aus, Blitz-Ingameproducer verlangt Championrow. | Bewusste Abweichung bestätigen oder Champion-only wählen. |
| Welche Blitzvorlage ist Abnahmeziel? | **Entscheidungsrelevant:** Legacy3.0.9 mit exakten Formeln oder aktuelle Flutterdarstellung mit fehlender Pixelaufnahme? | „Wie Blitz“ nicht mit OP.GG-Stratum oder Public-Webtiers gleichsetzen; Flutter-Livebeleg priorisieren. |

**Abschlusscheck der sechs Analysefragen:** (1) Diff, fokussierte native Vergleiche und Flutterstrings beantwortet. (2) Felder und Legacy-Geometrie/Farben exakt, aktuelle Flutterpixel/Animation ausdrücklich offen. (3) Endpunkte, Query, Felder und Populationsgrenzen beantwortet. (4) Native Erkennungsquelle und WGC/OCR getrennt, kein belegter Countdown. (5) OP.GG-Vertrag und Empfehlung beantwortet. (6) Aktuelle Companiondateien, beide Renderer und zehn ticketfähige Abweichungen dokumentiert.

Nur diese Spec wurde geschrieben. Verwendete RE-Arbeitsordner: vorhandene Snapshots `…/GameCompanions/2026-10-16/Blitz` und `…/2026-10-10/OP.GG`, Vergleichslesezugriff auf `…/2026-10-10/Blitz`. Keine Extraktion, kein Schreiben in Installation/Snapshots, keine App-/Leagueausführung, kein Commit/Push, keine Builds/Tests/Linters. Vorarbeiten wurden als Ausgangspunkt gelesen; heutige Fakten sind neu belegt oder ausdrücklich als historisch gekennzeichnet.

## 12. Kompakter Belegindex

- **B-J1:** `B/readable/src/gameHandlers/lol/index.js:156-184,366-402` (Transport/Logoentfernung).
- **B-J2:** `B/readable/src/gameHandlers/lol/overlaySettings.js:37-55,145-153,254-278` (Settings/Bravery).
- **B-J3:** `B/readable/src/gameHandlers/lol/messageHandler.js:35-40,63-70` (Event→DB/Sender).
- **B-J4:** `B/readable/src/getBaseURL.js:6-14`;`src/ota.js:20-33,41-49`;`src/util/domain.js:5-7,67-103` (Remoteversion).
- **B-N1:** `B/original/resources/binaries/blitz_league.dll` SHAbeaddc7…;aktuelleRVAsoben,radare2lesend.
- **B-N2:** `B/original/resources/binaries/blitz-overlay.dll` SHAf20f03…;aktuelleRVAsoben,radare2lesend.
- **B-F1:** `B/original/resources/binaries/flutter/app.so` SHA60454c…;`…/2026-10-16/native-reports/<sha>/strings.json`selektiertüber`paddr`;konkreteOffsetsoben.
- **B-W1–W4,API1–API6:**aktuelleverlinkteöffentliche3.0.9-JS-/JSON-/SVGressourcenin§2/§4,ohneAusführungoderAnmeldunggelesen.
- **O1–O3:**unveränderterOP.GG3.1.4Snapshot,formatierteQuellenundZeilenin§7.
- **C1–C5:**aktuelleCompanionquellenundZeilenin§8.
