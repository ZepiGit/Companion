# Verifikation der Overlay-Änderungen

Stand: 10. Oktober 2026. Alle Angaben beziehen sich auf diese lokale Arbeitskopie.
Es wurde kein Commit, Push, Merge oder Release erstellt.

## Ausgangsstand

Der Git-Arbeitsbaum war vor der Untersuchung sauber. `cargo check` bestand.
`npm run verify` bestand zunächst mit 355 Node-Tests und HMR; von 129
Browserfällen bestanden 128. Der übrige Fall scheiterte bereits beim
Dokumentaufruf mit `net::ERR_NO_BUFFER_SPACE`, bevor eine Produktassertion lief.
Der unveränderte Test bestand anschließend gezielt in 4,4 s. Der abgebrochene
Gesamtlauf wird deshalb nicht als vollständig bestanden ausgegeben; sein
Standalone-Schritt wurde nicht mehr erreicht.

Die tatsächliche `renderSkills`-Funktion wurde vor dem Fix zweimal unabhängig
mit simulierten Zuständen geprüft: Q/W/E wechseln zu W/Q/E bei unveränderten
Ability-Leveln. Der Renderer blieb fälschlich auf Q. Dies ist ein
reproduzierter Softwarefehler, kein beobachteter Ingame-Test.

## Unabhängige Prüfung vor Umsetzung

Der Review verlangte und der Plan enthält:

- eindeutige Startversuche gegen Aus/An derselben Partie, einschließlich
  verspätetem Commit, Cleanup und Fehlerpfad;
- aktuelle Master-Prüfung in eingereihten Fenster-/Foreground-Aufträgen;
- Abbruch laufender OCR und Freigabe der Capture-Ressourcen;
- revisionierte Snapshots und Events gegen verspätete Frontendantworten;
- getrennte Nachfrage von nativem Ladebildschirm und Live-Tab;
- begrenzten Tier-Refresh ohne Verlängerung der Sichtbarkeitsevidenz.

Ein ergänzender Review kontrollierte fünf statische Belegstellen und drei
relevante Screenshots. Die getrennten Arena-/Mayhem-Pfade und der Unterschied
zwischen erkanntem Angebot und geöffnetem Auswahlfenster wurden bestätigt.

## Untersuchung der Fremdanwendungen

| Fläche | Tatsächlich geprüft | Nicht dadurch nachgewiesen |
|---|---|---|
| Blitz | Aktuelles Archiv, Settings-/IPC-/Renderpfade, native Klartextsymbole; zwölf sichtbare Karten und Objective-Konfiguration | Ingame-Anzeige, Reroll/Close, Hotkey-Wirkung, Fullscreen und Mixed-DPI |
| OP.GG | Aktuelles Archiv einschließlich komprimierter Renderer; zwölf sichtbare Funktionskarten plus AI-/Debug-Bereich des älteren Modus | Aktivierter Stratum-Modus, tatsächliche Auswahlfenstererkennung, Datenqualität in einer Partie |
| U.GG | Aktuelles Archiv/native Symbolhinweise; sämtliche sechs Overlay-Settingsseiten | Berechnung der Remote-Benchmarks, tatsächliche Timer-/Hotkeyfunktion, Enemy-CD-Zugänglichkeit |

Die Screenshots zeigen Einstellungen und Produktvorschauen. Sie sind keine
Aufnahmen aus einer laufenden Partie. Werte wurden nicht verändert; weder
geschlossene Angebote noch Paywalls wurden umgangen. OP.GGs erweiterter Modus
wurde nicht aktiviert. Blitz beschreibt seine neue Ingame-Konfiguration als
nur während des Spiels erreichbar. Die native Codex-Desktop-Schnittstelle war
durch einen Sandbox-Startfehler blockiert; der erlaubte Windows-Fallback
ermöglichte die genannten Aufnahmen.

Zwölf relevante Rohaufnahmen liegen mit Größen und SHA-256-Manifest
`screenshots.json` außerhalb des Repositories unter
`C:\Users\miche\Documents\Companion-Overlay-Research-2026-10-10`.
Zwei weitere Aufnahmen dokumentieren die native Companion-Einstellungsseite
und ihren abgeschalteten Zustand. `build-23-validation.json` hält die
Artefaktidentität und die geprüften Fälle fest.
Die drei Archiv-Hashes wurden nach der Analyse erneut abgeglichen und stimmen
überein. Extrahierte Fremdressourcen wurden nach dem unabhängigen Review aus
den eigens angelegten temporären Verzeichnissen entfernt.

## Änderungen und abschließende Gates

Die Umsetzung umfasst den Skill-Cache, den persistenten Overlay-Hauptschalter
und die Wiederherstellung von Augment-Tiers. Der unabhängige Nachreview fand
zunächst vier relevante Rennen; alle wurden korrigiert und mit zuvor
fehlgeschlagenen Regressionen abgesichert:

- Capture-Ressourcen aus der alten Generation nach schnellem Aus/An;
- alter OCR-Tick überschreibt neueren Tierindex;
- neue Augment-Generation vor Master-An-Event wird dauerhaft gesperrt;
- alter fehlgeschlagener Setter überschreibt neueren bestätigten Status.

