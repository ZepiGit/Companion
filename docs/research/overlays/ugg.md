# U.GG: Overlay-Forschung

Stand: 10. Oktober 2026. Untersucht wurde die lokal installierte App **2.3.2** mit
Electron **40.8.0** und `@ugitgud/lol-game-module` **1.3.6**. Die Untersuchung war gegenüber
U.GG und League vollständig lesend. Fremdcode und native Module wurden weder geladen noch
ausgeführt; öffentliche Prozesszähler wurden passiv erfasst. Es gab keinen Test in einer Partie.

## Evidenz und Grenzen

- **UI**: angebotene Einstellungen, anhand eines aktuellen Screenshots bestätigt. Daraus folgt
  kein Nachweis für die Darstellung oder korrekte Berechnung während einer Partie.
- **Statisch**: Registrierung, Konfiguration oder Implementierung im aktuellen Paket gefunden.
- **Folgerung**: ausdrücklich benannte Bewertung aus diesen Befunden.
- **Offen**: mit den verfügbaren Belegen nicht entschieden; insbesondere keine Gleichsetzung
  von Konfigurationsartefakten mit angebotenen Funktionen.

Installation: `C:\Users\miche\AppData\Local\Programs\U.GG`.
Primärquelle ist `resources/app.asar`, nicht die ältere vorhandene Extraktion
`resources/app_extracted` mit abweichender Verzeichnisstruktur.

| Quelle | Identifikation |
|---|---|
| ASAR | SHA-256 `41d38a1ccfa375141b8b0e0babf4e589fad44e9fa0298c444db48cf3ecc55be4` |
| `build/electron/536.js` im ASAR | LoL-Code; SHA-256 `bb859ac89335cabdf94427e5719b9b0afd777ef6d3d8579fe16aae3f5c3a93e4` |
| `build/electron/main.js` im ASAR | Electron-Infrastruktur; SHA-256 `ca4964e3c9792f82b40d3593c827ae2b79ca5a03dac5832bbc5da64f717e425b` |
| `build/electron/overlay-preload.js` im ASAR | IPC-Bridge; SHA-256 `6b8c06826383f2777f6874143ba11ab7ffe0e5f82183006eb21374e8d960a811` |
| Native LoL-Bibliothek | `resources/app.asar.unpacked/node_modules/@ugitgud/lol-game-module/dist/UGG_LOL_API_32.node` |
| UI-Nachweise U1–U6 | `ugg-overlay-general.png`, `ugg-quick-stats.png`, `ugg-skill-order.png`, `ugg-item-build.png`, `ugg-jungle-timers.png`, `ugg-gold-diff.png`; lokaler Ordner `C:\Users\miche\Documents\Companion-Overlay-Research-2026-10-10` |

Die JavaScript-Fundstellen unten sind nullbasierte **Zeichenoffsets im unveränderten Text**;
native Fundstellen sind Byteoffsets. `L` bezeichnet `build/electron/536.js`, `M` bezeichnet
`build/electron/main.js`. Rohbilder und extrahierter Fremdcode liegen außerhalb des Repositories.
Temporäre Textkopien für den Review: System-Temp `ugg-overlay-research-31_g43yz/build/electron/`;
nach dem Review bereinigt. Archivpfad, Hash und Fundstelle bleiben die Quellenidentität.

Das Overlay-Frontend wird getrennt geladen: `OverlayManager.frontendTargetURL` verweist auf
`https://static.bigbrain.gg/apps/lol` (L:110510); der allgemeine Frontendhost ist
`https://static.bigbrain.gg/app` (M:3134602). Diese Ressourcen wurden nicht heruntergeladen.
Dadurch sind insbesondere UI-Inhalte, Empfehlungsquellen und Berechnungsformeln lokal nur
teilweise nachvollziehbar.

## Gemeinsames Untersuchungsprotokoll

