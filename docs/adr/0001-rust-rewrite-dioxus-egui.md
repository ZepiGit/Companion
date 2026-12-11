# ADR 0001: Produktcode in Rust — Dioxus-Hauptfenster, egui-Overlay

Datum: 2026-11-11 · Status: accepted (Michel) · Entscheidungseintrag: D-71 in
`docs/DECISIONS.md` · Maßnahmenplan: `.scratch/rust-rewrite/spec.md`

## Kontext

Der Companion besteht heute aus einem Rust-Backend (48.787 Zeilen unter `src-tauri/`) und einem
Vanilla-JS-Frontend (30.458 Zeilen unter `ui/`), das Tauri in drei separaten WebView2-Fenstern
ausliefert: Hauptfenster, In-Game-Overlay und Loadscreen. Entscheidung D-26 hält dieses Frontend
bewusst bei klassischen Skripten ohne Frontend-Build; der Preis sind ein geteilter globaler Scope,
keine Typsicherheit und UI-Tests, die `main.js` nie ausführen. Die Fenster-, Prozess- und
Win32-Schicht ist der komplexe Teil der App; die Logik dahinter ist portierbar. Für die neue UI
wird D-26 abgelöst: der Rewrite baut die Oberflächen in Rust, statt die JS-Struktur weiter zu
tragen.

## Entscheidung

Der Produktcode wird vollständig nach Rust überführt — als Strangler über sechs Phasen (P0–P6),
wobei die Tauri-App bis zum Cutover auslieferbar bleibt:

- Hauptfenster: **Dioxus 0.7** (`lol-companion.exe`).
- In-Game-Overlay und Loadscreen: **egui 0.37** als eigener Prozess (`companion-overlay.exe`).
- Backend ohne Tauri (`companion-backend`).
- Der bestehende IPC-Vertrag (Command-Namen, Event-Namen, Storage-Keys samt JSON-Formen) bleibt
  byte-gleich — er ist die Naht, an der alte und neue Oberfläche austauschbar bleiben.

Muster für jede Oberfläche: ein pures View-Model (`model(state) -> Model`) in `companion-core`
trägt die Logik; das egui-Painting bzw. die RSX-Komponente bleibt dünn. Getestet wird das Model.

## Folgen

- Dioxus-Desktop rendert weiter über WebView2; die Rendering-Abhängigkeit bleibt, der UI-Code ist
  aber Rust und nativ testbar (SSR, Kittest).
- `native-overlay/` bleibt eingefroren (D-70); kein Ticket ändert dort eine Datei.
- Mock-Client (`tools/preview`) und Playwright Live Suite (`tests/preview`) bleiben
  Node-Testwerkzeug und sind das Orakel für die neue UI.
- Neue Dependencies: `dioxus`, `eframe`/`egui`; dev-only `egui_kittest`, `dioxus-ssr`, `insta`.
- Die read-only-Grenze (D-01) gilt unverändert: der Rewrite ändert keine Datenquelle und keinen
  Schreibpfad.

## Nachtrag (nach dem Cutover)

Ausgeliefert wird eine einzige Exe: Der Overlay-Prozess ist dasselbe Binary mit dem
`overlay`-Subkommando (`lol-companion.exe overlay`). Ein separates `companion-overlay.exe`
entsteht nur beim Dev-Build des Overlay-Crates (Preview-Läufe). `src-tauri/` und `ui/` sind
mit dem Cutover gelöscht.
