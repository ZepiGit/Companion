# Vergleich der LoL-Overlays

Stand: 10. Oktober 2026. Grundlage: [Blitz](blitz.md), [OP.GG](opgg.md),
[U.GG](ugg.md) und [Companion-Audit](companion-audit.md).

**UI** = aktuell angebotene Einstellung fotografiert; **S** = statischer
Implementierungs-/Konfigurationsbeleg; **?** = nicht nachgewiesen. Ein Fragezeichen
behauptet keine Abwesenheit. Kein Konkurrenzoverlay wurde in einer Partie getestet.
Die Companion-Spalte beschreibt den untersuchten Ausgangsstand; umgesetzte
Änderungen und ihre Prüfung stehen in [validation.md](validation.md).

## Funktionen

| Funktion | Blitz | OP.GG | U.GG | Companion vor Änderung | Bewertung / Empfehlung |
|---|---|---|---|---|---|
| Objective-Vorwarnung | UI; Größe/Dauer/Vorwarnzeiten | S im AI-Modul, keine eigene Hauptkarte | ? | Timer-Zeitachse, kein gesonderter Hinweis | Bestehende Ereignisdaten reichen für begrenzte Hinweise; derzeit kein Bedarf an zusätzlichem Panel belegt |
| Jungle-Camp-Timer | UI | UI; GEP | UI; native Campdaten | Fehlt | Keine gleichwertige zulässige Quelle nachgewiesen; nicht nachbilden |
| Jungle-Route | UI; Simple/Detailed S | UI; erster Clear bis 240 s S | ? | Fehlt | Statische Route wäre möglich, automatische Fortschrittsmessung nicht belegt; zurückstellen |
| Inhibitor-Timer | UI im Minimap-Timer-Text | UI | S-Datenfeld, kein Funktionsnachweis | Vorhanden, Ereignis-Zeitachse | Bestehendes System genügt; Minimapverankerung wäre eigener Aufwand |
| ARAM-Heilrelikte | UI | UI; auch KIWI S | ? | Fehlt | Kein zuverlässiger read-only Ereignislieferant nachgewiesen |
| Spieler-Respawn | ? | ? | ? | Vorhanden aus Live-Client-Restzeit | Beibehalten, keine Neuentwicklung |
| Skill-Reihenfolge | UI | UI | UI | Vorhanden; Aktualisierung reproduzierbar veraltet | P0: neue Empfehlung ohne Skill-Levelwechsel übernehmen |
| Markierung am Skill-HUD | S Upgrade-Slot | UI-Vorschau; HUD-Bezug S | UI: Blue Skill Hover separat | Eigenes verschiebbares Skillpanel | Keine native Spiel-HUD-Anbindung übernehmen |
| Empfohlene Itemfolge | Im untersuchten Overlaykatalog kein gesonderter Beleg | UI | UI | Buildverwaltung und nächstes Ziel vorhanden | Funktionale Überschneidung; vorhandenen Ablauf bewahren |
| Gold bis nächstes Item / Komponenten | ? | ? | ? | Vorhanden | Companion besitzt bereits konkreten Kaufplanungsnutzen |
| Itemwert je Team / Spieler | UI | UI; Inventarpreis S | UI: Lane Gold Difference, Inventarwert | Team-Itemwertoverlay; individuelle Live-Gegenüberstellung | Als Itemwert benennen, nicht als unbekanntes Gesamtgold |
| Zusätzliches Player-Difference-Panel | S, genaue Produktzuordnung offen | Vergleichsfunktion oben | Vergleichsfunktion oben | Live-Vergleich vorhanden | Keine zweite ähnliche Oberfläche ohne geklärten Mehrwert |
| Ladebildschirm-Spielerinfos | UI | UI | ? | Natives Fenster und Live-Tab vorhanden | Bestehendes System zentral abschaltbar machen |
| Vertiefte Spielerübersicht | S Drawer/Player Overview | S Ladebildschirmdetails | ? | Profil/Live-Ansicht vorhanden | Kein zusätzlicher Ingame-Drawer nötig |
| CS/min-Vergleich | UI Benchmarkkarte, Detail S | UI Live-Stats | UI Quick Stats | Live-Tab, kein eigenes Benchmarkoverlay | Kleine eigene Anzeige möglich; Vergleichsserien brauchen verlässliche Daten |
| Gold/min-Vergleich | UI Benchmarkkarte, Semantik S teils unklar | UI Live-Stats, Heuristik S | UI Quick Stats | Kein eigener Benchmark | Goldbestand nicht durch Division als verdientes Gold ausgeben |
| Kill Participation | S Benchmarkmetrik | ? | UI Quick Stats | Im Overlay nicht vorhanden | Mit bestehenden Live-Daten möglich; P2 nach Nutzenprüfung |
| KDA-Benchmark | S Benchmarkmetrik | ? | ? | Spieler-/Profilinformationen, kein Benchmarkoverlay | Redundanz gegenüber Scoreboard/Live-Tab prüfen |
| Champion-Level-Benchmark | S Benchmarkmetrik | ? | UI Quick Stats | Live-Daten vorhanden, kein Benchmarkoverlay | Keine zusätzliche Datenquelle nötig, Vergleichspopulation weiterhin offen |
| Vision-Benchmark | S, Berechnungssemantik offen | ? | UI Vision/min | Kein Benchmarkoverlay | Nur tatsächlich verfügbare und korrekt benannte Werte verwenden |
| Rang-/Rollenbenchmarkwahl | S Rang/Pro und Rolle | S auswählbarer Rang/Rolle | UI Rank/Role Comparison | Empfehlungen haben eigenen Kontext, kein Overlaybenchmark | U.GGs kompakte Auswahl ist gut nachvollziehbar; Datenqualität separat nachweisen |
| Supportitem-Abschlusszeit | S, Serializerwirkung offen | ? | ? | Fehlt | Daten-/Patchpflegebedarf hoch, zurückstellen |
| Arena-Augmentauswahl | UI, native Cherry-Pfade S | Kein Beleg in KIWI-Komponenten | ? | WGC/OCR und frische Karten-Badges vorhanden | Bestehenden Detektor nutzen, keine Doppelentwicklung |
| Mayhem-Augmentauswahl | UI, native Kiwi-Pfade S | UI; GEP-Angebot/Wahl S | ? | WGC/OCR und frische Karten-Badges vorhanden | P1: Tiererholung und zentrale Abschaltung; kein zeitbasiertes Raten |
| Verbündete Ultimate-Timer | UI ausdrücklich Teamkollegen | ? | ? | Fehlt | Nicht aus konkurrierenden nativen Datenwegen ableiten |
| Summoner-Spell-/Enemy-CD-Tracker | S zusätzlicher Tracker | S Legacy-/AI-Artefakte, keine aktive Hauptkarte | S Enemy CDs, kein sichtbarer Settings-Eintrag | Fehlt | Produktzugang und zulässige Datengrundlage ungeklärt; nicht implementieren |
| Trinket-Erinnerung | UI | ? | ? | Fehlt | Kein belegter Datenpfad für aktuellen Cooldown; zurückstellen |
| Ward-Orte | S | S AI-geplante Panels | ? | Fehlt | Statische Lernansicht wäre eigener Produktumfang; keine Liveposition erfinden |
| Wardzahl | ? | UI; Inventarrückgänge S | ? | Fehlt | Inventardifferenz beweist keine auf der Karte gesetzte Ward; keinen irreführenden Zähler ergänzen |
| Heil-/Antiheilungs-Items | ? | UI; feste Item-/Championlisten S | ? | Inventar sichtbar, keine eigene Einordnung | Möglich, aber zusätzliche Patchpflege; derzeit P3 |
| Arena-Event/Missionen | S, von Augments getrennt | ? | ? | Fehlt | Für Companion kein klarer Nutzen |
| AI-Steuerung/-Hinweise | ? | UI; Untertitel/Scheduler S | ? | Kein solches Overlay | Neuer Produktumfang; kein Bestandteil dieser Erweiterung |
| Debug-Overlay | S native Settings/Diagnostik | UI Debug-Toggle | S Debug-Timer | Preview-/Testwerkzeuge außerhalb Produktdaten | Testhilfen nicht als Spielefeatures zählen |

