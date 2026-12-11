# The crates

One page per crate: what it owns and what it must not own. The wire between the app and
the backend is `companion-ipc` — command names, event names, payloads, the `Backend` trait —
and it is the only thing both sides agree on.

```mermaid
flowchart TB
    APP["companion-app — Dioxus window, tabs, view models, write queue"]
    IPC["companion-ipc — CommandName, EventName, payloads, Backend trait"]
    BE["companion-backend — LCU, live client, providers, Data Dragon, SQLite, event stream"]
    CORE["companion-core — prefs, i18n, items, builds, live board, overlay cards, pet"]
    OV["companion-overlay — egui process: panels, move mode, gate clock"]
    WIN["companion-win — Win32 windows, click-through"]
    APP --> IPC
    APP --> BE
    OV --> IPC
    BE --> IPC
    IPC --> CORE
    BE --> CORE
    APP --> CORE
    OV --> CORE
    APP --> WIN
    WIN --> BE
    WIN --> IPC
```

## companion-core

Pure functions and data, no I/O, no threads, no rendering. It owns:

- `prefs` — the mirror store, the versioned keys (`*_v1`), the write tickets.
- `i18n` — the embedded catalog `assets/i18n.json` (`en`, `de`, `es`, `ko`; `fr` is an easter egg).
- `items`, `builds_model`, `rec_model`, `meta_chain` — the model layer behind the tabs.
- `live_board`, `overlay_cards`, `overlay/*` (Jungle, Wards, Timer) — the in-game board and the jungle tracker/route model.
- `overlay_cards` — the card registry, the overlay model and its decisions.
- `pet` — the crawler: grid, A*, bond, presence, pose plan.
- `tests/golden/` — the frozen goldens the JS produced.

It must not know about HTTP, SQLite, Win32 or Dioxus. Everything here is tested without a
runtime, which is why most behavior is pinned here.

## companion-backend

Everything that talks to the outside world: the LCU REST/WebSocket client, the live client
poll (port 2999), Data Dragon and CommunityDragon, the provider fetchers (op.gg, blitz.gg,
deeplol.gg, probuildstats, mobalytics, lolalytics), the image cache, and SQLite storage with
its forward-only migrations. It owns the event stream (`host.rs`) and the in-process backend
the desktop shell mounts (`inproc.rs`).

It must not render anything and must not know the app's view models. The read-only rule of
`CLAUDE.md` applies to its client modules in full.

## companion-app

The Dioxus desktop application: the frameless window, the five tabs, the tray, the view
models, the write queue, and the page-side hook machines that measure geometry or run the
pointer/caret logic the markup cannot express. `desktop/` holds the Windows shell,
`backend_web.rs` the mock that lets the same crate build as wasm for the preview suite.

It builds from its own workspace (`crates/companion-app/Cargo.toml`, own `Cargo.lock`) because
its web and desktop dependencies are target-scoped and its assets are compiled in:
`companion-backend` is a `cfg(not(target_arch = "wasm32"))` dependency (the wasm build talks to the
preview mock instead) and `companion-win` a `cfg(windows)` one. It must not
duplicate model logic: if a rule belongs to the product, it lives in `companion-core`.

## companion-overlay

The second process: egui panels, the load screen, the move mode, the gate clock that decides
which panel may paint, the preview runner and the self tests. It speaks to the app over the
pipe (`backend_pipe.rs`) using the same `companion-ipc` names, hydrates from the same runtime
snapshot and replays the same scenarios as the old overlay page.

It must stay independent of the app's UI crate — sharing only `companion-core` and
`companion-ipc` — so that a fault in one process cannot take the other down.

## companion-ipc

`CommandName`, `EventName`, their argument shapes and the `Backend` trait. Changing a name or a
field here is a wire change: both processes and the mocks (`tools/preview/`,
`tools/standalone/backend.js`) must follow in the same change, and `tests/preview/runtime-contract.spec.js`
fails until they do.

## companion-win

The Win32 layer: window creation helpers, the click-through region, foreground detection. Only
`companion-app` depends on it (`desktop/host.rs`). Its own dependencies are target-scoped
(`[target.'cfg(windows)'.dependencies]`): `companion-backend` for `Handle`/`AppState`/`OverlayWindows`,
`companion-ipc` for the window target and event names, `serde_json`, and the `windows` FFI crate —
on every other target the crate is empty.

## Build outputs

`cargo build -p companion-app` (from `crates/companion-app`) produces the shipped
`lol-companion.exe`; the overlay process is the same binary started with the `overlay`
subcommand. `cargo build -p companion-overlay` produces the `companion-overlay` dev
binary used for preview runs (`--preview …`). `npm run live:build` builds the app as
release and syncs the `%OUT%` folder. `dx build --platform web`
produces the wasm bundle the preview suite verifies, and `dx bundle` the NSIS installer.
