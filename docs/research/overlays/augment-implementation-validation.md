# Augment-Umsetzung: Quellen, Live-Prüfung und offene Abnahme

Stand: 10. Oktober 2026, Deep-Dive-Nachtrag zum ursprünglichen Overlayvergleich.
Dieser Bericht ergänzt [validation.md](validation.md) und die
[Companion-Diagnose](augment-companion-diagnosis.md). Er trennt die Build-24-
Diagnose, den abgenommenen Reroll-Fix in Build 25, das Badge-Design und die
Minimap-Timer aus Build 26 sowie den nativen DirectX-Adapter aus Build 27.
**Build 26 hat echte Custom-Belege für Olaf-Badges B/C/A und den manuellen
Amumu-Minimaptimer. Build 27 besteht die vollständigen Frontend-/Rust-Gates;
die finale Produkt-DLL ist im eigenen DXGI-Fullscreen-Harness vor und nach
Device-Neuerstellung geprüft. Der einzige normale League-Versuch wurde bei
einer Modulaufzählung mit WinError 5 verweigert. Hookstart und native Ausgabe
wurden nicht bestätigt; Fullscreen in League ist derzeit nicht nutzbar.**
Game Bar wurde auf ausdrücklichen Nutzerwunsch verworfen und zurückgebaut.
Die ebenfalls ausdrücklich erlaubte native DirectX-Anbindung hat eine getrennte
Abnahme; ihr eigener Vollbild-Testprozess ist kein League-Nachweis.

## Ergebnis und Prüfgrenze

In einer echten Solo-Custom-Partie ARAM: Mayhem erschienen bei Smolder drei
schwarze Companion-Badges über den drei angebotenen Augments, mit Champion-Tiers
und Quellenangabe Blitz. Nach der Auswahl verschwanden diese Badges. Ein Reroll
legte einen weiteren Fehler offen: Die neue Karte wurde im Namenscache nicht
rechtzeitig neu gelesen und blieb ohne Bewertung. Der Fix ist mit den tatsächlich
aufgenommenen Bildern reproduziert und geprüft. Der native Build-25-Nachtest mit
Lucian bestätigte anschließend den Wechsel von Flashy zu Shrink Ray mit Tier C.

Ein separater Solo-Custom-Test mit Zoe belegt über das Spielmenü und gleichzeitiges
lesendes Prüfen von `game.cfg`: **Borderless entspricht WindowMode 2, Full Screen
entspricht 0.** Anschließend wurde Borderless über das Spielmenü wiederhergestellt
und erneut mit Wert 2 gelesen. Der Versuch beweist weder exklusiven Scanout noch
eine bestimmte Wirkung der Windows-Vollbildoptimierungen.

Die hier beschriebenen Build-24/25-Prüfungen verwendeten normale Maus- und
Tastatureingaben in ausdrücklich freigegebenen Custom Games. League-Dateien
wurden nicht direkt verändert; diese Prüfungen verwendeten keine DLL-Injection,
League-Hooks oder Zugriffe auf Spielprozessspeicher.
Öffentliche Daten wurden per GET geladen. Native CUA und der normale Shellstart
scheiterten am bestehenden Sandbox-Setupfehler; der freigegebene Windows-Fallback
nutzte UI Automation zur Fensteridentität und gewöhnliche Windows-Eingabeereignisse.

## Quellenvertrag der Umsetzung

Der frühere HTML-Pfad mit geforderter `standard`-Variante und ungenutztem
Championindex ist durch den belegten öffentlichen Blitz-CoreDataSource-Vertrag
ersetzt. Maßgeblich sind `augment_provider.rs`, `augment_catalog.rs`,
`augment_overlay.rs` und `augment_selection.rs` unter `src-tauri/src/`.