Anbieter aller Datensätze ist U.GG; Kategorie ist In-Game-Overlay beziehungsweise dessen
Konfiguration. Der **Companion-Status je Funktion** steht in der
[gemeinsamen Matrix](feature-matrix.md), gestützt auf [companion-audit.md](companion-audit.md). Aufwand und Qualität unten sind technische
Einschätzungen, keine nachgewiesenen Implementierungskosten oder Ergebnisse eines Spieltests.

Für alle Funktionen gilt: Eine konkrete Zuordnung sämtlicher Overlays zu Ranked, Normal, ARAM,
Arena oder Mayhem ist offen, sofern nicht ausdrücklich anders angegeben. Der lokale Modusparser
allein belegt diese Featurefreigabe nicht. Ohne Partie wurden weder tatsächliche Positionen,
Lesbarkeit, Klickverhalten, Transparenz, fehlende Daten noch Zustandswechsel im Spiel beobachtet.
Aktualisierung und Datenquellen beziehen sich auf die unten belegte gemeinsame Infrastruktur;
der genaue Bedarf einzelner Remote-Frontend-Komponenten bleibt offen.

**UI U1–U6:** Die vollständig durchgesehenen Overlay-Settings bieten Quick Stats, Skill Order, Item Build, Jungle Timers
und Gold Diff mit eigenen Schaltern. Die allgemeine Seite zeigt einen globalen Display-Schalter,
`Tab`/`Always`, Tab-Hotkey `Tab`, Settings-Hotkey `Ctrl+O`, Rank Comparison mit aktuell angezeigtem
`Emerald`, Role Comparison mit aktuell angezeigtem `Mid` und Overlaygrößen
**80 %, 90 %, 100 %, 125 %, 150 %, 200 %**. Das sind beobachtete Einstellungen; weitere Rank-/Role-
Auswahlwerte und ihre Berechnung sind offen. Quick Stats, Skill Order, Item Build und Jungle
Timers bieten ebenfalls Tab/Always; Gold Diff bietet dagegen **Hide/Tab, kein Always**. Diese
aktuelle UI weicht vom lokalen `dispGoldDiff:always`-Default ab. Aus dem Paketdefault darf daher
keine aktuell angebotene Always-Option für Gold Diff abgeleitet werden. Es wurde keine Einstellung verändert.

**Paketstandards, keine ausgelesenen Nutzerwerte:** `ce` (L:16888) ist die aktive Defaultquelle
(`It.config`, L:42074). Separate Toggles ergänzen die Sichtbarkeitswerte `always`, `hold`, `never`.
Eine ältere `tab`-Konfiguration wird nach `hold` migriert. Globale `overlaySize` sowie getrennte
Zoomwerte für Skill-Markierung, moderne Skillkarte und Jungle-Timer sind vorhanden. Die Migration
zielt auf Schema 1.12, während der aktive Defaultblock noch `version:1.11` trägt; die praktische
Auswirkung ist offen.

| Hotkey-Aktion | Paketstandard | In Settings bestätigt |
|---|---|---|
| Hold-Anzeige | Tab | U1 |
| Quick Stats | Ctrl+U | U2 |
| Item Build | Ctrl+K | U4 |
| InGameMenu | Ctrl+X | Nein; genaue Toggle-Semantik offen |
| Skill Order | Ctrl+L | U3 |
| Overlay Settings | Ctrl+O | U1 |
| Jungle Timers | Ctrl+J | U5 |
| Jungle Timers Debug | Ctrl+Shift+J | Nein; Entwicklerartefakt |
| Enemy CDs | Ctrl+N | Nein; nur statische Artefakte |
| Gold Difference | Ctrl+G | U6 |

## Featureinventar

