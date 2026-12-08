# Overlay regression after the Rust rewrite — consolidated plan (2026-12-08)

Status: ready-for-agent · Base: `d4fb1e8` · Evidence: the four `findings-*.md` files in this folder.

## What actually happened (build-39, 2026-12-07/08)

1. **No overlay process at all (blocker).** The store holds `overlayRenderer_v1 = "webview"` (the Tauri-era
   default). Since ticket 63 that value means "draw nothing": `supervise` returns early, the overlay child is
   never spawned, yet the backend logs `visible=true`. Every user upgrading from the Tauri build is affected.
2. **Exclusive fullscreen.** A topmost window cannot be composed over an exclusive swapchain (D-70, by design).
   The rewrite lost the second detection signal (`hwnd() = None`), so the "use borderless" hint is unreliable
   and never logged.
3. **Borderless.** League really lost focus after each show; who took it is not logged. The foreground hook
   skips only the app's own process, not the overlay child (pre-rewrite both lived in one process).
4. **Jungle tracker lag.** No CPU hotspot. Capture session is torn down and rebuilt (new D3D11 device) on every
   focus flip/error without backoff; the overlay requests 30 Hz repaints and deep-copies its store while hidden.
   Voice-only output = overlay process alive, window hidden.
5. **"Several instances".** Design: main + overlay child + WebView2 helpers. Real defects: ghost tray icons on
   quit (`process::exit` skips `NIM_DELETE`), generic icon without tooltip, pre-rewrite Tauri exes without the
   single-instance lock still on disk, child exits/boot never logged, exe needs `assets\` next to it.

## Wave 1 (parallel, disjoint files)

| Ticket | Owner files | Findings |
|---|---|---|
| A — overlay child always starts, supervised and logged | `companion-app/src/desktop/host.rs`, new `desktop/overlay_child.rs`, `tests/desktop_shell.rs` | D1 D4 U1 U5 R1 R2 |
| B — remove the dead "Natives Overlay (Beta)" switch | `settings/overlay/{globals,runtime}.rs`, `companion-core` `overlay_cards/{native,model}.rs`, `settings_model.rs`, `prefs.rs`, their tests, `tests/preview/{interaction-manifest.js,next/overlay.spec.js}` | D1 R1 |
| C — foreground gate, fullscreen hint, child window handles | `companion-win/src/win_overlay.rs`, `companion-backend/src/{overlay_windows,overlay_window}.rs` | U2 U3 U4 R3 R4 N4 |
| D — capture lifecycle (grace, backoff, device reuse, logs) | `companion-backend/src/{jungle_tracker,augment_capture,augment_overlay}.rs` | jungle 1 2, R5 |
| E — overlay process: diagnostics, repaint gating, shallow store copy, focus self-test | `companion-overlay/src/{app,store,cli,selftest}.rs` | jungle 3, U5 |
| F — quit teardown, tray/window identity, visible start failures | `companion-app/src/desktop/{chrome,tray,window}.rs`, `src/main.rs`, new `tests/desktop_quit.rs` | D2 D6 D7 |

Contracts between tickets:
- A stops reading `overlayRenderer_v1`; B deletes `overlay_cards::native`. Neither references the other's items.
- E writes single-line diagnostics to stderr; A pipes the child's stderr into the host log.
- C adds `NativeWindows::set_child(Option<ChildProcess>)`; wave 2 calls it from `host.rs`.
- `desktop/mod.rs` re-exports are added by the orchestrator after the wave.

## Wave 2 (after wave 1 is green)

- G — `host.rs`: call `set_child` after the child is accepted / cleared; real `NoShellWindow::primary_monitor`.
- H — embed `assets/` in the exe (`use_asset_handler` over an `include_bytes!` table), drop the copy step in `scripts/launch-latest.ps1`.
- Docs: `README.md` (switch removed, `COMPANION_OVERLAY=off`), `CHANGELOG.md`.

## Not in this change (decision for Michel)

- PE icon/VERSIONINFO resources need a new build dependency (`embed-resource`) and a resource compiler in every toolchain.
- Deleting the Tauri-era exes (`%OUT%\build-33..36`, Desktop `lol-companion (1|2|4).exe`).
- R6 (augment session restart on `queue_id=None`) is pre-existing, not a rewrite regression.
- Overlays over exclusive fullscreen stay unsupported (D-70).
