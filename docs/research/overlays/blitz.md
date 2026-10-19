# Blitz: LoL-Overlays

Stand: 10. Oktober 2026. Untersucht wurde die Installation unter
`C:\Users\miche\AppData\Local\Programs\Blitz`. Das lokale Electron-Paket meldet **3.0.7**;
die laufende Oberfläche zeigt **v3.0.8-ota.0**. Die Weboberfläche wird separat aktualisiert.
Ein statischer Fallback im Paket ist deshalb weder ein bestätigter Werksstandard noch der
aktuell eingestellte Wert der Oberfläche.

Die wichtigste technische Grenze: Der lokale Code sieht native, in den Spielprozess eingebundene
Module und dynamische Offsets vor. Seine Erkennung der Augment-Auswahl belegt keine entsprechende
Funktion der Riot-APIs. Für Companion sind Bedienkonzepte übertragbar; Spielzugriff, fremder
Code und Grafiken sind es nicht.

## Evidenz und Untersuchungsgrenzen

- **UI**: In der laufenden Anwendung angebotene Karten und geöffnete Settings. Vorschaubilder
  sind Produktvorschauen, keine Beobachtung im Spiel. Einstellungen wurden geöffnet, keine
  Werte verändert.
- **Statisch**: Lesbare Archivdateien, Datenmodelle und Klartextsymbole in nativen Ressourcen.
  Ein vorhandener Pfad beweist weder seine aktuelle Erreichbarkeit noch fehlerfreie Funktion.
- **Folgerung**: Technische Einordnung aus den Belegen; ausdrücklich als solche gekennzeichnet.
- **Unbekannt**: Nicht untersucht oder durch die vorhandenen Belege nicht entscheidbar.

Es gab keinen Ingame-Test. Fullscreen, Borderless, Fokus, Rerolls, DPI, Verzögerungen und
Langzeitlast sind nicht verifiziert. Keine Zielmodule wurden ausgeführt, keine privaten
Anbieterendpunkte abgefragt und keine Spiel-, Client- oder Browserprofildaten gelesen.
Verwendet wurden PowerShell, Python-Standardbibliothek, `rg`, Bildansicht und eine passive
Blitz-Prozessaufnahme. ASAR-Dateien wurden ausschließlich nach System-Temp kopiert.

Die Screenshots liegen außerhalb des Repositories unter
`C:\Users\miche\Documents\Companion-Overlay-Research-2026-10-10`:

| Beleg | Datei | Beobachtung |
|---|---|---|
| V0 | `blitz-main.png` | Oberflächenversion v3.0.8-ota.0; Navigation mit ARAM Mayhem, Arena, Overlays und Settings. |
| V1 | `blitz-overlays-1.png` | Neun Karten: Objective Notifications, ARAM Health Timers, Augments Stats, Benchmarking, Jungle Pathing, Item Value Difference, Loading Screen, Minimap Timers, Recommended Skill Order. |
| V2 | `blitz-objective-options.png` | Objective-Settings: Medium, 10 s, 60 s Vorwarnung; weitere Erinnerungen mit Premium beworben. |
| V3 | `blitz-overlays-2.png` | Weitere Karten: Trinket Reminder, Ultimate Timers Overlay, New Overlay experience. Letzteres laut Karte nur im Spiel über das Overlaypanel konfigurierbar. |

Statische Quellen sind Pfade **innerhalb** von `resources/app.asar`. Zeilennummern beziehen
sich auf unveränderte Archivdateien. Die temporäre Auswahl unter
`%TEMP%\companion-blitz-analysis-20261010` diente dem Review; maßgeblich bleiben
Archivpfad und Hash, nicht eine ins Repository übernommene Fremdcodekopie.

