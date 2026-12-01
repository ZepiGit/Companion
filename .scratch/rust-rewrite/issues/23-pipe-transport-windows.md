# 23 — Named-Pipe-Transport unter Windows
Status: resolved
Blocked by: 22
Phase: P2
Type: task

## Ziel
`companion_ipc::pipe` stellt Server und Client einer benutzergebundenen Named Pipe bereit, über die die Sitzung aus Ticket 22 läuft.

## Lies zuerst
- `src-tauri/src/native_overlay_bridge.rs:296-375` (SID lesen, SDDL `D:P(A;;GRGW;;;<SID>)`, `ServerOptions`, `GetNamedPipeClientProcessId`)
- `crates/companion-ipc/src/protocol/session.rs`
- tokio-Doku `tokio::net::windows::named_pipe` (Quelle im Answer nennen)

## Ändere/Erzeuge
- `crates/companion-ipc/src/pipe.rs` (`#[cfg(windows)]`), `crates/companion-ipc/Cargo.toml`, `tests/pipe_windows.rs` (`#![cfg(windows)]`), `CHANGELOG.md`

## Dependencies
Unter `[target.'cfg(windows)'.dependencies]`: `tokio` zusätzlich mit `net`; `windows = "0.61"` mit `Win32_Foundation`, `Win32_Security`, `Win32_Security_Authorization`, `Win32_System_Pipes`, `Win32_System_Threading`.

## Schritte
1. `pipe_name() -> String`: `\\.\pipe\LoLCompanion.Overlay.<SID>` (SID des aktuellen Benutzers, gleiche Ableitung wie in der Bridge).
2. `listen() -> PipeServer`: duplex (`access_inbound(true)`, `access_outbound(true)`), `reject_remote_clients(true)`, `first_pipe_instance(true)`, `max_instances(1)`, Security-Descriptor mit derselben SDDL wie die Bridge.
3. `accept(expected_pid: u32)`: nach `connect()` die Client-PID über `GetNamedPipeClientProcessId` lesen; weicht sie von `expected_pid` ab, Verbindung trennen und weiter warten.
4. `connect() -> PipeClient`: öffnet die Pipe mit bis zu 20 Versuchen im Abstand von 250 ms.
5. Windows-Tests: Server und Client im selben Prozess tauschen `Hello` und ein Event aus (erwartete PID = eigene PID); ein Client mit falscher erwarteter PID wird abgewiesen.
6. Kopiere die SID/SDDL-Helfer; `native_overlay_bridge.rs` bleibt unverändert (die Zusammenführung steht in Ticket 43).

## Orakel
`tests/pipe_windows.rs`. Lokal beweist `scripts/gates.sh win`, dass der Code für Windows kompiliert. Trage ein: „Offen bis Push: `cargo test -p companion-ipc` unter Windows (Pipe-Tests)".

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Der Linux-Build von `companion-ipc` enthält `pipe` nicht und bleibt grün.
- Commit `feat(ipc): add the user-bound named pipe transport`.

## Grenzen
`src-tauri/` bleibt unverändert.

## Answer
