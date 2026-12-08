# Context
Repo `C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust, Windows 11, Git Bash). Read `CLAUDE.md` at the repo root first. The overlay is its own process (`lol-companion.exe overlay --pipe --host-pid <pid>`, code in `crates/companion-overlay`, egui/eframe, renderer glow with wgpu fallback): a transparent, topmost, click-through window covering the monitor, fed by the host over a pipe.

Problems found in the first real game after the Rust rewrite (read completely before editing): `.scratch/overlay-regression/findings-jungle-lag.md` (cause 3 "overlay redraws" and its fix proposal) and `.scratch/overlay-regression/findings-overlay-visibility.md` (U3, U5):
- The overlay requests repaints at 30 Hz for the danger-card pulse (`crates/companion-overlay/src/app.rs` ~1464) and for every heat-map fade frame, without checking whether the window is visible; only the heat-map paint itself checks (`app.rs` ~646-654). Each fade frame deep-copies the whole overlay store including the raw live JSON (`store.rs` ~755-766 → `app.rs` ~1191; `Parsed.raw` at `store.rs` ~83-86). A hidden window therefore burns CPU/GPU next to the game.
- The overlay process writes no diagnostics at all, so nobody can tell from the logs whether it ran, which renderer it chose, or which window state it applied.
- Nobody has ever verified that showing the overlay window leaves the foreground window alone.

# Rules
- Edit ONLY the Target files. If another file must change, do not edit it; report it.
- Do NOT run cargo, npm, builds, tests, formatters, gates or the self-test; do NOT launch anything (a League client is running); do NOT touch `CHANGELOG.md`/`README.md`; do NOT regenerate snapshots under `crates/companion-overlay/tests/*-snapshots/` (goldens are frozen — your change must not alter any rendered pixel); do NOT commit. The orchestrator compiles, formats and tests afterwards.
- You cannot compile: read each egui/eframe API at its definition in the pinned version; keep `#[cfg(windows)]` gating consistent (the crate builds and tests on Linux CI). No new dependencies (so no `tracing` in this crate — diagnostics go to stderr, see below).
- You may spawn agent `m4` as a read-only scout.

# Target
- `crates/companion-overlay/src/app.rs`
- `crates/companion-overlay/src/store.rs`
- `crates/companion-overlay/src/cli.rs`
- `crates/companion-overlay/src/selftest.rs`
(adapt other files of this crate only where a changed type of `Parsed.raw` forces it — list each one.)

# Change
1. **Repaint only when visible.** The pulse repaint request (`app.rs` ~1464) and the fade-frame repaint request must be issued only while the overlay window is actually shown (the state the `Window` message last applied). When the window becomes visible again, exactly one repaint is requested so the first frame is current. Move mode / preview / self-test behaviour stays as it is. Speech must keep working while hidden (it is triggered from incoming events, `store.rs` ~613-622 → ~958-981, not from painting) — verify and say so in a comment where the gate lives.
2. **Shallow store copy.** Wrap `Parsed.raw` (and any other large immutable payload copied per frame that you find on the path `store.rs` ~755-766 → `app.rs` ~1191) in `Arc` so a fade frame clones pointers, not JSON. Readers keep working through `Deref`; writers replace the `Arc`.
3. **Diagnostics on stderr.** Contract: single-line records `overlay: <event> key=value …` written with `eprintln!` (the host process pipes the child's stderr into `companion.<date>.log`; `attach_parent_console` in `cli.rs` already preserves a redirected handle — verify the `--pipe` path does not replace it). Events, each only when the value changes, never per frame: `start` (pid, host_pid, renderer=glow|wgpu, version), `pipe` (state=connected|disconnected|reconnecting), `window` (target=overlay|loadscreen, visible, x, y, w, h, interactive) when a `Window` message is applied, `renderer_fallback` (reason). Put the formatting in one small pure function per event so it is unit-testable; no personal data, no game content.
4. **Self-test check `focus.kept_on_show`** in `selftest.rs`: bring the self-test's helper window to the foreground, show the overlay window through the same code path the `Window` message uses (`window.rs`: `SW_SHOWNOACTIVATE`, `SWP_NOACTIVATE`), then assert `GetForegroundWindow()` is still the helper. If the helper could not become the foreground window in the first place (Windows refuses for background processes — see how `transparency.edge_magenta` handles an invalid measurement at ~914-917), report the check as skipped/invalid in the same way instead of failing. Follow the existing structure for check names, report JSON and the list of checks any test pins (search `crates/companion-overlay/tests` and `.github/workflows` for check-name lists and report what must be updated outside your files).
5. **Tests**: (a) a store test that a fade-frame snapshot shares the raw payload with the store (`Arc::ptr_eq`), (b) a pure test of the repaint decision (hidden → no pulse/fade repaint; visible → as before; hidden→visible → one repaint), (c) the diagnostic formatters.

# Acceptance
- With the window hidden the app issues no periodic repaint requests; with it visible, timing and pixels are identical to today (frozen goldens stay valid).
- A fade frame performs no deep copy of the raw live payload.
- stderr carries the four event kinds in the documented single-line format, each only on change.
- The self-test has the new check and cannot fail on machines where the helper cannot take the foreground.
- Final answer: changed files with one line each; new/changed signatures; the exact stderr line formats; places outside your files that pin self-test check names; tests added; anything you are unsure compiles.