| Teil | Aktueller Vertrag |
|---|---|
| Championbewertungen | `https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/arena_champion?champion_id=<id>` beziehungsweise `aram_mayhem_champion`; nur `data.augments[augment_id].tier` der passenden Championzeile |
| Allgemeine Bewertungen | Derselbe Query-Endpunkt mit `arena_augments` beziehungsweise `aram_mayhem_augments`; nur `augment_id` und `stats.tier` der erwarteten Rootzeilen |
| Tierkonvertierung | Quellenwert 1/2/3/4/5 wird S/A/B/C/D; ungültige Werte bleiben unbekannt |
| Moduskatalog | `https://utils.iesdev.com/static/json/lol/arena/<patch>/augments_<locale>` beziehungsweise der tatsächlich veröffentlichte Pfad `mayham/<patch>/augments_<locale>` |
| Identitätsjoin | Numerische Augment-ID im passenden Modus-/Patchkatalog; keine Moduszuordnung anhand einer ID-Grenze |
| Herkunft | `metadataSchema=3`, Quelle/URL, Modus, Champion oder allgemeine Population, Patch aus der Antwort, Quellenzeit, Abrufzeit, TTL und Datenversion |
| Varianten | `modeVariant=null`, `sourceVariant=null`, `applicability=base-only`; keine aus der Anfrage erfundene Variantenfreigabe |
| Alter | Quellenzeit höchstens 48 Stunden alt; lokaler Abruf höchstens eine Stunde gültig. Zukünftige Quellenzeiten werden verworfen |
| Fehler | Falsche Query, falscher Champion, widersprüchlicher Patch oder ungültige ID werden abgelehnt. Doppelte numerische Schlüssel bleiben unbewertet |

Championbewertungen haben Vorrang. Ein allgemeiner Moduswert ist nur bei wirklich
fehlender Championzeile ein Fallback; ein vorhandener ungültiger oder mehrdeutiger
Championeintrag darf nicht still durch einen allgemeinen Wert ersetzt werden.
Der Scope bleibt in der Anzeige unterscheidbar. Ein Basistier ist keine Bewertung
der bereits gewählten Augments oder ihrer Synergien. Die Umsetzung übernimmt
keine Winraten, Auswahlhäufigkeiten oder gegnerischen Cooldowns in diese Badges.

Sitzung, Angebot, Quellenkontext und frische Sichtbarkeit werden getrennt geprüft.
Eine verspätete Tierantwort darf eine beendete Sitzung oder ein ersetztes Angebot
nicht wieder sichtbar machen. Bekannter Spielpatch und Quellenpatch müssen zur
gleichen Patchserie gehören. Der begrenzte Basispopulationsvertrag deckt die
expliziten Arena-Queues 1700/1710/1740 sowie Mayhem 2400/3270 ab; daraus folgt keine
Behauptung über eine vom Provider bestätigte besondere Spielvariante.

Für Patch 16.20 wurden 309 Arena- und 223 Mayhem-Katalogeinträge geladen. Arena
enthält inzwischen ebenfalls IDs über 1000. Die neue Trennung korrigiert deshalb
auch den älteren globalen Katalogfilter. Sechs historische echte Auswahlbilder
bestanden die Produktions-Detektor-/OCR-Prüfung mit den aktuellen Moduskatalogen.
Das ist ein Offlinebeleg für diese Bilder, keine vollständige WGC-, DPI- oder
Sprachenabnahme.

## Native Auswahl und Reroll

Die folgenden Screenshots liegen ausschließlich lokal im Tempverzeichnis
`C:\Users\miche\AppData\Local\Temp\companion-augment-deep-20261010-root`.
Das geprüfte Build-24-EXE hatte SHA-256
`4ea26acfcd3d4247f0435fef31cea087964626f3c619ee43771eaad6c19a8646`.

| Beobachtung | Beleg | Bewertung |
|---|---|---|
| Erste Auswahl: Upgrade Infinity Edge / Shrink Engine / It's Critical | `nativeqa-game-initial.png` | Über allen drei Karten schwarze Badges, Champion tier A / S / B und jeweils Blitz sichtbar |
| Linker Reroll: Upgrade Infinity Edge → Upgrade Ravenous Hydra | `nativeqa-reroll-one.png`, `nativeqa-reroll-settled.png` | Neue Karte sichtbar; linker Companion-Badge bleibt Base tier —. Mitte/rechts behalten S/B |
| Shrink Engine gewählt | `nativeqa-picked-shrink.png` | Obere Companion-Augment-Badges verschwinden mit der Auswahl |
| Inaktivitätsabbruch | `nativeqa-video-borderless.png` | Network Warning; dieser Screenshot belegt trotz Dateiname keinen Video-Modus |