| Identität und Zweck | Modus und Trigger | Darstellung und Interaktion | Konfiguration | Daten, Quelle und Aktualisierung | Aufwand, Qualität und Evidenz |
|---|---|---|---|---|---|
| **Quick Stats**: eigene Leistung während der Partie einordnen. UI + statisch. | Keine vollständige Modusfreigabe belegt. UI Tab/Always, Ctrl+U; Paketstandard always; native Partieverbindung. | Fenster `game-stats`; Basiskarte 184×163 × `overlaySize`, rechts unter dem erkannten FPS-Element; grundsätzlich verschiebbar. | `toggleOverlay`, `dispOverlay`; Einzel-Toggles Gold/min, CS/min, Kill Participation, Vision/min, Level in UI bestätigt; Paketstandard alle an. | Native Snapshot-Felder für Gold, CS, Vision, Level und persönliche/Team-KDA; ergänzende LCD-/LCU-Ereignisse verfügbar. Laut UI minutengenauer Vergleich nach Modus und Spieldauer; Formel und Datensatz offen. | Aufwand mittel bei gesicherter Datenbasis. Auswahl reduziert Informationsdichte; Lesbarkeit und Benchmarkqualität ungetestet. L:16888, `setupOverlayGameStats` L:96019, `processNativeApi` L:52914; U2. |
| **Rank Comparison**: Leistungswerte gegen gewählten Rang vergleichen. UI. | Bestandteil allgemeiner Overlay-Settings; Live-Stats-Benchmarking laut UI-Beschreibung. Genaue Feature-/Moduswirkung offen. | Auswahlfeld, aktuell Emerald. Darstellung des Vergleichs im Spiel unbekannt. | Weitere Ränge und Auswahlregeln noch nicht erfasst. | Laut UI werden Vergleichsdaten aus gewähltem Rang bezogen; Quelle, Patchbindung, Stichprobe und Formel unbekannt. | Aufwand hoch ohne belastbaren Vergleichsdatensatz; kein Qualitätsurteil zu Werten möglich. U1. |
| **Role Comparison**: Vergleichsdaten auf gewählte Rolle beziehen. UI. | Allgemeine Overlay-Settings; genaue Modus-/Featurewirkung offen. | Auswahlfeld, aktuell Mid. Darstellung im Spiel unbekannt. | Weitere Rollen und Wechselverhalten noch nicht erfasst. | Laut UI Vergleichsdaten aus gewählter Rolle; Quelle und Berechnung unbekannt. | Aufwand mittel bis hoch abhängig von Datensatz; Fehlzuordnung muss separat geprüft werden. U1. |
| **Item Build**: Build-Empfehlungen in der Partie nachschlagen. UI + statisch. | UI Tab/Always, Ctrl+K; Standard hold über Tab; Arena erhält ausdrücklich eine höhere Karte. Sonstige Modusfreigabe offen. | `build-order`, 126×384 × `overlaySize`, in Arena 126×444; vertikal zentriert, verschiebbar. UI-Beispiel zeigt Starting Items und Core Items, kein Beleg einer laufenden Partie. | `toggleBuild`, `dispBuild`; zusätzlich `disableBuild` im Defaultblock. | Snapshot enthält Champion, Inventar und Modus. Laut UI Empfehlungen nach Modus/Live-Benchmarks; Lieferant, Buildwechsel und Einkaufserkennung unbekannt; gemeinsame Snapshot-/LCD-Updates. | Aufwand mittel; kompakte Karte und Arena-Anpassung belegt, tatsächlicher Inhalt ungetestet. `setupOverlayBuildOrder` L:96903; L:16888; U4. |
| **Skill Order: moderne Karte**: Skillreihenfolge darstellen. UI + statisch getrennte Variante. | UI Tab/Always, Ctrl+L; Standard always; vollständige Modusfreigabe offen. | `modern-skill-order`, nominal 172×85, aus Ability-HUD-Breite skaliert; verschiebbar. Die Settings zeigen eine Skillreihenfolge als Vorschau. | UI-Schalter Display Skill Order; `toggleSkillOrder`, `dispModernSkillOrder`, `modernSkillOverlayZoom`; zusätzlich `disableSkillOrder`. | Native Skilllevel und ungenutzte Skillpunkte; laut UI modusspezifische Live-Benchmarks, genaue Quelle/Reihenfolge unbekannt; native Snapshots. | Aufwand mittel mit zulässigen Daten. Getrennter Schalter und HUD-Anpassung belegt; Partieverhalten ungetestet. `setupOverlayModernSkillOrder` L:98432; U3. |
| **Skill Order: blaue Markierung**: nächsten Skill direkt am HUD markieren. UI + statisch. | Standard an/always; kein eigener separater Default-Hotkey für die blaue Variante. Exakte Anzeige bei Skillpunktvergabe offen. | `skill-order`, 128×128; Zoom `ability0.w / scaleFactor / 32`. Ein Frontend-Event verschiebt das Overlay zum Skill; es automatisiert in der gelesenen Behandlung keine Spieleingabe. | Separater UI-Schalter Display Blue Skill Hover; `toggleBlueSkillOverlay`, `dispSkillOrder`, `skillOrderOverlayZoom`; Hold-Verarbeitung in dieser Setupfunktion aus. | Native Ability-Geometrie, Skilllevel, ungenutzte Punkte. Empfehlungslogik unbekannt. | Aufwand hoch bei exakter HUD-Verankerung ohne native Spielinspektion; U.GGs native Methode ist für Companion ungeeignet. `setupOverlaySkillOrder` L:97695; `onOverlayEvent` L:116271; U3. |
| **Jungle Timers**: Camp-Respawns auf der Minimap verfolgen. UI + statisch. | UI Tab/Always, Ctrl+J; Standard an/always. Konkrete Campauswahl, ARAM-/Arena-/Mayhem-Freigabe unbekannt. | `jungle-timers` folgt Minimapposition/-größe; nicht verschiebbar. Zoom `minimap.w / scaleFactor / 570`. | UI Small/Med/Large und Custom Text Size, aktuell 12; freie Eingabegrenzen nicht getestet. `toggleJungleTimers`, `dispJungleTimers`, `jungleTimersOverlayZoom`; Paket-Fontwerte 12/16/20 px; `jungleTimersDisableDisplay`. | Native Strings `monsterCamps`, `campRespawns`, `campNumber`, sichtbare/verdeckte Respawn-Anzeigen. Formel, Sichtbarkeitsregeln und konkrete Timerdaten unbekannt; nativer Datenpfad. | Aufwand hoch bei fehlender zulässiger Quelle. Minimap-Anker und Schriftwahl belegt, Genauigkeit ungetestet. `setupOverlayJungleTimers` L:100315; native Bytes 748392, 748424, 759392, 759439, 759584; U5. |
| **Lane Gold Difference**: Inventarwertunterschied je Scoreboard-Zeile und als Teamsumme darstellen. UI + statisch. | UI **Hide/Tab**, Ctrl+G; kein Always angeboten. Paketdefault abweichend an/always. Scoreboard-Größenbehandlung steigt für Arena aus; daraus folgt keine belegte vollständige Arena-Deaktivierung. | `gold-diff` folgt Scoreboardgeometrie einschließlich Zusatzhöhe für Feats-Bereich; nicht verschiebbar. UI beschreibt Lanevergleiche in derselben Scoreboard-Zeile und Team-GD darunter. | UI Display Lane GDs, When to Display Hide/Tab, Toggle-Hotkey; `toggleGoldDiff`, `dispGoldDiff`. | UI definiert den Vergleich ausdrücklich als realisierten Wert im Champion-Inventar. Native Scoreboard-Elemente/Snapshot und LCD verfügbar; genaue Itembewertung, Upgrades und Berechnungsformel bleiben offen. | Aufwand mittel für einen zulässigen Inventarwertvergleich, hoch für exakte Scoreboardintegration. Verständliche Wertdefinition im UI; tatsächliche Werte/Sortierung ungetestet. `setupOverlayGoldDiff` L:101261; `onApiProcessedForOverlays` L:115265; U6. |
| **In-Game Settings**: Einstellungen während der Partie erreichen. Statisch; Hotkey in UI belegt. | Ctrl+O; Toggle standardmäßig aus, Sichtbarkeitswert always. Tatsächlicher Öffnungsablauf nicht getestet. | `overlay-settings`, 648×460, horizontal/vertikal zentriert, nicht verschiebbar. | `toggleOverlaySettings`, `dispOverlaySettings`; genauer Fensterinhalt unbekannt. | Persistierte Settings/IPC, ereignisbasierte Verteilung; kein eigener Spielwert erforderlich. | Aufwand niedrig bis mittel. Fester Dialog vermeidet Positionsdrift; Fokus-/Klickverhalten offen. `setupOverlayOverlaySettings` L:99677; U1. |
| **Globale Anzeige, Größe und Hotkeys**: Overlays gemeinsam kontrollieren. UI + statisch. | Global standardmäßig an; Tab halten, InGameMenu Ctrl+X. Ctrl+X als tatsächlichen globalen Ein-/Aus-Schalter erst im Verhalten bestätigen. | U1: globaler Schalter, Tab/Always und sechs Größenstufen. Positionsreset, Transparenzoption und Hotkey-Konfliktprüfung noch offen. | `dispInGameOverlays`, `overlaySize`, Hotkeymap; UI-Werte siehe oben. Individuelle Toggles bleiben getrennt. | Konfigurationsereignisse; beim Spielprozessstart hängt Verbindung des nativen Listeners am globalen Schalter. Laufendes Stoppen/Neustarten durch späteren Toggle nicht belegt. | Aufwand niedrig bis mittel. Getrennte Aktivierung/Sichtbarkeit ist nachvollziehbar; vollständige Abschaltung und Wiederaktivierung ungetestet. L:16888, `registerHotkeys` L:108964, `handleDisplayOverlaysChange` L:109603, Prozessstart um L:137000; U1. |
| **Enemy CDs / Spell Tracker**: gegnerische Cooldowns verfolgen. Nur statische Artefakte. | Standard an/hold, Ctrl+N. In sämtlichen durchgesehenen Overlay-Settings keine eigene Kategorie; Verfügbarkeit und Modusfreigabe offen. | Kein separat registriertes Fenster. Integration in andere Karte, verstecktes Feature oder Altbestand unentschieden. | Formate seconds/minutesSeconds/gameTime; Timer-Löschen per MMB standardmäßig an, RMB aus. | Cooldownquelle, Startsignal und Korrektur unbekannt; aus der Konfiguration folgt kein automatisches Tracking. | Aufwand hoch beziehungsweise datenabhängig. Ohne UI-/Live-Beleg keine Produktbewertung. Feature-Enums ab L:15900, Defaults L:16888, Debug-IPC `debug-event-spell-tracker`; U1–U6. |

