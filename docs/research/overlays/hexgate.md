# Hexgate: Augment-Erkennung und Overlayfenster

Stand: 10.10.2026. Untersucht wurde ausschließlich die installierte Datei
`C:\Users\miche\AppData\Local\Hexgate\hexgate.exe`, Produktversion `1.0.22+5`,
15.343.080 Bytes, SHA-256
`0623dbd997eaf1a0d0c1f512b1382ac8aec6c4817ebf93edbc0b1debf6201c96`.

**Ergebnis:** Hexgate löst die Augment-Auswahl mit Desktopaufnahme, einer Bildheuristik,
Windows-OCR und einem Namensabgleich. Das Tierfenster erscheint erst bei erkannten
Karten. Es bietet keine Lösung für echtes exklusives Vollbild: Der installierte Build
weist ausdrücklich auf diese Einschränkung hin und empfiehlt Randlos.

Dies ist ein statischer Befund. Die Erkennungsrate, die sichtbare Darstellung im Spiel,
Latenzen und CPU-/RAM-Kosten wurden in dieser Untersuchung nicht live gemessen.

## Evidenz und Methode

PE32+, x86-64, Imagebase `0x140000000`; Rust/Tauri 2.12.0, Tao/Wry und WebView2
sind durch eingebettete Cratepfade und Ressourcen belegt. `rabin2` 6.2.4 lieferte
PE-Struktur, Imports und Strings; `radare2` disassemblierte gezielt lokalisierte
Funktionen. RIP-relative Referenzen und Funktionsgrenzen wurden zusätzlich aus
`.text` und der PE-Unwindtabelle `.pdata` ermittelt.

Tauri enthält Brotli-komprimierte JS-/CSS-Assets direkt in `.rdata`. Node.js `zlib`
dekomprimierte diese in ein neu angelegtes temporäres Verzeichnis. Die JS-Stringtabellen
wurden als Text dekodiert: eigenes Base64-Alphabet, Rotation anhand einer rein
arithmetischen Prüfsumme, Ersetzung konstanter Stringzugriffe. Kein fremder
JavaScript-Code und kein untersuchtes Programm wurden dafür ausgeführt.

Keine Spielprozessspeicherzugriffe, Injection, Hooks an League, Spielinputs oder
Änderungen an Hexgate. Browserprofile, Cookies, Tokens, API-Datenbanken und
benutzerspezifische Logs wurden nicht gelesen. Rohressourcen gehören nicht in dieses
Repository.

Alle folgenden File-Offsets beziehen sich auf das oben gehashte EXE. Asset-Symboloffsets
sind Bytepositionen im **unveränderten dekomprimierten Originalasset**, nicht in einer
nachträglich formatierten/dekodierten Fassung. Native Adressen sind bevorzugte VAs;
ASLR-Adressen einer laufenden Instanz können abweichen.

| Kürzel | Eingebettetes Originalasset | EXE-Pfadoffset | SHA-256 des dekomprimierten Assets |
|---|---|---|---|
| H1 | `nodes/6.BY4m_41T.js` | `0xa0869e` | `d8b1cd76ae6f15ae0977b956404d104cf7b6e79b68cdc73fba8c1652812bd13f` |
| H2 | `chunks/CGuhMP4U.js` | `0xb44f62` | `dababa2c11fb00ec67b221464242596a3ae22b579c4a556fe8c7caafe028aade` |
| H3 | `chunks/DXhB3A4I.js` | `0xa83ed9` | `db414d7615daa1e581d14942ce7570cb444006948eac1591765bf61a8184508e` |
| H4 | `chunks/CNVQX6i5.js` | `0xb13adc` | `3a8650b023490277543a3149f3a7dfbbb026e5816aa208735a6274f0f5f47e68` |
| H5 | `chunks/BRnyXehv.js` | `0xa0a6ac` | `d20171ca8165b0a532eb7840bc3d3cb2a11e0d6ddc58c633ae46d33b85a374fe` |
| H6 | `nodes/7.B31fGvpi.js` | `0xb42392` | `990840e2a00db035130b8eb6cc6fc098c6afe9f9397fbcc031724f31c017266c` |

Die vollständigen Pfade beginnen mit `/_app/immutable/`. Die Route `/mayhem-tiers`
verweist auf H1; `/overlay` auf H6, belegt durch `entry/app.C1yGJ76_.js`
(EXE-Pfadoffset `0xa0be78`, SHA-256
`4eaaa51fbbdceb9aa66542c26ef8a85955c13f462e013b4e2142d22ddcc78333`).

## Trigger, Modi und Lifecycle

