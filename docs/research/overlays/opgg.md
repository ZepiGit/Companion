# OP.GG: In-Game-Overlays

Stand: 10. Oktober 2026. Untersucht wurde die lokale Windows-Installation unter
`C:\Users\miche\AppData\Local\Programs\OP.GG`.

Die sichtbare Einstellungsseite bietet zwölf LoL-Overlayfunktionen im älteren Modus. Das lokale
Paket enthält zusätzlich einen neueren Stratum-Renderer mit fünf eigenen LoL-Features sowie
AI-, Untertitel- und Debugfunktionen. Für Mayhem ist ein Augment-Overlay belegt; eine zuverlässige
Erkennung des tatsächlich geöffneten Auswahlfensters ist nicht belegt. Arena und Mayhem dürfen
deshalb weder bei Daten noch bei Sichtbarkeit gleichgesetzt werden.

## Umfang und Beleggrenzen

- **UI:** Die Karten des älteren Modus wurden außerhalb einer Partie vollständig fotografiert.
  `opgg-overlays-2.png` zeigt die Map-/Statistikkarten; `opgg-overlays-3.png` die Informationskarten
  sowie Debugschalter und Monitorinformationen. Rohbilder liegen außerhalb des Repositorys.
- **Statisch:** Aktuelles ASAR-Archiv, Paketmetadaten, JavaScript, HTML und gewöhnlich
  gzip-komprimierte Textressourcen wurden gelesen. Fremdcode wurde nicht ausgeführt.
- **Nicht getestet:** Keine Partie, keine Einstellung geändert, kein Hotkey ausprobiert und kein
  Wechsel zum erweiterten Overlay aktiviert. Performance, Vollbild, Reconnect und tatsächliche
  In-Game-Darstellung bleiben ohne Live-Nachweis.
- **Laufzeitgrenze:** Beide Provider laden ihre Overlayseite per `loadURL` von einer aufgelösten
  Produktionsadresse. Lokale Renderer belegen enthaltene Implementierungen, aber nicht die
  Identität mit der aktuell vom Server ausgelieferten Seite. Sichtbare Karten und lokale
  Implementierung sind getrennte Belege.
- Es wurden keine privaten API-Abfragen, Prozessinjektionen, Speicherzugriffe oder Änderungen
  an OP.GG beziehungsweise League vorgenommen. Proprietärer Code und Grafiken wurden nicht
  ins Repository übernommen.

| Merkmal | Befund |
|---|---|
| Paket | `opgg-electron-app`, Version `3.1.4`, `version_prerelease` = `1` |
| Electron | `39.8.13` laut Paketmetadaten |
| Archiv | `resources\app.asar`, 203.588.908 Bytes |
| SHA-256 | `ea7f2377cb01558bbf76e51959211e36c3a57afc937b4a43cf70f821f3d462d5` |
| Einstieg | `assets/main/main.js` |
| UI | React 18, Redux, styled-components/Emotion |
| Native Abhängigkeiten | `electron-overlay`, `stratum-rs-overlay`, `rust-process`; Overwolf-Paket `gep` |
| Werkzeuge | PowerShell, Python-Standardbibliothek für ASAR/gzip, `rg` |
| Methodik | Statische Electron-/ASAR-Analyse; keine Debugger, Hooks oder Binärausführung |

## Featureprotokoll

Anbieter aller Datensätze ist OP.GG. **UI** bezeichnet fotografierte Einstellungen, **S** einen
statischen Codebefund. Keine Tabellenzeile behauptet einen erfolgreichen Spieltest. Die
Modusbezeichnungen Ranked/ARAM entsprechen den UI-Tags; präzisere Filter aus dem Code stehen
zusätzlich dabei. Gemeinsame Positionierung, Transparenz und Interaktion sind im nächsten
Abschnitt beschrieben. Der Companion-Status wird im [Companion-Audit](companion-audit.md)
bewertet und ist hier nicht aus Projektbeschreibungen abgeleitet.

