# 27 — Overlay-Fenster, Move-Mode, Hold-Gating
Status: ready
Blocked by: 26, 24
Phase: P3
Type: task

## Ziel
Der Overlay-Prozess wendet die `Window`-Nachrichten des Hosts auf seine Fenster an, härtet sie wie heute, lässt Panels im Move-Mode verschieben und zeigt Hold-Panels nur bei gehaltener Taste.

## Lies zuerst
- `porting-map.md` Abschnitt 8, `src-tauri/src/win_overlay.rs:300-340` und `src-tauri/src/overlay_window.rs:40-160` (nur lesen)
- `ui/overlay.js` (Move-Mode ab `:235` und `:919`, Panel-Positionen `:87-97`, `PANEL_ANCHOR`, Hold-Logik ab `:212`), `ui/shared.js:910-940`
- `crates/companion-overlay/src/selftest.rs` (Ticket 08)

## Ändere/Erzeuge
- `crates/companion-overlay/src/{window,layout,drag}.rs`, `src/app.rs`, `src/selftest.rs`
- `tests/{layout,drag}.rs`, `CHANGELOG.md`

## Schritte
1. `window` (`cfg(windows)`): je `Window`-Nachricht `SetWindowPos` auf das Rect, zeigen ohne Aktivierung (`SW_SHOWNOACTIVATE`) oder verstecken, Passthrough gemäß `interactive`; danach `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` und Topmost neu setzen (bei `interactive` ohne `NOACTIVATE`). Die HWNDs gehen im `Hello` an den Host.
2. `layout` (pur): Startposition je Panel aus den Ankern (`PANEL_ANCHOR` in `overlay.js`), überschrieben durch `overlayPanelPos_v1`, begrenzt durch `companion_core::overlay::panels::clamp_panel_pos`.
3. `drag` (pur): Zustandsmaschine für das Ziehen eines Panels (Start, Bewegung, Ende → neue Position); am Ende schreibt die Shell `overlayPanelPos_v1` über `storage_set`. Im Move-Mode zeigt jedes Panel einen Rahmen und seinen Namen; ein Knopf „Fertig" ruft `set_overlay_move_mode(false)`.
4. Hold: `global-key` setzt je Taste gedrückt/losgelassen; `PanelGate` bekommt den Hold-Zustand über `hold_config_for` (`overlayHold_v1`, Default `Tab` für Hold-Panels wie im JS).
5. Erweitere den Selbsttest: nach einer simulierten `Window`-Nachricht stimmen Rect, Sichtbarkeit und Ex-Styles.

## Orakel
`tests/layout.rs` (Anker, gespeicherte Position, Clamp an allen vier Rändern), `tests/drag.rs`. Mutationsprobe am Clamp. Windows: „Offen bis Push: erweiterter Selbsttest".

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`

## Fertig, wenn
- Zuordnungstabelle: Move-Mode- und Hold-Fälle aus `overlay-w3-integration.test.mjs` und `overlay-cards.test.mjs` → neue Tests.
- Commit `feat(overlay): apply host window control, move mode and hold gating`.

## Grenzen
Der Host bleibt Entscheider über Sichtbarkeit; der Overlay-Prozess installiert keinen eigenen Foreground-Hook.

## Answer