| Verhalten | Statisch belegter Pfad |
|---|---|
| Modi | H3 `r()` akzeptiert `KIWI` für Mayhem, `i()` `CHERRY` für Arena; `e()` verbindet beide. `e()` beginnt bei Assetoffset `0x370`. Normales `ARAM` gehört nicht zu diesem Augmenttrigger. |
| Kontext | H1 `Ra()` (`0x3ca0`) lauscht auf `live-data` für `mayhemtiers`. Champion aus `activePlayer` und passendem `allPlayers`-Eintrag; `rawChampionName`/`championName` werden normalisiert. |
| Zulässiger Appzugang | H6 sendet `mayhem:access` an das Tierfenster. H1 startet nur bei qualifiziertem Modus und wahrer Access-Entscheidung. Diese stammt aus dem regulären Build-/Quotazustand; sie wurde weder verändert noch umgangen. |
| Scannerstart | H1 `_0x3cd005()` (`0x4696`) bestimmt die League-Sprache, lädt Namen und ruft `mayhem_scan_start` auf. Native Funktion VA `0x1402c7223` setzt Armed-Flag `0x140e1f8a9`; ein zweites Flag bei `0x140e1f8a8` verhindert mehrfaches Erzeugen des Workers. |
| Anzeige | H1 `_0x5531b2()` (`0x4a5c`) verarbeitet `mayhem-ocr`. `Ra()` ruft `mayhem_overlay_show` nur beim Wechsel von null auf mindestens ein Badge auf; umgekehrt `mayhem_overlay_hide`. |
| Auswahl zu | Leere OCR-Zeilen starten einen 950-ms-Timer. Neue Zeilen heben ihn auf. Ablauf löscht alle drei Slots und blendet das Fenster aus. |
| Reroll | Kein eigener Reroll- oder Selection-API-Event im analysierten Pfad. Jede neue OCR-Passage aktualisiert die passenden Slots. Ein alter Slot verfällt erst nach mehr als 2.500 ms ohne erneuten Treffer. |
| Spielende | H1 `_0x5948fd()` (`0x495c`) leert Slots, Champion, Modus, Namen und Tiers, erhöht die Sitzungsrevision und ruft `mayhem_scan_stop`. Auch `mayhem:access=false` führt dort hinein. |
| Native Deaktivierung | VA `0x1402c6ed3` setzt das Armed-Flag auf null. Der Worker bleibt bestehen, nimmt im disarmed-Zweig keine Bilder auf und schläft. |

Die JS-Fetchkette besitzt einen Revisionsvergleich, sodass eine Tierantwort aus einer
beendeten Sitzung nicht als aktuelle Daten übernommen wird. Wiederholungen beginnen
nach 5 Sekunden, verdoppeln sich und sind bei 300 Sekunden gedeckelt (H2 `Ze()`,
`0x253a`). Ein Moduswechsel innerhalb eines bereits scharf geschalteten Workers wird
nicht separat behandelt; das Design verlässt sich auf Spielende/Access-Reset.

## Capture und Auswahlheuristik

Der Augmentpfad ist von Hexgates Recorder zu trennen. Recorder-Strings nennen WGC,
Desktop Duplication, DXGI und Media Foundation. **Der hier verfolgte OCR-Worker ruft
einen GDI-Desktopcapture-Helfer auf.** Die bloße Importpräsenz von D3D11/DXGI belegt
keinen entsprechenden Augment- oder Overlayrenderer.

* Monitor: Native VA `0x1402c7150` sucht `RiotWindowClass` über `FindWindowW`, verwendet
  `MonitorFromWindow(..., MONITOR_DEFAULTTOPRIMARY)` und `GetMonitorInfoW`. Bei fehlendem
  Fenster/Monitor fällt der Pfad auf primäre Bildschirmmaße aus `GetSystemMetrics`
  zurück. Es ist Monitorgeometrie, keine Geometrie der einzelnen Augmentkarte.
* Capture: VA `0x1402c6c15` verwendet `GetDC(NULL)` (Call `0x1402c6c36`),
  `CreateCompatibleDC`, eine DIB und `BitBlt` (Call `0x1402c6d20`) oder `StretchBlt`
  (`0x1402c6daa`). GDI-Objekte und DCs werden anschließend freigegeben.
* ROI: Im Worker `0x1402c7aef–0x1402c8b3e` ist die Aufnahme horizontal zentriert;
  Breite `min(Monitorbreite, 1,5 × Monitorhöhe)`, Beginn bei 20 % Monitorhöhe,
  Höhe 62 % Monitorhöhe. Der günstige Vorpass skaliert auf 192 × 54 Pixel.
