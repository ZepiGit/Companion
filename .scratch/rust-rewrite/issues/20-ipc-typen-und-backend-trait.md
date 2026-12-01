# 20 — `companion-ipc`: Event- und Command-Namen, Payload-Typen, `trait Backend`
Status: resolved
Blocked by: 10
Phase: P2
Type: task

## Ziel
Der IPC-Vertrag existiert als Rust-Typen: alle 18 Event-Namen, alle 59 Command-Namen, getypte Payloads für das, was Overlay und Hauptfenster lesen, und ein `trait Backend`, der nativ und für `wasm32` baut.

## Lies zuerst
- `.scratch/rust-rewrite/contract.md` (ganz)
- `src-tauri/src/state.rs` (`OverlayControl`), `src-tauri/src/live_client.rs` (Struct des `live`-Payloads: `grep -n "struct ActiveLiveSnapshot" -A 40`), `src-tauri/src/storage.rs` (`StorageChange`)
- `crates/companion-core/tests/fixtures/scenarios/` (Events als JSON)

## Ändere/Erzeuge
- `Cargo.toml` (Mitglied), `crates/companion-ipc/Cargo.toml`, `src/{lib,events,commands,payloads,backend}.rs`, `tests/{names,roundtrip}.rs`
- `scripts/gates.sh` (`NEUTRAL_CRATES+=companion-ipc`), `CHANGELOG.md`

## Dependencies
`serde`, `serde_json` (Feature `raw_value`), `companion-core` (Pfad). Sonst keine.

## Schritte
1. `EventName`: Enum mit 18 Varianten, `as_str()` und `FromStr`, Schreibweise exakt wie `contract.md` Abschnitt 2. `CommandName` ebenso für die 59 Commands.
2. `AppEvent { name: EventName, payload: Box<RawValue> }`: Umschlag, der das Payload-JSON unverändert trägt.
3. Getypte Payloads (serde, camelCase, unbekannte Felder werden ignoriert) für: `live`, `locale`, `overlay-control`, `move-mode`, `global-key`, `app-storage-changed`, `status`, `gameflow`, `summoner`. Für die übrigen Events genügt vorerst `serde_json::Value`; UI-Tickets ergänzen ihre Typen hier.
4. Argument-Structs für die zwölf Overlay-Commands aus `contract.md` Abschnitt 3, Feldnamen in camelCase wie Tauri sie erwartet.
5. `trait Backend`: `invoke(&self, cmd: CommandName, args: Value) -> impl Future<Output = Result<Value, String>>` und `subscribe(&self) -> impl Stream<Item = AppEvent>`. Der Trait baut für `wasm32-unknown-unknown` und nativ; prüfe beides mit `cargo check --target wasm32-unknown-unknown -p companion-ipc`.
6. Test `names.rs`: liest `src-tauri/src/main.rs`, zieht die Namen aus `generate_handler![…]` und vergleicht sie mit `CommandName` (gleiche Menge, 59). Test `roundtrip.rs`: jedes Event aus den Szenario-Fixtures, für das es einen getypten Payload gibt, deserialisiert und serialisiert zu gleichem JSON (`assert_json_close`).