| Beleg | Archivpfad und Symbol/Zeilen |
|---|---|
| S1 | `src/gameHandlers/lol/overlaySettings.js`: `getSettings` 40–226; Getter 229–635; `updateLolSettings` 666–697. |
| S2 | `src/gameHandlers/lol/constants.js`: `HEALTH`, `JUNGLE`, `ULTIMATE_TIMERS`, `WARDING_LOCATION`, `BENCHMARKING`, `ARENA`, `ARENA_AUGMENTS`. |
| S3 | `src/gameHandlers/flatbuffers/index.js`: `generateOverlaySettings` 113–307; `parseBuffer` 310–392. |
| S4 | `src/gameHandlers/lol/index.js`: `dllToInject`, `hasElectronOverlay`, `isReady`, `onInject`, `onExit`, `getOverlayURL`; Augment-/Skill-Updates. |
| S5 | `src/gameHandlers/lol/liveClient.js`: Initialisierung 65–123; Polling 163–289; Benchmarks 291–385; Livewerte 387–419; Endpoint 495–500. |
| S6 | `src/gameHandlers/lol/messageHandler.js`: Eventzuordnung 14–40; `saveMessage` 42–109; Skillfolge 112–124. |
| S7 | `src/gameHandlers/lol/jungle-paths.js`: Datenquelle 40; Cache 52–72; Rangkorrektur 87–103. |
| S8 | `src/overlay/internal/overlay-manager.js`: Offscreen-Fenster 151–239; Paint 380–381; Stop 386–405; Sichtbarkeit 407–428; Framebuffer 449–457; DPI 560–601. |
| S9 | `src/gameHandlers/gameManager.js`: Startbehandlung ab 175; Heartbeat 383–387; Native-ACK/Flutter-Shim 409–448; Retry 676; Shutdown 810–860. |
| S10 | `src/native.js`: `registerGameEvtCallbacks` 19–54. |
| S11 | `src/overlay/DBEntryKeys.json`: Settings- und Datenbankkeys; S1 `updateLolSettings`. |
| S12 | `src/constants/index.js`: Spielnamen 20–55; OSR-Puffer 95–97; IPC 113–135; Heartbeat 188. |

## Featureprotokoll

Anbieter aller Einträge ist Blitz. Der **Companion-Status je Funktion** steht in der
[gemeinsamen Matrix](feature-matrix.md), gestützt auf den separaten Audit. Alle Aufwandswerte sind Schätzungen für eine
eigenständige, read-only Umsetzung in Companion. „Hoch/offen“ bedeutet, dass zuerst eine
zulässige Datenquelle nachgewiesen werden muss. Position, Pixelgröße und Transparenz sind
außerhalb der unten genannten gemeinsamen Settings unbekannt. Die Tabellen ergänzen sich
über die ID und bilden gemeinsam die Protokollfelder Identität, Zweck, Modus, Trigger,
Darstellung, Interaktion, Konfiguration, Daten, Aktualisierung, Quelle, Aufwand, Status,
Qualität und Evidenz ab.