* Card-Gate: Pixel gelten in diesem Vorpass als hell bei RGB-Summe mindestens 471 und
  kleinstem Farbkanal mindestens 121. In **jedem** der drei horizontalen Drittel muss
  deren Anteil größer als 0,004 und kleiner als 0,6 sein. Die Vergleiche liegen bei
  `0x1402c7f13`, `0x1402c7f2a` und `0x1402c7fad–0x1402c7fca`.
* OCR: Erst nach positivem Gate wird dieselbe ROI mit maximal 1.920 Pixeln Breite
  aufgenommen und über WinRT-OCR verarbeitet. `Windows.Media.Ocr.OcrEngine` ist als
  Klassenname bei File-Offset `0xc9c386` vorhanden; Aufrufkette im Worker ab
  `0x1402c82c5`. Aus Wortboxen entstehen Zeilenboxen in Bildschirmkoordinaten.
* Takt: Die Sleep-Aufrufe tragen 500.000.000 ns bei fehlendem Gate/disarmed und
  800.000.000 ns nach einem OCR-Versuch (`0x1402c8196`, `0x1402c81b6`,
  `0x1402c88f2`). Das sind rekonstruierte Wartezeiten; Capture-/OCR-Laufzeit kommt hinzu.
* Ausgabe: Event `mayhem-ocr`; Payload `MayhemOcrEvent` mit `lines`, `mon_x`, `mon_y`,
  `mon_w`, `mon_h`. Jede `OcrLineOut` enthält `text`, `x`, `y`, `w`, `h`.
  Schemabeleg ab File-Offset `0x9d6b71`.

Die Engine berücksichtigt die League-Sprache und installierte Windows-OCR-Sprachen.
Es existieren die Commands `ocr_language_installed` und `install_ocr_language`.
Die Installation verwendet Windows Language.OCR-Capabilities, keine mitgelieferte
OCR-Modellbibliothek (Strings ab File-Offset `0x9afe40`). Es wurde keine Sprache
installiert. Fehlende OCR-Engine hat einen ausdrücklich benannten Fehlerpfad.

Das Gate ist eine Bildheuristik. Es beweist keinen autoritativen Auswahlzustand und
prüft im untersuchten Worker vor `GetDC(NULL)` keinen League-Vordergrundzustand.
Fensterverdeckung, andere Desktopinhalte, UI-Patches und Layoutänderungen bleiben
relevante Fehlerquellen; eine produktweite Fokusgarantie ist damit nicht nachgewiesen.

## Namensabgleich und IDjoin

H2 `tt()` (`0x3d8e`) arbeitet ohne Augment-IDs aus dem laufenden Spiel:

1. Katalog enthält Riot-ID, englischen Namen, Seltenheit und globale Bewertung;
   optionale lokalisierte Namen werden über dieselbe Riot-ID hinzugefügt.
2. Namen und OCR-Texte werden mit NFD normalisiert; kombinierende Zeichen sowie
   Nicht-Buchstaben/-Ziffern werden entfernt, anschließend Kleinschreibung.
3. Kandidaten liegen vertikal zwischen 32 % und 45 % Monitorhöhe. Die drei erwarteten
   X-Mitten liegen bei Monitorzentrum ± `0,3414 × Höhe`, zusätzlich `0,01 × Höhe` nach
   rechts. Zulässige horizontale Abweichung: `0,124 × Höhe`.
4. Pro Slot werden bis zu vier aufeinanderfolgende OCR-Zeilen zusammengefügt. Texte
   benötigen normalerweise mindestens drei Zeichen; bei Han/Hangul/Hiragana/Katakana
   genügt eines. Nicht-CJK-Zeilen mit mehr als zehn Wörtern werden ausgeschlossen.
5. Vergleich über normalisierte Levenshtein-Ähnlichkeit. Kandidatenschwelle 0,75;
   Längendifferenz über drei liefert Distanz 99. Bei konkurrierenden Treffern gewinnt
   zuerst die Zahl zusammengefügter Zeilen, dann der Score. Es gibt im Matcher keinen
   Mindestabstand zum zweitbesten Augment und keine Mehrframe-Bestätigung.
6. Ergebnis: `augment`, `rank`, `slot`, `centerX`, `score`. Erst der Katalogtreffer
   liefert die Riot-ID; sie wird mit `champRanks` beziehungsweise `share` verbunden.

Die passende Frontend-Funktion H1 `_0x5531b2()` speichert Treffer einzeln pro Slot und
wandelt Bildschirmkoordinaten über `devicePixelRatio` in CSS-Koordinaten um. Der
Reroll ersetzt Treffer desselben Slots; temporär unbekannte Namen können bis zum
Slotablauf das vorherige Badge stehen lassen.