Entwicklerartefakte werden nicht als angebotene Produktfunktionen gezählt: Jungle Timers Debug
(Ctrl+Shift+J, standardmäßig aus; Grid, Anzeige und Zeitdarstellung), Debug-Overlays, API-Dumps und
Overlay-DevTools sind im Paket vorhanden. Der native String `inhibitors` (Byte 759280) belegt ein
Datenfeld, kein eigenes Inhibitor-Timer-Feature. Es ist kein Augment- oder Loadscreen-Fenster in
der aktuellen LoL-Registrierung enthalten. Daraus wird keine sichere Aussage über das getrennt
geladene Frontend oder nicht beobachtete Produktbereiche abgeleitet.

## Architektur, Quellen und Lifecycle

LoL registriert sieben Fenster: `build-order`, `game-stats`, `gold-diff`, `jungle-timers`,
`modern-skill-order`, `overlay-settings`, `skill-order` (`Dt`, L:42390 ff.). Die App setzt
`manualRendering:true`. Damit wird der allgemeine Renderhook-Zweig aus `main.js` übersprungen;
LoL besitzt eine eigene native Ansteuerung.

Transparente, rahmenlose Offscreen-BrowserWindows erzeugen Bitmaps. LoLs Konfiguration setzt
`alwaysOnTop:true`, `resizable:false`, `skipTaskbar:true`, anfangs versteckt. Der Paint-Callback
übergibt Bitmap, Dirty-Rect und virtuelle Position an die native Bibliothek
(`configureOffscreenOverlay`, L:111170; `processPaintEvent`, L:47838). Eingabe- und Fokusregeln
sind implementiert, aber Click-through und Fokusverhalten wurden im Spiel nicht bestätigt.