## Steuerung und Darstellung

| Verhalten | Blitz | OP.GG | U.GG | Companion vor Änderung | Konsequenz |
|---|---|---|---|---|---|
| Gemeinsame Abschaltung | Ingame-Konfiguration S; UI nur Einzelkarten | UI „Alle aktivieren“, Umsetzung pro Feature | UI globaler Display-Schalter | Kein Master | P1: ein persistenter Master mit tatsächlicher Backendwirkung |
| Einzelmodule | UI | UI | UI | Fünf Module plus Loadscreen | Unverändert speichern; Master überschreibt keine Einzelwahl |
| Immer / gehaltene Taste | S Always-visible, genaue TAB-Semantik offen | S Shift+Tab und Tab | UI Tab/Always; Goldvergleich Hide/Tab | Vier Panels Always/Hold | Kein zweites Hold-System nötig |
| Hotkeys | S Haupt-/Spell-Tracker | UI Hotkey-Dialog, S Shift+Tab | UI pro Modul plus gemeinsamer Tab | Pro Panel frei wählbar | Bestehende Tastenabfrage weiterverwenden |
| Größe | S UI scale | S Legacy 1–200 %, Stratum Panelgrößen | UI 80/90/100/125/150/200 % | Keine freie Panelskalierung | P2, mit eigener DPI-/Clamping-Prüfung |
| Transparenz | S Hintergrund und Hover getrennt | S 1–100 % | Nicht nachgewiesen | Gemeinsame Plattendeckkraft | Ausreichend; zusätzliche Hoversteuerung bringt click-through wenig |
| Position / Reset | S Lock/Position/Auflösung | UI Reset; S Rastereditor | S normalisierte Anker und Restore | Verschieben, Speichern, Viewport-Clamping | Vorhandene Funktion bewahren; Mixed-DPI bleibt native Testaufgabe |
| Kompakt / erweitert | S Basic/Detailed Benchmark | S Stratum Build/Gold | Kleine separate Panels | Kleine spezialisierte Panels | Kein zusätzlicher Layoutmodus ohne konkreten Engpass |
| Augment nur bei offener Auswahl | Native UI-Pfade S, live ungeprüft | Angebot/Wahl S; keine sichere Offen-Erkennung | Nicht nachgewiesen | Sichtbare OCR-Geometrie mit 1,2-s-Frist | Frischevertrag beibehalten, kein Konkurrenzverhalten als Garantie ausgeben |
| Exklusives Vollbild | Native Darstellung S, live ungeprüft | Zwei verschiedene Renderer, live ungeprüft | Native DX-Anbindung S, live ungeprüft | Externes Fenster, dafür nicht vorgesehen | Borderless/Fenster bleiben die unterstützte Architektur |

