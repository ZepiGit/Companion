# Blitz: Datenkette des Augment-Overlays

Untersuchung vom 10. Oktober 2026. Lokales Paket 3.0.7, öffentlich ausgelieferte
Weboberfläche 3.0.8-ota.0. Der Schwerpunkt ist die Verbindung zwischen
Championbewertungen, Augmentidentitäten und den tatsächlichen Auswahlplätzen.
Die Dateien wurden statisch gelesen; die normalen öffentlichen Frontendressourcen
und von diesem Frontend referenzierte JSON-Ressourcen wurden ohne Anmeldung,
Cookies oder Zugangsdaten per GET abgerufen. Kein Zielmodul wurde ausgeführt.
League, Client und fremde Einstellungen wurden in dieser Teiluntersuchung nicht bedient.

## Ergebnis

Die Bewertungen sind regulär öffentlich abrufbar. Blitz holt je Champion ein eigenes
Arena- beziehungsweise Mayhem-Objekt, verbindet dessen Augment-IDs mit Patchmetadaten
und erzeugt einen Index über Anzeigenamen, Iconnamen und Assethashes. Der Desktop-Core
reicht diesen Index an den nativen Renderer weiter. Ein zweiter, unabhängiger Datenstrom
liefert die geöffneten Auswahlplätze einschließlich Namen, Assetkennung und Rechtecken.
Erst der Renderer verbindet beide Datenströme.

Die öffentliche Statistikantwort enthält **keinen Zustand der geöffneten Auswahl**.
Dieser stammt bei Blitz aus der nativen Spielanbindung. Die Ratingquelle ist deshalb
für Companion technisch nutzbar, die automatische Auswahlphasenerkennung folgt daraus
nicht. Die Tierberechnung selbst findet im untersuchten Frontend und Desktop-Core
nicht statt: Beide übernehmen die gelieferten numerischen Bewertungen.

```mermaid
flowchart LR
  C[Champion und Queue] --> R[Championbezogene Anbieterstatistik]
  M[Patch und Sprache] --> S[Statische Augmentmetadaten]
  R --> J[Join über Augment-ID]
  S --> J
  J --> A[Index über Name, Iconname und Assethash]
  A --> I[App-IPC und Core]
  I --> T[Statistikmodell im Renderer]
  U[Native Auswahl-UI] --> P[Auswahlplätze mit Identität und Rechteck]
  P --> T
  T --> O[Tieranzeige am passenden Auswahlplatz]
```

## Abruf und Modus

Die folgenden Adressen stammen aus der aktuellen Weboberfläche. Die Antworten wurden
für Champion 266 tatsächlich mit HTTP 200 gelesen; das ist ein Abrufbeleg, keine Zusage
über Verfügbarkeit, Nutzungsbedingungen oder Stabilität des Anbieterdienstes.

