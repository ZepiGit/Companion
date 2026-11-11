# STATE — Rust-Rewrite

Stand: 2026-11-11 · Branch: `rewrite/p0-fundament` (gestapelt auf `chore/ci-supply-chain-gates`, PR #3, CI grün, offen)

## Vorgaben von Michel

- Umsetzung durch `worker-glm`-Subagenten (GLM-5.3-Flash, effort max), einer zur Zeit; die Hauptsitzung orchestriert.
- Kein Push. Tickets enden bei lokalen Gates und Commit.
- Overlay als eigener Prozess. Volle Parität, nichts entfällt.

## Entscheidungspunkte

| Nr | Frage | Entschieden durch | Ergebnis |
|---|---|---|---|
| D1 | Laufen die Backend-Tests (`src-tauri`) lokal, etwa unter wine? | Ticket 02 | offen |
| D2 | egui-Renderer: wgpu oder glow | Ticket 08 + Windows-CI | offen |
| D3 | `companion-app` im selben Workspace wie `src-tauri` (wry/tao-Konflikt)? | Ticket 09 | offen |

Fällt D1 negativ aus, zieht der Orchestrator Phase 4 (Tickets 40–44) vor Phase 2, damit das Backend
nativ auf Linux testbar wird, bevor Ticket 21 es ändert. Ticket 07 wartet dann auf Ticket 40.

## Fortschritt

| Ticket | Status | Commit | Notiz |
|---|---|---|---|
| 01 VM-Umgebung + Gates | resolved | `25e1064` | gcc 13.3, mingw-w64, Playwright; `rust`, `win` (1 min 55 s), `js` (709/709), `supply` grün. Vom Orchestrator nachgeprüft. |

## Wartet auf Windows-CI (bis Michel pusht)

| Ticket | Punkt |
|---|---|
