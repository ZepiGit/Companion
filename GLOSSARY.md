# Glossar

Begriffe des Projekts, insbesondere des Rust-Rewrites (`.scratch/rust-rewrite/spec.md`).
Neue Begriffe hier eintragen; Issue-Titel, Refactor-Vorschläge und Testnamen verwenden
diese Namen (`docs/agents/domain.md`).

## Naht (IPC-Vertrag)

Der bestehende Vertrag zwischen Frontend und Backend: Command-Namen, Event-Namen und
Storage-Keys samt ihrer JSON-Formen (`crates/companion-ipc`). Er blieb beim Rewrite
byte-gleich; die beiden Rust-Oberflächen (Dioxus-Hauptfenster, egui-Overlay) teilen ihn heute.

## Orakel

Die bestehende Node-Testumgebung (Mock-Client `tools/preview`, Playwright Live Suite,
Golden-Dateien), an der das Verhalten des neuen Rust-Codes gemessen wird. Ein Umbau gilt
erst als fertig, wenn das Orakel dieselben Fälle grün hat wie die bestehende UI.

## Golden-Datei

Eingecheckte Soll-Ausgabe eines reinen Funktionstests (etwa ein JSON-Frame oder Snapshot).
Quelle ist die beobachtete Ausgabe der bestehenden JS- bzw. Rust-Logik; der Test scheitert,
sobald der portierte Code davon abweicht.

## View-Model

Das reine Datenmodell einer Oberfläche (`model(state) -> Model`) in `companion-core`:
kein I/O, keine Uhr, kein Netz. egui-Panels und Dioxus-Komponenten sind dünne Funktionen
über dem Model; getestet wird das Model, nicht das Zeichnen.

## Overlay-Prozess

Der eigene Overlay-Prozess (egui), der die In-Game-Overlay- und
Loadscreen-Fenster zeichnet. Ausgeliefert wird er als Subkommando derselben Exe
(`lol-companion.exe overlay`); `cargo build -p companion-overlay` erzeugt zusätzlich
das gleichnamige Dev-Binary `companion-overlay.exe` für Preview-Läufe. Er
entscheidet nichts selbst: Er empfängt Events und Fenster-Kommandos vom
Hauptprozess und greift auf nichts im Spiel zu.

## Overlay-Host

Die Stelle im Hauptprozess, die den Overlay-Prozess startet, ihm Events und
Fenster-Kommandos schickt (sichtbar, Monitor-Rect, Loadscreen-Rect, interaktiv) und seine
HWNDs zurücknimmt. (Bis zum Cutover spiegelte er die unsichtbaren Tauri-Ankerfenster;
seit dem Rewrite startet er den Overlay-Prozess der ausgelieferten Exe.)

## Phasen-Branch

Git-Branch `rewrite/pN-<name>` einer Migrationsphase (P0–P6) des abgeschlossenen
Rust-Rewrites; die Ticket-Branches `rewrite/tNN` wurden dort gemergt. Michel pushte
und mergte die Phasen-Branches. Heute landet Arbeit direkt auf `main`.

## Parität

Die Forderung, dass die neue Rust-UI belegbar dasselbe Verhalten zeigt wie die frühere
Vanilla-JS-UI vor dem Rewrite — jedes Feature aus `README.md` bleibt erhalten. Geprüft wird über die
Live-Suite-Specs gegen den Dioxus-Web-Build, Golden-Dateien und Snapshots.

## Mutationsprobe

Beweis, dass ein neuer Test wirklich etwas prüft: Nach dem Grün bricht man bewusst eine
Konstante oder Bedingung im neuen Code, sieht den Test rot und stellt den Code wieder her
(Worker-Regel 3 der Rewrite-Spec).
