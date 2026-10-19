# OP.GG Augment-Datenkette und öffentlicher Providervertrag

Stand: 10. Oktober 2026. Eigene statische Analyse; keine Partie, keine fremde Programmausführung, keine privaten API-Anfragen, keine Zugriffe auf Spielspeicher oder Hooks. Die Installation blieb unverändert. Extrahierte Fremdressourcen liegen außerhalb des Repositorys. Es wurde kein Programmcode geändert.

## Konkretes Ergebnis

Die öffentlich ausgelieferte Mayhem-Webseite bietet einen nutzbaren zweiten Statistikprovider mit championbezogenen und allgemeinen Tiers. Der installierte OP.GG-Renderer erklärt die Slotzuordnung, Sortierung und Bewertung. Angebotserkennung kommt dort aus GEP, nicht aus den öffentlichen Statistiken. Diese zwei Quellen sind strikt zu trennen.

Mayhem-Tierwerte sind exakt 0=S, 1=A, 2=B, 3=C, 4=D, 5=E. Ein fehlender Wert ist kein E. Der Desktop stellt fehlende/unbekannte Werte trotzdem als E dar; das ist ein Darstellungsfallback und keine Statistik.

## 1. GEP und Identität

Offizielle Primärquelle: https://dev.overwolf.com/ow-electron/live-game-data-gep/supported-games/league-of-legends/#augments (am Untersuchungstag gelesen; Abschnitt augments, Zeilen 2484–2507 im Webwerkzeug).

Seit GEP 299.0 sind für ARAM Mayhem Feature augments / Kategorie me / Schlüssel augments und picked_augment dokumentiert. Der Angebotswert ist ein JSON-String mit augment_1, augment_2, augment_3, jeweils einem Anzeigenamen. Die Wahl enthält einen Anzeigenamen als String. Ein geöffnet/geschlossen-Feld und Pixelkoordinaten stehen dort nicht.

OP.GG registriert für Game-ID 5426 jungle_camps und augments. Der Dispatcher akzeptiert für das Feature augments die Schlüssel me oder augments. Er dekodiert mögliches JSON, nimmt Object.values in deren JavaScript-Reihenfolge und liest pro Wert entweder den String oder .name. Die dokumentierten augment_1/2/3-Schlüssel haben damit bei normaler Reihenfolge die Slots links/mitte/rechts. Es gibt kein zusätzliches Sortieren nach dem Suffix.

Name-Matching: nur trim, Kleinschreibung und Zusammenfassen von Whitespace. Keine fuzzy/Teilwortsuche, keine Entfernung von Apostrophen, Akzenten oder Interpunktion. Die passende Sprache wird zuerst aus lol:config.region locale/localeCode/defaultLocale/displayLocale, danach dem als Standard markierten locales-Eintrag oder dem ersten Eintrag, danach der Appsprache bestimmt. Localeformen xx-YY und xx_YY werden normalisiert; letzter Fallback en_US.

Das Katalogargument hl ist diese Spiel-Locale. Katalogantwort .data.data[] muss ein Array sein; die Map wird nach normalisiertem .name aufgebaut. Felder für Angebot: id, key, name, largeIcon. Unbekannte Einträge erhalten intern negative IDs, können dadurch aber nicht veröffentlicht werden. Nur exakt drei positive endliche bekannte IDs werden angenommen. Unterschiedliche IDs werden dabei nicht eigens geprüft.

Der erzeugte Angebotzustand hat capturedAt, matches[], candidateCount, recognizedCount, complete. Die synthetischen rect-Werte sind x=100*Slotindex, y=0, width=100, height=40. Sie sind kein Screenshot- oder OCR-Befund. recognizedCount ist im Builder zunächst die Anzahl erzeugter Matches, auch bei unbekannten IDs; erst die Veröffentlichung filtert die drei bekannten Matches.