| ID / Kategorie | Funktion und Zweck | Modi | Trigger und Darstellung | Konfiguration / Interaktion | Beleg |
|---|---|---|---|---|---|
| F01 · Karte | Jungle-Timer: Respawnzeiten an Camps | UI: Ranked. S: `CLASSIC`, `PRACTICETOOL`, `SWIFTPLAY` | Minimap-Countdowns aus Campzustand und Zeitberechnung; Buffs, kleine Camps, Scuttle, Dragon und Atakan im lokalen Katalog | Eigener Toggle; folgt Minimap-Skalierung und -Seite | UI, E03, E04 |
| F02 · Karte | Jungle-Route: Reihenfolge für den ersten Clear | UI: Ranked; S: Rift-Modi | Camp-Icons neben Minimap, absolvierte Camps markiert; nur bis Spielzeit 240 s | Eigener Toggle; Route für eigenen Jungler nach Champion und Teamseite | UI, E05 |
| F03 · Karte | Inhibitor-Timer: Wiederkehr zerstörter Gebäude | UI: Ranked + ARAM; S: Rift und `ARAM`/`KIWI` | Countdown nach `InhibKilled`; zusätzlich Nexus-Turm-Countdowns nach `TurretKilled` | Eigener Toggle; Minimap-Flip/-Skalierung | UI, E06 |
| F04 · Karte | ARAM-Heilrelikt-Timer: nächste Reliktverfügbarkeit | UI: ARAM; S: `ARAM`/`KIWI` | Vier Minimap-Timer über GEP-Campzustände | Eigener Toggle; Minimap-Seite/-Skalierung | UI, E04 |
| F05 · Statistik | Verstärkungs-Tier: drei angebotene Augments bewerten | UI: ARAM; S: ausschließlich `KIWI` | Drei Karten mit Name, Icon, Tier und qualitativer Bewertung; Stratum markiert besten Kandidaten | Eigener Toggle; Karten ohne Mausinteraktion; genaue Sichtbarkeitsgrenzen unten | UI, E07–E09 |
| F06 · Statistik | Live-Stats: eigene Farm-/Goldentwicklung vergleichen | UI: Ranked; S: Rift | CS/min und Gold/min gegenüber gewähltem Rang/Rolle | Tier und Position im Overlay auswählbar; Panelposition | UI, E10 |
| F07 · Statistik | Skill-Empfehlungen: nächsten Skillpunkt zuordnen | UI: Ranked + ARAM; S: mehrere Nicht-TFT-Modi einschließlich Arena, mit Ausschlüssen | Q/W/E/R-Markierung bei ungenutztem Skillpunkt und vorhandener Skillfolge | Eigener Toggle; HUD-Skalierung berücksichtigt; diese Komponente löst keine Skill-Eingabe aus | UI, E11 |
| F08 · Statistik | Item-Builds: empfohlene Itemfolge | UI: Ranked + ARAM; Stratum schließt Arena/Swarm aus | Kleines Buildpanel; neue Variante kompakt oder erweitert | Eigener Toggle, Panelposition; Stratum-Aufrufer deaktiviert freies Resize | UI, E12 |
| F09 · Information | Gold- & Itemvergleich: ausgerüsteten Itemwert gegenüberstellen | UI: Ranked + ARAM; Stratum schließt Arena/Swarm aus | Teamwerte und individuelle Gegenüberstellung; berechnet Itempreise × Anzahl | Eigener Toggle; Stratum kompakt/erweitert | UI, E13 |
| F10 · Information | Ladebildschirm: Teilnehmer vor Spielbeginn einschätzen | UI: Ranked + ARAM; Legacyfilter schließt Arena aus | Ladephase: Spieler-/Rang-/Championdaten sowie jüngste Spiele mit KDA, W/L und Winrate; Leerzustände vorhanden | Eigener Toggle; tatsächlicher Ladezustandswechsel nicht live geprüft | UI, E14 |
| F11 · Information | Heilitem-Tracker: gegnerische Heilung und eigene Antiheilung einordnen | UI: Ranked + ARAM | Anzahl gegnerischer Heilchampions/-items und eigener Antiheilungsitems; relevante Champion-/Itemicons | Eigener Toggle; gemeinsame Paneldarstellung | UI, E15 |
| F12 · Information | Wardzahl: Control-Ward-Inventar und Benutzungen verfolgen | UI: Ranked; S: eigenes Rift-Team | Inventarzahl für Item `2055`; Benutzungen aus Rückgängen geschätzt; bei bestimmten Supportitems nicht trackbar | Eigener Toggle; unbekannter Zustand wird markiert | UI, E16 |
| F13 · Assistenz | AI: kontextbezogene Hinweise und geplante Panels | S: Legacyfilter für Rift/ARAM | Renderer empfängt Benachrichtigungen/geplante Panels; AI-Modul enthält Objective-, Flash- und Lane-ETA-Karten | Registry-/Kartenfunktion; praktische Erreichbarkeit der einzelnen Unterfunktionen ungetestet | S, E17 |
| F14 · Assistenz | AI-Untertitel: Assistenztext im Spiel | S: Legacy | Eigenes Panel zentriert nahe unterem Bildschirmrand | Registry-Schlüssel `ai-caption`, Standard aus; keine eigene Hauptkarte im untersuchten Kategoriencode | S, E02, E17 |
| F15 · Diagnose | Debug-Modus: Overlayzustand prüfen | S: Legacy | Debugdaten-Overlay | Unten in Einstellungen; Standard aus; daneben Monitorinformationen kopieren | UI, E02, E18 |