| ID / Feature / Kategorie | Zweck und Spielmodus | Trigger, Darstellung und Interaktion | Konfiguration und Belege |
|---|---|---|---|
| B01 Objective Notifications · Hinweis | Vor bevorstehenden Objectives warnen; genaues Modusspektrum unbekannt. | UI-Vorschau zeigt einzelne Baron-/Dragon-Zeilen mit Icon, Restzeit und Schließen. Tatsächlicher Spawntrigger nicht beobachtet. | UI aktuell Enabled; Customize: Medium, 10 s, 60 s vorher, zusätzliche Reminder Premium. Paketfallback: an, Large, 10 s, `[60 s]`; S1 329–348, S3 202–222, V1/V2. |
| B02 ARAM Health Timers · Timer | Respawn von Heilrelikten im Howling Abyss; ARAM laut Karte. | Vorschau: runder Countdown am Relikt; Abgrifftrigger und Klickverhalten unbekannt. | UI Enabled; `isHealthRelicOverlayEnabled`, Fallback aus; V1, S1 242–245, S3 139–144. |
| B03 Augments Stats Overlay · Empfehlung | Tiers beim Auswählen; Karte nennt ausdrücklich **ARAM Mayhem und Arena**. | Vorschau einer Augment-Karte mit Champion und Tier. Native Auswahl-Slots/Rects statisch belegt; tatsächliches Ein-/Ausblenden und Rerolls ungetestet. | UI Enabled; `isArenaAugmentsEnabled`, Fallback aus; Tier/Pickrate in nativen Ressourcen; V1, S1 381–389, S4 `sendArenaAugmentsData`, S6 79–83, N1–N4 unten. |
| B04 Benchmarking · Livevergleich | Eigene Leistungswerte und Vergleichsziel; JS-Polling nur Map 11, zusätzlicher Arena-Renderer als Artefakt. | Vorschau: kompakte Zahlen, Verlauf und Differenz; kein Liveverhalten beobachtet. Gemeinsamer Hotkey/Sichtbarkeit; Metriken unten. | UI Disabled; Hauptschalter `isSummonersRiftOverlayEnabled`; einzelne Metriken, Rang/Pro-Vergleich, Basic/Legacy/Detailed; V1, S1 99–145, 494–635, S3 229–250. |
| B05 Jungle Pathing · Route | Championbezogene Clearroute und Zeitvergleich; Summoner’s Rift aus Datenmodell ableitbar. | Vorschau mit Richtung an Camp; Native-Texte nennen ersten Clear und gestohlenes Camp. Route/Progress nicht live geprüft. | UI Disabled; `isJunglePathingOverlayEnabled2023`; Simple/Detailed; ohne Pro Simple, Pro ohne manuelle Wahl Detailed. V1, S1 118–127, 247–255, S7, S3 371–379. |
| B06 Item Value Difference · Vergleich | Wert sichtbarer Spielerinventare vergleichen; Modus nicht auf Karte eingeschränkt. | Vorschau am Scoreboard mit Einzel- und Teamwerten; Flutter hat Zeilen, Teamtotals und Pfeile. Scoreboardtrigger ist keine Laufzeitbeobachtung. | UI Enabled; `isItemDifferenceOverlayEnabled`, Fallback an; V1, S1 147–153, S3 170–174; Flutter `item_value_difference_team_totals_view.dart` bei 0x66eeb0. |
| B07 Loading Screen · Spieleranalyse | Informationen zu Mitspielern, Gegnern und Matchups vor Spielstart. | Produktvorschau mit Spielern, Rängen und Matchupwerten. Legacy-Weboverlay ohne Replay/Spectate/Custom Games; Beta verwendet anderen Pfad. | UI Disabled; `isLoadingScreenOverlayEnabled`, Fallback an; V1, S4 `hasElectronOverlay` und `getOverlayURL`; S5 186–200 schließt Weboverlay bei GameStart auf Map 11. |
| B08 Minimap Timers · Timer | Karte nennt Junglecamp- und Inhibitorrespawns. | Vorschau Countdown am Camp; Flutter modelliert Camps, Inhibitoren und Turrets. Letzteres ist kein bestätigtes aktuelles UI-Angebot. | UI Disabled; `isSummonersRiftJungleOverlayEnabled`; Always-visible/Displayoption werden gelesen, im Legacy-Serializer nicht entsprechend weitergereicht. V1, S1 313–318, S3 145–150. |
| B09 Recommended Skill Order · Empfehlung | Nächsten Skill anhand des ausgewählten Blitz-Builds empfehlen. | Vorschau markiert Level-up-Slot; Flutter-Provider für aktuellen Upgrade-Slot vorhanden. Keine automatische Skillvergabe im untersuchten Pfad. | UI Disabled; `isSummonersRiftSkillOverlayEnabled2023`; `skillOrder.displayOption`: static → 0, sonst vorhandener Wert → 1; V1, S1 229–232, 422–423, S4 `sendRecommendedSkills`, S6 102–124. |
| B10 Trinket Reminder · Hinweis | Einsatzbereites Trinket hervorheben. | Karte zeigt hervorgehobenes Trinket; tatsächlicher Cooldown-/Bereitschaftstrigger unbekannt. | UI Disabled; `isTrinketEnabled`; V3, S1 156, S3 157–162; Flutter `trinket_reminder_overlay.dart` 0x67acc0. |
| B11 Ultimate Timers Overlay · Timer | Karte nennt ausdrücklich **Ultimates von Teamkollegen auf deren Portraits**. | Vorschau: Timer über Verbündetenportraits; keine Aussage über gegnerische Cooldowns. | UI Enabled; `isUltimateTimersEnabled`, Fallback aus; V3, S1 351–355, S3 151–156. |
| B12 New Overlay experience · Darstellung | Neue Overlaydarstellung vor allgemeiner Veröffentlichung. | Karte: Konfiguration ausschließlich im Spiel über Overlaypanel. Keine Ingame-Konfiguration geöffnet. | UI Enabled. Naheliegende, nicht live bestätigte Zuordnung zu `optedIntoBeta` und Flutter-Pfad; V3, S4 `dllToInject`/`hasElectronOverlay`, S9 436–443. |
| B13 Summoner Spell Tracker · Timer, nur statisch | Separates Spell-Tracker-Fenster; ARAM eigener Opt-in. | Native Fensterkennung `##skill_timer_window`; Klickstart, Cooldownkorrekturen und Anzeigezustände unbekannt. | Aktivierung Fallback an; ARAM aus; eigener TAB-Key, Always visible/interaktive Anzeige jeweils an; Position und Lock separat. S1 185–196, S3 285–295. Keine eigene Karte in V1/V3. |
| B14 Player Difference · Vergleich, nur statisch | Separater Vergleichspfad; genaue Bedeutung nicht geklärt. | Nicht ohne Sichtprüfung mit B06 oder Goldvergleich gleichsetzen. | `playerDifference.enable` Fallback an, `showTeammate` aus, `yourPerspective` an; S1 157–168, S3 164–169. |
| B15 Warding Locations · Empfehlung, nur statisch | Wardempfehlung anhand Standardposition/Distanz; genauer Modus unbekannt. | Positionstrigger und Darstellung nicht nachgewiesen. | `isWardingMaps` aus, `wardingLocation.isStandardLocation` aus, `distance` 3000; S1 321–327, S3 195–201. |
| B16 Support Item Timer · Benchmark, nur statisch | Abschlusszeit von Supportitems verfolgen. | Native Meldung mit Item, Nutzer- und Zielzeit; kein Ingamebild. | `benchmarking.isSupportItemTimerEnabled`; `suppBenchmarks.leagueDivision`; S1 108–112, 536–548, S3 381–389. |
| B17 Player Overviews · Spieleranalyse, nur statisch | Vertiefende Spielerinformationen. | Flutter-Artefakte: Drawer, Stats, Playstyle-Tags, meistgespielte Champions, Schadensaufteilung. Eigenständiger Trigger unbekannt. | Aktuelle Settings/Erreichbarkeit unbekannt; `player_overviews_drawer_body.dart` 0x547060, `player_overview_list_card_stats.dart` 0x67c0e0. |
| B18 Arena Event · Eventpanel, nur statisch | Eventmissionen, Punkte und verbleibende Spiele; vom Augment-Overlay getrennt. | Native `arena_window.cpp` nennt Titel, Sponsor/Icon, Kriterienevents und Punkte. Spielmodus trotz Namen nicht bewiesen. | `isArenaOverlayEnabled` aus, `arena.minimized` aus; S1 369–395, S4 Datenpaket 1003; native Strings 0x150828–0x150c70. |