Im finalen Quellnachreview blieben keine relevanten Befunde offen. Der Reviewer
führte zusätzlich selbst 40 Consumer-/Augment-/Skilltests erfolgreich aus.
Die finale Rust-Prüfung bestand mit `cargo check`, 388 ausgeführten Tests
(52 Library, 336 Anwendung; 18 explizit ignoriert), Clippy für alle Targets und
Features mit `-D warnings` sowie `cargo fmt --all -- --check`.
Die ignorierten öffentlichen Provider-Livetests gelten nicht als ausgeführt.

Der Standalone-Adapter bestand zusätzlich einen isolierten Simulationstest
für Neustartpersistenz, ältere Events, unveränderten Zustand bei Schreibfehler
und einen leeren Augment-Snapshot.

| Abschließende Prüfung | Ergebnis |
|---|---|
| `npm run verify` | Bestanden: 368 Node-Tests, HMR, 135/135 Browserfälle, Standalone-Erzeugung |
| Settings-Snapshots | Zwei beabsichtigte Änderungen; gezielt neu erzeugt und im unveränderten zweiten Lauf bestätigt, anschließend im Gesamtgate bestanden |
| `npm run standalone:check` | Synchron, Quell-Hash `5149a925673987a1` |
| `cargo check` | Bestanden |
| `cargo test --all-targets --all-features` | 388 bestanden, 18 ignoriert, kein fehlgeschlagener Test |
| `cargo clippy --all-targets --all-features -- -D warnings` | Bestanden |
| `cargo fmt --all -- --check` | Bestanden |
| `git diff --check` | Bestanden |
| `npm run live:build` mit Buildnummer 23 | Tauri-Release-Build und Synchronisierung erfolgreich |

## Geprüfte lokale Exe

Version **0.2.0, lokaler Build 23**, Größe **13.646.336 Bytes**.
Release-Target, `%OUT%\lol-companion.exe` und
`%OUT%\build-23\lol-companion.exe` sind SHA-256-identisch:

```text
b6d03d145d606133bffdceb8dc488e5ffc124063f34e6e427d0045e8673ed16d
```

`WebView2Loader.dll` liegt sowohl neben der Live-Exe als auch im Buildarchiv.
Gestartet und geprüft wurde die Exe aus `%OUT%`, nicht eine Vite-Vorschau.
Windows UI Automation bestätigte die tatsächlichen Steuerelemente; die
Fensteraufnahme erfolgte über `PrintWindow`, auch bei verdecktem Fenster.

- App-Start: Hauptfenster geladen, Settings und neuer Schalter verfügbar.
- Vorschau: natives Overlay sichtbar; Master-Aus versteckt es tatsächlich.
- Master-Aus: Vorschau und Verschieben deaktiviert, Einstellung auf Platte
  `overlaysEnabled: false`.
- Regulärer Neustart: Schalter bleibt aus; anschließend wieder eingeschaltet.
- Verschiebemodus: Overlay sichtbar und interaktiv. Master-Aus beendet ihn;
  Fenster verborgen, `WS_EX_TRANSPARENT` und `WS_EX_NOACTIVATE` wieder gesetzt.
- Wiederan ohne Partie: Schalter an, Overlay bleibt verborgen. Die bestehenden
  Ladebildschirm-/Live-Tab-Einstellungen blieben erhalten.
- Kontrollierter Wiederholungslauf: ansprechbar geblieben, anschließend regulär
  mit Exitcode 0 beendet. Danach wurde Build 23 normal über die Windows-Shell
  gestartet; kein Testmonitor blieb zurück.

Eine zuvor nicht überwachte Instanz war zwischen zwei UI-Prüfungen beendet;
die Ursache blieb unbekannt. Es wurde kein passender Windows-Absturzbericht
gefunden. Der kontrollierte Wiederholungslauf reproduzierte das Beenden nicht.
Diese Beobachtung wurde nicht durch eine Änderung auf Verdacht verdeckt.

Die tatsächliche Capture-Abbruchlatenz, Aufnahmefreigabe während einer Partie
und Live-Tiererholung sind weiterhin nur durch Code-/Zustandstests abgedeckt.
Die native Desktopprüfung belegt dafür keine Ingame-Funktion.

## Verbleibende native Spielszenarien

Während der Untersuchung lief der League-Client, aber keine Spiel-EXE.
Automatisierte Fixture-/Zustandstests ersetzen deshalb keine Abnahme dieser
Szenarien:

1. Arena und Mayhem: Auswahl öffnen, schließen, rerollen; nur die aktuell
   sichtbaren Karten dürfen Badges tragen.
2. Master während einer geöffneten Auswahl aus-/einschalten; Aufnahmeabbruch
   und Wiederanlauf mit frischer Evidenz beobachten.
3. Alt-Tab, minimiertes Spiel, Partiestart/-ende und Moduswechsel.
4. Fenster/Borderless sowie zwei Monitore mit unterschiedlichen DPI-Werten.
5. Kurzer Quellen-/Verbindungsverlust, Erholung in derselben Partie und
   längere Ressourcenmessung einschließlich aller WebView2-Prozesse.

Keines dieser Szenarien wird als live bestanden bezeichnet, solange der
entsprechende Nachweis fehlt. Companions externe Fensterarchitektur erhält
dadurch auch keine neue Zusage für exklusives Vollbild.