### Daten, Aktualisierung und Aufwand

Die Aufwandsangaben sind Einschätzungen für eine eigenständige Umsetzung; sie schließen keine
Zusage ein, dass Companion dieselben Quellen zulässig und zuverlässig nutzen kann.

| ID | Benötigte Daten / nachgewiesene Quelle | Aktualisierung | Qualität / Grenze | Aufwand |
|---|---|---|---|---|
| F01/F04 | GEP `jungle_camps`, Spielzeit, teilweise Live-Events | GEP-Ereignisse; sichtbare Restzeit im Sekundentakt | Lokale Respawn-/Spawnkonstanten; aktuelle Spielregeln nicht live verifiziert. Gleichwertige Companion-Quelle offen | Hoch: Datenabhängigkeit |
| F02 | Eigener Jungler, Champion, Teamseite; OP.GG-Routenaggregat | Abruf bei erkanntem Jungler, Campfortschritt ereignisbasiert | Enger zeitlicher Fokus; API-Vertrag nicht geprüft | Mittel bis hoch |
| F03 | Live Client Data `eventdata`, Gebäudename und Modus | Live-Poll, danach Countdown im Sekundentakt | Nachvollziehbarer Eventbezug; feste Zeiten brauchen Patchprüfung | Mittel |
| F05 | GEP-Augmentangebot/-wahl; OP.GG-Metadaten und championbezogene Tiers | Angebot/Wahl ereignisbasiert, Statistikabruf bei Champion-/Moduswechsel | Katalogvalidierung vorhanden; kein belegter Auswahlfensterstatus | Hoch: Datenabhängigkeit |
| F06 | Eigene Live-Daten, Scores, Rang-/Rollenbenchmark | Live-Poll; Scores ungefähr alle 60 s | CS-/Goldentwicklung enthält Heuristiken; kein exakter vollständiger Goldverlauf | Mittel |
| F07/F08 | Skillfolge/Buildempfehlung aus OP.GG-Championdaten; aktive Fähigkeiten/Level | Empfehlungen bei Spiel-/Championzustand; Live-Updates | Braucht Daten und passende Moduszuordnung; Skill-Reihenfolge kann für einzelne Champions ausgeschlossen sein | Niedrig bis mittel |
| F09 | Live-Spielerliste/Inventare; Itemmetadaten `gold.total` | Mit Spielerliste und Metadaten | Itemwert ist kein Gesamtgold. Neue Gegenüberstellung paart Teilnehmer nach Listenindex; kein Nachweis rollenrichtiger Matchups | Niedrig bis mittel |
| F10 | Lade-/Gameflowzustand, Spieler-/Profil-/Championstatistiken | Session-/Ladezustand | Inhalt und Leerzustände vorhanden; reale Ladephase nicht geprüft | Mittel |
| F11 | Live-Inventare, Championmetadaten, feste Heil-/Antiheilungslisten | Mit Live-Spielerliste | Kein Heiltrank-Verbrauchszähler; feste Kategorien brauchen Patchpflege | Niedrig bis mittel |
| F12 | Eigene Teamzuordnung und Live-Inventare | Mit Live-Spielerliste | Inventarverlust ist nur eine Benutzungsheuristik; keine bestätigte Zahl aller platzierten Wards | Mittel |
| F13/F14 | AI-/Voice-/Scheduler-Nachrichten und Spielkontext | Nachrichten/Events, teils Countdown | Render-Unterstützung belegt; aktuelle Bedienbarkeit und Herkunft einzelner Schätzwerte nicht vollständig untersucht | Hoch |
| F15 | Overlay-/Monitorzustand | Zustandsbezogen | Diagnosefunktion; kein spielerischer Mehrwert | Niedrig |

