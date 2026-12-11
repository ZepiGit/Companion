# Ticket W1-ipc

## Owned paths
- `crates/companion-ipc/src/**`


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
Write `.scratch/cleanup-audit/reports/W1-ipc.md` (create it) and repeat a short summary as your final answer:
- `## Done`: one line per item id: files changed, what was removed/moved/merged, rough lines removed and added.
- `## Deleted tests`: every deleted test by name and file, with the proof it only exercised dead code. "none" if none.
- `## Skipped`: one line per item id with the reason (already gone, contradicted by code, behavior differs, …).
- `## Needs another area`: item id, the outside file and the exact edit that is needed there.
- `## Needs test-support feature`: item id, symbol, and which integration tests or crates use it.
- `## Checks for the orchestrator`: commands or tests most likely to show a problem with your changes.

## Explicit items and orchestrator decisions
- NOTE: this crate is the wire contract. Only dead code, test-only gating and visibility are allowed here; `SetJungleTrackerConfigArgs` stays.

## Findings by file (22 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### crates/companion-ipc/src/commands.rs
- [CHECK] DUP-cross-crate-sol-p4-solnach:F2 (abgeschwächt) `crates/companion-ipc/src/commands.rs:14-256`, `crates/companion-ipc/src/events.rs:13-116` | Command- und Event-Namen wiederholen dieselbe vollständige Namensmechanik || Namensmechanik CommandName/EventName doppelt (jscpd bestätigt). Aber companion-ipc ist laut CLAUDE.md die eine Wahrheit über den Draht; names.rs und runtime-contract.spec.js lesen die expliziten Match-Arme. Makro senkt L…
- [CHECK] DUP-cross-crate-sol-p4-solnach:F3 (abgeschwächt) `crates/companion-ipc/src/commands.rs:306-312`, `crates/companion-ipc/src/lib.rs:31`, `cra… | Zwei öffentliche Hilfs-APIs haben keine Verwendung || = DUP-cross-crate-sol-p4 F1 (Terra) / BE-ipc-luna F1-F2: WindowStream::from_receiver ungenutzt (bestätigt); SetJungleTrackerConfigArgs eher verwenden (App sendet json! statt Typ) als löschen, da ipc die Args dokumentiert
- [CHECK] DUP-cross-crate-sol-p4:F1 (abgeschwächt) `crates/companion-ipc/src/commands.rs:306-312`, `crates/companion-ipc/src/payloads/history… | Ungenutzte IPC-Hilfsdeklarationen und Re-Exporte || WindowStream::from_receiver = BE-ipc-luna F1 (bestätigt); SetJungleTrackerConfigArgs = BE-ipc-luna F2 (ipc-Typ übernehmen statt löschen). MatchHistoryPayload/RankHistoryPayload sind Typ-Aliase, die in der Naht-Crate die …
- [CHECK] BE-ipc-luna:F2 (abgeschwächt) `crates/companion-ipc/src/commands.rs:306-312`; Re-Export in `crates/companion-ipc/src/lib… | Ungenutzten Argumenttyp entfernen || Einziger ipc-Args-Typ ohne Nutzer; Backend definiert parallel JungleConfigArgs (command_args.rs:195). Da companion-ipc laut CLAUDE.md die Wahrheit über den Draht ist: eher Backend auf den ipc-Typ umstellen statt ihn zu l…
- [OK] ARCH-seam-muse-p2:F5 (bestätigt) crates/companion-ipc/src/commands.rs:13-255; crates/companion-ipc/src/events.rs:13-110 | Handgeschriebene `ALL`/`as_str`/`FromStr`/Serde-Tabellen für `CommandName` (63) und `EventName` (19) — dieselb… || Deckt sich mit dem bestätigten Befund CommandName/EventName-Impls identisch. Die Draht-Strings bleiben geschützt; ein Makro wäre die Abhilfe.
- [CHECK] DUP-cross-crate-muse-p4:F4 (bestätigt) crates/companion-ipc/src/commands.rs:225-256, crates/companion-ipc/src/events.rs:85-116 | `CommandName` und `EventName`: byte-identische Trait-Impls (Display/FromStr/Serialize/Deserialize) || Display/FromStr/Serialize/Deserialize für CommandName (commands.rs:225-255) und EventName (events.rs:85-115) nach Namenstausch zeilengleich (diff) -> Makro; Namen byte-gleich halten, names.rs/Roundtrip-Tests decken das
- [CHECK] DUP-overlay-ipc-muse:F3 (bestätigt) crates/companion-ipc/src/commands.rs:225-256, crates/companion-ipc/src/events.rs:85-118 | Serde-/Display-Boilerplate von CommandName und EventName dupliziert || wie DUP-cross-crate-muse-p4 F4
- [CHECK] DUP-cross-crate-muse-p4:F5 (abgeschwächt) crates/companion-ipc/src/commands.rs:306-312, crates/companion-ipc/src/payloads/history.rs… | Ungenutzte ipc-Exports: `SetJungleTrackerConfigArgs`, zwei Typ-Aliase, `WindowStream::from_receiver` || wie DC-ipc-tooling-muse F1 (ipc ist öffentliche Naht; from_receiver wird vom Overlay genutzt)
- [CHECK] BE-ipc-muse:F1 (bestätigt) crates/companion-ipc/src/commands.rs:310-313, crates/companion-ipc/src/lib.rs:31 | `SetJungleTrackerConfigArgs` wird nie konstruiert – nur Re-Export und Definition || wie DC-ipc-tooling-muse F1 (SetJungleTrackerConfigArgs nur Definition + Re-Export); ipc-Naht -> Entfernen braucht Freigabe

### crates/companion-ipc/src/payloads.rs
- [CHECK] DUP-cross-crate-sol-p4-solnach:F1 (bestätigt) `crates/companion-ipc/src/payloads.rs:83-100`, `crates/companion-ipc/src/payloads.rs:626-6… | Sechs einfache Drahttypen werden im Backend nochmals definiert || = Loading-Enums (ARCH-seam-sol-p2 F2) erweitert um JungleRouteSide, OverlayControl, StorageChange; Defaults (OverlayControl enabled:true) beim Zusammenführen ausdrücklich erhalten
- [CHECK] DUP-cross-crate-muse-p4:F2 (bestätigt) crates/companion-ipc/src/payloads.rs:627-663 (Gegenstück: crates/companion-backend/src/sta… | Loading-Enums (`LoadingLifecycle`/`LoadingPresentation`/`LoadingReason`) doppelt in ipc und Backend definiert || deckt sich mit T5 (Loading-Wire-Enums im Backend neben ipc-Typen)

### crates/companion-ipc/src/payloads/catalog.rs
- [CHECK] BE-ipc-luna:F3 (abgeschwächt) `crates/companion-ipc/src/payloads/catalog.rs:40,55`; `crates/companion-ipc/src/payloads.r… | Sichtbarkeit interner Hilfen einschränken || Sichtbarkeitshygiene im Naht-Crate
- [CHECK] BE-ipc-muse:F4 (abgeschwächt) crates/companion-ipc/src/payloads/catalog.rs:40, crates/companion-ipc/src/payloads/catalog… | Sichtbarkeiten zu weit: `ALLOW_FALLBACK`, `FALLBACK_VERSION`, `pipe_name`, `security_sddl`, `create_with_user_… || Sichtbarkeit in ipc (pipe.rs, catalog.rs) – ipc ist Naht-Crate, pub ggf. für Windows-Pfade anderer Crates; Compiler-Lauf auf Windows-Triple nötig

### crates/companion-ipc/src/protocol/session.rs
- [OK] ARCH-seam-sol-p3:F2 (bestätigt) `crates/companion-ipc/src/protocol/session.rs:1008-1053` | Zwei handgeschriebene Future-Typen durch vorhandenes `poll_fn` ersetzen || NextWindow u.a. handgeschriebene Futures (session.rs:1008ff.), während dieselbe Datei an 3 Stellen std::future::poll_fn nutzt; Vereinfachung, Verhalten gleich zu halten
- [OK] BE-ipc-luna:F1 (bestätigt) `crates/companion-ipc/src/protocol/session.rs:776-785` | Unbenutzten WindowStream-Konstruktor entfernen || from_receiver 0 Aufrufer (deckt sich)
- [CHECK] DC-ipc-tooling-terra:F1 (bestätigt) `crates/companion-ipc/src/protocol/session.rs:776-785`, `crates/companion-ipc/src/protocol… | Unbenutzte beziehungsweise nur für Tests benötigte Session-Einstiege || WindowStream::from_receiver (session.rs:778) 0 Aufrufer (backend_pipe.rs:192 ist EventStream::from_receiver); ServerSession::serve nur Tests, Produkt nutzt serve_with_windows
- [OK] ARCH-seam-sol-p3:F4 (abgeschwächt) `crates/companion-ipc/src/protocol/session.rs:83-93`, `:675-686`, `:719-723`; `crates/comp… | Identische Queue- und Ausgabe-Enums im Sessionmodul zusammenführen || Queued (intern) und Ordered (öffentlich, von overlay cli.rs:1001 genutzt) strukturgleich; Zusammenlegung berührt pub-API des Naht-Crates (keine Wire-Änderung), Ertrag ~10 Zeilen
- [CHECK] BE-ipc-muse:F3 (abgeschwächt) crates/companion-ipc/src/protocol/session.rs:694 (EventStream::from_receiver – genutzt), c… | `EventStream::poll_ordered` (pub) und `WindowStream::from_receiver` (pub) haben keinen externen Aufrufer || poll_ordered ohne externen Aufrufer bestätigt; WindowStream::from_receiver laut Muse ungenutzt, EventStream::from_receiver vom Overlay genutzt -> nur WindowStream-Variante prüfen
- [CHECK] DUP-overlay-ipc-muse:F4 (bestätigt) crates/companion-ipc/src/protocol/session.rs:694-737, crates/companion-ipc/src/protocol/se… | EventStream- und WindowStream-Terminal-/from_receiver-Logik dupliziert || wie DUP-cross-crate-muse-p4 F3
- [CHECK] DC-ipc-tooling-muse:F1 (abgeschwächt) crates/companion-ipc/src/protocol/session.rs:712, crates/companion-ipc/src/protocol/sessio… | Ungenutzte pub-Oberfläche in companion-ipc (Sammelfund) || poll_ordered/MatchHistoryPayload/RankHistoryPayload/SetJungleTrackerConfigArgs ohne Aufrufer bestätigt; aber from_receiver wird in companion-overlay/backend_pipe.rs genutzt; ipc ist die Naht -> Payload-Typen nur additiv …
- [CHECK] ARCH-seam-muse-p3:F2 (bestätigt) crates/companion-ipc/src/protocol/session.rs:712-726, crates/companion-ipc/src/protocol/se… | `WindowStream::from_receiver` ist tot; `EventStream::poll_ordered` nur intern gebraucht || WindowStream::from_receiver (session.rs:778) hat repo-weit keinen Aufrufer (grep). poll_ordered wird nur intern genutzt (nur Sichtbarkeit). companion-ipc ist eine öffentliche Naht-Crate; das Entfernen einer pub-Funktion …
- [OK] DUP-cross-crate-muse-p4:F3 (bestätigt) crates/companion-ipc/src/protocol/session.rs:730-742, 793-811, 1009-1052 | Session: `NextEvent`/`NextWindow`-Adapter und doppelte Terminal-Logik der Streams || deckt sich mit T5 (NextWindow-Futures statt poll_fn) und Stream-Terminal-Logik doppelt