## Einordnung der Bedienung

U.GG hat in den betrachteten Settings die klarste Trennung von globaler Anzeige,
einzelnen Modulen und deren Anzeigeart. OP.GGs Gruppen Karte/Statistik/Information
machen den Zweck der Module schnell erkennbar. Blitz erklärt Module mit großen
Vorschauen und bietet bei Objective-Hinweisen konkrete Zeitparameter; zusätzliche
Reminder sind in der beobachteten Oberfläche an Premium gebunden.

Diese Aussagen bewerten die erreichbaren Einstellungen. Eine Rangfolge der
Ingame-Lesbarkeit oder technischen Reife lässt sich ohne vergleichbare Partien,
DPI-/Monitorbedingungen und Fehlerszenarien nicht begründen. App-Prozesszahlen
und momentaner RAM-Verbrauch ersetzen diesen Vergleich ebenfalls nicht.

Companion besitzt bereits die wesentlichen Datenansichten, vier kleine Panels,
einen separaten Ladebildschirm und einen eigenen Augment-Detektor. Der größte
belegte Nutzen liegt deshalb in zuverlässiger Aktualisierung und gemeinsamer
Kontrolle. Neue Panels erhöhen derzeit vor allem Wartungs- und Bildschirmbedarf.

## Deep-Dive-Nachtrag: Augments und Hexgate, 10. Oktober 2026