Weitere Codebestände: `spell-check`, `swarm-builds` und AI-geplante Minimap-Panels wie
`ward-location` werden im Legacy-LoL-Code referenziert. `spell-check` und `swarm-builds` fehlen
im aktuellen zentralen LoL-Katalog; ein aktives `spell-check`-Panel ist in den untersuchten
Render-Aufrufen nicht nachgewiesen. Diese Bestände zählen nicht als bestätigte aktuelle
Einstellungsfeatures.

## Gemeinsame Einstellungen und Bedienung

Die ältere Variante speichert Features in `overlaySettings`, beispielsweise
`lol-goldCompare`. Der zentrale Katalog initialisiert alle LoL-Schlüssel außer `ai-caption`
und `debug-mode` mit an. Das sind **Code-Defaults, keine ausgelesenen Nutzereinstellungen**.

| Einstellung | Statischer Befund |
|---|---|
| Globale Steuerung | Alle Features aktivieren/deaktivieren; Einzelkarten; zentrale Overlayaktivierung |
| Hotkeys | `Shift + Tab`: `overlay.toggle`; `Tab`: `game.tab` für temporäres Tab-Verhalten |
| Hotkeyänderung | Modifier + Taste, Bestätigung mit Enter; nicht praktisch getestet |
| Erscheinungsbild | Header oder Simple; Opacity 1–100 %, Default 100 % |
| Skalierung | 1–200 %, Default 80 % |
| Positionen | Verschiebbarkeit an/aus, Default an; Reset; persistente Komponentenkoordinaten |
| Separater Editor | 20×20-Raster, Elternbegrenzung, gespeicherte Renderkoordinaten; aktuelle Erreichbarkeit offen |
| Benchmark | Rang und Rolle auswählbar; Defaults `PLATINUM` und `M` |
| Diagnose | Debugtoggle und Monitorinformationen kopieren |
| Variantenwechsel | Erweitertes Overlay mit Neustart-/Hardwarebeschleunigungshinweisen; nicht aktiviert |

Stratum hat fünf eigene LoL-Featuretoggles: Benchmark, Goldvergleich, Itembuild, Skill und
Mayhem. Die zugehörigen Schlüssel heißen `stratumLolBenchmarkEnabled`,
`stratumLolGoldCompareEnabled`, `stratumLolItemBuildEnabled`, `stratumLolSkillEnabled` und
`stratumLolMayhemAugmentsEnabled`. Timer fehlen in der lokal enthaltenen neuen LoL-Kartenliste.

Stratum-Panels besitzen Header und kompakte/erweiterte Zustände. Goldvergleich: kompakt
264×128, erweitert initial 264×372; Itembuild: kompakt 256×94, erweitert initial 256×232.
Diese beiden Aufrufer erlauben kein freies Resize. Maße werden anhand der Display-Skalierung
umgerechnet. Die Wirkung alter UI-Einstellungen auf Stratum ist nicht vollständig belegt.

## Augments: Sichtbarkeit und Modusgrenzen

### Nachgewiesene Datenkette

Das Backend registriert für LoL-GEP-Spiel-ID `5426` die Features `jungle_camps` und `augments`.
Ein Angebot wird aus `augments` mit Schlüssel `me` oder `augments` verarbeitet. Die Namen
werden gegen einen sprachabhängigen Augmentkatalog normalisiert. Nur ein vollständiges
Dreierangebot mit positiven bekannten IDs wird als `lol:mayhem.gepEvent` veröffentlicht.
`picked_augment` setzt `lol:mayhem.pickedAugment` und löscht das aktive Angebot. Leere,
unvollständige oder unbekannte Angebote werden verworfen; sie löschen den zuvor bestätigten
Zustand nicht automatisch. Beleg: E07.

