# Ticket W1-app-champs-builds-data

## Owned paths
- `crates/companion-app/src/champs/**`
- `crates/companion-app/src/builds/**`
- `crates/companion-app/src/data/**`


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
Write `.scratch/cleanup-audit/reports/W1-app-champs-builds-data.md` (create it) and repeat a short summary as your final answer:
- `## Done`: one line per item id: files changed, what was removed/moved/merged, rough lines removed and added.
- `## Deleted tests`: every deleted test by name and file, with the proof it only exercised dead code. "none" if none.
- `## Skipped`: one line per item id with the reason (already gone, contradicted by code, behavior differs, …).
- `## Needs another area`: item id, the outside file and the exact edit that is needed there.
- `## Needs test-support feature`: item id, symbol, and which integration tests or crates use it.
- `## Checks for the orchestrator`: commands or tests most likely to show a problem with your changes.

## Explicit items and orchestrator decisions
- [EXPLICIT] **C-24** — orchestrator decision: `StateCell` exists twice (data/static_data.rs and champs/mod.rs): keep one inside your paths if they are identical.
  - Kategorie: Duplikation
  - Datei:Zeile: app data/static_data.rs:177-195 ↔ champs/mod.rs:44-62
  - Beschreibung: `StateCell` zweimal
  - Nachweis: Impl-Rümpfe identisch
  - Empfehlung: generische Fassung in gemeinsames Modul
  - notwendige Tests: App-Tests (Linux + windows-app), `next:build`
  - Quell-IDs: A-09, DU-16 (Prod)
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-55** — orchestrator decision: only the bridges inside your paths, and only if the existing generic bridge reproduces the script text and the messages exactly; SSR tests pin the scripts. When in doubt skip.
  - Kategorie: Duplikation
  - Datei:Zeile: builds/escape.rs, champs/escape.rs, profile/lightbox.rs, onboarding.rs ↔ live/draft/bridges.rs
  - Beschreibung: `document::eval`-Bridge-Maschinerie 5× gebaut, Generikum existiert
  - Nachweis: jscpd, Jaccard 0,93
  - Empfehlung: `use_bridge` in neutrales Modul; Skript-Tests anpassen, nicht löschen
  - notwendige Tests: App-Unit/SSR, Playwright `app`, `gates.sh next`
  - Quell-IDs: DU-04, A-17(b)
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-40** — orchestrator decision: gate the preview-only helpers with `#[cfg(target_arch = "wasm32")]` only if every user is wasm-only code; otherwise skip.
  - Kategorie: Dead Code
  - Datei:Zeile: app champs/detail/web_hooks.rs:21-166 (mod.rs:23)
  - Beschreibung: Preview-Helfer landen ungated im Desktop-Release
  - Nachweis: 2 Schwester-Module sind wasm-gated
  - Empfehlung: `#[cfg(any(target_arch = "wasm32", test))]`, Desktop-No-op erhalten
  - notwendige Tests: App Clippy/Test, `next:build`, `test:next`
  - Quell-IDs: DC-21
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

## Findings by file (83 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### (location not given: find by symbol)
- [OK] DC-app-champs-kimi-p1:F1 (bestätigt)  | Überholte `lang`-Parameter an Toast und Pro-Detail || show_toast (builds/mod.rs:363) verwirft lang per 'let _ = lang'; ProDetail (probuilds_card.rs:564) nimmt lang, nutzt es nicht (neu)
- [CHECK] DC-app-champs-kimi-p1:F2 (bestätigt)  | ProBuilds-Favoritenlogik doppelt gepflegt || save_pro_favorite (probuilds_card.rs) und save_as_favorite (champs/detail/actions.rs) bauen denselben Pro-Favoriten-Build; builds_v2-Persistenzpfad -> mittleres Risiko, gezielte Tests vorher
- [OK] DC-app-champs-kimi-p1:F3 (bestätigt)  | ProBuilds-Toggle und Scroll-Reset doppelt implementiert || Toggle+Scroll-Reset probuilds_card.rs:334 ≡ champs/detail/probuilds.rs:63 bis auf DOM-ID (jscpd 14 Z.)
- [OK] DC-app-champs-kimi-p1:F5 (bestätigt)  | Runtime-, Future- und Backend-Testinfrastruktur mehrfach kopiert || = DC-app-champs-terra F1 / DC-app-profile-kimi-p3 F3 (Test-Runtime/Poll-Helfer mehrfach)
- [CHECK] DC-app-champs-kimi-p1:F6 (bestätigt)  | Item-/Meta-Fixtures und HTML-Selektoren wiederholt aufgebaut || item_rows()-Fixture und Selektoren in 5 Testdateien wiederholt; reiner Testcode
- [OK] DC-app-champs-kimi-p1:F7 (bestätigt)  | Patch-Testsetup dupliziert den kompletten Ladeablauf || patch_tests.rs:70-102 ≈ :173-209 Ladeablauf doppelt (Testcode), verwandt mit DC-app-champs-terra F2
- [CHECK] DC-app-champs-kimi-p1:F4 (abgeschwächt)  | Dioxus-Kartenheader für Runen und Skills doppelt vorhanden || = DC-app-champs-terra F3 (Runen-/Skill-Kartenheader; Komponenten-Extraktion mit UI-Risiko, geringe Einsparung)
- [CHECK] DC-app-champs-kimi-p2:F001 (bestätigt)  | `DrawerState.champion_scope` ist ein ausschließlich geschriebenes Zustandsfeld || DrawerState.champion_scope (champs/mod.rs:71) nur geschrieben (:342) und in Test-Fixture gesetzt; alle anderen Treffer sind lokale Variable/Parameter (neu, klein)
- [OK] DC-app-champs-kimi-p2:F002 (bestätigt)  | Dreifacher Test-Support für `Scripted` und sofortiges Future-Polling || = Test-Poll-/Scripted-Helfer mehrfach (DC-app-champs-kimi-p1 F5)

