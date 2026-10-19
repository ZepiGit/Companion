# Technische Erkenntnisse

Stand: 10. Oktober 2026. Archividentitäten und einzelne Fundstellen stehen in
[blitz.md](blitz.md), [opgg.md](opgg.md) und [ugg.md](ugg.md).

## Vorgehen und Werkzeuge

Alle drei Installationen wurden ausschließlich lesend untersucht. Die aktuellen
ASAR-Archive wurden direkt gelesen; vorhandene frühere Extraktionen waren keine
maßgebliche Quelle. Gewöhnlich komprimierte Textressourcen wurden mit Python
dekomprimiert. Es wurde kein Fremd-JavaScript importiert und keine fremde DLL
geladen. Proprietäre Ressourcen blieben außerhalb des Repositories.

| Werkzeug / Skill | Prüfung und Verwendung |
|---|---|
| PowerShell, `rg`, Python-Standardbibliothek | Dateiinventar, ASAR-/gzip-Lesen, Symbolsuche, Hashes und passive Prozesszähler |
| `reverse-engineering` mit Electron-/ASAR-Referenz | Statische Methode ausgewählt; invasive Debug-/Hook-/Speicherverfahren nicht verwendet |
| Nativer Windows-Computer-Use-Skill | Anleitung und Laufzeit geprüft; `@oai/sky` und CUA scheiterten an `windows sandbox failed: helper_unknown_error: setup refresh had errors`, auch nach Reset |
| Windows-Fallback | UI Automation für Fensteridentität, Windows-Fensterfunktionen und begrenzte Mausnavigation für die bereits laufenden Fremdapps; lokale Screenshots. Keine League-Eingaben oder Settings-Änderungen |
| Ghidra RPC, JDK 21, radare2 | Skill und konfigurierte Installationspfade vorhanden; keine fachliche Frage erforderte Decompilation, deshalb nicht gestartet |
| Weitere Skills | IDA, JS-Reverse, Accessibility und Architecture-Audit inventarisiert; kein zusätzlicher Installer oder ungeprüftes Skillskript ausgeführt |
| Weitere Integrationen | Octopus-/Claude-MCP-Werkzeuge waren sichtbar, wurden nicht zur Analyse- oder Subagentenausführung verwendet; kein Ghidra-RPC-MCP-Aufruf nötig |
| Native Codex-Subagenten | Drei getrennte App-Analysen, danach Companion-Audit sowie unabhängige Reviews; kein alternativer Agenten-Harness |

Der normale Shellstart hatte denselben Setupfehler. Lesende Analyse und lokale
Projektarbeit liefen über den freigegebenen Codex-Ausführungspfad. Kein
Sicherheits-/Provider-Setting wurde dafür verändert. Node 26.7.0, Rust 1.98.1
und Cargo 1.98.1 waren verfügbar. Windows meldete Build 26200, x64; die ältere
`WindowsProductName`-Anzeige lautete gleichzeitig „Windows 10 Pro“, weshalb sie
nicht als belastbare Produktversionsbestimmung übernommen wird.

## Drei unterschiedliche Renderwege

| App | Belegte Architektur | Konsequenz für Companion |
|---|---|---|
| Blitz | Electron-Offscreen-Frames an native IPC; separater Flutter-/nativer Beta-Pfad; `dllToInject` und versionsbezogene Offsets | Funktionales Vorbild für Settings, keine technische Vorlage für Spieleingriff |
| OP.GG | Legacy-Offscreen/Native-Injection; neuer Stratum-Pfad mit transparentem Windows-Fenster, Fenstertracking und nativer Bibliothek | Stratum-JS ähnelt teilweise externer Fenstersteuerung; unbekannte native Interna erlauben keine Gleichsetzung mit Companions Sicherheitsmodell |
| U.GG | Sieben LoL-Offscreen-Fenster; LoL-spezifische native WndProc-/DX-Anbindung und Snapshots | Allgemeiner `manualRendering`-Schalter bedeutet hier nicht „keine Hooks“; tatsächlichen LoL-Pfad verfolgen |
| Companion | Tauri/WebView2-Fenster, click-through, Foreground-/Monitorsteuerung; eigener WGC-/OCR-Pfad für sichtbare Augment-Karten | Bestehende Architektur erweitern; keine Offsets, Injection oder Spielspeicher |

Alle drei Fremdanwendungen laden Teile ihrer Oberfläche separat. Besonders
anschaulich ist Blitz: Paket 3.0.7, sichtbare Oberfläche v3.0.8-ota.0. Bei U.GG
bietet die aktuelle Goldvergleichsseite Hide/Tab, während ein Paketdefault
`always` nennt. Eine statische Einstellungsvariable beweist deshalb weder einen
sichtbaren Schalter noch dessen aktuelle Wirkung.

## Daten und Augment-Auswahl