Die Quellenantwort enthielt für Smolder und Upgrade Ravenous Hydra, ID 2140,
Championtier 3 = B und allgemeines Tier 4 = C. Fehlende Providerdaten erklären den
Reroll-Ausfall daher nicht. Die rohe OCR liest den neuen Namen korrekt. Der
Produktionspfad `read_cards` übersprang das erneute Lesen, weil seine grobe
Bildsignatur den Kartenwechsel nicht als Änderung einstufte: Der mittlere
Signaturunterschied links lag beim späteren Bild bei 4 und damit unter der
Änderungsschwelle 10. Bei der unveränderten mittleren Karte lag er zugleich bei 8.
Die Signatur allein kann die Identität hier nicht zuverlässig bestätigen.

Der folgende Fix ergänzt eine exakte Namensrevalidierung spätestens nach einer
Sekunde auf einem stabilen Namensband. Vor der Neuzuordnung wird die alte Identität
verworfen. Nulltreffer und OCR-Fehler warten 500 ms ab Abschluss des Versuchs, damit
ein Fehler keinen ungebremsten OCR-Loop auslöst. Zwischen den fälligen Versuchen
bleibt der günstige Vorpass erhalten.

Der Replay verwendet dieselben realen Screenshots und unverändert extrahierte
Produktionsfunktionen mit kontrollierter Uhr: Die initialen drei Namen werden bei
250 ms gelesen; nach dem Reroll gibt es bei 500/750/1000 ms keine weiteren
OCR-Aufrufe. Bei 1250 ms erfolgt ein neuer Dreierdurchlauf und der linke Slot wird
korrekt auf ID 2140 gesetzt. Das behebt den reproduzierten Cachefehler im Replay.
Es ist keine gemessene native Reroll-Latenz und ersetzt den Build-25-Livetest nicht.

Blitz, OP.GG, U.GG und Hexgate liefen ebenfalls. Die runden unteren Tierzeichen,
farbigen oberen Empfehlungsleisten, linke Augmentliste und rechte Statistikblöcke
dürfen nicht als Companion-Ergebnis gezählt werden. Die hier dokumentierten
Companion-Badges sind die kleinen schwarzen Textfelder oberhalb der Karten. Eine
zusätzliche Live-Zuordnung durch Master-Aus/Ein wurde in diesem Teiltest nicht
durchgeführt.

## Video-Modus und Wiederherstellung

Der anschließende Zoe-Test wechselte ausschließlich über Options → Video →
Window Mode. `game.cfg` wurde nach den Schritten gelesen, nicht direkt geändert.

| Schritt | Sichtbares Spielmenü | Gelesener WindowMode | Screenshot |
|---|---|---:|---|
| Ausgangszustand | Borderless | 2 | `root-video-initial.png` |
| Full Screen gewählt und angewendet | Full Screen | 0 | `root-video-full-selected.png`, `root-full-options.png` |
| Borderless wiederhergestellt | Borderless | 2 | `root-borderless-restored.png`, `root-restored-options.png` |

Damit ist die frühere Companion-Zuordnung 0 = Windowed, 1 = Borderless,
2 = Fullscreen widerlegt. Der Wert 1 wurde in diesem Ablauf nicht separat live
angewählt; der gesicherte Korrekturbeleg betrifft 0 und 2. Die Codekorrektur und
ihre Build-25-Prüfung werden im abschließenden Gate-Status geführt.

Das eigene Panel mit 1400 G war im Borderless-Ablauf sichtbar. Im Full-Screen-Bild
ist die eigene Overlaydarstellung nicht eindeutig abgenommen. Übergangsaufnahmen
zeigten teilweise ein älteres Bild; ein solches Capture beweist weder aktuelle
Overlay-Sichtbarkeit noch deren generelles Fehlen. Exklusiver Scanout, DirectFlip,
Independent Flip und Windows FSO wurden in diesem Video-Menütest nicht gemessen.
Diese Build-24/25-Prüfung verwendete externe Desktopfenster. Für die anschließend
ausdrücklich verlangte
Fullscreen-Unterstützung wurde Game Bar vom Nutzer verworfen. Nach seiner
anschließenden ausdrücklichen Freigabe wird ein eigener DirectX-Renderer
implementiert; dessen Prüfungen sind von diesem Video-Menütest getrennt.