## Mayhem-Tiers und Arena-Auswahlhäufigkeit

**Mayhem:** H2 verwendet die öffentliche OP.GG-Seite
`https://op.gg/lol/modes/aram-mayhem` und die championbezogene `/augments`-Unterseite.
`K()` (`0xf17`) rekonstruiert Next.js-Flight-Daten und erkennt Augmentobjekte anhand
des Iconpfads `/aram-augment/`. Es liest ID, Namen, Seltenheit, `performance` und
`popular`. Native Fetches haben einen zweistufigen Wiederholpfad; bei bestimmten
HTTP-Fehlern folgt ein WebView-Navigationsfetch. Diese Fallbacks wurden nicht aufgerufen.

Die Buchstabentiers sind **Hexgates berechnete Einteilung**, kein unverändert
übernommenes OP.GG-Tierfeld: H2 `B()` (`0x12a2`) gruppiert nach Seltenheit, lässt
`popular < 0,1` zunächst auf D und glättet die Performance mit dem gewichteten
Gruppenmittel und Gewicht 0,05. Per Score sortiert folgen Ranganteile 15/35/65/85/100 %
für S/A/B/C/D; S+ setzt zusätzlich mindestens zwei Standardabweichungen über dem
Mittel voraus. `qe()` (`0x2053`) verbindet globale Augments mit championbezogenen
Rängen. Fehlt ein Championrang, fällt `be()` auf die globale berechnete Bewertung
zurück. Die Cacheversion ist s4, Standard-TTL 24 Stunden; ein Katalog unter 50
Einträgen wird abgelehnt.

Lokalisierte Mayhemnamen stammen aus CommunityDragon
`/latest/plugins/rcp-be-lol-game-data/global/<locale>/v1/cherry-augments.json`
(H2 `et()`, `0x3589`). Der Join erfolgt über die Riot-ID. Damit hängt korrekte OCR
sowohl am aktuellen Katalog als auch an der Sprache.

**Arena:** H1 `ha()` (`0x38a5`) lädt CommunityDragon-Augments und Data-Dragon-Items
parallel zum championbezogenen Arena-Build. H4 `xt()` (`0x6447`) nennt als Quelle
`https://lolalytics.com/lol/<champion>/arena/build/q-data.json`; die Rückgabe enthält
`augmentShare` und `prismaticShare`. H1 `_a()` (`0x2a1e`) dedupliziert gleiche
Augmentnamen nach höherer Auswahlhäufigkeit. Prismatische Items mit sechsstelliger
`44…`-ID werden intern als `1.000.000 + Item-ID` in denselben Katalog aufgenommen.

Bei Arena rendert H1 `ma()` (`0x164c`) **Auswahlhäufigkeit in Prozent**, keine
S/A/B-Tierbewertung. Nur ein strikt höchster positiver Wert der drei Karten bekommt
die hervorgehobene Umrandung. Ein fehlender Share wird als null Prozent behandelt;
dies ist keine belegte Nullbeobachtung aus Spieldaten. Diese Semantik sollte
Companion nicht als Stärkeempfehlung ausgeben.

## Darstellung, Fokus und Vollbild

H1 `ma()` setzt die Badges an die drei Kartenmitten. Der vertikale Anker liegt bei
66,3 % Monitorhöhe; Basishöhe `max(22 CSS-px, 1,7 % Bildschirmhöhe)`, gerenderte
Badgehöhe das 2,15-Fache. Die CSS-Datei `assets/6.DRkWNs9J.css` (EXE-Pfadoffset
`0xad91ae`, SHA-256 `1ddffc33f114540f62712007b1abbf68a1a863007c37d731df40792fd547a362`)
belegt absolutes Positionieren, transparente Stage, `pointer-events:none`, eine
160-ms-Einblendung und getrennte Tier-/Prozentbadges.

Native Showfunktion `0x1402ed4f9` holt `mayhemtiers`, bestimmt denselben League-Monitor
und setzt Fensterposition/-größe auf dessen Rechteck. Ein Win32-Fallback zeigt das
Fenster mit `ShowWindow(hwnd, 4)` bei `0x1402ed60c` (`SW_SHOWNOACTIVATE`). Native
Hidefunktion `0x1402eedc3` verwendet als Fallback `ShowWindow(hwnd, 0)` bei
`0x1402eee60`. Das ist ein eigenständiges Desktopfenster, kein in den League-Renderpfad
eingebautes Element.