### crates/companion-app/src/builds/escape.rs
- [CHECK] FE-app-champs-terra:F5 (abgeschwächt) `crates/companion-app/src/builds/escape.rs:120`, `crates/companion-app/src/builds/probuild… | Rein dateiinterne Funktionen unnötig exportiert || Sichtbarkeitshygiene
- [CHECK] DC-app-champs-terra:F2 (bestätigt) `crates/companion-app/src/builds/escape.rs:151-170`, `crates/companion-app/src/builds/patc… | Identische Dioxus-Test-Runtime-Helfer teilen || jscpd 23-Z.-Klon escape.rs:151-173 <-> patch_tests.rs:151-173, beide Testcode
- [OK] FE-app-champs-terra:F4 (bestätigt) `crates/companion-app/src/builds/escape.rs:151-171`, `crates/companion-app/src/champs/name… | Identische Test-Runtime-Helfer mehrfach definiert || = in_runtime-Kopien (Test-Helfer)
- [OK] DUP-app-a-terra:F4 (bestätigt) `crates/companion-app/src/builds/escape.rs:151-171`; `crates/companion-app/src/builds/patc… | Der Virtual-DOM-Testhelfer ist mehrfach kopiert || Duplikat von DC-app-champs-terra F2
- [OK] DUP-cross-crate-sol-p1s1:F6 (bestätigt) `crates/companion-app/src/builds/escape.rs:151-171`; `crates/companion-app/src/champs/mod.… | Wiederholte Testtreiber und Dioxus-Panic-Weitergabe zentralisieren || = Test-Helfer-Duplikate (T6)
- [OK] DC-app-champs-muse:F4 (bestätigt) crates/companion-app/src/builds/escape.rs:120, crates/companion-app/src/champs/escape.rs:1… | pub-Items, die nur in der eigenen Datei (und ggf. deren Tests) benutzt werden || Stichprobe run_auto_import/open_overlay_settings/show_overview/sort_names/screen_of/StateBox/runes_tree: je nur Definition+1 Aufruf in eigener Datei; Sichtbarkeit verengen, Desktop+wasm prüfen
- [CHECK] DUP-app-a-muse:F1 (bestätigt) crates/companion-app/src/builds/escape.rs:25-145, crates/companion-app/src/champs/escape.r… | Fünf Document-Listener-Brücken mit identischer Frame-Maschine (builds/escape, champs/escape, live/draft/bridge… || Document-Listener-Brücken mehrfach (builds/champs escape, draft/board bridges, lightbox, onboarding); deckt sich mit NEXT_BRIDGE_ID-Befund; Skripte selbst bleiben, nur die Hülle teilen
- [CHECK] DUP-cross-crate-muse-p1s1:F2 (bestätigt) crates/companion-app/src/builds/escape.rs:29-141, crates/companion-app/src/champs/escape.r… | Escape-Brücken für Pro-Rows und Augment-Drawer wiederholen Installations-/Teardown-Lebenszyklus || deckt sich mit DC-app-champs-muse F2 (Escape-Bridge-Hülle)
- [OK] DC-app-champs-muse:F2 (bestätigt) crates/companion-app/src/builds/escape.rs:32-140, crates/companion-app/src/champs/escape.r… | Escape-Brücke in builds/ und champs/ doppelt implementiert || Escape-Bridge-Hülle builds/champs doppelt; deckt sich mit NEXT_BRIDGE_ID-3×-Befund (Kimi/Terra); Skripte bleiben, nur Hülle teilen

### crates/companion-app/src/builds/image_tests.rs
- [OK] TEST-app-src-terra:F2 (bestätigt) `crates/companion-app/src/builds/image_tests.rs:23-59`, `crates/companion-app/src/builds/l… | Identische Builds-Testkataloge teilen || jscpd 31-Z.-Klon overlay_preview.rs:29-59 <-> builds/lane_tests.rs:24-54; image_tests analog
- [E3-TEST] TEST-app-src-muse:F3 (bestätigt) crates/companion-app/src/builds/image_tests.rs:25-58, crates/companion-app/src/builds/lane… | Builds-Test-Fixtures `meta()`/`item_rows()` doppelt, Diana-`StaticMeta` in patch_tests zweimal literal || Laut Muse gelesen und von jscpd bestätigt; Testfixtures (E3).

