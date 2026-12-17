# AGENTS.md

Guide for every coding agent in this repository. `CLAUDE.md` imports this file; edit only here.

## Product boundary

LoL Companion is a Vanguard-safe League of Legends desktop app for Windows, written in Rust
(Dioxus main window, egui overlay process). Free, MIT, no ads, no paywall.

- **Rust only, and it stays that way.** All product code is Rust. Node exists solely as build and
  test tooling (`scripts/`, `tools/`, `tests/preview/`); a new feature is written in Rust.
- **Windows only.** Windows is the single target the app is built, tested and shipped for. Linux is
  not a target: no Linux build, packaging or `cfg` branch, and no CI job that builds or tests for it
  (`supply-chain` runs `cargo deny` on an Ubuntu runner; that checks lockfiles, not a Linux
  target). Work occasionally happens
  from a Linux device; that is a development convenience only, and a gate that fails there because
  of Windows-only code is expected, not a bug to fix.

**Read-only towards the game and the League client.** Data comes from the local Riot APIs (LCU,
Live Client Data), public stats sites and optionally the Riot Web API with the user's own key.
The app shows only what these sources deliver: no memory reads, no injection, no input automation,
no invented timers or values (D-04).

- The only writes are user-triggered opt-ins: `import_runes`, `import_spells` (LCU) and
  `set_borderless_windowed` (writes `game.cfg`). See D-01 in `docs/DECISIONS.md`.
- `native-overlay/` is frozen (D-70). The injection approval D-65 covers work on that folder only;
  ask Michel before touching it.
- Changes to `crates/companion-backend/src/{lcu_client,live_client,hold_keys,game_config}.rs` and
  `crates/companion-win/src/win_overlay.rs` sit on this boundary: re-read D-01 first and state in
  the report why the change stays inside it.

## Gates

Pick by what the change touches; a commit needs its gate green after the last edit.

| Change touches | Gate |
|---|---|
| Rust only (no markup, CSS, i18n, preview tooling) | `scripts/gates.sh rust` |
| UI, CSS, i18n, `tools/`, `tests/preview/`, `.design-sync/` | `scripts/gates.sh rust` and `npm run verify` |
| Dependencies or lockfiles | additionally `scripts/gates.sh supply` |

`scripts/gates.sh` and `package.json` are the source for what each stage runs. Single tests:
`cargo test -p companion-core --test build <name>`, `cd crates/companion-app && cargo test --test theme_tokens`.

Traps no config confesses:

- **Two workspaces.** `crates/companion-app` is excluded from the root workspace and has its own
  `Cargo.lock`. Root `cargo` commands skip it; run its checks from `crates/companion-app`.
  The shippable exe comes only from `npm run live:build`.
- **Git Bash linker.** coreutils `link` shadows MSVC `link.exe`. When linking fails there, run
  check/clippy/test as `cargo +stable-x86_64-pc-windows-gnu <cmd>`; `cargo fmt` works with the default.
- **Overlay tests.** `companion-overlay` test binaries crash sporadically with
  `STATUS_ACCESS_VIOLATION` under parallel threads. Rerun them with `-- --test-threads=1` before
  treating the crash as a finding.
- **`npm run verify`** needs the Dioxus CLI `dx` 0.7 and the `wasm32-unknown-unknown` target.
- **Right instance.** Playwright tests the build behind `NEXT_PORT`/`NEXT_BASE_URL`; rebuild
  `dist-next/` (`npm run next:build`) before trusting a result.
- **CI** (`.github/workflows/verify.yml`) does not run the Playwright family `app`; it is a local gate.

## Verification rules

1. Findings without live evidence stay observations; fix only what is reproduced (D-46).
2. The preview suite covers every page (main-window tabs, overlay, loadscreen). A new tab, panel or
   interactive element extends the tests and `tests/preview/interaction-manifest.js`.
3. Screenshot baselines exist per platform (`*-win32.png`, `*-linux.png`). Regenerate deliberately,
   on the platform you run on, prove stability with a second run, and report the other platform as open.
4. Goldens (`crates/companion-core/tests/golden/`, `crates/companion-overlay/tests/{golden,snapshots}/`)
   change only with an intended behavior change, evidence and a second run.
