# 08 — Spike: egui-Overlay-Fenster mit Selbsttest
Status: ready
Blocked by: 03
Phase: P0
Type: spike

## Ziel
`crates/companion-overlay` existiert als lib + bin; `companion-overlay.exe --selftest` belegt unter Windows Transparenz, Click-through, Topmost und ein zweites Fenster, und ein egui_kittest-Test läuft nativ auf Linux.

## Lies zuerst
- `.scratch/rust-rewrite/porting-map.md` Abschnitt 8 (Fenstermechanik)
- `src-tauri/src/win_overlay.rs:300-340` (Hardening), `src-tauri/tauri.conf.json` (Fenster `overlay`, `loadscreen`)
- Doku (Quelle im Answer nennen): `egui::ViewportBuilder` (`with_transparent`, `with_always_on_top`, `with_mouse_passthrough`, `with_decorations`, `with_taskbar`), `egui::ViewportCommand::MousePassthrough`, eframe `NativeOptions` (Renderer wgpu/glow), `egui_kittest::Harness`, Multi-Viewport (`show_viewport_immediate` / `show_viewport_deferred`).

## Ändere/Erzeuge
- `Cargo.toml` (Mitglied `crates/companion-overlay`)
- `crates/companion-overlay/Cargo.toml`, `src/lib.rs`, `src/main.rs`, `src/selftest.rs`, `tests/smoke.rs`
- `scripts/gates.sh` (`NEUTRAL_CRATES` um `companion-overlay` erweitern), `CHANGELOG.md`

## Dependencies
`eframe = "0.37"`, `egui = "0.37"`; dev: `egui_kittest = "0.37"`. Unter `[target.'cfg(windows)'.dependencies]`: `windows` in derselben Version wie `src-tauri` (0.61) mit den Features `Win32_Foundation`, `Win32_UI_WindowsAndMessaging`, `Win32_Graphics_Gdi`.

## Schritte
1. **lib:** `pub fn demo_panel(ui: &mut egui::Ui, gold: u32)` zeichnet ein Label `Gold: <n>` und ein gefülltes Rechteck. Test zuerst in `tests/smoke.rs`: `Harness::new_ui` rendert `demo_panel` und findet das Label über `get_by_label`.
2. **bin, Normalstart:** ein randloses, transparentes, immer oberstes Fenster ohne Taskleisteneintrag mit Mouse-Passthrough, das `demo_panel` zeigt. Der Hintergrund ist vollständig transparent (`clear_color` liefert `[0.0; 4]`).
3. **bin, `--selftest`** (nur Windows, sonst Meldung „selftest requires Windows" und Exit 0):
   a. Lege ein opakes Hilfsfenster in Magenta (`#FF00FF`) an, 400×300 an Position (100, 100).
   b. Lege das Overlay-Fenster deckungsgleich darüber, transparent, mit einem opaken grünen Rechteck (`#00FF00`) in der Mitte.
   c. Lies die Ex-Styles des Overlay-HWND mit `GetWindowLongPtrW(GWL_EXSTYLE)` und prüfe `WS_EX_LAYERED`, `WS_EX_TRANSPARENT`, `WS_EX_TOPMOST`. Setze danach `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` von Hand und prüfe erneut.
   d. Schalte Passthrough per `ViewportCommand::MousePassthrough(false)` aus, prüfe, dass `WS_EX_TRANSPARENT` fehlt; schalte wieder ein, prüfe, dass es gesetzt ist.
   e. Lies nach drei gerenderten Frames den Bildschirm mit `BitBlt` vom Desktop-DC: der Pixel in der Mitte ist grün, ein Pixel am Rand des Fensters ist magenta.
   f. Öffne ein zweites Viewport (Loadscreen-Platzhalter) und prüfe, dass es einen eigenen HWND hat.
   g. Gib ein JSON aus (`{"styles": …, "passthrough": …, "transparency": …, "second_viewport": …, "renderer": "wgpu"|"glow"}`) und ende mit Exit 0 bei Erfolg, sonst 1.
4. Der Renderer ist per `--renderer wgpu|glow` wählbar; Default wgpu.
5. Baue das Windows-Binary lokal: `cargo build --locked --target x86_64-pc-windows-gnu -p companion-overlay`.

## Orakel
- Linux: `cargo test -p companion-overlay` grün (kittest findet das Label). Mutationsprobe: ändere den Label-Text, sieh den Test rot.
- Windows: der Selbsttest. Er läuft erst in der CI; trage ein: „Offen bis Push: `companion-overlay.exe --selftest` mit beiden Renderern; entscheidet D2".

## Gates
`scripts/gates.sh rust && scripts/gates.sh win`; `cargo build --locked --target x86_64-pc-windows-gnu -p companion-overlay`

## Fertig, wenn
- Der kittest-Test ist grün, das Windows-Binary linkt lokal.
- `selftest.rs` enthält alle sieben Prüfungen a–g.
- Unter `## Answer` stehen die gelesenen Doku-Quellen und der Aufruf für die CI.
- Commit `feat: add the egui overlay spike with a windows selftest`.

## Grenzen
Kein Zugriff auf `src-tauri/`. Das Hardening wird hier minimal nachgebaut; die gemeinsame Win32-Schicht entsteht in Ticket 23.

## Answer