Die Tabellen oben bleiben der ursprüngliche Untersuchungsstand. Die spätere
Vertiefung ergänzt [Hexgate](hexgate.md), [Blitz-Augments](augment-blitz-deep-dive.md),
[OP.GG-Augments](augment-opgg-deep-dive.md) und die
[Umsetzungsprüfung](augment-implementation-validation.md). **S** bezeichnet weiter
einen statischen Implementierungsbeleg; **L** eine konkret benannte Livebeobachtung.
Diese Ergänzung ist kein vergleichender Ingame-Benchmark der vier Fremdapps.

| Augment-Aspekt | Blitz | OP.GG | Hexgate | Companion nach Deep Dive |
|---|---|---|---|---|
| Angebotserkennung | S: native Cherry-/Kiwi-Slotpfade | S: GEP-Angebot/Wahl für Mayhem; kein autoritativer Offen-Status im dokumentierten Payload | S: GDI-Desktopaufnahme, Drei-Bereich-Bildgate, Windows-OCR, Namensabgleich | WGC/Fensteraufnahme, Kartengeometrie, Windows-OCR, Modus-/Patchkatalog; L: echtes Mayhem-Dreierangebot erkannt |
| Championtier | S: CoreDataSource-Augmentmodell; öffentliche GET-Antwort belegt | S: Mayhem-Rootzeilen mit Champion-Tiers | S: Mayhem-Einteilung aus OP.GG-Performance/Popularität selbst berechnet | SourceSchema 3: publiziertes Blitz-Basistier; L: Smolder A/S/B mit Quellenangabe |
| Allgemeiner Fallback | Öffentliche Modusmodelle S | Mayhem-Moduszeilen S, Scope getrennt halten | S: berechneter globaler Mayhem-Rang | Expliziter Modus-Scope; nur bei fehlender Championzeile, keine erfundene Variante |
| Arena-Semantik | S: Tier und Auswahlhäufigkeit getrennte Felder | Öffentliche Top-15-Gruppen, kein gleichwertiger vollständiger Tierprovider belegt | S: Auswahlhäufigkeit in Prozent; kein S/A/B-Stärketier | Nur belegtes Basistier aus passendem Arena-Modell; Auswahlhäufigkeit wird nicht als Stärke dargestellt |
| Reroll | Native Hash-/Slotpfade S; praktische Latenz offen | Angebotsupdate S; Liveverhalten nicht separat abgenommen | S: neue OCR ersetzt Slot, alter Treffer kann bis zum Ablauf bleiben | L: Build 24 ließ neuen Namen ungeprüft. Fix mit realen Frames bestanden; native Build-25-Abnahme **PENDING** |
| Auswahl schließen | Native Sichtbarkeits-/Slotpfade S | Wahl-/Resetbehandlung S; kein eigener Offen-Beleg | S: leere OCR, 950-ms-Ausblendtimer; Slotrestlaufzeit bis 2,5 s | L: obere eigene Badges nach Auswahl verschwunden; frische Sichtbarkeit bleibt Voraussetzung |
| Darstellung | Native Spielrender-Anbindung S | Legacy- und externe Stratum-Pfade S | S: separates transparentes Desktopfenster, Show ohne Aktivierung | Kleine schwarze Textbadges über den Karten; fremde farbige Leisten/untere Tierzeichen nicht als eigene Evidenz zählen |
| Full Screen | Native DX-/Swapchainpfade S; keine Companion-Garantie | Zwei unterschiedliche Renderer S | S: eigener Hinweis auf Vollbildgrenze, empfiehlt Randlos | L: Spielmenü Borderless=2, Full Screen=0, danach 2 wiederhergestellt. Eigene Sichtbarkeit im Full-Screen-Bild nicht eindeutig belegt; kein FSE-/FSO-Nachweis |

Die neue Quelle behebt die fehlende Championanbindung und die erfundene
`standard`-Voraussetzung des früheren Companion-Pfads. Ein weiterer Livefehler lag
im OCR-Identitätscache und wird getrennt davon behoben. Quellenprüfung, Offline-
Replay und native Darstellung sind unterschiedliche Abnahmeschritte. Die gesamten
Build-25-Gates und der native Reroll-Nachtest bleiben **PENDING**, bis die Ergebnisse
in der [Umsetzungsprüfung](augment-implementation-validation.md) ergänzt sind.