Vor einer möglichen Leave-Bestätigung war der Spielprozess bereits verschwunden;
der Ablauf endete im Zusammenhang mit Inaktivität. Danach lief kein neuer
Spielprozess. Borderless war zuvor im Menü und mit WindowMode 2 wiederhergestellt.

## Native Abnahme von Build 25

Getestete Exe: `%OUT%/lol-companion.exe`, SHA-256
`ff0e3e864ecfc080c496503810d32638e408470ac3d4b0c8a2f4b3a110381a98`.
Release-Target und `build-25`-Archiv sind bytegleich. Die Exe wurde über
`npm run live:build` gebaut und nach normalem Schließen von Build 24 gestartet.

Solo-Custom ARAM: Mayhem mit Lucian: `b25-game.png` zeigt Flashy, It's Critical
und Upgrade Ravenous Hydra. Nach normalem linken Reroll zeigt
`b25-reroll-proof.png` Shrink Ray und die eigenen schwarzen Companion-Badges
mit **C / B / B**, jeweils Champion tier / Blitz. Die öffentliche Championquelle
für ID 236, Patch 16.20, liefert für IDs 1074/1047/2140 genau 4/3/3, also C/B/B.
Der kleine GET-Beleg liegt unter
`archive/repair-evidence/augment-provider-diagnosis/build25-lucian-source-proof.json`.
Der Test misst keine präzise Reroll-Latenz, bestätigt aber die neue Identität und
Bewertung in der laufenden Exe. Der vorausgehende Klick während eines
AFK-Hinweises löste keinen Reroll aus und wird nicht als erfolgreicher Versuch
gezählt. Nach Schließen des Hinweises erfolgte der tatsächliche Reroll.

Nach Wahl der mittleren Karte sind die Badges auf `b25-picked.png` beziehungsweise
`b25-leave-confirm.png` verschwunden. Der Custom wurde über Exit Game / Leave
verlassen; der Capture-Helfer fand danach kein Spielfenster mehr.

## Native Abnahme von Build 26: Design und Minimap

Build 26 wurde über Tauri erzeugt. Release-Target, Live-Exe und lokales
Buildarchiv stimmen mit SHA-256
`169306d06e6798a12eb9561b7bb21bd969d9f038b1266f0b1e93f6e140112bf0`
überein. Die folgenden Screenshots liegen im oben genannten privaten
Tempverzeichnis; sie wurden für diesen Nachtrag auch visuell geprüft.

| Laufende Custom-Partie | Beleg | Tatsächliche Beobachtung |
|---|---|---|
| Olaf, ARAM: Mayhem | `root26qa-game-badges.png` | Eigene schwarze Platten am oberen inneren Kartenrand: Shrink Engine B, It's Killing Time C, Terror A; jeweils „For Olaf“ und Blitz |
| Amumu, Custom-Queue 3270 | `timers-proof-timer-visible.png` | Eigener manueller Minimapmarker mit M-Kennzeichnung und Restzeit 1:28 |
| Dieselbe Amumu-Partie | `timers-proof-timer-countdown.png` | Derselbe eigene Marker zählt sichtbar auf M 1:25 herunter |

Diese Platten und der M-Marker gehören zu Companion. Die ebenfalls sichtbaren
U.GG-/OP.GG-Panels, oberen Heilreliktimer und zusätzlichen weißen Minimapzeiten
sind fremde Anzeigen und werden hier nicht als Companion-Ergebnis gezählt.
Der Timerbeleg bestätigt einen ausdrücklich gestarteten manuellen Countdown;
er behauptet keine automatische Jungle-/Heilrelikterkennung oder genaue
Tick-Latenz. Die gezeigte Queue ist 3270, nicht eine erfundene Custom-Queue 0.
Die Aufnahmen belegen den nativen Betrieb der Tauri-Exe mit ihrem externen
Overlayfenster; sie verwenden noch keinen injizierten DirectX-Renderer.

## Build 27: Produkt-DLL im eigenen Fullscreen-Harness

`npm run live:build` hat die Tauri-Exe für Build 27 erfolgreich erzeugt.
Release-Target, Live-Exe und Build-27-Archiv stimmen mit SHA-256
`008EA6480A8C409C95CFF39BE8EDFFEC3E5A116E18D07D714A4BE7BFD1284F15`
überein. Die Live-Exe wurde anschließend regulär gestartet. Dieser EXE-Beleg
ist getrennt von der nachfolgend geprüften nativen Produkt-DLL.