Beide lokalen Renderer filtern Mayhem über **`mapId === KIWI`**. Arena/`CHERRY` wird von diesen
Mayhem-Komponenten nicht unterstützt. Andere Arena-Statistikabfragen belegen kein
Arena-Augment-Auswahloverlay.

### Ältere Variante

- Hält das zuletzt bestätigte Dreierangebot in lokalem UI-Zustand.
- Unterdrückt bei deaktiviertem Feature beziehungsweise Fokusmodus.
- Löscht bei bestätigter Wahl und entsprechenden Reset-/Modusbedingungen.
- Wenn der zentrale Angebotzustand fehlt, werden gespeicherte Karten nach 4 s entfernt.
- Nach 20 s erfolgloser initialer Wartephase ist ein Fehlerhinweis vorgesehen; dieser
  verschwindet nach weiteren 3 s.

### Stratum

- Hält ebenfalls das bestätigte Angebot; löscht bei Wahl, Verlassen von KIWI und
  `EndOfGame`/`Lobby`/`PreEndOfGame`.
- Kein zeitlicher Verfall gespeicherter Angebote in der untersuchten Komponente.
- Vor der ersten erkannten Auswahl ist ein Wartehinweis in KIWI vorgesehen. Damit kann schon
  dieser Hinweis außerhalb einer tatsächlich geöffneten Auswahl erscheinen.
- Championbezogene Tiers werden nach Modus-/Championwechsel geladen. Leere Ergebnisse/Fehler
  werden bis zu viermal mit wachsendem Abstand wiederholt.
- Drei Karten zeigen Tier, Name, Icon und eine Bewertung aus Popularitäts-/Performance-Rängen.
  Der beste Kandidat hat den niedrigsten Tierwert, bei Gleichstand den besten Performance-Rang.
- Karten sind ohne Mausinteraktion; Position/Abstand werden aus Viewport und Skalierung
  berechnet.

**Technische Folgerung:** Ein GEP-Angebot und eine bestätigte Wahl sind keine verlässlichen
Signale für Öffnen/Schließen der Spiel-UI. Die alte 4-s-Regel löst diese Lücke nicht, solange
das Backend ein früheres Angebot hält. Für Companion rechtfertigen diese Befunde keine
automatische Sichtbarkeitsgarantie. Ohne zuverlässige zulässige Zustandsquelle ist eine
ausdrücklich manuelle, schnell erreichbare Anzeige die belastbare Alternative.

## Rendering, Lifecycle und Ressourcen

### Älterer Provider

Transparentes Electron-Fenster mit Offscreen-Rendering. Frames werden an ein natives
Overlaymodul übergeben; der JavaScript-Spielpfad ruft ausdrücklich `injectProcess` auf.
Dieser technische Befund über OP.GG ist mit den Companion-Regeln nicht vereinbar und kein
Implementierungsvorbild. Das native Modul wurde nicht ausgeführt oder weiter untersucht.

Das Offscreen-Limit beträgt 30 FPS. Painting startet nur bei sichtbarem Overlay oder
gedrückter Tab-Taste und stoppt sonst. Framebuffer und Dirty-Rects werden verarbeitet.

### Stratum-Provider

Separates transparentes, rahmenloses Electron-Fenster mit `skipTaskbar`, Always-on-top auf
`screen-saver`-Ebene und Sichtbarkeit auf allen Workspaces. Initial click-through mit
weitergeleiteten Mausereignissen und unfokussierbar. Native HWND-/PID-Anbindung an
`stratum-rs-overlay`; der JavaScript-LoL-Pfad bezeichnet sich als Fenstertracking.
Native Modul-Interna bleiben unbekannt.

Physische Bounds werden nach DIP umgerechnet; Display-Skalierung geht an den Renderer.
Loadfehler/Renderercrash blenden aus und planen Reloads. Ein Renderer-ready-Watchdog wartet
15 s und lädt einmal erneut; weitere Reloadabstände sind 2/5/15/60 s. Fokus kann einen späteren
erneuten Versuch anstoßen. Daraus folgt keine live geprüfte Vollbild-/Mehrmonitorgarantie.