| ID | Benötigte Daten / nachgewiesene Quelle | Aktualisierung | Aufwand und Qualität / offene Punkte |
|---|---|---|---|
| B01 | Objectivezustand und Zeit aus nativer Spielanbindung; keine reine API-Herkunft belegt. | Native Updatefunktion; konkrete Frequenz unbekannt. | Mittel/hoch. Kurze, konfigurierbare Hinweise; Datenverfügbarkeit zuerst prüfen. |
| B02 | Reliktabgriff/-zustand; Herkunft im nativen Teil. | Frequenz und Regeln unbekannt. | Hoch/offen automatisch; manuelle Alternative mittel. |
| B03 | Augment-Slots/-UI nativ; Champion, Tier und Pickrate aus Blitz-App-Daten. | Datenupdates per Event/IPC; UI-Sampling unbekannt. | Hoch/offen. Kontextnahe Karten sinnvoll; automatische Auswahlphasenerkennung nicht auf Riot-APIs nachgewiesen. |
| B04 | Live Client Data plus externe Champion-/Minutenbenchmarks. | Livewerte 2 s; Benchmarkfetch bei Initialisierung. | Niedrig bis mittel. Vergleichssemantik für Gold/Vision separat prüfen. |
| B05 | Anbieter-JSON, Champion/Team, native Camp-Tod-Meldungen. | Fetchcache 30 s; Campmeldungen ereignisbezogen. | Hoch für automatischen Fortschritt; statische Lernroute mittel. Pro-Gate für Detaildarstellung. |
| B06 | Spielerinventare und statische Itemwerte erforderlich; konkrete native Bewertungslogik unbekannt. | Native/Flutter-Zustand, Frequenz unbekannt. | Niedrig/mittel bei sichtbaren Inventaren. Keine Aussage über verborgenes Inventar. |
| B07 | Gameflow/Spieler-/Matchupdaten über App; genaue upstream-Quellen nicht vollständig lokal enthalten. | Vor Spielstart; Weboverlay-Schließen bei GameStart auf Map 11. | Mittel. Viele Detailmodelle, aktuelle Inhalte und Ladefehler unbekannt. |
| B08 | Camp-/Inhibitor-/Turretzustände nativ. | Frequenz und Respawnregeln unbekannt. | Hoch/offen. UI bestätigt Camp/Inhibitor, nur Artefakte zusätzlich Turret. |
| B09 | Gespeicherte Build-Skillfolge; Upgrade-Slot nativ. | Geänderte Skillfolge wird serialisiert nachgesendet. | Niedrig statische Folge, mittel kontextbezogene Hervorhebung. |
| B10 | Trinketzustand/Position nativ; Flutter-Snapshot vorhanden. | Frequenz unbekannt. | Mittel/offen; klare Bereitschaftsanzeige laut Karte. |
| B11 | Verbündete Ultimatezustände aus nativer Anbindung. | Frequenz unbekannt. | Hoch/offen ohne zulässige Quelle; Gegnerwerte nicht belegt. |
| B12 | Gemeinsame Overlay-/Spielzustände und Settings. | Native IPC/Flutter-Bridge. | Hoch als Architekturkopie; kein Anlass für zusätzlichen Renderer in Companion. |
| B13 | Spellidentität, Bedienereignis und Cooldownregeln; Herkunft nicht vollständig geklärt. | Frequenz unbekannt. | Aufwand erst nach geklärtem Scope sinnvoll; keine pauschale Freigabe für manuelle Timer, gegnerische Ultimate-Tracker ausgeschlossen. |
| B14 | Vergleichsdaten nicht ausreichend geklärt. | Unbekannt. | Offen; vor Priorisierung visuell zuordnen. |
| B15 | Wardpositionsdaten und möglicherweise Spielerposition. | Unbekannt. | Mittel statische Ansicht, hoch/offen positionsabhängig. |
| B16 | Native Itemabschlussmeldung mit `itemId`, `userTime`, `goalTime`. | Ereignisbezogen; Historie für Spielende wird gesammelt. | Mittel/hoch. Settings-/Serializerform vor Aussagen über Funktion prüfen. |
| B17 | Spielerprofile/Stats aus App; upstream-Quelle unvollständig. | Unbekannt. | Mittel; aktuelle Produktzuordnung offen. |
| B18 | Eventkonfiguration und native Kriterienevents. | Initialkonfiguration, danach native Events. | Mittel/hoch; geringer offensichtlicher Nutzen für Companion. |

