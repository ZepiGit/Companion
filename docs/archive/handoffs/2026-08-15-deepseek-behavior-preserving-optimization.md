# Behavior-Preserving Full-Codebase Optimization — Handoff

## Scope and acceptance criteria
Behavior-preserving optimization pass over LoLCompanion (Rust backend + Vanilla JS frontend).
Rule: no function/UX/feature change. Verified by the full gate (`npm run verify`: Unit + HMR + E2E)
and `cargo check / test / clippy -- -D warnings / fmt --check`. Baseline: npm verify EXIT 0
(Unit 155, E2E 30), cargo test 144/0, clippy clean, only `cargo fmt --check` dirty.

## Audit method
- Graphify mapping (LCU lifecycle, champ select, live client, draft intel, frontend state).
- Three read-only scout audits with a P0–P3 ledger: Rust (21 files, 11 668 LOC), Frontend
  (ui/* + tools/preview), Security/Tauri/network.
- Result: **no P0/P1**. 2×P2 + 9×P3 confirmed, all with behavior-preserving fixes. Each fix
  applied only where high confidence.

## Fixed (behavior-preserving)

### Rust — reliability/duplication
1. `src-tauri/src/lcu_client.rs` — LCU WebSocket handshake had **no timeout** (only local REST
   had 2s via local_http); a stalled/half-open wss connect could freeze the lifecycle reconnect
   loop. `run_lcu` now wraps the connect in `tokio::time::timeout(Duration::from_secs(8))`;
   on timeout it returns an `anyhow` error → identical to the existing connect-failure path
   (backoff). Regression risk low; verify: cargo test + clippy clean.
2. `src-tauri/src/lcu_client.rs` — the LCU Basic-auth header was derived inline in 2 places
   (`run_lcu`, `fetch_queue_mode`) instead of the existing `game_watcher::lcu_auth()`. Both now
   use the shared helper; removed the now-unused `base64` import. Also removed the
   `eprintln!("LCU-Lockfile ausgewaehlt: {}", candidate.path.display())` — a username-leaking
   stderr log (status is already emitted via the `lcu` event).
3. `src-tauri/src/meta.rs` — `fetch_champion_meta` interpolated a free-form frontend-supplied
   `champion_id` into a CDN URL path. Added `valid_champion_id()` ([A-Za-z0-9_-]{1,64}) and an
   8s client timeout (was `reqwest::Client::new()` with no timeout). `LazyLock` (std) replaces
   `OnceLock` + `get_or_init` per repo rule; the std `Mutex` stays (repo convention).

### Frontend — dead code + defensive sinks
4. `ui/champion.js` **removed** — entire file is dead in the shipped app (not in
   `storage.js` ENTRYPOINTS, no `<script>`, DOM targets absent from index.html) and was the
   only file interpolating fetched data into `innerHTML` templates. Removed its 2 tests in
   `ui/tests/feature-regressions.test.mjs` (source-reference test + behavior simulation), 86 lines.
5. `ui/main.js` — `fillHistory` was the only async refresh without a sequence guard (repo
   convention: recSeq/profileSession/…): rapid queue-filter changes could render the older
   response over the newer selection. Added `historySeq` snapshot + post-await check
   (`seq !== historySeq || !body.isConnected` → early return).
6. `ui/main.js` — removed dead `isAramMode()`; converted `applyLayoutOrder` drawer-widget label
   and `loadLobbyScout` name row from `innerHTML` template to `textContent`/`createElement`
   (textContent convention, no injection surface).
7. `ui/overlay.js` — `renderSkills` "next skill" line: `innerHTML` template string → DOM build
   (identical output).
8. `ui/tab-router.js` — removed dead `modeTabs()`.

### Formatting
9. `cargo fmt` applied (game_config.rs, match_history.rs formatting debt from prior work; pure
   whitespace, verified by diff review).

## Verification (exact reproduction)
```
npm run verify          → EXIT 0: Unit 153/153 (155 − 2 removed dead-file tests), E2E 30/30, HMR ok
cargo check --target x86_64-pc-windows-gnu → clean
cargo test  --target …  → 144 passed, 0 failed, 10 ignored
cargo clippy --target … --all-targets -- -D warnings → clean
cargo fmt --check       → clean
```

## Changed files
- src-tauri/src/lcu_client.rs, meta.rs (behavior fixes)
- src-tauri/src/game_config.rs, match_history.rs (fmt only)
- ui/main.js, overlay.js, tab-router.js (dead code + sinks)
- ui/tests/feature-regressions.test.mjs (removed champion.js tests)
- ui/champion.js (deleted)

## Known limits / non-goals
- Cert pinning for Riot's self-signed loopback TLS (SecurityAudit S1, P2): **not changed** —
  pinning only stays behavior-preserving while Riot's cert is stable; risk of breaking all LCU
  connections outweighs the local-single-user threat. Left as documented Produktiv-TODO in the
  module.
- Dev-only `ws://127.0.0.1:5173` origins in the shipped CSP (S4): not changed — required for
  `npm run dev` HMR; splitting dev/prod CSP needs a second config file.
- Constant dedup (shared UA/now_secs across mayhem/match_history/recommendations; 4th hand-rolled
  HTTP client in data_dragon.rs; Svelte-SSR helper copies): skipped — low value, differing types,
  medium churn; flagged in ledger.
- W4 (event-driven own-profile refresh): documented deliberate decision, not a bug — not touched.

## Integration notes
Single commit on `main` (session pattern per WORKFLOW_POLICY: end state is a commit on main).
No branches created. Backup ref `refs/backup/main-before-integration` untouched.