picked_augment setzt einen eigenen Wahlzustand mit source=gep, name und capturedAt und löscht das aktive Angebot. Der angegebene Name kann ein dekodierter JSON-Wert sein; das Desktopmodell validiert ihn dort nicht als reine Zeichenkette.

## 2. Katalog und Championtier-Datensatz

Installierte Referenzen (nicht abgefragt): https://lol-api-champion.op.gg/api/meta/aram-augments?hl=<locale> und /api/contents/stats/champions/<ownChampionId>/aram-augments. Der erste Abruf hat 5 s Timeout und pro Sprache einen gecachten Promise ohne nachgewiesene Patchinvalidierung. Ein Katalogfehler entfernt den Promise aus dem Cache.

Championidentität in Stratum: eigene Playerzeile über normalisierte riotId, riotIdGameName/summonerName oder puuid suchen; Champion zuerst aus rawChampionName der Zeile, dann active_player, danach championName. Rawname wird am Unterstrich aufgeteilt: beginnt er mit game, Index 3; sonst Index 1. Gegen den Championkatalog erfolgt ein case-insensitiver .key-Abgleich.

Tierabruf nur bei KIWI und vorhandenem Champion. Keine Rang-/Regions-/Patchparameter. JSON .data.data[] enthält id, tier, performance, popular. Es gibt keine clientseitige Formel zur Berechnung von tier aus performance. Stratum versucht maximal viermal: initial und nach 1.5/3/4.5 Sekunden; erneut nur bei leerem Resultat oder Fehler. Die Komponente setzt einen Abbruchguard bei Champion-/Mapwechsel, behält aber beim Beginn eines neuen Championabrufs vorübergehend alte Statistik bis zur Antwort.

Frontendmetadaten laden unabhängig nach Appsprache über /api/meta/versions und champions/aram-augments; cached_at dient als Cachekey. Stratum ersetzt Namen/Icon aus diesen Frontendmetadaten per ID. Falls der aktuelle Katalog nicht leer ist und eine Angebots-ID fehlt, wird das gesamte Angebot ausgeblendet.

## 3. Rang- und Bestsemantik

Ranks werden über die gesamte Championantwort berechnet, nicht über die drei Karten und nicht je Seltenheit. Einträge mit explizit null bei popular bzw performance werden ausgeschlossen; alle anderen werden absteigend sortiert. Rang = Index+1; Gleichstände bekommen unterschiedliche Ränge nach stabiler Reihenfolge, keine competition/dense-ranks. Null-Rank bedeutet keine zugeordnete Statistik. Der Code schließt undefined nicht explizit aus, behandelt es beim Sortieren wie 0.

Empfehlung in Stratum: kleinster numerischer tier-Wert; null ersatzweise 9. Bei Gleichstand kleinerer performanceRank; null ersatzweise maximaler sicherer Integer. Bleibt Gleichstand, gewinnt der erste/linke Slot. Sind sämtliche Statistikfelder leer, wird daher trotzdem links BEST markiert. Das sollte nicht übernommen werden.

Qualitative Zeile, in dieser Priorität:

- Fehlt einer der beiden Ränge/Denominatoren: checking stats.
- Gute Popularität = Rang <= max(2,ceil(0.2*Popularitätsanzahl)); gute Performance analog.
- Niedrige Popularität = Rang >= max(gute Grenze+1,floor(0.55*Anzahl)); niedrige Performance analog.
- Gute Performance und gute Popularität: strong and popular.
- Gute Performance und niedrige Popularität: strong sleeper.
- Gute Popularität und niedrige Performance: popular comfort.
- Tier 0 oder gute Performance: high upside option.
- Tier 1 oder gute Popularität: reliable pick.
- Tier >=4 und niedrige Performance: situational.
- Niedrige Popularität ohne niedrige Performance: good in spots.
- Sonst depends on comp.

