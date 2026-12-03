# 25 — The hidden loadscreen window is fully painted and buffer-swapped on every overlay frame
Status: resolved
Severity: medium
Kind: perf
Confidence: confirmed (traced into the eframe source)
Slice: OverlayIpcWin
Type: task

- Location: `crates/companion-overlay/src/app.rs:1422-1424`, `crates/companion-overlay/src/panels/loadscreen.rs:198-232`; eframe 0.37 `native/glow_integration.rs:1708-1858`
- What: in pipe mode the app always has `with_loadscreen_window()` (`main.rs:798`), and `ui()` calls `window.show(...)` → `ctx.show_viewport_immediate(...)` on every root frame. For an immediate viewport, eframe's `render_immediate_viewport` unconditionally:
  - runs a second `run_ui` pass and tessellates;
  - switches GL context and clears the whole surface (`egui_glow::painter::clear(...)`);
  - calls `paint_and_update_textures` and then `gl_surface.swap_buffers`.

  None of this checks whether the window is visible, and the viewport is built `.with_visible(false)` and stays hidden for the whole game.
- Trigger: every frame of the overlay, including the 60 fps periods above. That is a second full-size clear and swap per frame, plus possible extra vsync waits on the swap. [INFERENCE: the vsync stall is not measured.]
- Fix sketch: make the loadscreen a deferred viewport with its own repaint requests, or skip `show` (and its paint) while the host has it hidden and nothing is rendering. Keep the window alive with a minimal path so `hwnd_by_title` still finds it.

## Comments

- 2026-12-03 — fixed: Hidden loadscreen is a deferred viewport, no per-frame clear/swap.