Der nach ausdrücklicher Nutzerfreigabe entwickelte Adapter ist getrennt von
der lesenden Datenerfassung. Die Hauptapp gibt typisierte Snapshots über eine
auf den aktuellen Windows-Benutzer begrenzte, ausschließlich ausgehende Pipe
aus. Epoch, Sequenz und Masterrevision binden die Übertragung. Echte Livekarten
und Timer gehen nur an einen Client mit der PID des aktuellen League-Fensters;
andere Clients erhalten Idle/null. Timer benötigen zusätzlich die exakte
Live-Evidenzbindung aus Game-ID, Session, Beobachtungszeit und Clientgeometrie.

Der separate Injector bindet sein ausdrücklich angegebenes Ziel an Prozess-ID,
Prozessstartzeit, EXE-Dateiidentität, SHA-256 und Fensterbesitz. Er verwendet
normale Windows-APIs ohne Privilegänderung. Zugriffsverweigerungen beenden den
Versuch. Die Runtime zeichnet nur bei tatsächlichem DXGI-Fullscreen und
passendem Vordergrundfenster; ein Status `connected` allein beweist keine
sichtbare Ausgabe und aktiviert kein automatisches Frontend-Ausblenden.

Die unabhängig geprüfte finale Produkt-DLL hat SHA-256
`2DF56AB5AC8DA56843C5967FB980B535C2D0CC815250966815A17E260E5F08A4`.
Der unabhängige Nachreview umfasst Resize-/Present-Koordination, temporäre
Backbufferreferenzen, MRT/Predication/Shaderzustand, UAV-/Aliasing-Grenzen,
Ticketbindung von Devicefehlern und Stop ohne Laufzeit-Unload. Die reproduzierbare
Ableitung des MIT-ImGui-Backends behandelt GPU-Fontfehler und fehlgeschlagene
Indexbuffer-Maps; die unveränderten Upstreamarchive bleiben hashgeprüft.
Font-/Shaderinitialisierung und Dateioperationen liegen außerhalb von Present.
Normale Schreibmaps der eigenen Vertex-/Indexbuffer bleiben Teil der Zeichnung.
Der League-Pfad enthält keinen Backbuffer-Readback; der geprüfte Harness besitzt
dafür einen ausdrücklich auf sein verifiziertes Testziel begrenzten Callback.

Der Runtimebeleg liegt ausschließlich lokal unter
`native-overlay/build/proof-native-product-fullscreen-pid64220/`:

| Beleg | Ergebnis |
|---|---|
| `manifest.json` und gespeicherte `CompanionNativeOverlay.dll` | Hashgleich zur final geprüften Produkt-DLL |
| `native-frame-generation-1.json` / `.bmp` | PID 64220, Devicegeneration 1, 1440×576, drei Badges und ein Timer, `GetFullscreenState` TRUE mit HRESULT 0 |
| `native-frame-generation-2.json` / `.bmp` | Nach echter Device-/Swapchain-Neuerstellung: Generation 2, 2560×1440, erneut drei Badges und ein Timer, TRUE/HRESULT 0 |
| `native-product-fullscreen-recreated.png` | Gleichzeitige sichtbare Desktopaufnahme der zweiten Generation mit TEST-Beschriftung, drei Platten und Timer |
| `harness-state.json` | Zwei Devicegenerationen und zwei Pipeverbindungen; 234.211 Draws, 234.651 MRT-Zustandsprüfungen, `statePreserved=true`, Fullscreen TRUE |

Damit sind die Zeichnung mit der finalen Produkt-DLL, die sichtbare Ausgabe im
eigenen DXGI-Fullscreen und die Erholung nach Device-Neuerstellung belegt.
Die bewusst künstlichen TEST-Karten/-Timer stammen aus der auf die eigene
Harness-PID begrenzten Fixture-Pipe. Die hohen Framezahlen sind keine
Performance- oder p95-Messung. Der API-Fullscreenzustand belegt keine bestimmte
Windows-FSO-, DirectFlip- oder Scanout-Technik.

### League-Native-Probe: blockiert

