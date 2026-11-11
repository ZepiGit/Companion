# 21 — Event-Abgriff in `src-tauri`
Status: ready
Blocked by: 20
Phase: P2
Type: task

## Ziel
Jedes der 18 Events, das das Backend per `app.emit` sendet, landet zusätzlich in einem Broadcast-Kanal — ohne dass eine Sendestelle geändert wird.

## Lies zuerst
- `src-tauri/src/main.rs:628-770` (setup-Hook; `app.listen("gameflow", …)` bei :661 zeigt das Muster)
- `crates/companion-ipc/src/events.rs`
- Tauri-2-Doku zu `Listener::listen_any` und `Event::payload` (Quelle im Answer nennen)

## Ändere/Erzeuge
- `src-tauri/src/event_tap.rs` (neu), `src-tauri/src/main.rs` (Modul deklarieren, im setup-Hook starten, Zustand verwalten), `src-tauri/Cargo.toml` (Pfad-Dependency `companion-ipc`; tokio-Feature `sync`), `CHANGELOG.md`

## Schritte
1. `EventTap` hält einen `tokio::sync::broadcast::Sender<AppEvent>` (Kapazität 256) und bietet `subscribe()`.
2. `event_tap::start(app)` registriert für jede `EventName`-Variante einen `listen_any`-Handler, der `event.payload()` (JSON-Text) als `RawValue` in ein `AppEvent` verpackt und sendet. Ein voller Kanal verwirft das älteste Element; der Handler blockiert nie.
3. Unit-Test der puren Verpackung (`fn wrap(name, payload_json) -> Option<AppEvent>`): gültiges JSON, ungültiges JSON, leerer String.

## Orakel
Der Unit-Test für `wrap`. Laufzeit: „Offen bis Push: `cargo test` unter Windows". Steht in `baseline.md` `backend-tests-lokal: ja`, führe den Test lokal mit dem dortigen Befehl aus.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- `git diff --stat` zeigt unter `src-tauri/src/` nur `event_tap.rs` und `main.rs`.
- `grep -c "listen_any" src-tauri/src/event_tap.rs` ≥ 1 und die Schleife läuft über alle 18 Namen.
- Commit `feat: tap backend events into a broadcast channel`.

## Grenzen
Keine Sendestelle (`app.emit`) wird angefasst. Keine Vanguard-Datei wird geändert.

## Answer