### crates/companion-app/src/builds/list.rs
- [OK] DUP-cross-crate-muse-p1s1:F5 (bestätigt) crates/companion-app/src/builds/list.rs:220, crates/companion-app/src/builds/search.rs:119… | Item-Icon-Fallbackkette `icon_url(id).or_else(item_icon_url)` an vier Stellen im App-Crate wiederholt || icon_url(id).or_else(item_icon_url) 4× (list.rs:220, search.rs:119, probuilds_card.rs:499/633) -> Methode auf Assets

### crates/companion-app/src/builds/mod.rs
- [OK] DUP-cross-crate-sol-p1s1:F5 (bestätigt) `crates/companion-app/src/builds/mod.rs:330-359`; `crates/companion-app/src/champs/mod.rs:… | Plattformuhr und Dokument-Timer sind mehrfach lokal implementiert || wall_clock_ms je wasm/non-wasm-Paar doppelt (builds/mod.rs:335/346 und data/static_data.rs:81/91, Rumpf gleich); sleep_ms doppelt (image.rs:268 u64, champs/mod.rs:496 u32, gleicher eval). Klein, cfg-Paare beim Zusammenle…
- [CHECK] DUP-cross-crate-muse-p1s1:F7 (bestätigt) crates/companion-app/src/builds/mod.rs:335-359 | Wall-Clock vierfach implementiert (sync wasm/native, sync i64, async eval) || deckt sich mit T4 (Epochenuhr 3× in der App)
- [CHECK] DUP-app-a-muse:F3 (bestätigt) crates/companion-app/src/builds/mod.rs:335-360, crates/companion-app/src/data/static_data.… | Drei Wanduhren und drei `sleep_ms` mit divergierendem Verhalten || deckt sich mit T4 (Epochenuhr 3×, sleep_ms 2× image.rs/champs; u64 vs u32)
- [CHECK] FE-app-champs-muse:F5 (bestätigt) crates/companion-app/src/builds/mod.rs:335-379, crates/companion-app/src/champs/mod.rs:496… | Kleine DOM-/Zeit-Helfer sind mehrfach implementiert || Deckt sich mit ARCH-app F3.
- [OK] DUP-app-a-muse:F4 (bestätigt) crates/companion-app/src/builds/mod.rs:371-379, crates/companion-app/src/settings/mod.rs:1… | Dreimal dieselbe `focus_element`-Implementierung (+ `focus_selector` als vierte Variante) || focus_element 2× (builds/mod.rs:371, settings/mod.rs:143) plus focus_selector (champs/mod.rs:504); ~15 Zeilen

### crates/companion-app/src/builds/patch_tests.rs
- [CHECK] TEST-app-src-terra:F3 (bestätigt) `crates/companion-app/src/builds/patch_tests.rs:151-173`, `crates/companion-app/src/live/d… | Wiederholte Dioxus-Testharness-Bausteine bündeln || jscpd escape.rs/patch_tests.rs/draft chain_tests in_runtime-Klone

