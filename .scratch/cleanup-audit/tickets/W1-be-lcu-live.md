# Ticket W1-be-lcu-live

## Owned paths
- `crates/companion-backend/src/game_config.rs`
- `crates/companion-backend/src/game_watcher.rs`
- `crates/companion-backend/src/hold_keys.rs`
- `crates/companion-backend/src/lcu_client.rs`
- `crates/companion-backend/src/live_client.rs`
- `crates/companion-backend/src/match_history.rs`


## Context
LoL Companion is a Windows-only Rust desktop app (Dioxus main window, egui overlay process). Repo root is the current working
directory. Crates: `companion-core` (pure logic), `companion-backend` (LCU, live client, providers, SQLite), `companion-app`
(Dioxus app, OWN cargo workspace, depends on core, ipc, backend, overlay, win), `companion-overlay` (egui overlay, depends on core, ipc),
`companion-ipc` (wire contract), `companion-win` (Win32 layer, depends on backend, ipc). The same app crate also builds for wasm
(`#[cfg(target_arch = "wasm32")]`) for the preview/Playwright suite. `#[cfg(windows)]` code is live product code.

You implement findings of a read-only cleanup audit that the audit lead verified against the code at commit `5d12682`.
Three commits landed since, so line numbers may have shifted and locations are often truncated ("…"): locate every item by its
symbol names. The items below are grouped by file. The same issue is often reported by several auditors; treat those as one item.

## Rules (binding)
1. **Owned paths only.** Edit only files under "Owned paths". Other agents edit the rest of the repo at the same time. If an item
   needs an edit outside your paths, do not make it; report it under "Needs another area". Never revert or reformat other code.
2. **Verify before you change.** For every item, search the whole repo for the symbol: all six crates (`src` and `tests`),
   `tests/preview`, `tools`, `scripts`, strings inside `document::eval`/`rsx!`/JS string constants, macros, `#[cfg(windows)]`,
   `#[cfg(test)]`, `#[cfg(target_arch = "wasm32")]` code, `pub use` re-exports. If the code contradicts the item, skip it and say why.
3. **Allowed changes, by class:**
   - DEAD: zero references anywhere, tests included → delete completely (item, imports, doc comments, re-exports, now-unused helpers).
     A struct field that is written but never read → delete the field and its writes, unless the struct derives `Serialize`/`Deserialize`
     and is sent over IPC or persisted (then skip).
   - DEAD WITH OWN TESTS: the only callers are unit tests inside the same file that exercise nothing but this item → delete the item
     and those tests, and list every deleted test by name with your search proof. If such a test also asserts behavior of live code, skip.
     Tests in a `tests/` directory are outside your paths → skip and report.
   - TEST-ONLY: production item used only by `#[cfg(test)]` code of the same crate → put it behind `#[cfg(test)]` (or move it into
     the test module). If integration tests (`tests/` directories) or another crate use it → skip and report under
     "Needs test-support feature".
   - DUPLICATE: copies that behave identically for every input → keep the existing, most central one and point the callers at it.
     If the copies differ in any edge case (NaN, empty, negative, unknown value, error handling, limits, locale, trimming) → skip and
     report the difference. Do not create new shared modules outside your paths.
   - VISIBILITY: narrow `pub` to `pub(crate)` or private only when nothing outside the crate/module uses it.
   - COMMENT: fix or remove a stale comment that an item names.
4. **Never touch:** IPC command/event names (`CommandName`, `EventName`), payload JSON shapes and serde attributes, storage keys
   (`PrefKeys`, `*_v1` strings), SQLite `MIGRATIONS`, CLI flags, golden and snapshot files (`tests/golden`, `*-snapshots`), i18n keys,
   the bundle id, the `__TAURI__` runtime strings, `native_overlay_bridge.rs`, `bridge_frame.rs`, the shell-window layer
   (`OverlaySwitch`, `LoadscreenSwitch`, `NoWindow`, `NO_WINDOW`, `shell_state`, `activate_with`), the OP.GG trends HTML fallback,
   the boots id lists, any `js_round` variant, the LCU write path (`lcu_post`, `lcu_delete`, `lcu_patch`, `import_runes`,
   `import_spells`), and `lcu_client.rs`, `live_client.rs`, `hold_keys.rs`, `game_config.rs`, `win_overlay.rs` unless an item
   below names the exact change.
5. **No behavior change.** UI output, events, persisted data, network requests, timing and log semantics stay as they are, unless an
   item marked EXPLICIT says otherwise. No performance work, no renames, no reformatting, no new dependencies beyond the items.
6. Never delete, skip or weaken a test except under rule 3 "DEAD WITH OWN TESTS" or when an item marked EXPLICIT names the test.
7. Comments are English and explain why; no ticket or finding ids in code.
8. Do not run builds, tests, linters or formatters, and no git command that writes (no commit, stash, checkout, reset).
   The orchestrator runs the gates. Because you cannot compile: after every deletion or move, search the symbol again across the
   repo and check `use` lists, `mod` declarations, re-exports, match arms, struct literals and tests. Use `lsp` references and
   diagnostics if available. Do your own searches; do not spawn other agents.