Weder performance noch popular wird dort als Winrate bezeichnet. Die öffentliche Ahriantwort enthält performance bis 170. Rohwert-Einheit und serverseitige Berechnung bleiben unbelegt. 102 von 239 Ahri-Zeilen haben popular=0; Performance-Rang umfasst auch diese Zeilen. Keine Sample-Size-/Mindestgameschwelle ist im Desktopvertrag vorhanden. Beispiel Tank Engine: tier5, performance132.22,popular0. Ein E-Tier kann durch die Rangheuristik eine positive qualitative Zeile erhalten.

## 4. Kartengeometrie und Lifecycle

Stratum bekommt s=1/displayScale. Dies ist Displaynormalisierung, kein frei übergebener Mayhem-Zoomslider. Die HUD-Global-Scale wird im Elternaufruf nur dem Skilloverlay gegeben.

Mit Viewportbreite W und Höhe H (CSS/DIP):

- Kartenbreite = clamp(0.31*H,250*s,390*s)
- Abstand der Kartenmittelpunkte = clamp(0.327*H,Kartenbreite,Kartenbreite+96*s)
- y = clamp(0.128*H,108*s,226*s)-12*s
- x-Mittelpunkte W/2 minus Abstand, W/2, W/2 plus Abstand

Bei 1920x1080 und s=1: Breite334.8, Abstand353.16, y126.24, Mittelpunkte606.84/960/1313.16. rect wird nur zur Slotreihenfolge benutzt. Ausrichtung ist viewportbasiert, nicht am erkannten Spielfenster-Panel gemessen. Kein Mausinput, root pointer-events:none. Inhalt: Icon38*s, ellipsierter Name, qualitative Zeile, Tierbadge30*s, optional BEST. Stratum rendert Popularitäts-/Performanceränge nicht als sichtbare Zahlen; Legacy zeigt Popularitätsrang/Total rechts und keinen BEST-Badge.

Ein vollständiger neues Angebot ersetzt das alte; identische ID/Key/Name-Signatur wird mit aktualisierten Daten zusammengeführt. Ein separates Reroll-Ereignis ist nicht nötig. Leere/unvollständige/unbekannte Rerollpayloads werden ignoriert und löschen das alte Angebot nicht.

Legacy: Feature sichtbar, kein Fokusmodus, KIWI. Nach bestätigter Wahl lokale Karten löschen. Nach zentraler Angebotslöschung hält Legacy vorhandene Karten noch 4 s; dieser Timeout greift nicht, solange das Backend das alte Angebot hält. Nach erster 20-s-Wartephase kann ein Fehler 3 s erscheinen.

Stratum: Elternaufruf mountet Mayhem nur bei KIWI, aktiviertem Feature und !loading. Karten werden bei Wahl, Verlassen von KIWI und EndOfGame/Lobby/PreEndOfGame gelöscht. Kein Angebots-TTL. Vor erster Wahl kann ein Wartehinweis ohne geöffnetes Auswahlfenster erscheinen. Der Hook allein macht keine sichere Offen/Zu-Erkennung.

Backendreset bei websocket.close, Lobby, Matchmaking, PreEndOfGame, neuem InProgress/Game-ID, Reconnect, TerminatedInError/None. Die Veröffentlichung wartet async auf den Katalog ohne Session-/Revisionguard. Eine vor Wahl/Reset gestartete Veröffentlichung könnte daher nach dem Reset alte Karten erneut setzen. Das ist eine statisch plausible Race, kein beobachteter Livefehler.

## 5. Tatsächlich öffentliche Seiten und Umfang

Alle folgenden normalen GETs lieferten HTTP200 ohne Authentifizierung. HTML wurde als Daten gelesen, kein fremdes JavaScript ausgeführt.