### crates/companion-app/src/builds/probuilds_card.rs
- [OK] FE-app-champs-terra:F3 (bestätigt) `crates/companion-app/src/builds/probuilds_card.rs:318-344`, `crates/companion-app/src/cha… | ProBuilds-Expand-Toggle existiert zweimal || Toggle-Markup gleich bis auf IDs und Zustandsquelle; als Komponente mit id/state-Callback teilbar
- [CHECK] DUP-cross-crate-sol-p1s1:F3 (abgeschwächt) `crates/companion-app/src/builds/probuilds_card.rs:370-412`; `crates/companion-app/src/cha… | Pro-Favoritenentscheidung wird in App und Core mehrfach nachgebildet || = FE-app-champs-terra F1 (Pro-Favoriten, abgeschwächt)
- [CHECK] FE-app-champs-terra:F1 (abgeschwächt) `crates/companion-app/src/builds/probuilds_card.rs:371-416`, `crates/companion-app/src/cha… | Pro-Favoriten-Speicherung wird zweimal aufgebaut || Kern (Name, removing-Erkennung, SaveProFavorite) gleich; Champs-Variante loggt und springt in Builds-Tab -> nur Teilextraktion
- [CHECK] DUP-cross-crate-muse-p1s1:F10 (bestätigt) crates/companion-app/src/builds/probuilds_card.rs:326-340, crates/companion-app/src/champs… | Pro-Listen-Toggle scrollt per inline-Eval an zwei Stellen auf Anfang || deckt sich mit T5 (ProBuilds-Toggle Scroll-Reset)
- [CHECK] DUP-app-a-muse:F6 (bestätigt) crates/companion-app/src/builds/probuilds_card.rs:334-347, crates/companion-app/src/champs… | ProBuilds-„Expand/Collapse“-Toggle mit Scroll-Reset zweimal implementiert || deckt sich mit T5 (ProBuilds-Toggle und Scroll-Reset)

### crates/companion-app/src/champs/detail/actions.rs
- [CHECK] FE-app-champs-muse:F3 (bestätigt) crates/companion-app/src/champs/detail/actions.rs:240-285, crates/companion-app/src/builds… | „★ Favorit speichern“ ist zweimal implementiert (Detail-Seite vs. Builds-Tab) || Deckt sich mit Q-app-pages F7.
- [CHECK] Q-app-pages-muse:F7 (bestätigt) crates/companion-app/src/champs/detail/actions.rs:240-298, crates/companion-app/src/builds… | ProBuilds-Favorit-Logik doppelt (Shard ↔ Builds-Tab) — gleiche `position(name)`/`position(fav)`-Prüfung und To… || Die ProBuilds-Favoritenlogik steht in champs/detail/actions.rs und builds/probuilds_card.rs (jscpd-Paare, laut Muse gelesen).

### crates/companion-app/src/champs/detail/chain_tests.rs
- [OK] TEST-app-src-terra:F1 (bestätigt) `crates/companion-app/src/champs/detail/chain_tests.rs:19-79`, `crates/companion-app/src/c… | Dreifach vorhandenen Backend-Testtreiber zusammenführen || Duplikat von DC-app-champs-terra F1 (jscpd 64 Z.)
- [CHECK] DUP-tests-js-terra:F2 (bestätigt) `crates/companion-app/src/champs/detail/chain_tests.rs:21-81`; `crates/companion-app/src/c… | Drei identische Scripted-Backends für asynchrone Race-Tests || Duplikat von DC-app-champs-terra F1
- [E3-TEST] TEST-app-src-muse:F1 (bestätigt) crates/companion-app/src/champs/detail/chain_tests.rs:25-81, crates/companion-app/src/cham… | Scripted-Backend, `wait` und `in_runtime` mehrfach identisch kopiert || detail/chain_tests.rs und trends/chain_tests.rs Zeilen 18-81 sind bis auf Import und eine Zeile identisch (diff). in_runtime gibt es fünfmal, Scripted zusätzlich in champs/mod.rs:874. Nur Testcode (E3).

### crates/companion-app/src/champs/detail/items.rs
- [CHECK] DUP-cross-crate-muse-p1s1:F3 (abgeschwächt) crates/companion-app/src/champs/detail/items.rs:131-190, crates/companion-app/src/champs/d… | Acht Detail-Sektionen wiederholen denselben Seitenrahmen (Hidden-Flag, HideButton, Card-Fallback) || Detail-Sektionen teilen Rahmen (Hidden/HideButton/Fallback); Inhalt verschieden, Wrapper-Komponente möglich; SSR-/Playwright-Specs pinnen Markup -> Markup muss byte-gleich bleiben

### crates/companion-app/src/champs/detail/mod.rs
- [OK] Q-app-pages-muse:F2 (bestätigt) crates/companion-app/src/champs/detail/mod.rs:163-188, crates/companion-app/src/champs/tre… | Payload-Validierung kopiert die volle JSON-Antwort (`value.clone()` + `from_value::<Payload>` + Rückgabe als `… || value.clone() + from_value::<Payload> steht in detail/mod.rs, trends/mod.rs und im checked!-Makro (grep laut Muse). Kleiner Helfer, dazu ein Performance-Hinweis.