### Daten und Intervalle

| Teil | Statischer Befund |
|---|---|
| Spielzustand | LCU-WebSocket: Gameflow, Queue, Map, Clientzustand |
| Live-Daten | `https://127.0.0.1:2999/liveclientdata`: `activeplayer`, `gamestats`, `playerlist`, `eventdata` |
| Live-Poll | 2 s Wartezeit nach Abschluss des vorherigen Durchlaufs; kein garantierter exakter 2-s-Takt |
| Benchmark-Scores | Ungefähr einmal pro 60 s; dazwischen Heuristiken zur CS-/Goldentwicklung |
| Sichtbare Timer | Restzeitberechnung im Sekundentakt |
| Stratum Cursor/Idle | Poll-/Emitintervalle 100 ms |
| Stratum Hotkeys | 100 ms; Push-to-talk 50 ms |
| Ende/Disconnect | Tracking beenden, Mayhem zurücksetzen, Overlay ausblenden/umrouten |
| Modusfilter | Rift, KIWI, CHERRY/Arena, STRAWBERRY/Swarm getrennt; JADE/KIWI_JADE unterdrückt |

OP.GG-Metadaten, Tiers und Routen stammen aus im Code referenzierten OP.GG-Endpunkten. Beispiele
sind `lol-api-champion.op.gg/api/meta/aram-augments`,
`/api/contents/stats/champions/{id}/aram-augments` und
`desktop-api.op.gg/timer/route/rank/{id}/{side}`. Es wurden keine Anfragen dorthin gestellt.
Diese Referenzen belegen Verwendung durch OP.GG; öffentliche Dokumentation, Stabilität und
Nutzungsbedingungen für eine fremde Anwendung sind damit nicht bestätigt. GEPs interne
Datenerhebung wurde nicht untersucht und darf nicht als Companion-kompatibel vorausgesetzt
werden.

CPU, RAM, Prozessanzahl, Renderlatenz und Verhalten bei komplett deaktivierten Features wurden
nicht gemessen. Die Intervalle sind Codebefunde und keine Performancebewertung.

## Fundstellen

Alle Pfade liegen im oben gehashten ASAR. Offsets sind nullbasiert im UTF-8-dekodierten,
gegebenenfalls gzip-dekomprimierten Text, **keine Byteoffsets im Archiv**. Symbole und Bereiche
dienen der Wiederauffindbarkeit; es wird kein proprietärer Quelltext wiedergegeben.