Ein weiterer nativer Pfad `0x14028b0cf` setzt `SetWindowDisplayAffinity` auf `0x11`
beziehungsweise `0` (Call `0x14028b195`) für `overlay`, `champselect`, `scout`,
`postgame`, `mayhemtiers`. Die Liste steht bei File-Offset `0x9d3920`. Dies belegt
umschaltbare Capture-Exclusion; deren Zuordnung zu Recorderstart/-ende wurde nicht
abschließend verfolgt. Sie ist kein Vollbildprivileg.

**Echte Vollbildgrenze:** H5 `fe()` (`0x2391`) ruft `league_window_mode` auf und meldet
Fullscreen bei Rückgabe 0. Der deutsche Hinweis erklärt, dass im Vollbild weder
Build-Overlay noch Karten-Tiers über dem Spiel sichtbar sind, und nennt den manuellen
Wechsel auf Randlos. Der String steht im selben gehashten Asset. Die API liest
`WindowMode` unter `[General]` aus `game.cfg` (native Stringbeleg File-Offset
`0x9d7080`, Modul `src\\window_mode.rs`); der Hinweis ist keine live gemessene
Unterscheidung zwischen DWM-Komposition und tatsächlich exklusivem Scanout.

Exakte resultierende `WS_EX_*`-Flags des laufenden Tierfensters wurden nicht erhoben.
Das allgemeine Vorhandensein von `SetWindowLongPtrW`, Tauri-Topmost-Commands oder
D3D11-Imports ersetzt diesen Nachweis nicht. Ebenso fehlt ein Livebeleg für Alt-Tab,
gemischte DPI, Zweitmonitor, Fenstermodus und Randlos.

## Konsequenz für Companion

* Eigenständig nutzbares Konzept: offizieller Spielkontext → modusspezifisches
  Capture-Gate → lokale OCR → Katalog/IDjoin → nur erkannte Karten anzeigen.
  Capture und Renderer müssen getrennte Entscheidungen bleiben.
* Verlässlicher umsetzen: globale Overlay-Deaktivierung, League-Vordergrund und
  Sitzungsrevision als harte Gates; fehlenden Capture-/OCR-Zustand ausblenden;
  Rerollgeneration und alte Slottreffer sauber trennen. Keine vergangenen Treffer
  als aktuelle Auswahl verkaufen.
* Daten sauber benennen: championbezogene Tiers, globale Fallbacks und
  Auswahlhäufigkeit sind unterschiedliche Größen. Quelle, Aktualität und
  fehlende Werte müssen erkennbar bleiben.
* Nicht ungeprüft übertragen: feste Monitorproportionen, 0,75-Matchergrenze,
  einpassige Bestätigung und 2,5-s-Slotrestlaufzeit. Eigenes Testmaterial muss die
  unterstützten Sprachen, UI-Skalierungen und Auflösungen abdecken.
* Fullscreen bleibt eigene Einschränkung. Hexgate liefert dafür weder einen
  nachgewiesenen technischen Ausweg noch einen Grund für Spielmanipulation.

Die [offiziellen Terms](https://hexgate.app/terms/) vom 04.10.2026 nennen DAVOS
TECHNOLOGIES S.R.L. als Rechteinhaber und gewähren nur ein persönliches, nicht
übertragbares Nutzungsrecht (§10); §8 untersagt Kopieren und Reverse Engineering.
Eine Lizenz zur Übernahme von Code, Gestaltung oder Assets ist nicht belegt.
Entsprechend wurde hier ausschließlich Verhalten dokumentiert und kein Hexgate-Code
oder Asset in Companion übernommen. Das GitHub-Projekt `cuppachino/hexgate` ist kein
Lizenzbeleg für diese Anwendung.

Die [Produktseite](https://hexgate.app/) beschreibt Tauri, Augmentbadges und eine
Integration ohne Injection. Solche Anbieterangaben sind getrennt von den oben
nachgewiesenen Dateipfaden zu behandeln; insbesondere beschreibt der eigene
Augmentpfad zusätzlich Bildschirmaufnahme/OCR. Weder eine Riot-Freigabe noch eine
generelle Sicherheitsgarantie wurde daraus abgeleitet.

## Noch zu verifizieren

Tatsächliche Badges bei geöffneter Auswahl, erstes Erscheinen, Reroll und Schließen;
deutsche OCR; echte Champion-/Tierzuordnung und fehlende Providerdaten; Spielende und
erneuter Spielstart; Fokuswechsel; globale Deaktivierung; zwei Monitore und DPI;
Randlos gegenüber dem vom Spiel als Vollbild bezeichneten Modus. Die statischen
Rekonstruktionen sind hierfür Testhypothesen, keine bestandenen Liveprüfungen.