### crates/companion-app/src/champs/detail/probuilds.rs
- [OK] FE-app-champs-muse:F4 (bestätigt) crates/companion-app/src/champs/detail/probuilds.rs:47-112, crates/companion-app/src/build… | Verdrahtung von `ProList` und Expand-Toggle ist auf beiden Tabs dupliziert || Die ProList-Verdrahtung und der Expand-Toggle sind auf beiden Tabs dupliziert (jscpd). Sie unterscheiden sich nur in der Signal-Quelle und der Scroll-Id.

### crates/companion-app/src/champs/detail/runes.rs
- [CHECK] FE-app-champs-terra:F2 (bestätigt) `crates/companion-app/src/champs/detail/runes.rs:53-95`, `crates/companion-app/src/champs/… | Runen-Tabs und Skill-Kopf werden für Champions und Live doppelt gerendert || = runes-tab-Duplikat
- [OK] DUP-app-a-terra:F2 (bestätigt) `crates/companion-app/src/champs/detail/runes.rs:54-95`; `crates/companion-app/src/live/bo… | Rune-Tabs und Skill-Kopf werden für Detail und Live separat gerendert || jscpd 21-Z.-Klon runes.rs detail<->live; Skill-Kopf analog (UI-Refactor, mittleres Risiko)
- [CHECK] DUP-cross-crate-sol-p1s1:F4 (bestätigt) `crates/companion-app/src/champs/detail/runes.rs:54-96`; `crates/companion-app/src/champs/… | Gemeinsame Rune-/Skill-Renderer enden vor den ebenfalls identischen Headern || = Runen-Tabs/Skill-Kopf (T5)
- [CHECK] Q-app-pages-muse:F9 (bestätigt) crates/companion-app/src/champs/detail/runes.rs:54-92, crates/companion-app/src/live/board… | Rune-Tabs-Markup in Detail- und Live-Karte wortgleich (21 Zeilen) mit unterschiedlicher Click-Semantik — eine … || Das Rune-Tabs-Markup in detail/runes.rs und live/board/runes.rs ist laut jscpd 21 Zeilen gleich; die Click-Semantik unterscheidet sich (Callback). Änderung braucht SSR- und Playwright-Beleg.
- [CHECK] DUP-cross-crate-muse-p1s1:F4 (bestätigt) crates/companion-app/src/champs/detail/runes.rs:54-96, crates/companion-app/src/champs/det… | Live-Board-Karten kopieren Rune-Tabs und Skill-Kopfchip der Detailseite || deckt sich mit T5 (Runen-Tabs/Skill-Kopf)

### crates/companion-app/src/champs/escape.rs
- [CHECK] FE-app-champs-muse:F1 (bestätigt) crates/companion-app/src/champs/escape.rs:29-128, crates/companion-app/src/builds/escape.r… | Beide Escape-Bridges duplizieren den generischen Bridge-Rahmen aus `live/draft/bridges.rs` || Deckt sich mit Q-app-pages F1 und ARCH-app F1.
- [CHECK] Q-app-pages-muse:F1 (bestätigt) crates/companion-app/src/champs/escape.rs:36-124, crates/companion-app/src/live/draft/brid… | Drei fast identische Bridge-Frames (install/teardown/id/release) statt einer gemeinsamen `use_bridge`-Basis || Bridge-Frames mit install/teardown sind in champs/escape, builds/escape, live/draft und live/board bridges sowie im profile/lightbox ähnlich (jscpd-Paare). Eine Vereinheitlichung berührt document::eval-Skripte, also Play…
- [OK] DUP-app-a-muse:F7 (bestätigt) crates/companion-app/src/champs/escape.rs:44-56, crates/companion-app/src/live/board/bridg… | Fokusfallen-Skript (Tab-Wrap in Drawer) dreifach kopiert || Fokusfalle (Tab-Wrap) in champs/escape.rs und live/board/bridges.rs gleich; lightbox Variante ohne Wrap

### crates/companion-app/src/champs/mod.rs
- [CHECK] DUP-cross-crate-sol-p1s1:F2 (abgeschwächt) `crates/companion-app/src/champs/mod.rs:525-601` | Eigene Bild-Retry-Maschine dupliziert den gemeinsamen Bildpfad || = DUP-app-a-terra F1 (Bild-Retry, abgeschwächt)
- [OK] DC-app-champs-terra:F1 (bestätigt) `crates/companion-app/src/champs/mod.rs:870-928`, `crates/companion-app/src/champs/detail/… | Dreifache Test-Backend- und Future-Helfer zusammenführen || jscpd: champs/detail/chain_tests.rs:18-81 == champs/trends/chain_tests.rs:18-81 (64 Z.); champs/mod.rs:870ff dritte Kopie im Testmodul
- [CHECK] ARCH-app-muse:F2 (bestätigt) crates/companion-app/src/champs/mod.rs:528-603, crates/companion-app/src/image.rs:110-266 | `GameImg` dupliziert die Zustandsmaschine von `FallbackImg` || Deckt sich mit dem Fallback-Ketten-Befund und Q-app-state F5.
- [CHECK] DC-app-champs-muse:F1 (bestätigt) crates/companion-app/src/champs/mod.rs:874, crates/companion-app/src/champs/detail/chain_t… | Test-Scaffolds mehrfach kopiert (Scripted-Backend, wait/in_runtime, Fixture-Helfer) || Scripted 3× (champs/mod.rs:874, detail+trends chain_tests:25), in_runtime 5× app-weit (2 im Shard) geprüft; reine Testhelfer, deckt sich mit Kimi/Terra