| Datenpfad | Nachweis und Einordnung |
|---|---|
| Live Client Data | GET `https://127.0.0.1:2999/liveclientdata/allgamedata`; `fetchLCD` L:4689, Initialisierung im Ready-Handler L:126275 ff. Für Companion grundsätzlich geeignete Quelle. |
| LCU | WSS `OnJsonApiEvent`, Gameflow, Champion Select, Summoner, Region/Locale und End-of-Game-/LP-Endpunkte; `bindDefaultHandlers` L:3428. Der allgemeine Request-IPC kann weitere Methoden weiterreichen; die Untersuchung hat keine Anfrage gestellt. |
| Native Snapshot | `processNativeApi` L:52914 mappt Gold, Vision, Skillpunkte/-level, Inventar, Team-KDA, Spielzeit und Spiel-UI-Geometrie. Diese Werte nicht pauschal LCD zuschreiben. |
| Native Hooks | `acquireApiForTarget` L:45972, `installWndProcHook` L:48287, `installDxHook` L:48716 und Listener L:80322. Die Binärdatei enthält zusätzlich ReadProcessMemory-/WriteProcessMemory-Import- und Diagnosenamen, Bytes 1440582/1440686 und 755929/766392 ff. Das sind statische Belege, keine Beobachtung eines konkreten Laufzeitaufrufs. |
| Offsetdaten | Versionsgebundene Remote-Offsetdatei anhand League-Exe-MD5; Datei-/Remote-Watcher. Wartungsabhängigkeit belegt, kein Request ausgeführt. |
| Empfehlungen/Benchmarks | Teilweise im getrennten Frontend; Datenlieferant, Berechnung, Stichprobengröße und Patchbindung offen. U1 belegt angebotene Rang-/Rollenwahl. |