Riot dokumentiert die Live Client Data API als lokale Quelle für laufende
Partien. Die League Client API ist dagegen ausdrücklich nicht offiziell für
Drittanwendungen unterstützt. Die Dokumentation liefert keinen Nachweis für
einen Augment-Auswahlfensterstatus. Das ist eine Grenze des untersuchten
Dokumentationsstands, keine Behauptung über sämtliche privaten Spielinternas.
[Riot: League- und Game-Client-APIs](https://developer.riotgames.com/docs/lol#league-client-api)

Ein erkanntes Dreierangebot ist kein dauerhaft gültiger Beweis für eine offene
Auswahl. OP.GGs Mayhem-Code hält Angebote bis Wahl-/Resetereignissen; Blitz
besitzt native UI-Pfade für Cherry/Kiwi. Beides rechtfertigt keinen Zeitplan,
mit dem Companion eine Auswahlphase erraten könnte.

Companion bleibt beim vorhandenen Fensteraufnahme-/OCR-Verfahren. Seine
Zustandsmaschine trennt Sitzung, Angebot, Bewertung und frische Sichtbarkeit.
Ein Refresh der Bewertung darf die Sichtbarkeitsfrist nicht verlängern. Bei
fehlendem Modus-, Identitäts- oder Quellenbeleg bleibt die Bewertung neutral.
Ohne echte Partie ist die Erkennungszuverlässigkeit weiterhin nicht vollständig
validiert; eine Riot-/Vanguard-Freigabe wird daraus nicht abgeleitet.

Die aktuelle Riot-Dokumentation schließt Augment-Winraten und Winraten von
Arena-Items aus. Die Umsetzung ergänzt weder solche Werte noch gegnerische
Ultimate-Tracker. Diese Entscheidung folgt den Projektgrenzen und wird nicht
aus dem Verhalten einer Konkurrenz-App abgeleitet.
[Riot: Game Policy und Game Integrity](https://developer.riotgames.com/docs/lol#game-policy)

## Ressourcen und Aktualisierung

Statische Intervalle gelten jeweils für bestimmte Pfade: Blitz-Live-Client
2 s/Map 11 und Electron-Offscreen-Limit 30 FPS; OP.GG-Live-Abfragen ungefähr
2 s nach dem vorherigen Durchlauf, Timeranzeige 1 s; U.GG-LCD-Standard 200 ms,
nativer Tick 15 ms, Snapshotanforderung ungefähr 250 ms. Das sind keine
vergleichbaren gemessenen Bildraten. U.GGs gesetzte Option `frameRate:20`
allein beweist beispielsweise keine tatsächlichen 20 FPS.

Passive Stichprobe am 10.10.2026, 13:33:27 +02:00, über 5,041 s; keine Partie,
Blitz-Settings im Vordergrund, andere Apps im Hintergrund:

| App-Prozessname | Prozesse | Private Memory | Summierter Working Set | CPU-Zeit im Fenster |
|---|---:|---:|---:|---:|
| Blitz | 7 | 1516,23 MiB | 1168,08 MiB | 3,984 s |
| OP.GG | 8 | 1517,39 MiB | 1228,64 MiB | 0,203 s |
| U.GG | 10 | 613,09 MiB | 1162,36 MiB | 0,844 s |

Die Zuordnung erfolgte nach Prozessname. Gemeinsam genutzte Seiten können im
Working Set mehrfach zählen; Werbung, Vordergrundzustand und geladene Seiten
unterscheiden sich. Eine Rangfolge der Overlaykosten ist damit nicht möglich.
Der einzelne Companion-Hauptprozess wurde bewusst nicht gegenübergestellt:
seine WebView2-Kinder laufen unter anderem Prozessnamen. Eine reine EXE-Messung
würde den Vergleich verfälschen. Langzeit-Leaks, Spielkosten und ausgeschaltete
Module wurden nicht vergleichend gemessen.

## Übernahme in Companion

Gemeinsame Steuerung, getrennte Featurepräferenzen, versionierte Zustände und
begrenzt wiederholte Datenabrufe passen zur bestehenden Architektur. Die
Umsetzung ist in [implementation-plan.md](implementation-plan.md) beschrieben.
Sie übernimmt weder fremden Code noch Grafiken und führt keine neue
Spiel-Datenquelle ein. Größenregler, neue Benchmarkpanels und zusätzliche
Timer bleiben begründete spätere Optionen statt ungeprüfter Erweiterungen.

## Deep-Dive-Nachtrag: Augmentpfade, Quellenvertrag und Video-Modus

Stand: 10. Oktober 2026, nach der ursprünglichen Untersuchung. Die Aussagen oben
beschreiben deren damaligen Umfang. Die neue Evidenz steht in
[Hexgate](hexgate.md), [Blitz-Augments](augment-blitz-deep-dive.md),
[OP.GG-Augments](augment-opgg-deep-dive.md), der
[Companion-Diagnose](augment-companion-diagnosis.md) und der
[Umsetzungsprüfung](augment-implementation-validation.md).

Hexgate ergänzt einen vierten belegten Architekturweg: Der verfolgte Augment-
Worker nimmt per GDI den Desktop auf, prüft ein günstiges Bildgate und verarbeitet
anschließend Windows-OCR. Ein lokaler Namenskatalog liefert die Augment-ID. Das
Tierfenster ist ein eigenständiges Desktopfenster. Die im selben Programm
vorhandenen WGC-/DXGI-/Recorder-Strings beweisen keinen entsprechenden Renderer
dieses Augmentpfads. Hexgates Mayhem-Buchstabentiers entstehen aus einer eigenen
Berechnung über OP.GG-Performance und Popularität; bei Arena zeigt derselbe
Produktbereich Auswahlhäufigkeit. Beides darf nicht unverändert als dasselbe
Stärketier bezeichnet werden. Es wurde kein fremder Code oder Asset übernommen.

Blitz und OP.GG trennen ebenfalls Statistikquelle und laufendes Spielangebot.
Blitz verwendet im untersuchten nativen Pfad Cherry-/Kiwi-Slots und separate
CoreDataSource-Modelle. OP.GGs Mayhem-Angebot kommt aus GEP; die öffentlichen
Webdaten liefern Bewertungen, keinen geöffneten Auswahlzustand. Für Companion
bleibt die Beobachtung sichtbarer Karten der Auswahlbeleg. Die Bewertung kommt
nun per öffentlichem GET aus dem gebundenen Blitz-Modell, nicht aus Spielspeicher,
fremden Hooks oder GEP.

SourceSchema 3 trägt die tatsächliche Query, Champion- oder Moduspopulation,
Augment-ID, Patch der Antwort, Quellenzeit, Abrufzeit, TTL und Datenversion.
`modeVariant` und `sourceVariant` bleiben null; `base-only` bezeichnet die
veröffentlichte Grundbewertung. Es wird keine `standard`-Variante aus der Anfrage
erfunden. Championtier und allgemeiner Modusfallback bleiben unterscheidbar,
mehrdeutige Schlüssel bleiben neutral. Für die Auswahl-OCR werden explizite
Modus-/Patchmetadaten geladen. Eine ID-Grenze wäre falsch: Der aktuelle
Arena-Katalog enthält ebenfalls IDs über 1000. Mit den neuen Katalogen bestanden
sechs vorhandene echte Auswahlbilder die Produktions-OCR offline.

Der erste native Mayhem-Test mit Build 24 zeigte Champion-Badges A/S/B für
Smolder und das Ausblenden nach der Wahl. Ein Reroll von Upgrade Infinity Edge
auf Upgrade Ravenous Hydra blieb dagegen ohne neues Tier. Die Quelle enthielt
den Wert, und die rohe OCR las den Namen korrekt. Der Fehler lag in der groben
Bildsignatur des Identitätscaches: Der Kartenwechsel unterschritt die
Änderungsschwelle. Die Korrektur liest stabile Namensbänder spätestens nach einer
Sekunde erneut exakt und hält bei Nulltreffern/Fehlern 500 ms Backoff ein. Der
Replay der tatsächlich aufgenommenen Bilder liefert nach dem Fix ID 2140 und
keine zusätzlichen OCR-Aufrufe auf den Zwischenticks. Der native Build-25-Nachtest
und die vollständigen Frontend-/Rust-Gates sind **PENDING**.

Ein weiterer freigegebener Solo-Custom-Test prüfte Video-Einstellungen mit
gewöhnlichen Menüeingaben und ausschließlich lesendem `game.cfg`-Zugriff.
Borderless zeigte WindowMode 2, Full Screen nach Anwendung 0; anschließend wurden
Borderless und Wert 2 wiederhergestellt. Die frühere Companion-Zuordnung von 0
und 2 ist damit widerlegt. Wert 1 wurde dabei nicht separat live gewählt. Das
eigene Goldpanel war im Borderless-Ablauf sichtbar; im Full-Screen-Bild ist die
eigene Darstellung nicht eindeutig belegt. Teilweise ältere Captureframes beim
Moduswechsel und die gleichzeitigen Fremdoverlays erlauben keine weitergehende
Sichtbarkeitsgarantie. Exklusiver Scanout oder FSO-Wirkung wurden nicht gemessen.

Die Custom-Partien endeten im Zusammenhang mit Inaktivität; der letzte
Spielprozess war vor einer möglichen Leave-Bestätigung bereits verschwunden.
Der abschließend beobachtete Menü-/Konfigurationszustand war wieder Borderless.
Diese begrenzten Liveprüfungen ersetzen weder Alt-Tab-/DPI-/Mehrmonitortests noch
eine Riot-/Vanguard-Freigabe.