Am 10. Oktober 2026 um 18:33:55 UTC fand genau ein normaler Versuch
in einer frisch gestarteten Solo-Custom-Partie statt: Queue 3270, `isCustom=true`,
ein Spieler, Zac, Game-ID 8009571193, League-PID 62456 und HWND 18682280.
Verwendet wurden die oben geprüfte DLL mit Hash `2DF56AB5…`, der Injector mit
SHA-256 `C2FAAA4C46A176D0AE0E05953F473230E305A98E44072C474E7D586FCF3FE970`
und die unmittelbar verifizierte Spiel-EXE. Der lokale Ablauf steht in
`%TEMP%/companion-native-league-probe.log`.

Die Ausgabe lautete:

```text
native League operation stage=module-enumeration WinError=5 (DLL remains resident after stop)
ExitCode=4
```

`OpenProcess` mit den dokumentierten Anfangsrechten war erfolgreich. Danach
wurde ein Zugriff im Abschnitt `module-enumeration` verweigert.
`native_injector.cpp` setzt dieses Stage-Label bei mehreren `module_base`-
Aufrufen: vor dem möglichen `LoadLibraryW`-Aufruf, nach ihm und bei der
Exportauflösung. **Das Log lokalisiert den konkreten Teilaufruf nicht eindeutig;
ob eine DLL zuvor geladen wurde, ist damit weder bestätigt noch ausgeschlossen.**
Hookstart und native Ausgabe in League wurden nicht bestätigt. Der generische
Konsolenzusatz „DLL remains resident after stop“ beschreibt die vorgesehene
Stop-Lebensdauer und ist kein Laufzeitnachweis einer geladenen DLL.

Damit ist der native Fullscreen-Renderer für League **blockiert und derzeit
nicht nutzbar**. Es gab keinen zweiten Versuch, keine höheren Privilegien und
keinen Umgehungsweg. Die konkrete Ursache der Zugriffsverweigerung ist durch
den Fehlercode allein nicht bewiesen.

`native-probe-after.png` aus dem privaten Tempverzeichnis zeigt dieselbe
Zac-Partie mit dem weiter funktionierenden externen Build-27-Overlay:
Nature is Healing B, Snowblast C, Porcupine S, jeweils eigener Championbezug
und Blitz. Diese Aufnahme wurde auch visuell geprüft. Sie belegt die normale
Desktopausgabe, nicht den gescheiterten DirectX-Pfad. Die Custompartie wurde über das normale Spielmenü beendet. Die erste Logprüfung unmittelbar danach fand den
Prozess noch; eine spätere Prüfung fand ihn nicht mehr. Abschließend waren
WindowMode 2, primär 2560×1440 und sekundär 1920×1080 bestätigt; Build 27 lief
weiter. Es liefen keine League-, Harness- oder Injectorprozesse mehr.