**Companion-Grenze:** U.GGs native Hooks, Prozesszugriff, versionsgebundene Offsets und Spiel-UI-
Inspektion dürfen nicht übernommen werden. Vergleichbare Bedienung braucht eine eigenständige
Implementierung mit zulässigen Daten. Eine punktgenaue Verankerung darf nicht durch Vermutungen
über nicht verfügbare Spielzustände ersetzt werden.

Der Prozessmonitor verfolgt `League of Legends.exe`, `LeagueClient.exe` und `LeagueClientUx.exe`.
Der native Listener benötigt passende Offsetdaten. Ein neuer Spielzustand wird erst angenommen,
wenn Viewport/Snapshot vorliegen und das FPS-UI-Element gültig ist. `onNewGame` (L:92595) setzt
Geometrie-Caches/Zoomwerte zurück und richtet Fenster ein. Fokusverlust beendet Drag und speichert
Positionen; Fokusgewinn invalidiert Inhalte. Prozessende trennt native und LCD-Verbindungen und
leert LCD-Zustand; App-Ende räumt Listener, Watcher und Fenster auf (L:138793 ff.).

Positionen werden je Overlay mit Koordinaten, Viewportgröße, DPI-Faktor und normalisierten
Randankern gespeichert. Größen-/Viewportwechsel restaurieren und begrenzen sie
(`saveOverlay` L:103359; `restoreOverlayVirtualBounds` L:104888; `validateOverlayVirtualBounds`
L:105546). Scoreboard-, Minimap- und Ability-Geometrie können eigene Resets auslösen. Mehrere
Displays werden erfasst; die LoL-Berechnung verwendet wiederholt den primären DPI-Faktor.
Gemischtes DPI, Zweitmonitor, Borderless, exklusives Fullscreen und Alt-Tab bleiben ungetestet.

Der Parser unterscheidet ARAM, Nexus Blitz, Arena/CHERRY, Swarm/STRAWBERRY, Swiftplay, Brawl,
ARAM Mayhem/KIWI und KIWI_JADE, Classic/JADE sowie TFT und URF-/ARURF-Fälle (L:52914 ff.).
Das ist Moduserkennung und kein Beleg dafür, dass jede Karte in jedem Modus sinnvoll arbeitet.

