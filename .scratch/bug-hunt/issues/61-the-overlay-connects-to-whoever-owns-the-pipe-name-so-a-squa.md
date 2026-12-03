# 61 — The overlay connects to whoever owns the pipe name, so a squatter can hijack or block the connection
Status: resolved
Severity: low
Kind: security
Confidence: likely
Slice: OverlayIpcWin
Type: task

- Location: `crates/companion-ipc/src/pipe.rs:429-456` (client side), `pipe.rs:337-372,468-473` (server create); `crates/companion-app/src/desktop/host.rs:614-629,675-677`
- What:
  - The pipe name `\\.\pipe\LoLCompanion.Overlay.<SID>` is derivable (SIDs are not secret), and pipe names are machine-global.
  - The client `connect()` opens the name and starts the handshake without checking who the server is: no `GetNamedPipeServerProcessId` compared against the parent/host pid.
  - The host creates a fresh `listen()` per child run, so the name is free between restarts. If another user's process creates the name first (with its own ACL), the host's `CreateNamedPipe(FIRST_PIPE_INSTANCE)` returns `ERROR_ACCESS_DENIED`. `is_name_taken` retries for 2 s and then fails, and `supervise` loops forever: the real overlay never connects.
  - Meanwhile the overlay talks to the squatter. The squatter can send `Window` messages (make the overlay interactive, place it anywhere), fake storage snapshots and events, and it receives the overlay's `storage_set` values.
  - Impersonation is already limited by tokio's default `SECURITY_IDENTIFICATION`; the server-side pid check only protects the host.
- Trigger: a local process of another account pre-creates the pipe before app start or during an overlay restart window.
- Fix sketch: in `connect()`, check `GetNamedPipeServerProcessId` against the parent process (passed as `--host-pid`), and/or check the pipe owner SID. Keep one listener alive across child restarts.

## Comments

- 2026-12-03 — fixed: Client checks GetNamedPipeServerProcessId against --host-pid before any write.