| Seite | Statistikzeilen/IDs | Mit Name/Rarity | Tierverteilung0,1,2,3,4,5 | Rarity4,8,1,fehlend |
|---|---:|---:|---|---|
| /lol/modes/aram-mayhem | 299 | 229 | 2,88,54,20,41,94 | 88,80,61,70 |
| /lol/modes/aram-mayhem/ahri/augments | 239 | 193 | 17,50,10,11,33,118 | 75,67,51,46 |
| /lol/modes/aram-mayhem/jinx/augments | 201 | 160 | 22,28,8,6,27,110 | 67,52,41,41 |

IDs sind in allen drei Rootarrays eindeutig. Ahri/Jinx sind Teilmengen der allgemeinen299. Dies ist eine Providerantwort, kein nachgewiesener vollständiger Spielkatalog. Das öffentliche UI rendert nur Zeilen mit name oder desc. Die übrigen Statistikzeilen existieren im Payload, werden aber nicht angezeigt.

Mayhem Rootrow: id,tier,performance,popular, optional name,key,largeIcon,smallIcon,rarity,desc,tooltip. Rarity1=silver,4=gold,8=prismatic. Keine Nulltiers in den drei beobachteten Rootarrays.

Allgemeine Rows zusätzlich: champions[] enthält championbezogene Statistik {id [Champion-ID],tier,performance,popular}; champion_ids[] enthält beim erfolgten Metadatenjoin Championobjekte, sonst teils Zahl-IDs. Diese verschachtelten champions dürfen nicht vom Parser als Augmentrows eingesammelt werden.

Allgemeine und Championtiers unterscheiden sich wirklich. Warlock Juicebox2132: allgemein1=A,Ahri0=S; Quickstep2064: allgemein2=B,Ahri0=S. Allgemeine Tiers nur ausdrücklich als mode scope, Championtiers ausdrücklich als champion scope führen. Fehlende Championrow darf eine allgemeine Bewertung anbieten, muss diese Herkunft aber erhalten.

Identitätskontext der Champion-Augmentseiten: main=modes,sub=aram_mayhem,detail=augments,params.game_region=global,params.game_patch_version=16.20; Routingsegment mode=aram-mayhem und slug=ahri/augments; championKey=ahri; im Championkatalog key=ahri,id/champion_id=103. Ein anderer Header hat championName=ahri,type=aram. Auch die Championliste hat type=aram mit isAramMayhem=true. Dieses Headerfeld ist allein keine brauchbare Augment-Moduskennung.

### Filter-/Patchprobe

/lol/modes/aram-mayhem/ahri/augments?region=euw&tier=emerald_plus und ?region=global&tier=all&patch=16.19 liefern exakt dieselben 239 Datenobjekte wie Default16.20/global/all. Die Metaobjekte spiegeln dennoch EUW/Emerald bzw16.19 wider.

Folge: pagePatch und pageRegion sind Seitenkontext, keine verifizierte Herkunft der Augmentstatistik. sourcePatch=null; Rang-/Regionsaggregation unbekannt bzw provider aggregate. Keine Behauptung, diese Augmenttiers seien auf 16.19/EUW/Emerald gefiltert. filterApplied=false bzw unverified. Der Desktopabruf ohne Parameter passt dazu, beweist aber keine interne Aggregationsdefinition.

## 6. Arena: anderer Vertrag

Der öffentliche Index /lol/modes/arena verlinkt /lol/modes/arena/ahri/build; dieser verlinkt /lol/modes/arena/ahri/augments. Letztere Antwort enthält ein gebundenes props-Objekt mit mode=arena und data={1:[15Rows],4:[15Rows],8:[15Rows]}.

Arena Rootrow: id,name,rareity (Schreibfehler im tatsächlichen Schema),image_url,pick_rate,win_rate,play (formatierter String),desc. Keine tier-,performance-,popular-Felder. Raritygruppen sind Top15: 45 Rows, alle IDs eindeutig. Dies liefert einen begrenzten Championempfehlungsdatensatz, keinen vollständigen Augmenttierprovider. Kontext main=modes,sub=arena,detail=augments,patch16.20/global,championName=ahri,type=arena.

