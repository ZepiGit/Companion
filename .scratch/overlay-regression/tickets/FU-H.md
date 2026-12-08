# Fix-up H — exclusive-fullscreen hint: withdraw, re-arm, worker lifetime, start-of-game flap

# Rules
- Repo `C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust, Windows 11, Git Bash). Read `CLAUDE.md` at the repo root first (English comments that explain why, no stray `unwrap()`, no new dependencies; i18n texts exist in en/de/es/ko).
- The working tree holds uncommitted fixes on top of commit `d4fb1e8`. Read `.scratch/overlay-regression/rereview-backend-overlay.md` completely (minor findings N3, N4, N5, N6 with path:line and proposed fixes) before editing.
- Edit ONLY the Target files. If another file must change, do not edit it; report it.
- Do NOT run cargo, npm, builds, tests, formatters or gates; do NOT launch anything (a League client is running); do NOT touch `CHANGELOG.md`/`README.md`; do NOT commit. Edit only; compilation, formatting and tests run centrally afterwards. Every `#[cfg(test)] mod` stays at the END of its file.
- Boundary: strictly read-only towards the game; this ticket only concerns our own hint about exclusive fullscreen.
- You may spawn agent `m4` as a read-only scout.

# Background
The backend publishes event `overlay-hint` with payload `{ "kind": "exclusive_fullscreen", "active": <bool> }` (`crates/companion-backend/src/overlay_window.rs`, `publish_fullscreen_hint`; signals: shell reports D3D fullscreen, overlay not reachable in z-order, `game.cfg` `WindowMode == 0` read once per game on a worker thread). The app consumer sets `facts.fullscreen_hint = active` (`crates/companion-app/src/settings/overlay/events.rs` ~127-136); the topbar shows a badge and opens a modal once per session on the rising edge (`crates/companion-app/src/topbar.rs` ~80-100, ~232-245).

# Target
- `crates/companion-app/src/topbar.rs`
- `crates/companion-backend/src/overlay_window.rs`
- the one backend file where the hint latch is reset today (the review names it for N4; `OnceLatch` `state.fullscreen_hint`, reset at ChampSelect — likely `game_watcher.rs` or `loadscreen_manager.rs`; edit only that one function)

# Change
1. **N3** — a hint that is raised and then withdrawn (`active:false`) leaves the modal open (`topbar.rs` ~239). When the hint is withdrawn, close the modal and hide the badge; a later real raise in a later game behaves as today (badge; the modal opens by itself only once per session). Add/adjust the SSR/unit test in `topbar.rs`'s test module next to the existing hint test (~404-416).
2. **N4** — the backend re-arms its latch only at ChampSelect, the app clears its flag at every game start: a game entered without ChampSelect (reconnect, app started mid-game) can never raise the hint. Re-arm the backend latch at the same moment a new game session begins on the backend side (the place that already knows "a game started", independent of ChampSelect), keeping the ChampSelect reset. Unit-test the re-arm decision if the surrounding code has tests.
3. **N6** — at game start the hint can be raised from the config signal alone and cleared again within ≤500 ms once the z-order probe says the overlay is reachable. Do not raise from the config-only signal before the live probes have produced their first result for this game (i.e. the config signal confirms/extends, it does not pre-empt); keep it able to raise when the live probes are inconclusive (`None`) after that first evaluation. Extend the pure decision function and its tests.
4. **N5** — the `game.cfg` worker thread is detached; make its lifetime bounded: one worker at a time (a pending read is not started again for the same game), and a result that arrives for an older game generation is discarded (the review says the latter is already correct — keep it). No join on the hook thread.

# Acceptance
- Raise → withdraw leaves neither badge nor modal; reconnecting into a fullscreen game raises the hint; no raise/clear flap in the first second of a borderless game with a stale `WindowMode=0`.
- Final answer: per finding one line (fixed how, path:line), the file/function chosen for N4, changed signatures, tests added, anything you are unsure compiles.