Die [Riot-Mitteilung vom 29. September 2026](https://support.riotgames.com/en-us/riot/performance/game-memory-access-removed-for-third-party-apps)
beschreibt seit dem 6. Oktober eine standardmäßige Blockierung von Spielspeicher-
Zugriffen unbekannter Drittanbieteranwendungen. Die Regel passt zum Befund;
sie beweist nicht, welche Windows-/Riot-Komponente diesen einzelnen Zugriff
verweigert hat. Der eigene Harness und die
Nutzerfreigabe sind keine Riot-/Vanguard-Zulassung. Der Versuch umfasst keine
Umgehung, kein Ausweichen auf höhere Privilegien und keine Übernahme fremder
Provider-Zugangsdaten. Ein Fehlercode allein wird keiner unbewiesenen Ursache
zugeschrieben.

## Evidenz, Gates und offene Abnahme

Die reproduzierbaren lokalen Artefakte liegen unter
`archive/repair-evidence/augment-provider-diagnosis/mode-catalog-validation/`:

- `source-provenance.json`: angefragte und tatsächlich beantwortete Katalog-URLs,
  Status, Eintragszahlen, Downloadzeit und Hashes.
- `fixture-results-current-mode-catalogs.json`: 6/6 historische Auswahlbilder mit
  unverändertem Produktionsdetektor, Namenscrop, Windows-OCR und Matching.
- `nativeqa-reroll-raw-ocr.json`: rohe Namenserkennung der aktuellen Reroll-Bilder.
- `read-cards-real-frame-regression.json`: ursprünglicher Cachefehler mit den
  tatsächlichen Frames.
- `read-cards-real-frame-controlled-time.json`: erfolgreicher Replay nach dem Fix,
  kontrollierte Zeitpunkte und Anzahl der OCR-Aufrufe.

| Prüfung | Status dieses Berichts |
|---|---|
| Öffentlicher Quellenvertrag und modusspezifische Kataloge | Belegt; Herkunft und begrenzte Abdeckung erhalten |
| Historische Produktions-OCR mit neuen Katalogen | 6/6 bestanden |
| Build-24-Badges und Ausblenden nach Wahl | Nativ beobachtet |
| Build-24-Reroll | Fehler nativ beobachtet und offline reproduziert |
| Reroll-Replay nach Fix | Bestanden; ID 2140 korrekt, begrenzte Neuversuche |
| Video-Mapping 2/0/2 und Borderless-Wiederherstellung | Nativ über Menü und lesende Konfigurationsprüfung belegt |
| `npm run verify` für Build 25 | Bestanden: 376 Node-Tests, HMR, 138 Browserfälle, Standalone-Erzeugung |
| Build 25: `cargo check`, `cargo test --all-targets --all-features`, Clippy mit `-D warnings`, `cargo fmt --all -- --check` | Bestanden: 400 Rust-Tests; 19 explizit ignoriert |
| Shippable Build 25 und Identität der getesteten EXE | Tauri-Build und SHA-256-Abgleich bestanden |
| Native Build-25-Reroll-Abnahme | Flashy → Shrink Ray; Champion-Tiers C/B/B und Ausblenden nach Wahl belegt |
| Build-26-Olaf-Badges | Eigene B/C/A-Platten, Championbezug und Quelle in echter Custom-Partie sichtbar |
| Build-26-Minimap-Countdown | Manueller Amumu-Marker M 1:28 → M 1:25 in Custom-Queue 3270 sichtbar |
| `npm run verify` für Build 27 | Bestanden: 387 Node-Tests, HMR, 144 Browserfälle, Standalone-Erzeugung |
| Build 27: `cargo check`, `cargo test --all-targets --all-features`, Clippy mit `-D warnings`, `cargo fmt --all -- --check` | Bestanden: 416 Rust-Tests, davon 52 Library- und 364 Binarytests; 19 explizit ignoriert |
| Nativer MSVC-Build und gezielte Fehlerprüfungen | `/W4 /WX` bestanden; 47 Modell-, 13 Grafik-/Identitäts-/Concurrencychecks und vier echte Font-/Map-Fehler-/Recoverychecks bestanden |
| Finale Produkt-DLL im eigenen Fullscreen-Harness | PID 64220: sichtbare 3+1-Ausgabe mit TRUE/S_OK, vor und nach Device-Neuerstellung; zweite Generation 2560×1440 |
| League-Fullscreen mit externem Companion-Fenster (Build 24/25) | Im damaligen Video-Menütest nicht eindeutig belegt |
| Normale League-APIprobe | Genau ein Versuch: OpenProcess erfolgreich, danach module-enumeration/WinError 5/Exit 4; genauer Teilaufruf und möglicher DLL-Load mit diesem Log nicht eindeutig |
| Injizierter Fullscreen-Renderer in League | Blockiert und derzeit nicht nutzbar; Hookstart und Ingame-Rendering nicht bestätigt |
| Externes Build-27-Overlay nach Probe | Zac-Custom: eigene B/C/S-Platten sichtbar; normales Verlassen und abschließender WindowMode 2 bestätigt |
| Alt-Tab, Master-Aus/Ein während Auswahl, deutsche OCR, Mixed-DPI/Zweitmonitor | In diesem Deep Dive nicht vollständig abgenommen |

Die automatisierten Build-27-Gates sind bestanden. Die noch offenen nativen
Abnahmen bleiben als solche ausgewiesen. Das Fullscreen-Ziel in League ist
wegen der Zugriffsverweigerung nicht erfüllt. Die vollständigen Gate-Logs liegen
lokal unter `archive/repair-evidence/build27-gates/`: `companion-build26-verify-final.log`,
`companion-build27-rust.log` und `companion-build27-package.log`.
Kein Commit, Push oder Release; keine behauptete Riot-/Vanguard-Freigabe.