### crates/companion-app/src/champs/trends/chain_tests.rs
- [CHECK] DUP-tests-js-muse:F3 (bestätigt) crates/companion-app/src/champs/trends/chain_tests.rs:71-81, crates/companion-app/src/cham… | wait_immediate/wait und park_once je mehrfach kopiert || deckt sich mit T6/DC-app-champs-muse F1 (wait_immediate/park_once)

### crates/companion-app/src/data/builds.rs
- [CHECK] DC-app-shell-kimi-p1:F4 (bestätigt) `crates/companion-app/src/data/builds.rs:197-208`, `crates/companion-app/src/data/builds.r… | Skip-Mutatoren sind testexklusive Altexporte || add_skip/clear_skips keine Treffer außerhalb data/builds.rs (nur Test 528-530). cfg(test) ohne Testlöschung. Deckt sich mit DC-app-shell-sol.
- [CHECK] DUP-app-b-terra:F1 (bestätigt) `crates/companion-app/src/data/builds.rs:198-207`, `crates/companion-app/src/data/static_d… | Verwaiste Skip-Writer und Waiter-Alias entfernen || add_skip/clear_skips prod=0, ItemWaiters 0 Refs
- [E3-TEST] DC-app-shell-kimi-p1:F3 (bestätigt) `crates/companion-app/src/data/builds.rs:210-241`, `crates/companion-app/src/data/builds.r… | Ungenutzter Skill-Order-Leser dupliziert den produktiven Overlay-Leser || SkillContext/skill_order (builds.rs:210-241) nur im eigenen Test; Prod-Leser in core overlay/skills.rs:241. Deckt sich mit Q-app-state-terra. Entfernen der Leseassertionen = Teständerung → E3.
- [CHECK] DC-app-shell-sol:F3 (bestätigt) `crates/companion-app/src/data/builds.rs:27-32,124-140,197-207` | Alte Build-Brücken besitzen keine entsprechenden Produktaufrufer mehr || Scope::Default nur in Tests konstruiert; add_skip/clear_skips prod=0
- [OK] DUP-cross-crate-sol-p1s1:F1 (bestätigt) `crates/companion-app/src/data/builds.rs:27-32`, `:124-187`, `:197-207` | Sieben interne Storage-Items gehören nur noch zum Test-Altpfad || data/builds.rs: set_favorite/toggle_favorite/favorite_index/scope_container/Scope/add_skip/clear_skips nur aus dem cfg(test)-Modul ab :322 erreicht (quick_pick nutzt champion::toggle_favorite, anderes Symbol). Erweitert …
- [CHECK] DC-app-shell-kimi-p1:F1 (bestätigt) `crates/companion-app/src/data/builds.rs:29-32`, `crates/companion-app/src/data/builds.rs:… | Alte Favoriten-/Scope-API wird nur noch von eigenen Tests verwendet || Scope/scope_container/favorite_index/set_favorite/toggle_favorite in data/builds.rs: außerhalb data/ nur gleichnamige core-Funktionen (builds_model.rs) bzw. champion::toggle_favorite. Prod über BuildAction/builds_model::…
- [OK] DC-app-shell-kimi-p1:F5 (bestätigt) `crates/companion-app/src/data/builds.rs:317-320`, `crates/companion-app/src/data/static_d… | Zwei vollständig referenzlose Reste der alten Daten-API || data/builds.rs:318 save() ohne Aufrufer (alle save(-Treffer sind JS-Strings in pet.rs); ItemWaiters kein Rust-Treffer. Deckt sich mit DC-app-shell-sol/ARCH/FE.
- [OK] DUP-app-b-muse:F8 (bestätigt) `crates/companion-app/src/data/builds.rs:327-374`, `crates/companion-app/src/data/champion… | Testhelfer `store_with`/`writes`/`sets` dreifach kopiert || store_with 3× identisch in data/builds.rs, champion.rs, mod.rs (Testhelfer)
- [CHECK] FE-app-shell-muse:F2 (bestätigt) crates/companion-app/src/data/builds.rs:198-209, crates/companion-app/src/data/builds.rs:3… | Nur von Tests genutzte Storage-Helfer `add_skip`/`clear_skips` und `save` || add_skip und clear_skips: nur der eigene Test. data::builds::save (builds.rs:317) hat laut grep keinen Aufrufer (weder 'builds::save' noch ein freier save(-Aufruf).
- [E3-TEST] DC-app-shell-muse:F2 (bestätigt) crates/companion-app/src/data/builds.rs:214-240 | `skill_order`-Leser und `SkillContext` nur von Tests benutzt || deckt sich mit Kimi p1 F3 (SkillContext/skill_order nur Tests); Key SKILL_ORDER_V1 bleibt; E3
- [CHECK] DC-app-shell-muse:F1 (bestätigt) crates/companion-app/src/data/builds.rs:29-33, crates/companion-app/src/data/builds.rs:127… | Nur testgenutzte Storage-Helfer in `data/builds.rs` (Favoriten-Cluster, Scope, Skip-Schreiber) || deckt sich mit DC-app-shell-kimi-p1 F1/F4 (Favoriten-/Scope-/Skip-Altpfad)

### crates/companion-app/src/data/champion.rs
- [OK] DC-app-shell-sol:F2 (bestätigt) `crates/companion-app/src/data/champion.rs:147-149,163,201-202,221-222`; `crates/companion… | Zwei Zustandsspiegel haben keinen Produktleser mehr || champion.banner nur geschrieben (champion.rs:201,221, draft/mod.rs:424); Topbar liest session.banner(); live_page_peek test-only

### crates/companion-app/src/data/mod.rs
- [CHECK] Q-app-state-muse:F13 (bestätigt) `crates/companion-app/src/data/mod.rs:174-185`, `crates/companion-app/src/data/champion.rs… | Doppelte Test-Helfer `store_with`/`sets`/`writes` in drei Shard-Dateien || Deckt sich mit dem bestätigten Befund store_with 3×.
- [CHECK] DUP-cross-crate-muse-p1s1:F12 (bestätigt) crates/companion-app/src/data/mod.rs:174-176, crates/companion-app/src/data/builds.rs:327-… | Identische Test-Helfer `store_with` in drei Data-Modulen (plus `in_runtime`-Duplikat) || deckt sich mit DUP-app-b-muse F8

### crates/companion-app/src/data/static_data.rs
- [OK] DC-app-shell-sol:F4 (bestätigt) `crates/companion-app/src/data/static_data.rs:124,425,663,670,694-695,1841`; `crates/compa… | Unbenutzte Manifest-Kopie, Typalias und nicht aufrufbarer Native-No-op || ItemWaiters 0 Refs; news-Feld/Router-No-op laut Bericht, Stichprobe ok
- [CHECK] DC-app-shell-sol:F1 (bestätigt) `crates/companion-app/src/data/static_data.rs:190-221,248-256,415-429,835-846`; `crates/co… | Katalog-Testhelfer und ein Settings-Fixture-Konstruktor werden als Produkt-API kompiliert || knowing_manifest/manifest_told(nur via knowing_manifest)/request_items/apply_meta prod=0
- [CHECK] DUP-cross-crate-sol-p1s2:F4 (bestätigt) `crates/companion-app/src/data/static_data.rs:197-211,249-256,415-429,694-695` | Test-Comfort-API und verwaister Alias bleiben im Produktmodul || = static_data Testhelfer + ungenutzter Waiter-Alias (DC-app-shell-sol F1/F4)
- [CHECK] FE-app-shell-terra:F2 (bestätigt) `crates/companion-app/src/data/static_data.rs:197-222`, `:249-257`, `:415-430`, `:694-695`… | Test-Helfer im Produktions-API und ungenutzter Alias || = DUP-app-b F6
- [CHECK] ARCH-app-terra:F2 (bestätigt) `crates/companion-app/src/data/static_data.rs:197-225`, `:249-257`, `:415-430`; `crates/co… | Test-Fixtures und Test-Wrapper liegen in der Produktions-API || = DC-app-shell F1 / FE-app-live F1
- [OK] DC-app-shell-kimi-p1:F2 (bestätigt) `crates/companion-app/src/data/static_data.rs:198-222`, `crates/companion-app/src/data/sta… | `static_data` enthält eine ausschließlich testgenutzte Komfortfassade || knowing_manifest/request_items/reload nur in Tests (champs/mod.rs ab 856 cfg(test), patch_tests, chain_tests); manifest_told/apply_meta zusätzlich in tests/champs_ssr.rs → dort pub nötig, erst Test-Naht nötig. Deckt sich…
- [CHECK] DUP-app-b-terra:F6 (bestätigt) `crates/companion-app/src/data/static_data.rs:199-211,251-256,417-428`; `crates/companion-… | Test-Hilfsadapter liegen im Produkt-Build || knowing_manifest/request_items/apply_meta/live_page_peek prod=0
- [E3-TEST] Q-app-state-muse:F9 (bestätigt) `crates/companion-app/src/data/static_data.rs:199-220,251-256,417-428,839-847,695`, `crate… | Test-only Kompatibilitäts-Wrapper und ein-Aufrufer-Helfer in `static_data.rs`/`pet.rs` || knowing_manifest, request_items und apply_meta haben nur Aufrufer in den cfg(test)-Modulen (static_data.rs ab :1281, champs/mod.rs-Tests). Das ist Test-API im Produktcode; mit #[cfg(test)] markieren statt löschen (E3, we…
- [CHECK] DUP-cross-crate-sol-p1s2:F3 (bestätigt) `crates/companion-app/src/data/static_data.rs:69-96`; Vergleich: `crates/companion-app/src… | Synchrone Epochenuhr ist innerhalb der App zweimal implementiert || = wall_clock_ms 2x (DUP-cross-crate-sol-p1s1 F5)
- [CHECK] Q-app-state-terra:F4 (bestätigt) `crates/companion-app/src/data/static_data.rs:694-695`, `crates/companion-app/src/data/sta… | Ungenutzter Waiter-Alias und nur in Unit-Tests genutzter Reload-Wrapper || ItemWaiters 0 Refs; reload-Wrapper test-only laut Stichprobe
- [OK] ARCH-app-terra:F3 (bestätigt) `crates/companion-app/src/data/static_data.rs:694-695`; `crates/companion-app/src/router.r… | Ungenutzter Waiter-Alias und nicht erreichbarer Desktop-Shortcut-Stub || Aufruf app.rs:136 ist wasm32-gated; der not-wasm32-Stub router.rs:377 wird nie aufgerufen
- [CHECK] ARCH-app-muse:F5 (bestätigt) crates/companion-app/src/data/static_data.rs:177-195, crates/companion-app/src/champs/mod.… | Zwei identische `StateCell`-Traits (konkret und generisch) || trait StateCell steht zweimal: static_data.rs:177 konkret und champs/mod.rs:44 generisch (grep). Laut Muse textgleich bis auf den Typparameter.
- [CHECK] DUP-cross-crate-muse-p1s2:F11 (bestätigt) crates/companion-app/src/data/static_data.rs:199-215 | Nur von Tests benutzte pub-Helfer in static_data ( plus toter Typ-Alias) || deckt sich mit DC-app-shell-kimi-p1 F2/F5
- [OK] FE-app-shell-muse:F1 (bestätigt) crates/companion-app/src/data/static_data.rs:695 | Toter Typ-Alias `ItemWaiters` || Deckt sich mit ARCH-app F6 (ItemWaiters ohne Nutzer).
- [CHECK] ARCH-app-muse:F6 (bestätigt) crates/companion-app/src/data/static_data.rs:695, crates/companion-app/src/data/builds.rs:… | Toter Alias und produktions-unbenutzte Helfer (Listensammlung) || ItemWaiters (static_data.rs:695) ist ein Alias ohne jeden Nutzer. add_skip und clear_skips (builds.rs:198/205) werden nur im eigenen Unit-Test aufgerufen (:528-530). runtime.rs:146 wurde nicht einzeln geprüft.
- [CHECK] DC-app-shell-muse:F5 (abgeschwächt) crates/companion-app/src/data/static_data.rs:695, crates/companion-app/src/desktop/autosta… | Sammel-Finding – toter Typ-Alias und überweite `pub`-Sichtbarkeiten || ItemWaiters tot bestätigt; Konstanten AUTOSTART_ON/PROBE_SCRIPT/META_SETTLED/BUILD_NUMBER dateilokal bestätigt; aber TIMER_ENTRY wird von tests/overlay_ssr.rs gelesen (muss pub bleiben), select_champion von champs/* (nur…