### Benchmarkmetriken

Für jede Metrik gelten B04-Modus, Sichtbarkeit, Darstellung, Interaktion, Companion-Status
und Belege zusätzlich zur folgenden Präzisierung. Einzelne Settings sind vorhanden, wurden
in der laufenden Oberfläche aber nicht geöffnet.

| Metrik / Zweck | Setting unter `benchmarking` | Live-/Vergleichsdaten und Qualität | Aufwand |
|---|---|---|---|
| CS/min · Farmvergleich | `isCsPerMinuteEnable` | Eigene CS und Spielzeit; externe CS-Minutenserie. | Niedrig/mittel |
| Gold/min · Einkommensvergleich | `isGoldPerMinuteEnabled` | JS liest `activePlayer.currentGold`; Zielserie Gesamtgold, um 500 Startgold korrigiert. Kein Beleg für semantisch korrektes Live-Gold/min. | Mittel |
| Kill Participation · Teambeteiligung | `isKillParticipationEnabled` | `(Kills + Assists) / Teamkills`, null bei null Teamkills. | Niedrig |
| KDA · Verhältnis | `isKdaEnabled` | `(Kills + Assists) / max(Deaths, 1)`. | Niedrig |
| Champion Level · Levelvergleich | `isChampionLevelEnabled` | Aktives Spielerlevel; externe Minutenserie. | Niedrig |
| Vision · Sichtkontrolle | `isVisionPerMinuteEnable` | JS liest `wardScore` ohne Minutenteilung. Im sichtbaren Benchmarkfetch fehlt eine Vision-Zielserie. | Niedrig eigener Wert, mittel Vergleich |
| Supportabschluss · Zeitvergleich | `isSupportItemTimerEnabled` | Native Nutzer-/Zielzeit, siehe B16. | Mittel/hoch |

## Gemeinsame Bedienung und Persistenz

Diese Paketfallbacks gelten bei fehlenden Werten. Aktuelle Einstellungen sind nur dort
bestätigt, wo ein UI-Beleg genannt ist.