| Zweck | Tatsächlich gelesene Ressource | Antwort |
|---|---|---|
| Arena-Bewertungen je Champion | [arena_champion?champion_id=266](https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/arena_champion?champion_id=266) | Patch `16.20`, `generated_at=2026-10-10T09:09:00.516006Z`, eine Zeile. |
| Mayhem-Bewertungen je Champion | [aram_mayhem_champion?champion_id=266](https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_champion?champion_id=266) | Patch `16.20`, `generated_at=2026-10-10T10:18:58.573522Z`, eine Zeile. |
| Allgemeine Arena-Bewertungen | [arena_augments](https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/arena_augments) | 247 Augmentzeilen, `generated_at=2026-10-10T08:49:03.642566Z`. |
| Allgemeine Mayhem-Bewertungen | [aram_mayhem_augments](https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_augments) | 370 Augmentzeilen, `generated_at=2026-10-10T09:06:51.918079Z`. |
| Arena-Metadaten | [arena/16.20/augments_en_us](https://utils.iesdev.com/static/json/lol/arena/16.20/augments_en_us) | 309 Einträge, nach ID indiziert. |
| Arena-Anvil-Metadaten | [arena/16.20/anvil_en_us](https://utils.iesdev.com/static/json/lol/arena/16.20/anvil_en_us) | 209 Einträge. |
| Mayhem-Metadaten | [mayham/16.20/augments_en_us](https://utils.iesdev.com/static/json/lol/mayham/16.20/augments_en_us) | 223 Einträge; `mayham` ist die tatsächliche URL-Schreibweise. |

Der Frontendfetch für Arena verwendet nur `champion_id` als Queryparameter und eine
Cachezeit von einer Stunde. Mayhem verwendet denselben Parameter und vier Stunden.
Weder Rang noch Rolle werden in diesen beiden Aufrufen übergeben. Die Antwortform ist:

- Arena: `data[0].champion_id`, `patch`, `dt`, `data.augments[augment_id]` mit
  `tier`, `pick_rate`, `num_games`, `num_duos`; dazu `data.items` und weitere Statistiken.
- Mayhem: `data[0].champion_id`, `patch`, `dt`, `data.augments[augment_id].tier`.
  Die gelesene Antwort enthält auch `data.items` und einen Champion-Gesamttier.
- Beide: `meta.generated_at`, `meta.query`, `meta.game`, `meta.count`.

Die allgemeinen Augmentseiten verwenden separate Antworten mit
`data[].augment_id`, `data[].patch` und `data[].stats.tier`; dazu
`stats.top_champions[].{champion_id,tier}`. Die gelesene allgemeine Arenaantwort
enthält außerdem Pickraten, Stichprobenzahlen, Platzierungen und Stufenstatistiken.
Die allgemeine Mayhemantwort enthält diese Zusatzwerte nicht. Beide allgemeinen
Frontendfetcher verwenden vier Stunden Cachezeit.

Bei diesen Aufrufen fehlen auch Regions-, Rang- oder Rollenfilter. Nachgewiesen ist
damit eine ohne diese Clientfilter angeforderte Anbieterpopulation. Welche Regionen,
Ränge und Spiele serverseitig einfließen oder wie gewichtet wird, steht nicht in der
Antwort. Die Bezeichnung „alle Ränge weltweit“ wäre ohne weiteren Beleg zu weitgehend.

Der ID-Abgleich ist nicht überall vollständig: Alle 247 allgemeinen Arena-IDs und alle
127 Arena-IDs für Aatrox ließen sich mit den 309 Arena-Metadateneinträgen verbinden.
Bei Mayhem passen 211 der 370 allgemeinen IDs zu den 223 Metadateneinträgen; für
159 allgemeine Statistik-IDs fehlen Metadaten. Sämtliche 124 Mayhem-IDs für Aatrox
ließen sich verbinden. Die Ursache dieser Differenz ist unbekannt. Ein Consumer
sollte unbekannte IDs nicht mit erfundenen Namen oder Grafiken auffüllen.

Für Augmentbewertungen ist ausschließlich `data.augments[id].tier` maßgeblich.
`data.tier` bewertet den Champion. Die statische `rarity` bezeichnet Silber/Gold/Prismatisch
und ist ebenfalls eine andere Größe.

Die aktuellen Queueprädikate sind weiter als der Name des Mayhem-Endpunkts:

| Gruppe | Erkannte Queue-IDs bzw. Kennung |
|---|---|
| Arena | `1700`, `1704`, `1710`, `1740`, `1750` oder `CHERRY`. |
| ARAM Mayhem | `2400`, `3270`. |
| Classic Mayhem | `2450`, `3280`; wird vom selben Frontendprädikat wie ARAM Mayhem erfasst. |

Der gemeinsame JSON-Fetcher hat standardmäßig acht Sekunden Timeout. Er prüft HTTP-Status,
leeren Inhalt, JSON und das jeweilige Schema. Bei Fehlern liefert er vorhandenen abgelaufenen
Cacheinhalt oder `null`; auch eine leere Anbieter-`data`-Liste bevorzugt vorhandene alte Daten.
Der Augmentproducer selbst fügt der Nutzlast keine Kennzeichnung für Alter oder Fehler hinzu.
Die Ingame-Championobjekte werden zusätzlich im Frontend nach Champion-ID zwischengespeichert.

Belege: W1, W2, W3 und W5 unten.

## Join und Nutzlast

Der Producer wählt anhand der aktuellen Queue und Champion-ID entweder
`inGameChampionStatsArena[id]` oder `inGameChampionStatsAramMayhem[id]`.
Fehlt `row.data.augments`, beendet er diesen Durchlauf ohne neue Augmentnutzlast.
Die Metadaten stammen zunächst aus den geladenen Seitendaten. Weicht die Clientregion-Sprache
ab, lädt Blitz die Arena-, Anvil- und Mayhemmetadaten für diese Sprache und den Seitenpatch nach.

Für jede ID in den Championstatistiken sucht Blitz den entsprechenden Metadateneintrag.
Ohne `iconLarge` wird der Eintrag ausgelassen. Aus dem Icondateinamen wird die letzte
Wortzeichenfolge vor `.tex`, `.dds` oder `.png` genommen; ein optionales Präfix
`Icon_Stat_` wird dabei entfernt. Die Groß-/Kleinschreibung wird in diesem JS-Schritt
nicht verändert. Anschließend entstehen bis zu drei gleichwertige Schlüssel:

| Indexschlüssel | Herkunft |
|---|---|
| Iconname ohne Dateiendung | Aus `iconLarge`. |
| Assetkennung | `iconLargeHash`, als undurchsichtige Zeichenfolge übernommen. |
| Anzeigename | `displayName` aus den sprachabhängigen Metadaten. |

Jeder Schlüssel verweist auf ein Objekt mit `tier` und `pick_rate`. Arena-Einträge werden
nur übernommen, wenn ihr Statistikobjekt tatsächlich ein Feld `pick_rate` enthält.
Nicht endliche Tier- und Pickratewerte werden zu `0`. Zusätzlich verarbeitet Arena die
`data.items`-Einträge über die Anvil-Metadaten auf dieselbe Weise. Mayhem übernimmt den
Tier und setzt die Pickrate ausdrücklich auf `0`, weil dieser Datenvertrag keine liefert.
Gleiche Aliasnamen werden durch spätere Zuweisungen überschrieben; der Producer behandelt
Namenskollisionen nicht gesondert.

Danach versucht Blitz, das Championportrait als Base64-PNG unter `Logo` einzufügen.
Erst nach Abschluss dieses Versuchs sendet es `lol/SET_ARENA_AUGMENTS_DATA`.
Ein fehlgeschlagenes Portrait verhindert die Statistikübertragung nicht.
Der Producer enthält für diesen asynchronen Portraitschritt keinen eigenen Abbruch- oder
Sequenzschutz. Eine verspätete Nutzlast bei Kontextwechsel ist damit eine statische Prüfstelle,
kein in dieser Untersuchung beobachteter Produktfehler.

Konkrete Verbindung aus den gelesenen Antworten:

| Kontext | Augment-ID | Anzeigename / Assetkennung | Tier | Pickrate |
|---|---:|---|---|---|
| Arena, Aatrox, 16.20 | 310 | `Clown College` / `a346c602acb2e427` | `1 = S` | `0.0972967057020904`, dargestellt `9.73 %`. |
| Arena, Aatrox, 16.20 | 218 | `Desecrator` / `729d08dcae25f721` | `2 = A` | `0.041260807704935974`, dargestellt `4.13 %`. |
| Mayhem, Aatrox, 16.20 | 1404 | `Stats!` / `5db60337faf3ff2d` | `2 = A` | Keine geliefert; im Blitztransport `0`. |
| Mayhem, Aatrox, 16.20 | 1353 | `Tank Engine` / `97d69441430d06dd` | `1 = S` | Keine geliefert; im Blitztransport `0`. |

Die geprüfte Webkomponente ordnet numerische Tiers so zu: `1=S`, `2=A`, `3=B`,
`4=C`, `5=D`, `6=none`. Der Producer clampiert endliche Zahlen nicht auf diesen Bereich.
Die eigentliche statistische Herleitung der gelieferten Tiers bleibt serverseitig und unbekannt.

Belege: W1, W2, W4, J1 sowie die Antwort-Snapshots R1–R5.

## Desktop-Core und zwei Renderverträge

`messageHandler.js` ordnet das App-Ereignis dem DB-Key `LOL_ARENA_AUGMENTS_DATA` zu.
Es löst einen gegebenenfalls wartenden Resolver aus, ruft den Sender auf und persistiert
danach die ursprüngliche JSON-Nutzlast. Eine neue Tierberechnung findet dort nicht statt.

Der Sender arbeitet bei `state.ready` und bedient zwei Wege:

1. Legacy: FlatBuffer `JsonCommand` mit Kennung `1004`; dessen Stringfeld enthält das
   JSON-Objekt einschließlich `Logo`.
2. Flutter: Bridgekanal `league_of_legends/blitz/set_arena_augments`; UTF-8-JSON derselben
   Aliasmap, wobei ein vorhandenes `Logo` zuvor entfernt wird.

Der separate Konfigurations-FlatBuffer `ArenaAugments` enthält nur `enabled: boolean`.
Sein Schemadefault ist `true`; der vorgelagerte JS-Settingsfallback ist `false`.
Das ist kein Ratingmodell und keine Aussage über den aktuell gewählten UI-Wert.
Beim Start erfolgt ebenfalls eine Initialübertragung. Deren Legacy-Bedingung prüft das
Vorhandensein des Settingsobjekts, nicht ausdrücklich dessen `enable`-Wert.
Die eigentliche Rendererfreigabe wird zusätzlich nativ geprüft.

Für die Bravery-Auswahl mit `championId=-3` leert Blitz den Augmentresolvercache und wartet
beim Settingsaufbau bis zu 30 Sekunden auf neue Daten. Bei Timeout wird `null` aufgelöst;
der Settingsaufbau kann anschließend auf den DB-Eintrag zurückfallen. Das entfernt nicht
automatisch sämtliche alten Ratings. Bei Spielende schickt das aktuelle Frontend eine leere Map.

Belege: J1–J4; aktuelles Frontend `DdZo8nVq.js`, Ereignisfolge um Byte 16059.

## Auswahlplätze: aktueller nativer Flutter-Pfad

In `blitz_league.dll` erzeugt die Methode bei RVA `0x3a0f0` ein optionales JSON-Array.
Die mit der ausführbaren Datei verknüpfte Dart-Ressource enthält dazu
`ArenaAugmentsInterfaceSlotSnapshot`, `liveArenaAugmentsUiProvider`,
`liveArenaAugmentsRectProvider`, `LiveArenaAugmentSnapshot`,
`LiveArenaAugmentTierConverter` und einen getrennten Provider für Hashzuordnungen.

Ein frisch gelesener Auswahlplatz hat die flache Form:

```text
name: string
hash: string
x: number
y: number
width: number
height: number
```

Der native Slotleser prüft vorhandene Namens-/Iconknoten, nicht leeren Namen,
ein Sichtbarkeitsbit des zugehörigen UI-Objekts und ein gültiges Rechteck.
Der übergeordnete Snapshotpfad benötigt einen internen Spielzustandswert `2` und einen
Kartenwert aus `{-1,12,30}`. `12` wählt den Kiwi-Pfad, die anderen zugelassenen Werte
den Cherry-Pfad. Es werden die tatsächlichen Instanzen der Augmentregion gesammelt;
die Zuordnung folgt ihrem Instanzschlüssel, nicht einer geschätzten Bildschirmdrittelung.
Eine neue Scanantwort wird nur bei mindestens drei aufgelösten Auswahlplätzen ausgegeben.
Die genaue Bedeutung des internen Zustandswerts wurde nicht unabhängig benannt.

Es gibt einen wichtigen Unterschied im Cachepfad: Bei mindestens drei vorhandenen Plätzen
und weniger als einer Sekunde seit dem letzten erfolgreichen Scan werden die gecachten
Plätze erneut serialisiert. Dieser Zweig schreibt `name`, `x`, `y`, `width`, `height`,
aber **kein `hash`**. Der frische Zweig schreibt den Hash. Ein Consumer dieses Vertrages
muss Hashes daher optional behandeln; eine reine Hashzuordnung deckt diesen Snapshot nicht ab.
Die statische Folge legt einen Namenfallback nahe. Dessen genaue Ausführung in der
kompilierten Dart-Providerfunktion wurde nicht vollständig dekompiliert.

Die UI-Pfadkennungen werden nativ mit kleingeschriebenem FNV-1a32 erzeugt.
Diese Kennungen dienen der Knotensuche. Sie sind nicht mit den 16-stelligen
`iconLargeHash`-Assetkennungen gleichzusetzen; deren Berechnungsverfahren wurde nicht belegt.
Der native Assetkonverter formatiert den gelesenen 64-Bit-Wert als kleingeschriebene
Hexzeichenfolge mit Breite 16 und führenden Nullen. Damit ist das Transportformat des
Slotfelds `hash` belegt, die Herleitung des zugrunde liegenden Assetwerts weiterhin nicht.

Der nativen UI fehlen in diesem Snapshot freigegebene Kartenwerte für Map 11, obwohl
das aktuelle Webfrontend auch Classic-Mayhem-Queues in seinen Mayhemproducer einschließt.
Das ist ein Versions-/Erreichbarkeitsunterschied zwischen den Schichten, kein belegter
Livefehler. Ein pauschaler Schluss von Frontendunterstützung auf alle nativen Modi wäre falsch.

Belege: N1, N2. Die zusätzliche Sekunde ist ein Slot-Cacheintervall, keine gemessene
Bildrate und keine garantierte Reroll-Latenz. Der optionale Rückgabevertrag allein belegt
noch nicht die sichtbare Ausblendverzögerung des vollständigen Flutter-Renderers.

## Legacy-Lookup und Anzeige

Der Legacy-Slotleser speichert einen Namen, einen aus Iconmetadaten gewonnenen Alias und
ein Rechteck. `get_augment_stats` sucht zuerst über den sichtbaren Namen und danach über
den Iconalias. Fehlt ein nicht leeres Statistikobjekt, bleibt `found=false`;
beide untersuchten Legacy-Renderer überspringen dann diesen Auswahlplatz.

Bei gefundenen Daten liest der Renderer `tier` und `pick_rate` jeweils mit Default `0`.
Er begrenzt den Tier auf `0..5`, multipliziert die Pickrate mit `100` und formatiert zwei
Nachkommastellen plus Prozentzeichen. Der Webwert `6=none` darf deshalb nicht ungeprüft
als identische Legacy-Renderingsemantik dokumentiert werden. Der native Kartenwert `12`
wählt einen anderen Layoutpfad als Cherry. Layout, Fokus und reale Ausblendzeit wurden
nicht im Spiel beobachtet.

Beleg: N3. Diese Lookupregeln sind dekompilierte statische Semantik, kein ausgeführter
Zugriff auf eine League-Partie.

## Rendertechnik und Fullscreen

Der Legacy-Weboverlay erzeugt ein verborgenes Electronfenster mit `offscreen:true`.
Es rendert mit 30 FPS, liest die Paint-Bitmap und schickt sie per Framebuffer-IPC weiter.
Dieses Electronfenster ist damit die Bildquelle. Es beweist kein sichtbar über League
liegendes Desktopfenster. Der Legacy-Augmentrenderer liegt zusätzlich im nativen Modul.

Bei LoL-Beta wählt der Core `blitz_league.dll` und startet nach dem nativen ACK
`game-shim.exe` im Modus `game_shim`, mit `aero_overlay:false`.
Die DLL enthält `FlutterOverlayEx`, Shared-Memory-Texturpfade, die Übergabe von
Grafikinformationen an Flutter sowie DXGI-Swapchain-/Backbufferanbindung für DirectX 11/12.
Ein separater Flutterprozess bedeutet hier also nicht, dass ausschließlich ein normales
Always-on-top-Fenster verwendet wird. Die native Komposition ist ein wesentlicher Teil
dieses Pfades.

Daraus lässt sich keine Fullscreen-Garantie für Companion ableiten. Ein externes
Windowsfenster und eine Komposition im Präsentationspfad des Spiels sind verschiedene
Techniken. Windows kann Borderless über DirectFlip/Independent Flip präsentieren;
die Menübezeichnung „Fullscreen“ allein weist echtes exklusives Fullscreen nicht nach.
Siehe [Microsoft: DXGI Flip Model](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model)
und [DXGI Best Practices](https://learn.microsoft.com/en-us/windows/win32/direct3darticles/dxgi-best-practices).
Diese Teiluntersuchung hat weder Blitz noch Companion im Fullscreenbetrieb getestet.

Belege: J5–J7 und N4.

## Übertragung auf Companion

Ein eigenständiger Provider kann die öffentlichen IDs und Zahlen unmittelbar
normalisieren. Sein Ergebnis sollte Champion, tatsächlichen Modus, Patch,
Erzeugungszeit und Augment-ID behalten. Namen und Assetkennungen sind Zusatzzuordnungen,
kein Ersatz für diesen Kontext. Unbekannte oder außerhalb `1..5` liegende Tiers bleiben
unbewertet. Eine nicht gelieferte Mayhem-Pickrate bleibt fehlend statt als echte Nullrate
zu erscheinen. Ebenso dürfen aus dem Mayhem-Tier keine Winrate oder Stichprobengröße
erfunden werden.
Die Höhe einer Augment-ID identifiziert den Modus nicht: Die geprüfte Arenaantwort
enthält beispielsweise bereits ID `1325`. Eine Moduszuordnung durch pauschale
ID-Grenzen oder Subtraktion eines angenommenen Offsets ist durch diese Daten nicht gedeckt.

Für schnelle Suche kann Companion die eigenen erlaubten Augmentmetadaten nach ID,
normalisiertem Anzeigenamen und Iconalias indizieren. Anbieterbewertungen werden erst
nach passendem Champion-/Modus-/Patchkontext angefügt. Ein Sequenzschutz verhindert, dass
ein verspäteter Abruf den nächsten Champion oder die nächste Partie überschreibt.
Der vorhandene globale Overlay-Schalter und eine explizite Bedienung bleiben getrennt
von der bloßen Verfügbarkeit der Ratings. Die native Blitz-Auswahlerkennung ist keine
zulässige Quelle für Companion.

Hier wurden weder fremder Quellcode noch Grafiken in Companion übernommen.
Die beschriebenen Datenverträge und Algorithmen sind eigene Analysen. Vor einer
Produktnutzung der Anbieterressourcen sind deren Bedingungen und dauerhafte
Erreichbarkeit gesondert zu bewerten; die erfolgreichen unauthentifizierten GETs sind
keine Authentifizierungs- oder Paywallumgehung.
Das lokale `package.json` kennzeichnet das Paket mit `license: UNLICENSED`.
Eine offene Wiederverwendungslizenz für Blitz-Code oder die Statistikdaten wurde
in dieser Untersuchung nicht gefunden. Eine Prüfung der offiziellen Nutzungsbedingungen
über die Websuche lieferte wegen der Robots-Sperre von `blitz.gg` keinen belastbaren Text;
hier wird daraus keine konkrete Vertragsregel abgeleitet.

## Fundstellen und Snapshotnachweis

`J*` bezeichnet unveränderte Archivdateien in `resources/app.asar`. `W*` bezeichnet
öffentliche Dateien unter
`https://blitz-desktop.blitz.gg/3.0.8-ota.0/_app/immutable/chunks/`.
Bytepositionen sind nullbasiert. Native RVAs sind relativ zur Imagebasis `0x180000000`;
die zugehörigen Dateioffsets stehen ausdrücklich daneben.

| Beleg | Datei / Symbol / Fundstelle | SHA-256 |
|---|---|---|
| A1 | `resources/app.asar` | `44132b54235250bc4db85c09c80a247ce20d4fac95476bb10244bb0ecf344193` |
| A2 | `package.json` im Archiv, `license: UNLICENSED`. | `c2575502179bcc05baf2c4730b863eeb323a73e50e1756c62715ca5dc6be1640` |
| W1 | `DBVrec0_.js`, Augmentproducer Byte `16621–18375`; Sprachmetadaten ab `1968`. | `e9079f1b7804b72c3ffe6d1798509af015b2b03242f08d2938dd43e5134c2fbc` |
| W2 | `DfqBDQYn.js`, Arena-Schema `3325`, Mayhem-Schema `1911`, Championfetcher `21766`/`14978`, allgemeine Fetcher `21088`/`14604`, Metadaten `12868`/`13354`. | `886849b8978a49b639a1cf531bd4738016903fca54a846fe2d997c869df84790` |
| W3 | `J8fhXFYs.js`, Queuegruppen `3028`/`4150`/`1098`, Prädikate `6190`/`6293`. | `74b73cbe1248ec7d07805b23d859c8739edba82aec3c83fb4921d26d38c8dc80` |
| W4 | `EnG2CYTH.js`, Tierzuordnung Byte `292`. | `77730dc7c150c9fa5fd5caef7342c8606f7e4fae160819e8b747bca295f6d318` |
| W5 | `hSGqkzgg.js`, Timeout `138`, Schemaprüfung `1020`, Leerantwortfallback `1191`. | `37b35b5b075279584640fcbb5f892f18e9c1c386a4508cc05343d3dff2554c33` |
| W6 | `DdZo8nVq.js`, Spielende/Reset um Byte `16059`. | `9b32d2413c84845f56314a72c745377f5e73dc96e8f1e624e8cffde1f8506679` |
| J1 | `src/gameHandlers/lol/messageHandler.js`, Eventzuordnung 35–40, Empfang/Persistenz 79–86. | `b05b1cde976f3f88078dcef10a8bdfd4336cb2d96eaedec8fff25dea41ce2ebd` |
| J2 | `src/gameHandlers/lol/index.js`, Sender 170–207, Initialübertragung 389–438, DLL-/Beta-Wahl 89–114. | `8c0c9d623f572b797985054d109df90e83d4eefc16270249cb4aa6a2eae5bc4d` |
| J3 | `src/gameHandlers/lol/overlaySettings.js`, Bravery-Wartepfad 43–55, Resolver 285–310, DB-Fallback 176/381–383. | `d032a8490c1538a8a3643483f93cd7f9cbcdb5cc606bec15b1952f1401e65ce5` |
| J4 | `src/gameHandlers/flatbuffers/generated/flatbuffers-lol/arena-augments.js`, `enabled`/`addEnabled`; `flatbuffers/index.js` 49–64. | `3d215a71c415ae27fc60c08c1422762dcfcde59310f448b9bf918e8ad69c9afe` / `984bb24dd2f0b238fdc535bcc177c4859cbdf85f8cb88f5674cc8addb5019a1e` |
| J5 | `src/gameHandlers/gameManager.js`, nativer ACK und Flutter-Shim 409–448. | `42c9008954cd9d1c20dd5111fa7260ff68fe59cc3c7eb1ccb67310e8fb5cb181` |
| J6 | `src/injection-manager.js`, Modulpfade 17–20, Shim-Pfad 54, Render-Modus 525–537. | `09a55a580eb6d760b1aa5347c1d95c0b49dbc0057dca23730af333a3b2dbf6f8` |
| J7 | `src/overlay/internal/overlay-manager.js`, 30 FPS 37/239, verborgenes OSR-Fenster 174–190, Paint/Bitmap 380–381/449–455. | `101096727c292606267ea68e089021da69c11b4866db80b694c71f8b02606a1f` |
| N1 | `resources/binaries/blitz_league.dll`: UI-Snapshot RVA `0x3a0f0`, Datei `0x394f0`; Gates `0x3a232–0x3a284`, Datei `0x39632–0x39684`; Cachezweig `0x3a2c6–0x3a69f`; frischer Hashsetter `0x3ab03`, Datei `0x39f03`; Drei-Slot-Prüfung `0x3aa01`, Datei `0x39e01`. | `a61494d3968e00af388f6f2d4edeb79038519c8b32adfca39cf24bffd5e34e00` |
| N2 | Dieselbe DLL: Slotleser RVA `0x389a0`, Datei `0x37da0`; Sichtbarkeitsbit/Rect `0x38b11–0x38b2b`, Datei `0x37f11–0x37f2b`; Assetformatierer RVA `0x38760–0x38996`, Datei `0x37b60–0x37d96`; UI-Kanalstrings Datei `0x1479f8`/`0x147a68`. Dart `resources/binaries/flutter/app.so`: Provider-/Modellstrings Datei `0x485b30`, `0x487650`, `0x4bdb20`, `0x55ca60`, `0x661c70`. | DLL wie N1; Dart `d4edc1298211737b1f6511fa246beee9636c5a6b60df15d8ab0e731557982093` |
| N3 | `resources/binaries/blitz-overlay.dll`: Slotleser RVA `0x396d0`, Datei `0x38ad0`; `get_augment_stats` RVA `0x3a420`, Datei `0x39820`; Tier/Pickrate `0x3a790–0x3a7f5`; Prozentkonstante Datei `0x1500f8`; Found-Checks `0x3be43`/`0x3c503`; Layoutdispatch `0x3b140`. | `243b281463d1b6da2e0afd2b2da40d480c762dd9da30c1646f571bba7747440b` |
| N4 | `blitz_league.dll`: `FlutterOverlayEx`/GraphicsInfo Datei `0x14c5c0–0x14c7c8`, DX11-Backbuffer `0x14d650–0x14d890`, Swapchainhook `0x14e3e8`, Shared-Memory-Präfix `0x14f2d0`; Legacy-DLL `before_present`/`after_present` Datei `0x158b28`/`0x158b70`. | DLL-Hashes wie N1/N3. |
| R1 | Antwort Arena Champion 266, 89.939 Bytes. | `c509c93efa9612be9a040093342172ac3106a5c06288c2942e9d6c7879189ff9` |
| R2 | Antwort Mayhem Champion 266, 4.258 Bytes. | `233986471a2a690a7347ac631f2c971b6aef84e9bb83571a173ab36c64b6cbc6` |
| R3 | Arena-Metadaten 16.20/en_us, 221.619 Bytes. | `415df13f582ba445fb573d9c199699bb7749bc99f423445897b9988326678f44` |
| R4 | Anvil-Metadaten 16.20/en_us, 117.546 Bytes. | `b1f8e8f3b5369b55826a15f4e703fc099da8e529d11ca654894f8fc1ea8b8901` |
| R5 | Mayhem-Metadaten 16.20/en_us, 152.944 Bytes. | `8b3339743a3e6ae25442b0a3feca3b349984ea6cf7759c035eae0a5bf4106651` |
| R6 | Allgemeine Arena-Augments, 417.121 Bytes. | `7abea31ac4ac0e6ee6695870c038e8a86af6aa62b6b46b53de8fc43e1738b707` |
| R7 | Allgemeine Mayhem-Augments, 72.893 Bytes. | `b6b020f65be4f1e49b3df7ff6b0f13f13b65d0cbce213f92e07f72c2b17ecd4b` |

Werkzeuge: PowerShell, Python-Standardbibliothek für selektives ASAR-Lesen, HTTP und
Hashes; `rg`; vorhandenes radare2/rabin2 6.2.4 für Dateiformat, Referenzen und gezielte
Disassemblierung; Websuche nach Microsofts Präsentationsdokumentation. Rohextrakte,
JSON-Antworten und Disassemblierungen wurden ausschließlich in einem neuen System-Tempordner
abgelegt. Diese Dokumentation enthält keine Binär-Dumps oder kopierten Implementierungen.

Offen bleiben die vollständige Dart-Providerkontrolllogik, deren Tierkonverterdetails,
konkrete Rendererreaktion auf Hashverlust oder optionale Snapshots, echte Reroll-Latenz,
Ausblendverzögerung, Fokus, DPI sowie der praktische Fullscreenbetrieb.
