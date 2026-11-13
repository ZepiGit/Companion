# 68 — Overlay: Evidenzalter auf einer monotonen Uhr
Status: ready
Blocked by: 28
Phase: P3
Type: bug

## Ziel
Gegatete Overlay-Panels gelten im echten Prozess als frisch, solange ihre Daten jünger als die Evidenz-TTL sind. Heute stempelt `crates/companion-overlay/src/main.rs` Events mit Unix-Millisekunden (`now_millis`, `state.apply(&event, Duration::from_millis(now_millis()))` bzw. `apply_event`), `app.rs` vergleicht mit egui `input.time` (Sekunden seit Prozessstart). In `gate.rs` (`fresh`) ergibt `now.checked_sub(received_at)` damit immer `None`: unter Windows ist kein gegatetes Panel je frisch. Die Tests merken es nicht, weil sie beide Zeiten konsistent injizieren.

## Herkunft
Fund aus Ticket 38 (Runde 4, OPEN), vom Orchestrator bestätigt: `main.rs:422` (Unix-ms) gegen `app.rs:392` (egui-Zeit) und `gate.rs:226`.

## Lies zuerst
- `crates/companion-overlay/src/gate.rs` (`fresh`, `EVIDENCE_TTL`), `app.rs` (`gate_input`, `ui`), `main.rs` (`now_millis`, Event-Loop), `store.rs` (`received_at`, `PageClock` aus Ticket 38), `catalog.rs` (`Clock` aus Ticket 28)
- `ui/overlay.js:943–948` (monotone und Unix-Hälfte der Frische-Prüfung)

## Schritte
1. Eine monotone Uhr (Prozessstart) für den Empfangsstempel und für `now` im Frame, injizierbar für Tests; vorhandene Uhren (`PageClock`, `catalog::Clock`) zusammenführen, wo es passt.
2. Die Unix-Hälfte aus `ui/overlay.js:943–948` nachbilden, falls der Payload eine Wanduhr trägt.
3. Regressionstest über den Produktionspfad: Event über den echten Stempelweg, Frame über den echten `now`-Weg → frisch; nach Ablauf der TTL → nicht frisch.

## Orakel
Der Regressionstest aus Schritt 3; Mutationsprobe: Stempel zurück auf Unix-Millisekunden → rot.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Commit `fix(overlay): judge evidence age on one monotonic clock`.

## Grenzen
Nur Overlay-Prozess; keine Änderung am Host oder an Payloads.

## Answer
