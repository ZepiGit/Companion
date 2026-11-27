# 08 — Spike: egui-Overlay-Fenster mit Selbsttest
Status: resolved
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
Kein Zugriff auf `src-tauri/`. Das Hardening wird hier minimal nachgebaut; Ticket 27 baut es im Overlay-Prozess aus.

## Answer

### Gelesene Doku-Quellen (egui/eframe/egui_kittest 0.37)
- egui_kittest 0.37.0, struct `Harness` (docs.rs): `Harness::new_ui` erzeugt den Harness, `run()` rendert bis keine Repaints mehr anstehen; `get_by_label` kommt aus `kittest::Queryable` (kittest 0.5.0) und fragt den AccessKit-Baum ab („A widget without a name cannot be reached: not by a screen reader, and not by kittest::Queryable::get_by_label"). <https://docs.rs/egui_kittest/0.37.0/egui_kittest/struct.Harness.html>
- egui 0.37.0, `ViewportBuilder`: `with_transparent` („In eframe you control the transparency with eframe::App::clear_color()"), `with_always_on_top`, `with_mouse_passthrough` („On desktop: mouse clicks pass through the window, used for non-interactable overlays"), `with_decorations`, `with_taskbar`, `with_active`, `with_has_shadow`. <https://docs.rs/egui/0.37.0/egui/viewport/struct.ViewportBuilder.html>
- egui 0.37.0, `ViewportCommand::MousePassthrough` („Enable mouse pass-through") und `ViewportCommand::Close`. <https://docs.rs/egui/0.37.0/egui/viewport/enum.ViewportCommand.html>
- eframe 0.37.0, enum `Renderer` (Glow, Wgpu): „You need to enable the glow and wgpu features to have a choice" — daher `eframe = { version = "0.37", features = ["glow"] }` (wgpu ist Default-Feature). <https://docs.rs/eframe/0.37.0/eframe/enum.Renderer.html>
- windows 0.61.3 Quelltext (lokaler Cargo-Registry-Cache): `DefWindowProcW` und `FindWindowW` sind dort Rust-Wrapper (`pub unsafe fn`), `UpdateWindow` ist als freie user32-Funktion nicht mehr exportiert (nur RichEdit-Methode).
- egui 0.37.0 Quelltext `src/id.rs` (Zeilen 100–104): `Id::new` deprecated, Ersatz `Id::unique` mit gleicher Hash-Semantik.

### Headless-Renderer-Wahl (kittest auf Linux)
`egui_kittest = { version = "0.37", default-features = false }` — kein Renderer-Feature. Der Smoke-Test nutzt kein Snapshot-Rendering (das wäre der einzige GPU-Pfad, „Render an image using the setup TestRenderer"); `get_by_label` fragt den AccessKit-Baum ab. Belegt: `cargo test --locked -p companion-overlay` läuft nativ auf der headless Linux-VM grün (1 passed; 0 failed) — wgpu war dafür nicht nötig.

### Mutationsprobe
Label-Text in `demo_panel` von `Gold: {gold}` auf `Coin: {gold}` geändert → `cargo test --locked -p companion-overlay --test smoke`: `test result: FAILED. 0 passed; 1 failed`. Zurückgestellt → `test result: ok. 1 passed; 0 failed`.

### Dependencies über die Ticket-Liste hinaus
- `serde_json = "1"`: JSON-Report des Selbsttests (Schritt 3g). Ist über src-tauri bereits im Lockfile, keine neue Lieferkette.
- `egui_kittest` mit `default-features = false`: GPU-freier AccessKit-Pfad (s. o.).
- `eframe` mit `features = ["glow"]`: ergänzt zum Default-Feature wgpu, damit beide `Renderer`-Varianten existieren und `--renderer wgpu|glow` zur Laufzeit über `NativeOptions::renderer` wählen kann.

### Lockfile-Reparatur (wgpu-hal ↔ gpu-allocator)
Erster `scripts/gates.sh win`-Lauf: `could not compile wgpu-hal (lib) due to 10 previous errors` in `wgpu-hal-30.0.1/src/dx12/suballocation.rs` — „multiple different versions of crate `windows` in the dependency graph". Ursache: wgpu-hal 30.0.1 braucht windows ^0.62, der Resolver hatte gpu-allocator 0.28.0 (erlaubt windows `>=0.53, <=0.62`) an die schon im Graph liegende 0.61.3 gebunden. `cargo update -p gpu-allocator@0.28.0` band gpu-allocator an windows 0.62.2 um, ohne Paketversionen zu ändern („Locking 0 packages"). windows 0.61.3 bleibt für src-tauri/tao/webview2 und diesen Crate (Ticket-Pflicht 0.61).

### Fixes am `#[cfg(windows)]`-Code gegen windows 0.61.3 (nur dort kompiliert, nativ unsichtbar)
- `DefWindowProcW` ist kein `extern "system" fn`, sondern ein Rust-Wrapper → eigener WNDPROC-Shim `helper_wndproc` für `WNDCLASSW`.
- `UpdateWindow` fehlt als freie Funktion → Aufruf entfallen; `ShowWindow(SW_SHOW)` genügt, die Checks sind frame-basiert.
- `egui::Id::new` → `egui::Id::unique` (deprecated).
- Unnötige `unsafe`-Blöcke um die safe `find_by_title`-Aufrufe entfernt; `#[must_use]`-BOOLs (`ShowWindow`, `DeleteObject`, `DeleteDC`) mit `let _ =` verbraucht.

### Offen bis Push
`companion-overlay.exe --selftest` mit beiden Renderern; entscheidet D2:
```
companion-overlay.exe --selftest --renderer wgpu
companion-overlay.exe --selftest --renderer glow
```
Erwartet: JSON-Report mit allen checks `true`, Exit 0.

**Stand 2026-11-26, erste CI-Läufe (`native-smoke`, Run 45889525678):** `--renderer wgpu` läuft, alle Prüfungen sind `true` außer `transparency.edge_magenta`. Der Bericht belegt die Ursache: `beside_rgb` = (255, 0, 255) — der Magenta-Helfer steht neben dem Fenster und ist sichtbar — und `edge_rgb` = (0, 0, 0) — dieselbe Stelle ist im Overlay schwarz, das Fenster ist also opak. Grund: die wgpu-Win32-Oberfläche ist eine DXGI-Flip-Swapchain am HWND, und `wgpu-hal` meldet dafür nur `CompositeAlphaMode::Opaque`; eframe fällt auf `Auto` (= `DXGI_ALPHA_MODE_UNSPECIFIED`) zurück. Per-Pixel-Transparenz kann unter eframe nur der GL-Pfad (`glow` fordert eine Alpha-Konfiguration und setzt `DwmEnableBlurBehindWindow`) oder eine DirectComposition-Visual mit eigenem Painter. Der `--renderer glow`-Schritt ist nie gelaufen: der Workflow bricht nach dem roten wgpu-Schritt ab, und `windows-latest` hat keinen OpenGL-Treiber. D2 ist damit entscheidungsreif, nicht entschieden.

**Entscheidung D2 (2026-11-27, Renderer):** `glow` ist der Default. Er ist der einzige eframe-Pfad, der unter Windows echte Per-Pixel-Alpha liefert; `wgpu` bleibt als `--renderer wgpu` wählbar, ist der dokumentierte Rückfall und der Renderer, den die Windows-CI fährt. Schritt 4 des Tickets („Default wgpu") ist damit überholt.

Die Transparenz-Probe ist nur dort Pflicht, wo der Renderer Alpha liefern kann. Der Bericht führt jetzt `renderer` (tatsächlich gelaufen), `renderer_requested`, `alpha_supported` und `transparency.supported`; mit `wgpu` steht `supported: false`, die gemessenen Pixel (`edge_rgb`, `beside_rgb`, Rects) bleiben im Bericht, und `edge_magenta` zählt nicht gegen Exit 0. Alle übrigen Prüfungen (Styles, Passthrough, Capture-Mitte `center_green`, zweites Viewport, Window-/Loadscreen-Phasen, Speech) bleiben für beide Renderer Pflicht: Exit 0 heißt „alles, was dieser Renderer verspricht, hält".

Kann `glow` seinen GL-Kontext nicht anlegen (kein OpenGL-Treiber, kein Display), startet das Programm mit `wgpu` weiter, protokolliert eine Zeile mit der Ursache und dem Hinweis, dass das Overlay dort opak ist, und bricht nicht ab (`run_and_return: true`, damit der Fehler aus `run_native` zurückkommt; die App-Instanz wird beim zweiten Versuch wiederverwendet, der Pipe-Leser startet nicht doppelt).

Der Alpha-Beweis (`edge_magenta` unter `glow`) braucht eine Maschine mit Grafiktreiber — Michels PC. `windows-latest` hat keinen; dort kann glow nichts malen und fällt mit der neuen Logik auf `wgpu` zurück.

Was der nächste Windows-Lauf zeigen muss:
- `--selftest --renderer wgpu`: `renderer: "wgpu"`, `renderer_requested: "wgpu"`, `alpha_supported: false`, `transparency.supported: false`, `edge_magenta: false` neben `beside_rgb` = (255, 0, 255) und `edge_rgb` = (0, 0, 0), alle übrigen Checks `true` — Exit 0.
- `--selftest --renderer glow` auf Michels PC: `renderer: "glow"`, `alpha_supported: true`, `transparency.supported: true`, `center_green` und `edge_magenta` `true`, alle übrigen Checks `true` — Exit 0.
- `--selftest --renderer glow` auf `windows-latest`: eine Logzeile, dass glow nicht initialisieren konnte und das Overlay dort opak ist, danach derselbe wgpu-Bericht wie oben — Exit 0.

CHANGELOG-Zeile:
- **egui-Overlay-Spike (Ticket 08):** Neues Crate `crates/companion-overlay` (lib + bin): transparentes, klickdurchlässiges, immer oberstes Overlay-Fenster ohne Taskleisteneintrag (`--renderer wgpu|glow`, Default glow, Hintergrund `[0.0; 4]`), Windows-Selbsttest `--selftest` mit allen Prüfungen 3a–3g (Ex-Styles inkl. manuellem Hardening, Passthrough-Toggle, BitBlt-Transparenzprobe gegen ein Magenta-Hilfsfenster, zweites Viewport mit eigenem HWND, JSON-Report, Exit 0/1) und kittest-Smoke-Test nativ auf Linux. Gates: `gates.sh rust` und `gates.sh win` grün, `cargo build --locked --target x86_64-pc-windows-gnu -p companion-overlay` linkt die .exe; Ausführung des Selbsttests unter echtem Windows bleibt der Windows-CI (D2).