5. Preview mocks (`tools/preview/`, `tools/standalone/backend.js`, `backend_web.rs`) serve Vite,
   Playwright and the standalone file only; product code never depends on them.

## Architecture

Six crates. Details per crate: `docs/architecture/CRATES.md`.

| Crate | Role |
|---|---|
| `companion-core` | Domain logic without I/O: prefs, i18n, builds, recommendations, view-models, overlay card model |
| `companion-backend` | Devices and network: LCU, Live Client, providers, Data Dragon, image cache, SQLite, in-process host |
| `companion-app` | Dioxus app: window, tabs, state signals, write queue, web mock for the preview target |
| `companion-overlay` | egui overlay process: panels, move mode, self-tests |
| `companion-ipc` | The wire: `CommandName`, `EventName`, payloads, backend trait |
| `companion-win` | Win32 layer; keeps zero references to the crates above it |

- **Two processes, one exe.** `lol-companion.exe` runs the backend in-process and the Dioxus window;
  the overlay is the same binary with the `overlay` subcommand, fed over a pipe.
- **Events, no polling.** The backend pushes `EventName` events; the app attaches one handler per
  event in `crates/companion-app/src/state.rs`. App-triggered work goes through `CommandName`.
- **State in three layers.** `AppState` (Dioxus signals, one per concern) is the runtime source.
  `PrefStore` (`companion-core/src/prefs.rs`) mirrors persistence, and every write goes through the
  write queue (`write_queue.rs`: FIFO, ticket per write, rollback on error). SQLite
  (`companion-backend/src/storage.rs`) persists.
- **View-models.** Each tab computes its view in `companion-core` and renders it as `rsx!`; tests
  check the view-model directly and the page over SSR (`crates/companion-app/tests/*_ssr.rs`).
  What markup cannot express runs as a named `document::eval` script in its module.
- **Web target.** The same app crate builds as wasm against the mock; that is what `npm run verify`
  tests. Desktop-only code lives under `desktop/` and is covered by the Rust tests and the Windows CI.

## Conventions

- **Wire stability.** Command and event names, storage keys (`PrefKeys::*`, versioned `*_v1`),
  JSON shapes and shipped SQLite migrations stay byte-identical; extend additively, append migrations.
- **New command or event:** add it in `crates/companion-ipc` (the source of truth), in the backend
  handlers, and in the tables of `README.md`; `crates/companion-ipc/tests/names.rs` checks the tables.
- **i18n.** Visible text goes through `i18n_ctx::tr(lang, key)`; a new key in
  `crates/companion-core/assets/i18n.json` carries `en`, `de`, `es` and `ko`.
- **Colors.** State colors come from the semantic tokens (`--state-*`) in
  `crates/companion-app/assets/tokens.css`; contrast is at least 4.5:1.
- **Rust.** Errors leave a module as `Result`; `expect()` only for deliberate init. Page code sits
  behind `#[cfg(target_arch = "wasm32")]`.
- **Comments** are English and explain the why (invariant, contract, workaround).
- **Dependencies** are pinned on purpose (`Cargo.toml`, `deny.toml`); add one only with a stated reason.
- **Window.** Base and minimum size 1080×720; layouts fit 1080 px without horizontal scrolling.
- **Version** has one source: `version` in `crates/companion-app/Cargo.toml`.

## Workflow

- Subagents and parallel agents are welcome. Work ends on `main`; leave no branch behind.
- With green gates, commit, push to `origin/main` and `npm run live:build` (syncs the exe to the
  literal folder `%OUT%\`) proceed without asking Michel.
- Each commit with a user-visible effect adds a `CHANGELOG.md` entry: what changed in user terms,
  then the gate line with what ran and what stayed open.
- A decision that contradicts `docs/DECISIONS.md` or `docs/adr/` is named and justified in the
  report, then recorded there.

## Docs

- `docs/README.md`: index of all documentation.
- `docs/DECISIONS.md`, `docs/adr/`: read the entries for the area before changing its behavior.
- `docs/DEVELOPMENT.md`: dev server, preview scenario URLs, ports, snapshot regeneration, troubleshooting.
- `docs/LIVE_SUITE.md`: preview suite architecture, when a Playwright gate is red.
- `GLOSSARY.md`: domain terms; use them in names and reports.