| Option | Statischer Befund |
|---|---|
| Haupt-Hotkey | `srOverlayToggleKey.code`, TAB/9. Halten versus Toggle nicht nachgewiesen. |
| Sichtbarkeit | `isAlwaysVisible`, Fallback aus; `hideSimplified`/Hide Settings. |
| Interaktion | `clickThrough`; OSR unterstützt Block-input und Click-through-Rechtecke. |
| Größe/Transparenz | `ui_scale` 1.0; `bgTransparency` 85; `hoverTransparency` 0. Grenzen unbekannt. |
| Position/Lock | `ui_position_x/y`, `game_resolution_x/y`, `ui_lock`; Spell-Tracker separat. |
| Benchmarkziel | Division oder ProPlayer; Iron bis Challenger, Gold als Fallback; rollenbezogene Proauswahl. |
| Spell-Tracker | Eigener TAB-Key; Always visible/interaktive Anzeige an; ARAM aus; Position -1/-1 und Lock. |

Native UI-Texte belegen die Gruppen Support, Benchmarking, Other Overlays und General sowie
die genannten Skalierungs-/Transparenzoptionen (`blitz-overlay.dll`, 0x151f70–0x152110).
Das ist keine Bestätigung für dieselben Gruppen in der aktiven OTA-/Beta-Oberfläche.

Settings liegen unter `srOverlaySettings`. Native Änderungen kommen als FlatBuffer 200
zurück; General-, Benchmarking-, PlayerDifference- und SpellTracker-Werte werden zusammengeführt
und an die Desktop-App gemeldet. Settings-, Skill- und Augmentupdates werden per Ereignis/IPC
weitergegeben (S1/S3/S6/S11).

## Rendering, Lifecycle und Daten

- Native Callbacks melden Spielstart, Fensteränderung und Ende. Die interne Watcherfrequenz
  ist unbekannt (S10). LCU-Gameflow und Spectate werden lesend zur Readiness geprüft (S4).
- `dllToInject` wählt je Spielversion und Beta-Opt-in Legacy- oder Flutter-DLL. Nach dem
  Native-ACK werden Offsets, Settings und Daten gesendet; im Beta-Pfad startet ein Flutter-Shim
  (S4/S9). Das ist ein statischer Architekturbeleg, kein ausgeführter Zugriff dieser Untersuchung.
- Der Legacy-Loading-Screen wird von einer versionierten Webadresse geladen. Ein verborgenes,
  transparentes Electron-Offscreen-Fenster liefert Paint-Bitmaps über Shared Memory an die
  native Darstellung. Kein Beleg für ein sichtbares Always-on-top-Desktopfenster nach
  Companions Modell (S8).
- DPI-/Displayänderungen lösen Größenupdates aus. Der ScaleFactor stammt aus
  `getDisplayNearestPoint({x:0,y:0})`; Mixed-DPI und Mehrmonitorverhalten sind deshalb zu prüfen,
  nicht als korrekt bestätigt (S8 163–172, 573–589).
- Bei Spielende werden Fenster und IPC zerstört, Zustände und Datenresolver zurückgesetzt
  und Livepolling beendet (S4/S9). Der Map-11-LiveClient schließt den Weboverlay bei GameStart.
  ARAM-/Beta-Schließbedingungen sind im untersuchten JS nicht vollständig sichtbar.

| Datenpfad | Einordnung |
|---|---|
| LCU `/lol-gameflow/v1/session`, `/lol-gameflow/v1/spectate` | Statisch belegte lokale GET-Nutzung; nicht in dieser Untersuchung aufgerufen. |
| Live Client `/liveclientdata/allgamedata` | Eigene Werte, Spieler, Spielzeit und Events; Portfallback 2999, Map-11-Polling. |
| `data.v2.iesdev.com/.../champion_by_minute_stats` | Anbieter-Benchmarkdaten nach Champion, Queue, Rang und Position; nicht abgefragt. Keine Aussage über öffentliche API-Lizenz oder Stabilität. |
| `utils.iesdev.com/static/json/lol/junglePaths` | Anbieterpfade; nicht abgefragt. Rankkorrektur verändert erwartete Zeiten je Routenschritt. |
| App → Core/DB | Skillfolge, Champion, Rolle, Augment-Rankings; upstream-Erzeugung nicht vollständig im lokalen Paket. |
| Native Spielanbindung | Augment-UI, Camp-Tode, Supportabschluss und weitere Zustände. Nicht pauschal als Riot-API bezeichnen. |

### Augment-Auswahl

