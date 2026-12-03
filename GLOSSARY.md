# Glossar

Begriffe des Projekts, insbesondere des Rust-Rewrites (`.scratch/rust-rewrite/spec.md`).
Neue Begriffe hier eintragen; Issue-Titel, Refactor-Vorschläge und Testnamen verwenden
diese Namen (`docs/agents/domain.md`).

## Naht (IPC-Vertrag)

Der bestehende Vertrag zwischen Frontend und Backend: Command-Namen, Event-Namen und
Storage-Keys samt ihrer JSON-Formen (`contract.md`). Er bleibt beim Rewrite byte-gleich
und ist damit die Stelle, an der alte und neue Oberfläche austauschbar bleiben.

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

Der eigene Overlay-Prozess (egui; `lol-companion.exe overlay`, im Dev-Bau auch
`companion-overlay.exe`), der die In-Game-Overlay- und
Loadscreen-Fenster zeichnet. Er entscheidet nichts selbst: Er empfängt Events und
Fenster-Kommandos vom Hauptprozess und greift auf nichts im Spiel zu.

## Overlay-Host

Die Stelle im Hauptprozess, die den Overlay-Prozess startet, ihm Events und
Fenster-Kommandos schickt (sichtbar, Monitor-Rect, Loadscreen-Rect, interaktiv) und seine
HWNDs zurücknimmt. Bis Phase 4 spiegelt er die unsichtbaren Tauri-Ankerfenster.

## Phasen-Branch

Git-Branch `rewrite/pN-<name>` einer Migrationsphase (P0–P6); die Ticket-Branches
`rewrite/tNN` werden dort gemergt. Michel pusht und mergt die Phasen-Branches.

## Parität

Die Forderung, dass die neue Rust-UI belegbar dasselbe Verhalten zeigt wie die bestehende
Vanilla-JS-UI — jedes Feature aus `README.md` bleibt erhalten. Geprüft wird über die
Live-Suite-Specs gegen den Dioxus-Web-Build, Golden-Dateien und Snapshots.

## Mutationsprobe

Beweis, dass ein neuer Test wirklich etwas prüft: Nach dem Grün bricht man bewusst eine
Konstante oder Bedingung im neuen Code, sieht den Test rot und stellt den Code wieder her
(Worker-Regel 3 der Rewrite-Spec).