IDs sind modusgebunden. Beispiele: Mayhem Magic Missile1133, Arena133; Mayhem Jeweled Gauntlet1048,Arena48; Phenomenal Evil1390 vs65 zeigt, dass kein allgemeines +1000-Mapping zulässig ist. Key mindestens provider+mode+id. Kein Join zwischen den Modi nach nackter Zahl.

## 7. Öffentliche Tierdarstellung

Public Renderer9380 Modul88605: Switch0/1/2/3/4/5 auf SVG-Icons. Module80160 bindet die Icons; Bundle9992 enthält die konkreten Buchstabenpfade S/A/B/C/D/E.

| Nummer | Buchstabe | Öffentliche Badgefüllung | Stratum Desktop Tiertext/-randfarbe |
|---:|---|---|---|
|0|S|Gradient #FF9BD2 → #6B42DC → #54ACEE|#FF8A5B|
|1|A|#EB9C00|#6DA8FF|
|2|B|#9AA4AF|#31D0AA|
|3|C|#907659|#F2BE42|
|4|D|#676678|#9AA0AA|
|5|E|#424254|#756F86|

Web- und Desktopfarben sind verschieden; beides nicht als Companiondesign übernehmen müssen. Fehlender/unbekannter Publicwert rendert null (kein Badge); Desktop nimmt E. Das Publicverhalten ist für unbekannte Tiers die genauere Semantik.

## 8. Companion-Vertrag

Vorgeschlagene Felder (eigener Entwurf): provider=op.gg,mode=aram-mayhem,scope=champion|mode,championId=103|null,sourceId=<positive Integer>,tierValue=0..5|null,tierLabel=S..E|null,rarity=silver|gold|prismatic|null,name/key/icon optional,performanceScore=<finite Zahl>|null,popularityScore=<finite Zahl>|null,pagePatch=16.20,sourcePatch=null,sourceRegion=null,sourceRank=null,filterApplied=false,sourceUrl,retrievedAt,availability=available|partial|unavailable.

Mode, Scope und Championidentität kommen aus dem gebundenen Seiten-/Routenvertrag; Augment-ID aus genau dem erwarteten Rootdataarray. Fehlende Metadaten oder Tierwerte bleiben unbekannt. Statistikfelder niemals umbenennen zu winRate/pickRate ohne belegte Semantik. Ein champion tier schlägt beim gleichen Provider/Modus die allgemeine Bewertung, aber allgemeiner Fallback bleibt scope=mode. Kein besonderer Tooltip zur vermeintlich offenen Spielauswahl.

Bestehender eigener Parser flight_values() und walk_flight() in src-tauri/src/recommendations.rs (2455/2485 im gelesenen Stand) kann die begrenzte JSON-Decodierung wiederverwenden. parse_opgg_mayhem_page()2520 ist ein Buildparser mit source_mode==aram_mayhem-Guard; er passt nicht unverändert auf das Augmentmodell, dessen Header type=aram ist. Eigener Augmentparser sollte die Propbindung/Shape vor einer begrenzten Rootrow-Iteration validieren und nicht jeden beliebigen tier/id-Record rekursiv einsammeln.

Regressionfälle: Allgemein- vsChampiontier, Arena-IDgleichheit, verschachtelte champions-IDs, falscherSlug/falscherModus, fehlendeMetadaten, Tiernull/outofrange, Filter ignoriert, Response mit nur Championliste ohneAugmentdata, verspäteteAntwort nachChampion-/Sessionwechsel.

## 9. Kurzbefund U.GG

Aktuell öffentlich belegt: https://u.gg/lol/champions/aram-mayhem/brand-aram-mayhem mit Patch26.20, Suche/Rarityfilter/Champion-Augmenttiers. Das belegt eine Webstatistikfunktion. Kein direktes Desktop-Augmentoverlay durch diesen kurzen Check bestätigt. Keine U.GG-Dateien extrahiert.