| ID | Datei / Symbol / Zeichenoffset |
|---|---|
| E01 | `package.json`; `assets/main/main.js` als Paket-Einstieg |
| E02 | `assets/react/4618.e9e00c01.bundle.js`, Modul `46012`, etwa 5700–9800: Registry, Defaults, gemeinsame Toggles |
| E03 | `assets/main/main.js`, GEP-Registrierung 543080–543350; Dispatcher etwa 547900 |
| E04 | `assets/react/LoL.c4a25cd8.bundle.js`, `Mn`/`Ln` 128600–130700; Camp-Handler/Darstellung 143700–147100 |
| E05 | `LoL.c4a25cd8.bundle.js`, Route 140500–141800 und Sichtbarkeitsfilter 147105 |
| E06 | `LoL.c4a25cd8.bundle.js`, `Sn` 122650–125800; Countdown `Cn` 119300–119950 |
| E07 | `assets/main/main.js`, `getLoLMayhemCatalog`, `createLoLMayhemGepEvent`, `isTrustedLoLMayhemGepEvent`, `publishLoLMayhemGepEvent`, `clearLoLMayhemGepEvent` 536300–539750; GEP-Dispatcher 547300–548200 |
| E08 | `LoL.c4a25cd8.bundle.js`, `_e` 192617–198800: ältere Mayhem-Komponente |
| E09 | `assets/react/stratum.ef0c5379.js`, `Du` 304600–311900, `ed` 322300–325800: neue Mayhem-Komponente |
| E10 | `assets/react/1159.b8af4cc3.bundle.js` 6546–7130; `LoL.c4a25cd8.bundle.js`, `R` 89000–92500; `stratum.ef0c5379.js` 158861–160300, `Xt` 187275; `main.js`, `trackLiveGameData` 241280–245500 |
| E11 | `main.js` 242800–243500; `LoL.c4a25cd8.bundle.js` 306862 und 319618; `stratum.ef0c5379.js`, `Vf` 383020–385200 |
| E12 | `LoL.c4a25cd8.bundle.js`, `Nn` ab 125800, Filter 315100–315900; `stratum.ef0c5379.js`, `qc` 300787–301500 |
| E13 | `assets/react/9634.a1adb646.bundle.js`, Modul `82944`, 11000–14500; `stratum.ef0c5379.js`, `os` 258000–263000, `Ps` 277094 |
| E14 | `LoL.c4a25cd8.bundle.js` 149000–157000, 314000–315900, etwa 332100 |
| E15 | `9634.a1adb646.bundle.js`, Modul `77827`, 1700–5300: Heil-/Antiheilungslisten und Auswertung |
| E16 | `LoL.c4a25cd8.bundle.js`, `xn` 113020–116700; Supportitem-Ausschlussliste etwa 112950 |
| E17 | `LoL.c4a25cd8.bundle.js` 213000–214700, 313490, 315950, ab 321800, 330900–332100; `assets/react/AIChatBot.1939fdac.bundle.js` 78373 und 102427 |
| E18 | `assets/react/OverlayLoLSettings.1938cf44.bundle.js` 12200–12600, 13400, 20964–24700; `LoL.c4a25cd8.bundle.js` etwa 330900 |
| E19 | `assets/react/OverlayLoLUiSettings.6f826921.bundle.js` 25414–28900; `1159.b8af4cc3.bundle.js` 3400–3550 und 4297–4800; `4618.e9e00c01.bundle.js`, Modul `75005`, 54400–55700; `OverlayLoLEditor.d3f5d1af.bundle.js`, Koordinatenspeicherung und Raster |
| E20 | `main.js` 1808500–1811100, `syncPaintingState` etwa 1812400; Modul `15414` 531650–531950; `tryOverlay` 251300–254500 |
| E21 | `main.js` 1031000–1042500, 1055600–1061200: Stratum-Fenster, Reload und Hotkeys |
| E22 | `main.js` 241160–248700, 257716, `gameFlowChanged` ab 260000; `LoL.c4a25cd8.bundle.js` 314000–316700; `stratum.ef0c5379.js` 408200–410900 und 412900–413500 |

## Folgerungen für Companion und offene Prüfung

- Augment-Angebot, Wahl, Modus und Metadatenverfügbarkeit getrennt führen. Ein Angebot ist kein
  Beweis für eine offene Auswahl. Keine automatische Sichtbarkeit ohne belastbare Quelle.
- Itemwert als Itemwert benennen; Ward-Inventarrückgänge als Schätzung. Heil-/Itemlisten
  müssen patchbezogen gepflegt werden.
- Sichtbarkeitsregeln je Feature und Spielmodus festlegen; globale Overlaydeaktivierung muss
  alle Wege erreichen. Die tatsächliche globale Wirkung in beiden OP.GG-Varianten bleibt
  ohne Live-Test offen.
- Kompakt-/Detailzustand und gespeicherte Positionen sind nützliche Bedienmuster. Bestehende
  Companion-Events und Fenster verwenden; Legacy-Injection nicht übernehmen.
- Renderarbeit bei unsichtbaren Fenstern reduzieren, ohne den nötigen Datenzustand zu verlieren.
- Vor einer Umsetzung mit GEP-ähnlichen Daten eine eigenständige zulässige Quelle nachweisen.

Offen bleiben echte Auswahlfensterwechsel, Rerolls/Abbruch, Moduswechsel, Alt-Tab, Reconnect,
Vollbild, DPI/Mehrmonitor, Hotkey-Konflikte, aktuelle Timerkonstanten und Ressourcenverbrauch.
Ein In-Game-Test muss insbesondere bestätigen, wann Augmentkarten erscheinen und verschwinden;
statische Tests oder vorhandene Einstellungen ersetzen diesen Nachweis nicht.
