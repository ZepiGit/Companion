# 33 — Minimap-Layer: Timer, Inhibitoren, Relikte, Kalibrierwerkzeug
Status: ready
Blocked by: 32, 15
Phase: P3
Type: task

## Ziel
Auf der Minimap erscheinen manuelle Camp-Timer, Inhibitor- und Relikt-Countdowns an den richtigen Stellen; das Kalibrierwerkzeug setzt `minimapCalibration_v1`; der Minimap-Frame geht weiter an die Bridge.

## Lies zuerst
- `spec.md` „Muster: Overlay-Panel"
- `ui/minimap-timers.js` (ganz), `ui/inhibitor-timers.js` (`placement`), `ui/aram-heal-timers.js` (`drawables`), `ui/overlay.js` (`:1118-1135`, `publish_native_overlay_minimap`)
- `src-tauri/src/native_overlay_bridge.rs:32-130` (`MinimapFrame`, `Marker`, Grenzen: 32 Marker, TTL 1200 ms)
- Tests: `minimap-timers.test.mjs`, `aram-heal-timers.test.mjs`, `tests/preview/minimap-timers.spec.js`, `overlay-w2.spec.js`

## Ändere/Erzeuge
- `crates/companion-overlay/src/panels/{minimap_layer,minimap_tool}.rs`, `src/bridge_frame.rs`, `tests/{panel_minimap_layer,minimap_tool,bridge_frame}.rs`, Snapshots, `CHANGELOG.md`

## Schritte
1. Geometrie über `companion_core::minimap::resolve_geometry` (Kalibrierung oder Formel, DPI).
2. Layer zeichnet drei Markerarten: manuelle Timer (`minimapDuration_v1`), Inhibitoren (Gate `inhibitors_v1`), Relikte (aus `relic-timers`, nur Map 12, nur beobachtete Aufnahmen).
3. Kalibrierwerkzeug im Move-Mode: Rechteck ziehen und skalieren, speichern als `minimapCalibration_v1`; manuelle Timer per Klick auf die Minimap setzen.
4. `bridge_frame` (pur): baut aus den sichtbaren Markern den `MinimapFrame` in der JSON-Form der Bridge; die Shell sendet ihn über `publish_native_overlay_minimap` im selben Takt wie `overlay.js`.

## Orakel
kittest für Map 11 und 12, kalibriert und unkalibriert; `tests/bridge_frame.rs` vergleicht das JSON mit einem Golden-Fall aus dem JS. Mutationsprobe an der Marker-Obergrenze.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js`

## Fertig, wenn
- Zuordnung für die DOM-Fälle der drei Node-Tests und für `minimap-timers.spec.js`.
- Commit `feat(overlay): add the minimap layer and calibration tool`.

## Grenzen
`native_overlay_bridge.rs` bleibt unverändert. Relikte: nur sichtbares present→absent (DECISIONS D-66).

## Answer