## Evidenz

Alle lokalen Codeoffsets nullbasiert im UTF8-dekodierten, nötigenfalls gzip-dekomprimierten Text. Keine Archivbyteoffsets. Der Bericht enthält keinen übernommenen Programmcode.

ASAR resources/app.asar: 203588908 B; SHA256 ea7f2377cb01558bbf76e51959211e36c3a57afc937b4a43cf70f821f3d462d5.

- assets/main/main.js SHA256 8e4968ac50eb38152919a003594a808299c76ac25a863125cda2eaa09e7f1ce0:531650ff GEPmodul;536300–539750 Katalog/Builder/Publish;543147 Registrierung;547300–548200 Dispatcher;241113 reset;247898 websocketclose;260158/261012/261523/262219/269464/270250 Flowreset;1797475–1798610 Modul92715 Matching/Locale.
- assets/react/stratum.ef0c5379.js SHA256 dc7fa3103d606d797d09e51b389bb33240bc21a5ccbedf694f303177c05f53c7:303300–304600 Tiermap/Rawname/Clamp/Signature;304600–311900 Du Datenhook;312000–322350 Styling;322350–325800 ed Positionierung/Heuristik/Render;407800–413500 Parentgate+Displayscale.
- assets/react/LoL.c4a25cd8.bundle.js SHA2561cf1ce43d41c0ec728c8b121ad286143b6f6960e30aaafc320ecb62f610a62f3:192617–199800 Legacyhook/Cardrender.

Öffentlicher Releasepfad: https://c-lol-web.op.gg/app-router/releases/production-347-1-9c0bc03a/_next/static/chunks/

-9380-adc5670da041740e.js SHA256 a663da7044c8e4c363de470b43aa2b2dd66132103d7631f56e0b6cc2079b1c6c:Modul74536 ab63300,Datenrender+rarityfilter bis65900;Modul88605 ab67731,Tierswitch.
-9237-1bd6c3a5d8f5064c.js SHA256 a54260a634eaf3c11dc2b853762a6d9179c7eb3846b1c60096d3ab57ddcb83ef:Modul80160 ab556,Iconbindings.
-9992-7a48ba930ecb7186.js SHA256157af646c07d396b9dc143e7a2042d4c22467be31fffc8623ca4148888a25950:module85876 S244604;96057 A261814;67477 B150274;12388 C44605;32035 D79705;96322 E262472.

Öffentliche HTML-Hashes:

- Ahri Mayhem /augments863217B:8b8494e2b2f11750091ab6cc7909bf09770e2c0d46d988613ddb196f418a46a0
- Jinx Mayhem /augments803119B:693b521d6f97e048b7c7a5d91db431421153672952af30fe757dc373db00251f
- Allgemein Mayhem1982555B:1a4ec483ec3e31648260ff0fa42737996e9a244aa689bd5b52858c7a7ecb4f49
- EUW/Emerald Ahri869334B:9fd888c1ed12525f11bb3cd434600218ea70a04b3022c6c82cf4f2385d71d3b3
- Patch16.19 Ahri871190B:24c6a51e23eeebe8a1578770c2aebe52bab54b8243d26fe4c64292c3f76b630d
- Arenaindex640264B:bb16769ff9e80945eba2560b2d851cdf6fcd0df8c02123bb958fd4e14656be61
- Arena Ahri/build680479B:de2a120abdb0b0856b1a8585a2c3abb680b16958926ea0e4244e00d1645de2d4
- Arena Ahri/augments595015B:f94a945ce29014b74a4e0675251c989a0592557ef3146456d7f13c93848a36f4

OP.GG package.json hat kein license-Feld; Drittbibliothekslizenzen belegen keine Freigabe des eigenen OP.GG-Programmcodes. Diese Analyse benutzt Fakten und eigenes Modell, keine kopierten UI-/Logikfunktionen.