## Aktualisierung und Ressourcen

| Mechanismus | Statischer Wert | Fundstelle / Grenze |
|---|---:|---|
| LCD-Verbindungsprüfung | 100 ms | `connectLCD`, L:2672 |
| LCD-Poll nach Verbindung | 200 ms Standard | L:2672; Requestdauer nicht gemessen |
| Nativer Listener | 15 ms Tick | Prozessstart L:138123; asynchroner Interval-Callback |
| Native Snapshot-Anforderung | 250 ms Schwellwert | L:81011/L:138123; Akkumulation in 15-ms-Schritten, nominal 255 ms |
| Remote-Datei-Watcher | 60 s Standard | `init`, L:72994 |
| Dropped-Frame-Watchdog | 5 s | L:109776; Invalidierung bei längerem Frameverlust beziehungsweise >15 s ohne Render |
| Native Bitmap-Sichtbarkeit | 25 ms Retry | `updateVisibility`, L:125659; Aufrufpfad außerhalb dieser Methode lokal nicht belegt |
| App-Updatecheck | 60 s | M:3087226; kein Overlay-Datenpoll |
| Telemetrie-Heartbeat | 30 min | M:3081783; kein Overlay-Datenpoll |

Eine Option `frameRate:20` wird in LoLs Offscreen-Konfiguration gesetzt. Der gelesene
`setWindowOptions`-Setter aktualisiert aber nur Optionen/Bounds; er ruft nicht
`webContents.setFrameRate` auf. Die allgemeine Klasse hat separat `frameRate=60` und explizite
Framerateaufrufe in einem anderen Renderwindow-Pfad. **Eine reale Renderfrequenz von 20 FPS ist
daher nicht bestätigt** (L:111170; M:3066723, `setWindowOptions` M:3067549).

Passive Stichprobe am 10.10.2026, 13:25:17 +02:00, über 5,021 s: **8 U.GG-Prozesse**, summierter
Working Set **823,88 MiB**, summierter Private Memory **490,33 MiB**, CPU-Zunahme insgesamt
**0,031 CPU-Sekunden**, 16 logische Prozessoren. Shared Pages können im summierten Working Set
mehrfach enthalten sein. Das ist keine Messung einer Spielpartie, kein Leak-Nachweis und kein
Beleg für Ressourcenverbrauch bei deaktivierten Overlays.

## Offene Prüfung und eigenständige Umsetzung

Ausstehend sind tatsächliche Karteninhalte und Zustandswechsel im Spiel, weitere Rank-/Role-
Auswahlwerte und Benchmarkformeln, Enemy-CD-Verfügbarkeit, Timerdaten/Modusgrenzen, Skillpunkt-
Trigger, globale Abschaltung/Reaktivierung und DPI-/Fullscreen-Verhalten. Bilder der bisherigen
UI-Beobachtung liegen im oben genannten lokalen Forschungsordner samt `screenshots.json`.

Übertragbare Konzepte sind getrennte Aktivierung und Hold-/Always-Anzeige, passende Skalierung
je Kartentyp, Positionsrestaurierung und ein kompakter Einstellungszugang. Diese Einschätzung ist
auf die Einstellungen begrenzt; die gemeinsame Matrix und der Maßnahmenplan enthalten den
Companion-Abgleich. An U.GG wurden keine Programmänderungen vorgenommen.

Werkzeuge: PowerShell, `rg`, eigene Python-ASAR-Leselogik, statische Binärstrings, öffentliche
Prozesszähler und Sichtprüfung des aktuellen Screenshots. Methodik: `reverse-engineering`-Skill
mit Electron-/ASAR-Referenz, ausschließlich statische Verfahren; keine invasiven Methoden,
keine Zugangsdaten-/Browserprofilanalyse und keine Abfrage privater Fremdsysteme.
