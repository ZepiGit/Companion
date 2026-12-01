# 22 — Overlay-Protokoll: Nachrichten, Framing, Sitzungslogik
Status: resolved
Blocked by: 20
Phase: P2
Type: task

## Ziel
`companion_ipc::protocol` definiert die Nachrichten zwischen Hauptprozess und Overlay-Prozess, kodiert sie als JSON Lines und fährt Client- und Server-Sitzung über jedes `AsyncRead + AsyncWrite` — nativ auf Linux getestet.

## Lies zuerst
- `src-tauri/src/native_overlay_bridge.rs:376-430` (bestehendes JSON-Lines-Framing, 64-KiB-Grenze) und `:474-528` (Schleife)
- `contract.md` Abschnitt 3

## Ändere/Erzeuge
- `crates/companion-ipc/src/protocol/{mod,message,codec,session}.rs`, `tests/protocol.rs`, `CHANGELOG.md`

## Dependencies
`tokio` mit den Features `io-util`, `sync`, `time`, `rt`, `macros` — nur für Nicht-wasm-Targets (`[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`).

## Schritte
1. `Message` (serde, `#[serde(tag = "t", rename_all = "camelCase")]`):
   - `Hello { protocol: u32, role: "host"|"overlay", pid: u32, hwnds: Vec<u64> }`
   - `Event { name, payload }` (Payload als `RawValue`)
   - `Request { id: u64, cmd, args }` · `Response { id, ok: Option<Value>, err: Option<String> }`
   - `Window { target: "overlay"|"loadscreen", visible: bool, rect: {x, y, width, height}, interactive: bool }`
   - `Bye { reason }`
2. `codec`: `encode(&Message) -> String` (eine Zeile, `\n` am Ende), `decode(&str) -> Result<Message, CodecError>`; `MAX_LINE_BYTES = 4 * 1024 * 1024`; längere Zeilen ergeben `CodecError::TooLong`.
3. `session`: `ClientSession` und `ServerSession` über generisches `AsyncRead + AsyncWrite`. Ablauf: beide senden `Hello` mit `PROTOCOL = 1`; bei abweichender Version `Bye` und Ende. Der Client bietet `invoke(cmd, args)` (ordnet `Response` per `id` zu, Timeout 5 s) und einen Event-Strom; der Server nimmt einen Handler `Fn(cmd, args) -> Future<Result<Value, String>>` und eine Event-Quelle.
4. Tests zuerst mit `tokio::io::duplex`: Hello-Austausch, Versionskonflikt, Event vom Server zum Client, Request/Response in vertauschter Antwortreihenfolge, Timeout, zu lange Zeile, kaputtes JSON (Sitzung endet mit Fehler, kein Panic).

## Orakel
`tests/protocol.rs` mit den sieben Fällen. Mutationsprobe: ändere `PROTOCOL` auf einer Seite, sieh den Versions-Test anschlagen.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`; `cargo check --target wasm32-unknown-unknown -p companion-ipc`

## Fertig, wenn
- Alle sieben Testfälle grün; der wasm-Check baut (das Modul `session` ist dort ausgeblendet).
- Commit `feat(ipc): add the overlay protocol, codec and session logic`.

## Grenzen
Kein Windows-Code in diesem Ticket; die Pipe folgt in Ticket 23.

## Answer
