# Ticket W1-app-live-profile

## Owned paths
- `crates/companion-app/src/live/**`
- `crates/companion-app/src/profile/**`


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
Write `.scratch/cleanup-audit/reports/W1-app-live-profile.md` (create it) and repeat a short summary as your final answer:
- `## Done`: one line per item id: files changed, what was removed/moved/merged, rough lines removed and added.
- `## Deleted tests`: every deleted test by name and file, with the proof it only exercised dead code. "none" if none.
- `## Skipped`: one line per item id with the reason (already gone, contradicted by code, behavior differs, …).
- `## Needs another area`: item id, the outside file and the exact edit that is needed there.
- `## Needs test-support feature`: item id, symbol, and which integration tests or crates use it.
- `## Checks for the orchestrator`: commands or tests most likely to show a problem with your changes.

## Explicit items and orchestrator decisions
- [EXPLICIT] QAPP-001: `live/board/mod.rs` and `live/draft/mod.rs` call `StaticDataState::assets()` every tick, which clones the catalog map and meta, although a cached `Rc<Assets>` exists in `data/static_data.rs` (outside your paths, read-only for you). If an existing accessor returns the cached `Rc`, use it at these two call sites without changing what is rendered; otherwise report under "Needs another area".

## Findings by file (48 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### (location not given: find by symbol)
- [CHECK] DC-app-live-kimi-p2:F1 (bestätigt)  | Test-only-Wrapper und Core-Reexports werden unnötig im Produktionsabschnitt exportiert || pet.rs:607,759-782 ungated pub: pose_along-Wrapper, settings_store, presentation, meals_after_two_offers, pub use; Aufrufer nur im Testmodul (3469-3592), Prod nutzt pet::pose_along qualifiziert (619,1203). Keine Aufrufer…
- [E3-TEST] DC-app-live-kimi-p2:F2 (bestätigt)  | Der Loading-Switch-Test ist tautologisch und vollständig durch echte Host-/Browser-Tests abgedeckt || loading.rs:390-399 prüft nur !accepted\|\|!false/true, nicht LoadingHost (Zeile 22); Sichtbarkeit durch live.spec.js:248-260 gedeckt. Deckt sich mit DUP-cross-crate-sol-p1s4. Testlöschung nur per E3-Freigabe; Alternative…
- [CHECK] DC-app-profile-kimi-p2:F2 (bestätigt)  | Deterministische Testuhren werden unnötig in Produktions-Builds kompiliert || PinnedYear/PinnedClock (local_time.rs:19/23) nur von Testmodulen bereitgestellt (identity.rs Testmodul, local_time.rs:99, lifecycle_tests, ssr_tests); use_local_year fragt sie im Prod-Build ab -> #[cfg(test)] (neu, klein…
- [OK] DC-app-profile-kimi-p2:F3 (bestätigt)  | Zwei Testhelfer duplizieren den bereits vorhandenen `handle_app`-Helper || late_assets_tests.rs publish_patch/fail_meta wiederholen handle_app (:529) wörtlich; Testcode, 8 Z.
- [E3-TEST] DC-app-profile-kimi-p3:F1 (bestätigt)  | `profileView` ist im Dioxus-Web-Hook ein reines Schreibziel || window.profileView (web_hooks.rs:42/98) hat keinen Leser; nur Schreiber in profile-repair.spec.js:144 und Kommentare. Kleiner Nutzen; Spec-Anpassung = Teständerung (E3)
- [CHECK] DC-app-profile-kimi-p3:F2 (bestätigt)  | SSR-Testgrundfunktionen sind mehrfach identisch implementiert || fn render<F: Fn() -> Element...> in 10 Dateien, count/position/element_of mehrfach; reiner Testcode, ~70 Z.
- [CHECK] DC-app-profile-kimi-p3:F3 (bestätigt)  | Die Poll-Helfer der asynchronen Ketten-Tests existieren sieben- beziehungsweise sechsmal || Noop-Waker/Poll-Helfer in ≥8 Testdateien (profile/test_support.rs, champs/*, live/draft/chain_tests.rs, data/static_data.rs); reiner Testcode
- [CHECK] DC-app-profile-kimi-p3:F5 (abgeschwächt)  | Vier Sichtbarkeiten sind weiter als ihre tatsächlichen Verwendungen || Sichtbarkeitshygiene ohne Zeilenersparnis (T12)

### crates/companion-app/src/live/board/bridges.rs
- [CHECK] DUP-app-b-terra:F5 (abgeschwächt) `crates/companion-app/src/live/board/bridges.rs:43-60`; `crates/companion-app/src/champs/e… | Zwei Drawer-Fokusfallen enthalten denselben JS-Algorithmus || Fokus-Wrap identisch (~15 Zeilen JS), Fragment-Komposition erschwert Lesbarkeit

### crates/companion-app/src/live/board/mod.rs
- [OK] DUP-app-b-muse:F4 (bestätigt) `crates/companion-app/src/live/board/mod.rs:884-904`, `crates/companion-app/src/live/draft… | Sprachwechsel-Erkennung („erstes Mal mount, danach bei Änderung feuern“) sechsfach kopiert || Sprachwechsel-Hook mehrfach (board, draft, Katalogversion u. a.); deckt sich mit DC-app-live-muse F6
- [OK] DC-app-live-muse:F7 (abgeschwächt) crates/companion-app/src/live/board/mod.rs:65-133, crates/companion-app/src/live/draft/mod… | Zwei fast gleiche `Inputs`-/`Env`-Builder (~160 Zeilen) || Inputs/Env-Builder überlappen nur in 7 von 12 Feldern; gemeinsamer Kern möglich, Einsparung deutlich unter 160 Zeilen
- [OK] DC-app-live-muse:F6 (bestätigt) crates/companion-app/src/live/board/mod.rs:885-901, crates/companion-app/src/live/draft/mo… | Dupliziertes Sprachwechsel-Boilerplate in beiden Hosts || Sprachwechsel-Hook board/mod.rs:885-901 und draft/mod.rs:654-670 gleich bis auf Ziel; ~12 Zeilen
- [CHECK] FE-app-live-muse:F5 (bestätigt) crates/companion-app/src/live/board/mod.rs:888-901, crates/companion-app/src/live/draft/mo… | Dreifach duplizierte Mini-Muster im Live-Tab (Sprachwechsel-Effekt, Runen-Tab-Chips, Skill-Head-Chip) || Deckt sich mit Q-app-pages F9 (Runen-Tabs). Der Sprachwechsel-Effekt steht zweimal (board und draft, jscpd).

### crates/companion-app/src/live/board/runes.rs
- [CHECK] DUP-app-b-terra:F3 (bestätigt) `crates/companion-app/src/live/board/runes.rs:23-48`, `crates/companion-app/src/champs/det… | Rune-Tabs und Skill-Kopf werden für Live und Champion-Detail doppelt gerendert || deckt sich mit runes-tab-Befund
- [CHECK] DUP-cross-crate-sol-p1s2:F2 (bestätigt) `crates/companion-app/src/live/board/runes.rs:24-48`, `crates/companion-app/src/live/board… | Runen-Tabs und Skill-Header werden trotz gemeinsamer Modelle doppelt gerendert || = Runen-Tabs/Skill-Kopf (T5)
- [CHECK] DC-app-live-kimi-p1:F4 (bestätigt) `crates/companion-app/src/live/board/runes.rs:24` | Runen-Tabs und Skill-Kopfzeilen sind zweimal als RSX implementiert || Runen-Tabs/Skill-Kopf Board vs Champ-Detail; deckt sich mit DUP-app-b-terra/FE-app-live-terra. CSS-Klassen und Playwright-Selektoren unverändert lassen.
- [CHECK] FE-app-live-terra:F2 (bestätigt) `crates/companion-app/src/live/board/runes.rs:25-45`, `crates/companion-app/src/live/board… | Runen-Tabs und Skill-Kopfzeile gemeinsam rendern || = runes-tab-Duplikat
- [CHECK] DUP-app-b-muse:F2 (bestätigt) `crates/companion-app/src/live/board/runes.rs:25-47`, `crates/companion-app/src/champs/det… | Rune-Tab-Buttons und Skill-Kopf-Chips wörtlich dupliziert (Detail- vs. Live-Ansicht) || deckt sich mit T5 (Runen-Tabs/Skill-Kopf)

### crates/companion-app/src/live/draft/bridges.rs
- [CHECK] DUP-app-b-muse:F1 (bestätigt) `crates/companion-app/src/live/draft/bridges.rs:26-121`, `crates/companion-app/src/live/bo… | Vier fast identische `document::eval`-Bridge-Installationen (frame, id, teardown, Runner) || wie DUP-app-a-muse F1 (eval-Bridge-Hüllen)
- [CHECK] DC-app-live-kimi-p1:F3 (bestätigt) `crates/companion-app/src/live/draft/bridges.rs:71` | Dokument-Bridge-Lifecycle wird trotz generischer Implementierung erneut gebaut || NEXT_BRIDGE_ID + AbortController-Lifecycle 3x (champs/escape.rs:77, builds/escape.rs:72, live/draft/bridges.rs:74); deckt sich mit DUP-app-a/b-terra. eval-Skripte bleiben byte-gleich.
- [CHECK] ARCH-app-muse:F1 (bestätigt) crates/companion-app/src/live/draft/bridges.rs:103-122, crates/companion-app/src/champs/es… | Drei parallele Document-Bridge-Implementierungen statt einer generischen || Deckt sich mit Q-app-pages F1 (Bridge-Frames). Playwright-Beleg nötig.

### crates/companion-app/src/live/draft/chain_tests.rs
- [E3-TEST] DC-app-live-kimi-p1:F5 (bestätigt) `crates/companion-app/src/live/draft/chain_tests.rs:29` | Dioxus- und Future-Testinfrastruktur ist mehrfach kopiert || in_runtime/wait-Kopien in Testmodulen; deckt sich mit TEST-app-src-terra. Nur Testhelfer, keine Testlöschung (E3).
- [OK] DC-app-live-muse:F5 (bestätigt) crates/companion-app/src/live/draft/chain_tests.rs:29-48, crates/companion-app/src/state.r… | Duplizierte `in_runtime`-Testhelfer || in_runtime 5× app-weit, deckt sich mit Kimi/Terra

### crates/companion-app/src/live/draft/mod.rs
- [OK] FE-app-live-terra:F3 (abgeschwächt) `crates/companion-app/src/live/draft/mod.rs:52-58` | Interne Draft-Komponenten nicht unnötig re-exportieren || Re-Export-Hygiene, 1 Zeile

### crates/companion-app/src/live/draft/pick_advisor.rs
- [CHECK] DUP-cross-crate-muse-p1s2:F9 (abgeschwächt) crates/companion-app/src/live/draft/pick_advisor.rs:15-26 | Draft-Block-Köpfe doppelt und elffache Hidden-Block-Schablone || Hidden-Block-Schablone in Draft-Blöcken; Markup von SSR/Playwright gepinnt, Wrapper-Komponente möglich

### crates/companion-app/src/profile/collection.rs
- [OK] FE-app-profile-muse:F3 (bestätigt) crates/companion-app/src/profile/collection.rs:239-287 | `TopBar`-Segmentblöcke für Kategorien und Gruppierungen doppelt || TopBar-Segmentblöcke für Kategorie und Gruppierung in collection.rs:239-287 (jscpd, gelesen laut Muse). Ein generischer Segment-Helfer ist möglich; SSR-Beleg nötig.

### crates/companion-app/src/profile/collection_state.rs
- [CHECK] DC-app-profile-kimi-p1:F1 (bestätigt) `crates/companion-app/src/profile/collection_state.rs:160-163` | `CollectionState::cached` nur für Unit-Tests kompilieren || CollectionState::cached (collection_state.rs:161) nur aus collection_tests.rs (cfg(test)) aufgerufen; #[cfg(test)] oder pub(crate) genügt, 0 Zeilen

### crates/companion-app/src/profile/collection_tests.rs
- [CHECK] DC-app-profile-muse:F4 (abgeschwächt) crates/companion-app/src/profile/collection_tests.rs:53-158, crates/companion-app/src/prof… | Zweites scripted Backend + Future-Poller nur für Collection-Tests dupliziert || HoldBackend (hold/release) und Script (park_once) haben verschiedene Semantik; Zusammenlegung nur teilweise sinnvoll

### crates/companion-app/src/profile/history/backfill.rs
- [CHECK] Q-app-pages-muse:F6 (abgeschwächt) crates/companion-app/src/profile/history/backfill.rs:48-83 | `run_sync` und `run_backfill` in history/backfill.rs sind bis auf Command/Kind identische Zwillinge || run_sync und run_backfill teilen das Gerüst begin_run/set_note/fill_history/end_run, aber Args und Outcome-Funktion unterscheiden sich. Kleiner Gewinn.

### crates/companion-app/src/profile/history/mod.rs
- [OK] DUP-cross-crate-muse-p1s3:F4 (bestätigt) crates/companion-app/src/profile/history/mod.rs:112-124, crates/companion-app/src/profile/… | Zwei SVG-Shape-Renderer mit leicht divergierender Tag-Liste || ShapeNode (history/mod.rs:112, line/polyline/circle) und SparkShapeNode (lp_chart.rs:44, path/polyline/circle) gleiche Mechanik, andere Tag-Liste -> eine Komponente mit erweiterter Tag-Liste
- [CHECK] FE-app-profile-muse:F5 (bestätigt) crates/companion-app/src/profile/history/mod.rs:112-126, crates/companion-app/src/profile/… | Zwei SVG-`ShapeNode`-Komponenten mit gleicher Attribut-Logik || Deckt sich mit dem bestätigten Befund ShapeNode/SparkShapeNode.
- [CHECK] DUP-cross-crate-muse-p1s3:F7 (abgeschwächt) crates/companion-app/src/profile/history/mod.rs:50-101, crates/companion-app/src/profile/m… | Wiederholte `spawn_forever(host …)`-Hüllen für jede Lade-Kette || spawn_forever-Hüllen je Lade-Kette; ähnliche Form, unterschiedliche Abhängigkeiten; kleiner Gewinn

### crates/companion-app/src/profile/history/state.rs
- [CHECK] DC-app-profile-terra:F1 (bestätigt) `crates/companion-app/src/profile/history/state.rs:321-334`; `crates/companion-app/src/pro… | Vier Cache-Inspektionsmethoden nur für Tests kompilieren || cached_*_ids: 0 Produktreferenzen, nur Tests (v.py)
- [CHECK] FE-app-profile-terra:F1 (bestätigt) `crates/companion-app/src/profile/history/state.rs:322-334`, `crates/companion-app/src/pro… | Test-Inspektoren und Test-Metadatum aus Produktivbuilds ausblenden || cached_*_ids test-only
- [CHECK] DC-app-profile-terra:F2 (bestätigt) `crates/companion-app/src/profile/history/state.rs:36-41,372-382`; `crates/companion-app/s… | History speichert die Herkunft nach Berechnung des Hinweises ein zweites Mal || HistoryBody::Matches.source wird im Produkt nur mit '..' gematcht (history/mod.rs:186); einziger Schreiber state.rs:381
- [OK] DC-app-profile-muse:F1 (bestätigt) crates/companion-app/src/profile/history/state.rs:322-334 | Drei Cache-Beobachtungs-Methoden öffentlich, aber nur testgenutzt || cached_*_ids nur in history/chain_tests.rs; Kandidat für #[cfg(test)] wie WardImages::asked
- [OK] FE-app-profile-muse:F9 (bestätigt) crates/companion-app/src/profile/history/state.rs:322-334, crates/companion-app/src/profil… | Reine Test-Zugriffe stehen als Produkt-API (`cached_*_ids`, `cached`) || Deckt sich mit dem bestätigten Befund cached_*_ids (nur Tests). Mit #[cfg(test)] markieren.
- [CHECK] DUP-app-a-muse:F8 (bestätigt) crates/companion-app/src/profile/history/state.rs:322-335, crates/companion-app/src/builds… | Sammel-Finding — test-only `pub`-Zugriffe und doppelte Test-Helfer || deckt sich mit DC-app-profile-muse F1 und in_runtime 5×; Testhelfer

### crates/companion-app/src/profile/lifecycle_tests.rs
- [E3-TEST] TEST-app-src-muse:F5 (bestätigt) crates/companion-app/src/profile/lifecycle_tests.rs:113, crates/companion-app/src/profile/… | Tote No-op-Anweisungen und Trivial-Wrapper in Profil-Tests || lifecycle_tests.rs:521 'let _ = (Cell::new(0), ProfileState::default());' ist ein No-op, der nur Importe am Leben hält. profile_value() ist ein Wrapper um profile(). Testcode (E3).

### crates/companion-app/src/profile/lightbox.rs
- [OK] DC-app-profile-muse:F2 (bestätigt) crates/companion-app/src/profile/lightbox.rs:34, crates/companion-app/src/profile/search.r… | Überweite `pub`-Sichtbarkeit für datei- bzw. modul-lokal genutzte Items || 9 Items: kein Treffer außerhalb src/profile (src, tests, tools); Sichtbarkeit verengen

### crates/companion-app/src/profile/lp_chart.rs
- [CHECK] DUP-cross-crate-sol-p1s3:F5 (abgeschwächt) `crates/companion-app/src/profile/lp_chart.rs:43–54`; `crates/companion-app/src/profile/hi… | Zwei nahezu identische SVG-Shape-Renderer || SparkShapeNode (lp_chart.rs:43, path/polyline/circle) und ShapeNode (history/mod.rs:110, line/polyline/circle) ähnlich, aber verschiedene Tag-Sets; Zusammenlegung braucht Tag-Erweiterung, ~10 Z.

### crates/companion-app/src/profile/mod.rs
- [OK] DUP-cross-crate-sol-p1s3:F2 (bestätigt) `crates/companion-app/src/profile/mod.rs:168–176`; Vergleich: `crates/companion-core/src/i… | Profil-eigene Sprachcode-Tabelle dupliziert `Lang::code` || profile/mod.rs:169 lang_code ≡ core i18n.rs:51 Lang::code (identische Arme)
- [CHECK] DUP-cross-crate-muse-p1s3:F2 (bestätigt) crates/companion-app/src/profile/mod.rs:161-165 | Drei Wanduhr-Implementierungen im App-Crate || deckt sich mit T4 (Epochenuhr 3× App)

### crates/companion-app/src/profile/pool.rs
- [CHECK] FE-app-profile-muse:F4 (abgeschwächt) crates/companion-app/src/profile/pool.rs:128-141, crates/companion-app/src/profile/history… | Lazy-open-Muster (`open`+`built`-Signale) dreimal handgestrickt || Das Lazy-open-Muster dreimal, mit eigener Begründung je Stelle. Klein.

### crates/companion-app/src/profile/search.rs
- [CHECK] FE-app-profile-muse:F8 (bestätigt) crates/companion-app/src/profile/search.rs:31-38, crates/companion-app/src/profile/history… | Diagnostik-Disclosure (`details.data-provenance`) zweimal im Shard gebaut || Deckt sich mit dem bestätigten Befund Provider-Diagnostik-Markup 5×.
- [OK] FE-app-profile-muse:F7 (bestätigt) crates/companion-app/src/profile/search.rs:69-72, crates/companion-app/src/profile/search.… | Fokus-per-eval-Strings mehrfach inline statt eines Helfers || Deckt sich mit dem bestätigten Befund focus_element 2× plus focus_selector.

### crates/companion-app/src/profile/ssr_tests.rs
- [OK] DC-app-profile-muse:F3 (bestätigt) crates/companion-app/src/profile/ssr_tests.rs:126-143, crates/companion-app/src/profile/hi… | SSR-Testhelfer `count`/`position`/`element_of` mehrfach kopiert || count/position/element_of 4×/4×/2× in profile-Testdateien; Testhelfer zusammenlegen, Tests bleiben
- [E3-TEST] TEST-app-src-muse:F2 (bestätigt) crates/companion-app/src/profile/ssr_tests.rs:22-27, crates/companion-app/src/profile/ssr_… | HTML-/Golden-Helfer (`count`, `position`, `element_of`, `render`, `golden`, `img_tag`) in fünf Dateien kopiert || count, position und element_of mehrfach in den Profil-Testdateien. Nur Testcode (E3).
