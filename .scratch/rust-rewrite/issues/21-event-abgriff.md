# 21 — Event-Abgriff in `src-tauri`
Status: resolved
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
**Umgesetzt.** `src-tauri/src/event_tap.rs` (neu): `EventTap` (Broadcast-Kanal, Kapazität 256, `subscribe()`), pure `wrap(name, payload_json) -> Option<AppEvent>` (`RawValue::from_string`, Payload bleibt byte-gleich), `start(app, &tap)` mit einer `listen_any`-Schleife über `EventName::ALL` (alle 18). `main.rs`: `mod event_tap;` und drei Zeilen als Erstes im setup-Hook nach `initialize_logging` (Tap erzeugen, starten, per `app.manage` verwalten), damit auch das frühe `status`-Emit aus dem Storage-Init gesehen wird. Keine `emit`-Stelle und keine Vanguard-Datei angefasst.

**Quelle (Tauri-2-API):** docs.rs/tauri `Listener::listen_any<F: Fn(Event) + Send + 'static>(&self, event: impl Into<String>, handler: F) -> EventId` („listens to an emitted event to any target"; paniert bei Zeichen außer alphanumerisch, `-`, `/`, `:`, `_` — alle 18 Namen sind zulässig) via context7 `/websites/rs_tauri`; `Event::payload(&self) -> &str` gegen den Quelltext von tauri 2.11.2 (`src/event/mod.rs:162`) geprüft, das ist die Version in `Cargo.lock`.

**Abweichungen:**
1. Kanalelement ist `Arc<AppEvent>`, nicht `AppEvent`: `tokio::sync::broadcast::channel` verlangt `T: Clone`, `AppEvent` (companion-ipc, `events.rs`) ist nicht `Clone`. Das Ändern von `events.rs` liegt außerhalb der erlaubten Dateien; `Arc` bleibt lokal und spart eine Kopie je Subscriber. `wrap` liefert weiter `Option<AppEvent>` wie im Ticket. Alternative für später: `#[derive(Clone)]` auf `AppEvent` (`Box<RawValue>` ist `Clone`), dann kann das `Arc` entfallen.
2. `Cargo.lock`: eine Zeile (`companion-ipc` unter `lol-companion`), nötig wegen `--locked`; per `cargo update -w --offline`, keine Versionen verschoben.
3. `#[allow(dead_code)]` auf `EventTap::subscribe`: im Bin-Target gibt es bis Ticket 23 keinen Aufrufer, clippy `-D warnings` würde sonst rot.
4. Dependencies: nur die im Ticket genannten (Pfad-Dependency `companion-ipc`, tokio-Feature `sync`). `serde_json::value::RawValue` braucht das Feature `raw_value`; es kommt über Feature-Unification von `companion-ipc` (Resolver 2), `src-tauri/Cargo.toml` bleibt dafür unverändert.
5. Das Ticket sagt unter „Orakel" `backend-tests-lokal: ja`; `baseline.md` sagt `nein` (D1). Der Test im Bin-Target lief deshalb nicht. Ersatzbeleg: das tauri-freie Stück von `event_tap.rs` (alles außer `use tauri` und `start`) wurde per `awk` in ein Scratch-Crate außerhalb des Repos (`/tmp/t21-scratch`) kopiert und dort nativ mit `cargo +1.99.1 test` ausgeführt. Der Test-Code ist derselbe Text wie im Repo, aber nicht im Bin-Target gelaufen.

**Orakel (Scratch, nativ):** Rot mit Stub `wrap -> None`: 4 von 6 Tests FAILED (die zwei Negativtests laufen mit dem Stub zufällig grün). Grün nach Implementierung: 6 passed. Tests: gültiges JSON byte-gleich (Leerzeichen/Schlüsselreihenfolge bleiben), Skalar/`null`, ungültiges JSON (auch trailing Text), leerer String, voller Kanal verwirft das Älteste (257 Events in 256 Slots, erstes `try_recv` = `Lagged(1)`, danach Payload `1`), `publish` ohne Subscriber harmlos.

**Mutationsprobe (auf der echten Datei, danach per `diff` identisch zurückgestellt):** A) `CAPACITY 256 -> 255`: `full_channel_drops_the_oldest_event_and_never_blocks` FAILED. B) ungültiges JSON fällt auf `null` zurück statt `None`: `wrap_rejects_empty_string` und `wrap_rejects_invalid_json` FAILED. Wiederhergestellt: 6 passed.

**Gates:** `scripts/gates.sh rust` Exit 0 (fmt, clippy, Tests der drei neutralen Crates, alle grün). `scripts/gates.sh win` Exit 0 (clippy `-D warnings`, `x86_64-pc-windows-gnu`, `--all-targets --all-features`, inkl. `lol-companion` samt `event_tap`-Tests, 0 Warnungen).

**Offen bis Push:** `cargo test` im Bin-Target unter Windows (die sechs Tests in `event_tap::tests`), sowie das Laufzeitverhalten: dass `listen_any` unter WebView2/Tauri tatsächlich alle 18 Events inkl. Window-gerichteter `emit_to` sieht und dass das frühe `status`-Emit des Storage-Inits im Tap ankommt.

CHANGELOG-Zeile: - **Event-Abgriff (Ticket 21):** `src-tauri/src/event_tap.rs` legt jedes der 18 Backend-Events per `listen_any` in einen Broadcast-Kanal (Kapazität 256, ältestes Element fällt bei vollem Kanal weg, Handler blockiert nie); Payload bleibt als `RawValue` byte-gleich. Warum: Die Pipe-Anbindung (Ticket 23) soll Events abgreifen, ohne eine einzige `app.emit`-Stelle oder Vanguard-Datei umzuschreiben. Gates: `gates.sh rust` und `gates.sh win` grün; Tests im Bin-Target offen bis Push (D1 nein), Ersatzlauf der puren Logik nativ grün (6/6), Mutationsprobe rot/grün.