| Beleg | Datei / Dateioffset | Aussage |
|---|---|---|
| N1 | `resources/binaries/blitz-overlay.dll`, 0x14f610 / 0x14f690 | Cherry-/Kiwi-AugmentSelection-Regionen; weitere Strings für Icon, Name und Beschreibung bis 0x14f990. |
| N2 | `resources/binaries/blitz_league.dll`, 0x144120 / 0x1441a0 | Entsprechende Kiwi-/Cherry-Regionen. |
| N3 | `resources/binaries/flutter/app.so`, 0x485b30 / 0x487650 / 0x51c360 | UI-/Rechteckprovider und Interface-Snapshot für Augmentauswahl. |
| N4 | dieselbe Datei, 0x55ca60 / 0x63e750 / 0x6b2be0 | Slotname, Tier-Snapshot und Tier/Pickrate-Textschlüssel. |

Fakt: native UI-Anbindung und Augmentstatistikmodelle sind vorhanden; die aktuelle Karte
bietet Arena und ARAM Mayhem an. Folgerung: das Overlay kann sich wahrscheinlich an realen
Auswahl-Slots orientieren. Unbekannt: exakte Offen-/Geschlossen-Bedingung, Rerollupdate,
Sampling und API-Verfügbarkeit. Für Companion folgt daraus kein zulässiger automatischer
Trigger. Ohne eigenen Nachweis ist manuelles Öffnen/Halten mit schneller Suche belastbarer
als eine anhand von Spielzeit oder Runden erratene Auswahlphase.

## Performance und offene Prüfungen

| Befund | Aussagegrenze |
|---|---|
| Electron-OSR: 30 FPS | S8 37/239; gilt nicht automatisch für native/Flutter-Darstellung. |
| Livewerte, Portsuche, Datenwarteprüfung: je 2 s | S5 137–152, 286, 468–491; Livewerte nur Map 11. |
| Heartbeat: 2 s | S12 188; S9 383–387. |
| Champion-/Augmentresolver: je 30 s Timeout | S1 257–310. |
| Jungle-Pfadcache: 30 s | Mindestalter beim Fetch, kein unabhängiger Poller; S7 62–65. |
| Native Startretry: nach 15 s | S9 676; keine übertragbare Empfehlung für Companion. |
| Livefehlerzähler: bis 90 | Danach Pollingende; kein Reset im sichtbaren Erfolgspfad. Auswirkung ungetestet. |
| OSR-Puffer: 3840 × 2400 × 4 + 8 Bytes | Rund 35,16 MiB; S12 95–97. |
| Passive Prozessaufnahme | Sechs Blitz-Prozesse, summierte Working Sets 595.058.688 Bytes / 567,49 MiB. Geteilte Seiten können mehrfach zählen; kein isolierter Overlaybenchmark. |

Offen bleiben Ingamezustände, echte CPU-/GPU-Last, Ressourcenverbrauch bei deaktivierten
Features, Fokus-/Fullscreenverhalten, Mixed-DPI, Slidergrenzen und genaue Hotkeysemantik.
Einzelne gelesene Settings werden im Legacy-Serializer anders oder nicht weitergereicht;
das ist eine Prüfstelle, kein beobachteter Produktfehler. Fehlende Benchmarkdaten unterbrechen
die Benchmarkübertragung des betreffenden Ticks; sichtbare Fehler-/Offlinezustände sind unbekannt.

Für Companion bieten sich getrennte Toggles, gemeinsame Sichtbarkeitsregeln, kurze
Objective-Hinweise, verständliche Benchmarkziele und ein schnell bedienbares Augmentpanel an.
Jede automatische Funktion benötigt zuvor eine eigenständig nachgewiesene zulässige Datenquelle.

## Snapshotzuordnung

| Datei relativ zur Installationswurzel | SHA-256 |
|---|---|
| `resources/app.asar` | `44132b54235250bc4db85c09c80a247ce20d4fac95476bb10244bb0ecf344193` |
| `resources/binaries/blitz-overlay.dll` | `243b281463d1b6da2e0afd2b2da40d480c762dd9da30c1646f571bba7747440b` |
| `resources/binaries/blitz_league.dll` | `a61494d3968e00af388f6f2d4edeb79038519c8b32adfca39cf24bffd5e34e00` |
| `resources/binaries/flutter/app.so` | `d4edc1298211737b1f6511fa246beee9636c5a6b60df15d8ab0e731557982093` |