9. Item tags: `[OK]` lead-verified and classified as safe; `[CHECK]` lead-verified, but decide from the code whether a concrete,
   behavior-preserving change remains (the lead's note limits what is allowed); `[E3-TEST]` the lead says tests are involved:
   only rule 3 "DEAD WITH OWN TESTS" or "TEST-ONLY" may apply, otherwise skip; `[WAVE2-JS]` JS-semantics helpers
   (`truthy`, `number`, `js_string`, whitespace): do NOT change in this ticket, they are merged centrally later; `[EXPLICIT]` a
   change written out in full in this ticket.

## Report
Write `.scratch/cleanup-audit/reports/W1-be-lcu-live.md` (create it) and repeat a short summary as your final answer:
- `## Done`: one line per item id: files changed, what was removed/moved/merged, rough lines removed and added.
- `## Deleted tests`: every deleted test by name and file, with the proof it only exercised dead code. "none" if none.
- `## Skipped`: one line per item id with the reason (already gone, contradicted by code, behavior differs, …).
- `## Needs another area`: item id, the outside file and the exact edit that is needed there.
- `## Needs test-support feature`: item id, symbol, and which integration tests or crates use it.
- `## Checks for the orchestrator`: commands or tests most likely to show a problem with your changes.

## Explicit items and orchestrator decisions
- [EXPLICIT] X1, hardening of `get_collection_asset` in `game_watcher.rs` (approved behavior fix):
  - Today the shared client follows redirects by default and the host check runs only on the final URL, so a redirect to another host is requested before it is rejected, although the doc comment promises "makes no request". Without `Content-Length` the whole body is buffered before the 5 MiB limit applies.
  - Required: no request is ever sent to a host other than `https://cdn.communitydragon.org:443`. Use a client that does not follow redirects on its own, or validate every hop before following it; `crate::http::external_with_redirect` in `http.rs` already exists for this purpose (read it; `http.rs` is not yours to edit).
  - Required: read the body in chunks and stop with the existing error "Asset ist zu groß" as soon as more than 5 MiB arrived, with or without `Content-Length`.
  - Keep the existing error strings, the MIME allow-list, the `identity` encoding header and the data-URI result. Fix the stale comment about the unused handle only if it is wrong.
  - Tests: extract the pure decisions (URL allow check for a hop, bounded accumulation of chunks) into small private functions and unit-test them: allowed URL, wrong host, wrong scheme, wrong port, credentials in URL, redirect target on another host, body exactly at the limit, body one byte over the limit without a length header.
- [EXPLICIT] X2: the file-system tests at the end of `lcu_client.rs` (around line 1349) use fixed paths under `std::env::temp_dir()`. Switch them to `tempfile::tempdir()` (already a dev-dependency), keeping every assertion.
- [EXPLICIT] Allow-list for the sensitive files `lcu_client.rs` and `live_client.rs` (nothing else in them may change):
  - `ChampSelectState.champ` and `.mode` are written (around `lcu_client.rs:792`) and never read: delete both fields and their writes. First check where `ChampSelectState` is defined; if it is defined outside your paths (for example `state.rs`), make no edit and report the exact edits under "Needs another area". Same for `LoadingState.start_cause` (`end_cause` IS read and stays).
  - Transport equality: `port == … && token == …` is compared by hand in several places. Only if `Lcu` has exactly the two fields `port` and `token` AND already derives `PartialEq`, replace the manual comparisons in your files with `==`. If `Lcu` lacks the derive (it is defined in `state.rs`, outside your paths), change nothing and report it.
- NOTE: every other finding about `lcu_client.rs`, `live_client.rs`, `hold_keys.rs`, `game_config.rs` is out of scope. `match_history.rs` and the non-LCU-write parts of `game_watcher.rs` follow the normal rules.

## Findings by file (14 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### crates/companion-backend/src/game_watcher.rs
- [CHECK] Q-be-runtime-sol-p1-solnach:F5 (bestätigt) `crates/companion-backend/src/game_watcher.rs:1313–1358` | Skin- und Array-Metadatenloader wiederholen dieselbe Cache-/Fetch-Logik || = DUP-cross-crate-sol-p2s2 F5 (skin_meta/cdragon_meta)
- [CHECK] Q-be-runtime-sol-p1-solnach:F1 (abgeschwächt) `crates/companion-backend/src/game_watcher.rs:1730–1765, 2053–2139` | Collection-Vertragstest verwendet eine zweite Implementierung des Antwortaufbaus || = DUP-cross-crate-sol-p2s2 F1; Differenz konkret belegt: Testhelfer (game_watcher.rs:2063) setzt skins auch bei leerer Liste, Produkt (:1729) nicht. Testqualität, kein Produkt-Cleanup
- [CHECK] DC-be-jungle-muse:F3 (bestätigt) crates/companion-backend/src/game_watcher.rs:1313-1357 | skin_meta dupliziert cdragon_meta || deckt sich mit T5 (Skin-JSON und CDragon-Metadaten-Abruf 2× im game_watcher)

### crates/companion-backend/src/lcu_client.rs
- [CHECK] Q-be-runtime-sol-p2:F5 (bestätigt) `crates/companion-backend/src/lcu_client.rs:790-795`, `crates/companion-backend/src/lcu_cl… | `ChampSelectState` führt zwei ausschließlich beschriebene Felder mit || = ChampSelectState.champ/mode write-only (BE-seam-persistence-sol F5)
- [CHECK] DC-be-seam-kimi-p2:F1 (bestätigt) `crates/companion-backend/src/lcu_client.rs:792-793,1032-1035` | `ChampSelectState` enthält zwei ausschließlich geschriebene Felder || = ChampSelectState.champ/mode write-only (DC-be-seam-sol F4)
- [CHECK] Q-be-runtime-sol-p2-solnach:F3 (bestätigt) `crates/companion-backend/src/lcu_client.rs:792–793,1032–1036` | Schreibgeschützte Altlasten aus `ChampSelectState` entfernen || = ChampSelectState.champ/mode write-only (BE-seam-persistence-sol F5, DC-be-seam-sol F4)
- [CHECK] DC-be-seam-sol:F4 (bestätigt) `crates/companion-backend/src/lcu_client.rs:792–793`, `:1032–1035`; `crates/companion-back… | Drei interne Sitzungsfelder werden geschrieben, aber nie gelesen || ChampSelectState.champ/.mode und LoadingState.start_cause nur geschrieben (end_cause wird gelesen). lcu_client.rs sensibel
- [CHECK] BE-seam-persistence-muse:F5 (bestätigt) crates/companion-backend/src/lcu_client.rs:1030-1035 (Felder), 789-794 (Schreibzugriffe) | ChampSelectState.champ/.mode werden geschrieben, nie gelesen || ChampSelectState.champ und .mode werden nur in lcu_client.rs:792-793 geschrieben, gelesen nie (grep). lcu_client ist eine sensible Datei; Entfernen nur mit Sorgfalt.
- [CHECK] DC-be-seam-muse:F8 (bestätigt) crates/companion-backend/src/lcu_client.rs:1032-1036, 792-793 | `ChampSelectState.champ` und `.mode` werden geschrieben, aber nie gelesen || deckt sich mit T3 (ChampSelectState.champ/mode write-only); lcu_client.rs sensibel, nur Feldentfernung

### crates/companion-backend/src/live_client.rs
- [CHECK] Q-be-runtime-muse-p2:F6 (bestätigt) crates/companion-backend/src/live_client.rs:61-67,120-126; crates/companion-backend/src/lc… | Transport-Vergleich (`port == && token ==`) sechsmal handgestrickt statt `Lcu`-Gleichheit || Deckt sich mit dem bestätigten Befund Port+Token-Vergleich 7×.
- [CHECK] DUP-cross-crate-muse-p2s3:F5 (bestätigt) crates/companion-backend/src/live_client.rs:61-68, crates/companion-backend/src/live_clien… | LCU-Transportgleichheit (`port` + `token`) an sieben Stellen von Hand verglichen || port+token-Vergleich 7× von Hand (live_client 2×, augment_overlay, loadscreen_manager 2×, lcu_client 2×) -> Methode Lcu::same_transport; sensible Dateien, reine Strukturänderung

### crates/companion-backend/src/match_history.rs
- [OK] DUP-cross-crate-sol-p2s4:F2 (bestätigt) `crates/companion-backend/src/match_history.rs:104-114`, `:188-326`; `crates/companion-bac… | LCU-Teilnehmerauflösung und gemeinsame Profilfelder werden mehrfach implementiert || = Teilnehmerauflösung 3x (BE-sessions-windows-terra F1)
- [CHECK] BE-sessions-windows-terra:F1 (bestätigt) `crates/companion-backend/src/match_history.rs:104-115`; Duplikate in `crates/companion-ba… | Teilnehmerauflösung für Match- und Profilparser teilen || own_participant + 2 identische Inline-Kopien in profile_parser.rs:28,334
- [CHECK] DUP-cross-crate-muse-p2s4:F10 (abgeschwächt) crates/companion-backend/src/match_history.rs:1111-1114, crates/companion-backend/src/pick… | Prozent→Anteil und Runden-auf-2-Stellen ohne geteilten Zahlen-Helfer (klein, aber drei Stellen) || Prozent→Anteil/Runden an drei Stellen, Mikro-Duplikat