## Orakel
`names.rs` und `roundtrip.rs`. Mutationsprobe: benenne eine Enum-Schreibweise um (`champ-select` → `champ_select`), sieh `names.rs` bzw. `roundtrip.rs` rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`; `cargo check --target wasm32-unknown-unknown -p companion-ipc`

## Fertig, wenn
- 18 Event- und 59 Command-Namen sind per Test gegen den Code belegt.
- Commit `feat(ipc): add the typed contract and the backend trait`.

## Grenzen
`src-tauri/` bleibt unverändert.

## Answer

**Orakel zuerst.** `tests/names.rs` und `tests/roundtrip.rs` wurden vor der Implementierung geschrieben und rot gesehen (Kompilierfehler: „no `EventName` in the root"). Erst danach die Module implementiert.

**Orakel-Aufbau.** `names.rs` (4 Tests) gleicht `CommandName` (a) gegen die Namen aus `generate_handler![…]` in `src-tauri/src/main.rs` (Quelle der Wahrheit, letzte Pfadsegmente) und (b) gegen die Tabellen in `contract.md` (59 Commands, 18 Events). `roundtrip.rs` (4 Tests) führt jedes Szenario-Event mit getyptem Payload durch deserialize → serialize → `assert_json_close` (Spiegel von `companion-core/tests/common`, das testlokal ist und nicht importiert werden kann); `live: null` in neun Szenarien läuft über `Option<LivePayload>`.

**Mutationsproben.** Probe 1: `champ-select` → `champ_select` in `src/events.rs` — `names.rs::event_names_match_the_contract` rot (3 von 4 Tests bestanden, 1 fehlgeschlagen). Probe 2: `game_name` → `gamename` in `payloads.rs::SummonerPayload` — `roundtrip.rs::scenario_events_with_typed_payloads_roundtrip` rot (Objekt-Schlüsselsatz weicht ab). Beide zurückgestellt, danach alles grün.

**Zusätzliche Dependency (über die des Tickets hinaus).** `futures-core = "0.3"`: das Ticket schreibt `Backend::subscribe -> impl Stream` vor; der `Stream`-Trait kommt aus futures-core (nur Trait, kein Executor, kein I/O), Version 0.3.32 ist bereits über tauri im Workspace-Lock — keine neue Lieferketten-Oberfläche.

**Zusätzliche Dateien (über „Ändere/Erzeuge“ hinaus).**
- `crates/companion-ipc/tests/common/mod.rs`: Test-Helfer (`repo_root`, `assert_json_close`, Szenario-Loader); die Vorlage liegt testlokal in companion-core.
- `Cargo.lock` (geteilt Datei): Eintrag des neuen Mitglieds `companion-ipc` (nötig, damit die Gates mit `--locked` laufen) plus ein reparierter Abhängigkeitsrand: `gpu-allocator 0.28.0 → windows 0.61.3` war im Lock eingefroren, während `wgpu-hal 30.0.1` gegen windows 0.62.2 kompiliert — `scripts/gates.sh win` scheiterte deshalb am Basis-Commit (E0277/E0308 in `gpu-allocator-0.28.0/src/d3d12/mod.rs:79` und `wgpu-hal-30.0.1/src/dx12/suballocation.rs`, 10 Fehler, alle in Registry-Crates). Reparaturversuch 1: `cargo update -p gpu-allocator:0.28.0` verschiebt nur diesen Rand auf windows 0.62.2 (gpu-allocator 0.28 erlaubt `>=0.53, <=0.62`, keine Versions-Sprünge, kein Quellcode berührt); danach ist das Win-Gate grün.

**Umfang über die Ticket-Orakel hinaus (klein).** Unit-Tests in `commands.rs` (die Argument-Structs serialisieren genau die camelCase-Schlüssel, die Tauri erwartet) und in `backend.rs` (der Trait lässt sich ohne async-Runtime implementieren und treiben); `roundtrip.rs` führt zusätzlich die fünf getypten Payloads aus, für die es noch keine Szenario-Fixtures gibt (`locale`, `overlay-control`, `move-mode`, `global-key`, `app-storage-changed`), mit Formen direkt von den Emit-Stellen aus `contract.md` Abschnitt 2.

**Abhängigkeit `companion-core`.** Pflicht laut Ticket, wird derzeit von keinem Code benutzt — Platzhalter dafür, dass UI-Tickets ihre Payload-Structs auf die View-Model-Typen von companion-core stützen.

**API-Recherche.** `serde_json::value::RawValue` (Feature `raw_value`): trägt Payload-JSON unverändert, implementiert Serialize/Deserialize, aber kein `Clone` — daher trägt `AppEvent` nur `Debug`/`Serialize`/`Deserialize` (Quelle: serde_json-Quelltext in der lokalen Registry, `src/raw.rs`, Version 1.0.154). `Waker::noop()` ist seit Rust 1.85 stabil (Release Notes), Toolchain-Pin 1.99.1.

CHANGELOG-Zeile: - **companion-ipc (Ticket 20):** das IPC-Vertrag steht als Rust-Typen im neuen Crate `crates/companion-ipc`: 18 Event-Namen (`EventName`) und 59 Command-Namen (`CommandName`) als Enums mit `as_str`/`FromStr`/serde, der `AppEvent`-Umschlag mit unverändertem Payload-JSON (`raw_value`), getypte Payloads für `live`, `locale`, `overlay-control`, `move-mode`, `global-key`, `app-storage-changed`, `status`, `gameflow`, `summoner` (die übrigen Events bleiben rohes JSON, bis ein UI-Ticket ihren Typ ergänzt), Argument-Structs für die zwölf Overlay-Commands mit den camelCase-Schlüsseln, die Tauri erwartet, und der runtime-neutrale `trait Backend` (`invoke`, `subscribe`), der nativ und für `wasm32-unknown-unknown` baut. **Warum:** die Naht zwischen Backend und UI ist damit getestet, bevor Ticket 23 die Backend-Implementierung und die UI-Tickets ihre Fenster anschließen; `names.rs` und `roundtrip.rs` pinnen jeden Namen und jede Payload-Form gegen `generate_handler!` und die Szenario-Fixtures. **Gates:** `scripts/gates.sh rust`, `scripts/gates.sh win` und `cargo check --target wasm32-unknown-unknown -p companion-ipc` Exit 0; Mutationsproben in beiden Orakeln rot/gegrünt. Dazu ein Lock-Rand-Repair (`gpu-allocator` → windows 0.62.2), der das am Basis-Commit rote Win-Gate behebt.
