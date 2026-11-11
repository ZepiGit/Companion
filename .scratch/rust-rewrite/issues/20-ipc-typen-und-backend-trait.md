# 20 — `companion-ipc`: Event- und Command-Namen, Payload-Typen, `trait Backend`
Status: ready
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
