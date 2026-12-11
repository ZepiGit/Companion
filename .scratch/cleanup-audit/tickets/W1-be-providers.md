# Ticket W1-be-providers

## Owned paths
- `crates/companion-backend/src/augment_catalog.rs`
- `crates/companion-backend/src/augment_provider.rs`
- `crates/companion-backend/src/augment_tiers.rs`
- `crates/companion-backend/src/data_dragon.rs`
- `crates/companion-backend/src/draft_intel.rs`
- `crates/companion-backend/src/fetch.rs`
- `crates/companion-backend/src/http.rs`
- `crates/companion-backend/src/image_cache.rs`
- `crates/companion-backend/src/local_http.rs`
- `crates/companion-backend/src/lolalytics_direct.rs`
- `crates/companion-backend/src/mayhem.rs`
- `crates/companion-backend/src/mobalytics_direct.rs`
- `crates/companion-backend/src/pick_advisor.rs`
- `crates/companion-backend/src/profile_parser.rs`
- `crates/companion-backend/src/recommendations/**`
- `crates/companion-backend/src/riot_api.rs`
- `crates/companion-backend/src/season_archive.rs`
- `crates/companion-backend/src/static_data.rs`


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
Write `.scratch/cleanup-audit/reports/W1-be-providers.md` (create it) and repeat a short summary as your final answer:
- `## Done`: one line per item id: files changed, what was removed/moved/merged, rough lines removed and added.
- `## Deleted tests`: every deleted test by name and file, with the proof it only exercised dead code. "none" if none.
- `## Skipped`: one line per item id with the reason (already gone, contradicted by code, behavior differs, …).
- `## Needs another area`: item id, the outside file and the exact edit that is needed there.
- `## Needs test-support feature`: item id, symbol, and which integration tests or crates use it.
- `## Checks for the orchestrator`: commands or tests most likely to show a problem with your changes.

## Explicit items and orchestrator decisions
- [EXPLICIT] **C-18** — orchestrator decision: Keyed-lock duplicate: merge only if both lock tables behave identically. `is_lane`: delete if never read. The `_variant` parameter is pinned by a test: do not touch it.
  - Kategorie: Backend
  - Datei:Zeile: resolver.rs:220 ↔ season_archive.rs:232 (+augment_catalog.rs:181); jungle_map.rs:654; augment_provider.rs:25-44
  - Beschreibung: Kleine Interna: Keyed-Lock doppelt, Feld `is_lane` nie gelesen, toter Parameter `_variant`
  - Nachweis: Körpervergleich, rg
  - Empfehlung: `KeyedLocks`-Utility; Feld entfernen; getrennte Konstruktoren (Slug-Guard bleibt)
  - notwendige Tests: resolver-, season_archive-, jungle_map-, augment_provider-Tests
  - Quell-IDs: BE-11, BE-19, BE-20
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

## Findings by file (65 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### crates/companion-backend/src/augment_catalog.rs
- [CHECK] DUP-backend-a-muse:F2 (abgeschwächt) crates/companion-backend/src/augment_catalog.rs:20-26, crates/companion-backend/src/augmen… | Patch-„major.minor“-Parsing in fünf Varianten mit leicht divergierender Validierung || Patch-major.minor-Parsing 5× mit leicht abweichender Validierung; Vereinheitlichung ändert Grenzfälle -> nur mit Tests je Aufrufer
- [CHECK] DUP-cross-crate-muse-p2s1:F5 (abgeschwächt) crates/companion-backend/src/augment_catalog.rs:20-26, crates/companion-backend/src/augmen… | Patch-String-Prüfung dreifach (`valid_patch`, `patch_series`, Kern-`patch_prefix`) || wie DUP-backend-a-muse F2 (Patch-Prüfung mit abweichender Validierung)

### crates/companion-backend/src/augment_provider.rs
- [CHECK] DUP-cross-crate-muse-p2s1:F1 (bestätigt) crates/companion-backend/src/augment_provider.rs:261-320, crates/companion-backend/src/fet… | Civil-Date→Epoch-Tage dreimal implementiert (ISO-`generated_at`, HTTP-Date in `fetch`, HTTP-Date im Provider-T… || deckt sich mit DUP-backend-a-muse F3 (Civil-Date 3×)

### crates/companion-backend/src/augment_tiers.rs
- [CHECK] BE-augment-relic-terra:F1 (bestätigt) `crates/companion-backend/src/augment_tiers.rs:22-26`, `:86-112`, `:140-145`, `:182-195` | Arena-Champion-HTML-Parser wird nur von Tests aufgerufen || parse_champion_tiers nur mit "mayhem" aus blitz.rs:32 gerufen; Arena-Zweig nur Tests. Hinweis: Fähigkeitsverlust falls Arena später angebunden wird

### crates/companion-backend/src/data_dragon.rs
- [CHECK] BE-providers-muse:F8 (bestätigt) crates/companion-backend/src/data_dragon.rs:42-50, crates/companion-backend/src/data_drago… | Doppelte Fehler-Publikation im data_dragon-Lader || data_dragon.rs:42-50 und 64-74: Status-Publish und Retry-Sleep wortgleich (gelesen). Klein.

### crates/companion-backend/src/draft_intel.rs
- [OK] DC-be-sessions-muse:F1 (abgeschwächt) crates/companion-backend/src/draft_intel.rs:230,277; crates/companion-backend/src/loadscre… | `pub`-Sichtbarkeit weit über den tatsächlichen Konsumenten hinaus (Sammel-Finding) || Sammel-Sichtbarkeit: Stichproben plausibel, aber Liste sehr lang (>30 Items) und nicht einzeln geprüft; nur mit Compiler-Lauf (Desktop+Linux) verengen

### crates/companion-backend/src/fetch.rs
- [CHECK] DUP-backend-a-terra:F3 (abgeschwächt) `crates/companion-backend/src/fetch.rs:131-204`, `crates/companion-backend/src/recommendat… | Zwei HTTP-Datumsparser mit unterschiedlichen Validierungsregeln || zwei HTTP-Datumsparser existieren (fetch.rs:146, transport.rs:46), Validierung unterscheidet sich -> erst Randfalltests
- [CHECK] BE-providers-terra:F4 (abgeschwächt) `crates/companion-backend/src/fetch.rs:13`, `crates/companion-backend/src/image_cache.rs:1… | Zu weit sichtbare interne Helfer einschränken || Sichtbarkeitshygiene, 0 Zeilen
- [CHECK] DC-be-providers-muse:F6 (bestätigt) crates/companion-backend/src/fetch.rs:122-188, crates/companion-backend/src/recommendation… | IMF-fixdate-Parser zweimal implementiert (`fetch.rs` vs. `transport.rs`) || parse_http_date (fetch.rs:146) und http_date_seconds (transport.rs:46) parsen beide IMF-fixdate; Grenzen differieren leicht (Tag-Check) -> beim Zusammenlegen Tests beider Seiten erhalten; deckt sich mit Gregorianik-3× in…
- [CHECK] DUP-backend-a-muse:F3 (bestätigt) crates/companion-backend/src/fetch.rs:146-201, crates/companion-backend/src/recommendation… | HTTP-Datum/Civil-Date-Algorithmus (Hinnant) dreimal implementiert || Civil-Date 3× (fetch.rs, transport.rs, augment_provider.rs generated_at); deckt sich mit T5 Gregorianik
- [OK] BE-providers-muse:F1 (bestätigt) crates/companion-backend/src/fetch.rs:146-204, crates/companion-backend/src/recommendation… | Duplikat HTTP-Datumsparser (IMF-fixdate) in fetch.rs und transport.rs || fetch.rs:146 parse_http_date/days_from_civil und transport.rs:46 http_date_seconds sind zwei IMF-fixdate-Parser. Beide sind produktiv und je mit eigenem Test.
- [CHECK] Q-be-net-muse:F1 (bestätigt) crates/companion-backend/src/fetch.rs:146-204, crates/companion-backend/src/recommendation… | HTTP-Datum/Hinnant-Algorithmus zweimal implementiert || Deckt sich mit BE-providers F1.

### crates/companion-backend/src/lolalytics_direct.rs
- [CHECK] DUP-cross-crate-sol-p2s4:F3 (bestätigt) `crates/companion-backend/src/lolalytics_direct.rs:323-335`; `crates/companion-backend/src… | Begrenztes HTTP-Body-Lesen ist an fünf Stellen unabhängig implementiert || Begrenztes Chunk-Lesen mit Gesamtlimit in lolalytics_direct, mayhem, augment_catalog, augment_provider, jungle_tracker (grep chunk().await). Sicherheitsmechanik -> gemeinsamer Helfer mit Tests; Limits/Fehlerverträge je A…
- [CHECK] DUP-cross-crate-muse-p2s4:F7 (abgeschwächt) crates/companion-backend/src/lolalytics_direct.rs:247-310, crates/companion-backend/src/mo… | Lane-/Rang-/Rollen-Mappings in den Direct-Adaptern parallel zu `game_context::role` und `normalize`-Tierfunkti… || wie DUP-backend-a-muse F5 (Rollen-Mappings je Provider)

### crates/companion-backend/src/mayhem.rs
- [CHECK] DUP-cross-crate-muse-p2s4:F3 (bestätigt) crates/companion-backend/src/mayhem.rs:476-485, crates/companion-backend/src/recommendatio… | Tier-Buchstabe→Sortierrang viermal kopiert || deckt sich mit T4 (tier_rank 4×)
- [CHECK] DC-be-augment-muse:F8 (bestätigt) crates/companion-backend/src/mayhem.rs:674-684, crates/companion-backend/src/recommendatio… | Test-Helper `wait_until` wortgleich in `mayhem.rs` und `recommendations/cache.rs` || wait_until 2× in Testmodulen (mayhem.rs, recommendations/cache.rs)

### crates/companion-backend/src/mobalytics_direct.rs
- [OK] BE-providers-terra:F1 (bestätigt) `crates/companion-backend/src/mobalytics_direct.rs:155-164`, `crates/companion-backend/src… | Identische Tier-Rangfunktion zusammenführen || tier_rank und normalized_tier_rank byte-gleich
- [CHECK] DUP-cross-crate-muse-p2s4:F2 (abgeschwächt) crates/companion-backend/src/mobalytics_direct.rs:111-115, crates/companion-backend/src/mo… | ID-Listen-Extraktion dreifach (`ids_vec` / `ids_of` / `ids`), Prozent-/Raten-Konvertierung ohne gemeinsamen He… || wie DUP-backend-a-muse F7 (ID-Extraktion aus verschiedenen JSON-Formen)
- [OK] DUP-backend-a-muse:F14 (bestätigt) crates/companion-backend/src/mobalytics_direct.rs:118-127, crates/companion-backend/src/re… | `skill_letter` in mobalytics nachgebaut statt den zentralen aus `recommendations` zu nutzen || skill_letter 2× (mobalytics Option, normalize '?'); eine Funktion mit Option + map reicht
- [CHECK] DUP-cross-crate-muse-p2s4:F1 (bestätigt) crates/companion-backend/src/mobalytics_direct.rs:119-153, crates/companion-backend/src/re… | Skill-Buchstaben- und Skill-Prioritäts-Logik dreifach implementiert statt `normalize::skill_letter` zu nutzen || deckt sich mit DUP-backend-a-muse F14 (skill_letter) plus Skill-Prioritäts-Kopie in blitz.rs
- [CHECK] Q-be-net-muse:F9 (bestätigt) crates/companion-backend/src/mobalytics_direct.rs:500-512, crates/companion-backend/src/mo… | Tierlisten-Abschlussblock in SR- und Arena-Normalisierung dupliziert || Deckt sich mit BE-providers F5.
- [CHECK] BE-providers-muse:F5 (bestätigt) crates/companion-backend/src/mobalytics_direct.rs:502-512, crates/companion-backend/src/mo… | Bekannte-Champion-Prüfung in mobalytics_direct doppelt || jscpd-Paar, wortgleich laut Muse und Klonliste. Nicht einzeln nachgelesen, daher Einsparung klein.
- [OK] DC-be-providers-muse:F7 (bestätigt) crates/companion-backend/src/mobalytics_direct.rs:502-512, crates/companion-backend/src/mo… | Champion-Integritätscheck in `mobalytics_direct` zweimal (SR- und Arena-Tier-Listen) || mobalytics_direct.rs:502-508 und :557-563 wortgleich (Champion-Integritätscheck); ~7 Zeilen
- [OK] DC-be-providers-muse:F3 (bestätigt) crates/companion-backend/src/mobalytics_direct.rs:523, crates/companion-backend/src/recomm… | Intern-only Helfer mit `pub(crate)` statt privat (`normalize_arena_tier`, `distinct_item_builds`, `normalized_… || normalize_arena_tier/parse_v5_timeline nur Definitionsdatei (Fremdtreffer sind Doc-Kommentare); pub(crate)->privat

### crates/companion-backend/src/pick_advisor.rs
- [OK] BE-sessions-windows-terra:F3 (abgeschwächt) `crates/companion-backend/src/pick_advisor.rs:43,59`; `crates/companion-backend/src/season… | Sichtbarkeit dateilokaler Helfer einschränken || Sichtbarkeitshygiene

### crates/companion-backend/src/profile_parser.rs
- [CHECK] DC-be-providers-muse:F4 (abgeschwächt) crates/companion-backend/src/profile_parser.rs:17,108,167,325,470,647,683,713,735, crates/… | `pub`-Modul-API von `profile_parser`, `riot_api` und `data_dragon` ist crate-weit überdimensioniert || Sichtbarkeit profile_parser/riot_api/data_dragon: Nutzer quer im Backend (game_watcher, match_history, loadscreen_manager) -> höchstens pub(crate), keine Löschung
- [OK] DUP-cross-crate-muse-p2s4:F5 (bestätigt) crates/companion-backend/src/profile_parser.rs:28-37, crates/companion-backend/src/profile… | `own_participant` (participantIdentities → participantId) dreifach im LCU-Parsing || deckt sich mit T5 (own_participant + 2 Inline-Kopien)

### crates/companion-backend/src/recommendations/blitz.rs
- [OK] DUP-cross-crate-sol-p2s4:F4 (bestätigt) `crates/companion-backend/src/recommendations/blitz.rs:17-28`; `crates/companion-backend/s… | Vier identische Tier-Ordnungen besitzen getrennte Wahrheitsquellen || 4 wörtlich gleiche Tier-Ordnungen (mayhem.rs:476, mobalytics_direct.rs:155, blitz.rs:17, tier_list.rs:220 normalized_tier_rank); erweitert BE-providers-terra F1
- [OK] Q-be-net-muse:F2 (bestätigt) crates/companion-backend/src/recommendations/blitz.rs:17-26, crates/companion-backend/src/… | Tier-Rang- und Skill-Buchstaben-Helfer mehrfach kopiert || Deckt sich mit BE-providers F3 (tier_rank 4×) und skill_letter 2×.
- [OK] BE-providers-muse:F3 (bestätigt) crates/companion-backend/src/recommendations/blitz.rs:17-27, crates/companion-backend/src/… | Tier-Rank-Abbildung (S=0..D=4, sonst 9) dreifach implementiert || Sogar vierfach: blitz.rs:17 mm_tier_rank, tier_list.rs:220, mobalytics_direct.rs:155 und mayhem.rs:476 mit identischen Match-Armen (gelesen).
- [CHECK] DC-be-providers-muse:F5 (bestätigt) crates/companion-backend/src/recommendations/blitz.rs:17-27, crates/companion-backend/src/… | Tier-Rank-Mapping dreimal implementiert (S=0 … D=4, unbekannt=9) || deckt sich mit T4 (tier_rank 4×: mayhem, mobalytics, blitz, tier_list); Muse sah 3

### crates/companion-backend/src/recommendations/cache.rs
- [CHECK] DUP-backend-a-muse:F16 (bestätigt) crates/companion-backend/src/recommendations/cache.rs:563-571, crates/companion-backend/sr… | Test-Helfer `wait_until`/gated-write-Schleifen in cache.rs- und mayhem.rs-Tests dupliziert || deckt sich mit DC-be-augment-muse F8 (wait_until 2×)
- [OK] BE-providers-muse:F11 (bestätigt) crates/companion-backend/src/recommendations/cache.rs:98-103, crates/companion-backend/src… | Veraltete Parse.bot-Kommentare im Cache nach D-50 || cache.rs:60 sagt selbst 'removed Parse.bot sources', :93 und :262 beschreiben Parse.bot aber noch als aktiv. Die Kommentare sind veraltet (D-50).

### crates/companion-backend/src/recommendations/mod.rs
- [CHECK] DC-be-providers-kimi-p2:F4 (bestätigt) `crates/companion-backend/src/recommendations/mod.rs`:78; `crates/companion-backend/src/re… | Drei Sichtbarkeiten beziehungsweise Re-Exports haben keinen externen Verwender || OPGG_REGIONS-Reexport mod.rs:78 ohne Nutzer außerhalb normalize.rs; Sichtbarkeit verkleinerbar, kleiner Nutzen

### crates/companion-backend/src/recommendations/normalize.rs
- [CHECK] DUP-cross-crate-muse-p2s5:F8 (abgeschwächt) crates/companion-backend/src/recommendations/normalize.rs:128-131, crates/companion-backen… | Patch-Major.Minor-Parsing (`split('.')` + parse) verstreut statt einmal zentral || wie DUP-backend-a-muse F2
- [CHECK] DUP-backend-a-muse:F7 (abgeschwächt) crates/companion-backend/src/recommendations/normalize.rs:414-424, crates/companion-backen… | Item-/ID-Listen aus JSON-Varianten dreimal (+inline) extrahiert || Item-/ID-Extraktion aus verschiedenen JSON-Formen; nur Teilmengen gleich
- [CHECK] BE-providers-muse:F6 (bestätigt) crates/companion-backend/src/recommendations/normalize.rs:428-437, crates/companion-backen… | skill_letter zweifach mit gegenläufigem Umgang mit unbekannten Werten || Deckt sich mit dem schon bestätigten Befund skill_letter 2×. Die Semantik für unbekannte Werte ist gegenläufig, also bei einer Zusammenführung Verhaltensänderung beachten.
- [OK] DC-be-providers-muse:F1 (bestätigt) crates/companion-backend/src/recommendations/normalize.rs:7, crates/companion-backend/src/… | Überbreite `pub`-Exports ohne jeden externen Konsumenten (`OPGG_REGIONS`, `REQUEST_TIMEOUT`, `cache_path` u. a… || OPGG_REGIONS/REQUEST_TIMEOUT/cache_path nur eigene Datei (+Re-Export mod.rs); Sichtbarkeit verengen

### crates/companion-backend/src/recommendations/probuilds.rs
- [CHECK] DC-be-providers-kimi-p2:F3 (bestätigt) `crates/companion-backend/src/recommendations/probuilds.rs`:27-31; `crates/companion-backe… | Stale-Cache-Markierung wird in drei Providern wiederholt || stale-Markierung 3x (probuilds.rs:27, synergies.rs:49, trends.rs:631 mit Zusatzfilter); klein

### crates/companion-backend/src/recommendations/resolver.rs
- [CHECK] DUP-backend-a-terra:F4 (bestätigt) `crates/companion-backend/src/recommendations/resolver.rs:218-235`, `crates/companion-back… | Schwache, schlüsselgebundene Single-Flight-Locks doppelt implementiert || source_lock (resolver.rs:225) und fetch_lock (season_archive.rs:239) gleiches Weak-Map-Muster
- [CHECK] BE-providers-terra:F2 (bestätigt) `crates/companion-backend/src/recommendations/resolver.rs:221-234`; Vergleich: `crates/com… | Single-Flight-Lockverwaltung doppelt implementiert || Single-Flight-Lock-Muster, deckt sich mit source_lock/fetch_lock
- [CHECK] DUP-cross-crate-sol-p2s5:F3 (bestätigt) `crates/companion-backend/src/recommendations/resolver.rs:221-238`; `crates/companion-back… | Doppelte Weak-Registry für keyed Async-Mutexes gemeinsam implementieren || = Weak-Keyed-Lock-Tabelle 2x (BE-providers-terra F2 / DUP-backend-a-terra F4)
- [OK] DC-be-providers-kimi-p2:F2 (bestätigt) `crates/companion-backend/src/recommendations/resolver.rs`:220-236; Gegenstück `crates/com… | Weak-Mutex-Single-Flight-Verwaltung ist vollständig doppelt implementiert || resolver.rs:220-236 source_lock ≡ season_archive.rs:235-249 fetch_lock (Weak-Mutex-Map, retain, upgrade) bis auf OnceLock/LazyLock
- [CHECK] DUP-cross-crate-muse-p2s5:F4 (bestätigt) crates/companion-backend/src/recommendations/resolver.rs:221-236, crates/companion-backend… | Single-Flight-Schlüsselverzeichnis (Weak-Lock-Registry) dupliziert || deckt sich mit T5 (Weak-Lock-Registry 2×)
- [CHECK] DUP-backend-a-muse:F4 (abgeschwächt) crates/companion-backend/src/recommendations/resolver.rs:225-238, crates/companion-backend… | Single-Flight-Muster (Lock → Cache-Check → Fetch → Put/Stale-Fallback) sechsmal von Hand nachgebaut; Weak-Lock… || Weak-Lock-Map 2× bestätigt (T5); die übrigen Single-Flight-Nachbauten haben je eigene Cache-/Stale-Regeln -> nur Kern teilbar

### crates/companion-backend/src/recommendations/tier_list.rs
- [CHECK] DUP-backend-a-muse:F5 (abgeschwächt) crates/companion-backend/src/recommendations/tier_list.rs:151-161, crates/companion-backen… | Rollen-/Lane-Kanonisierung (TOP/JUNGLE/MID\|MIDDLE/ADC\|BOT\|BOTTOM/SUPPORT\|UTILITY) in jedem Adapter neu || Rollen-Kanonisierung je Adapter: Provider-Eingaben unterscheiden sich (MIDDLE/UTILITY usw.); gemeinsame Tabelle möglich, Verhalten je Provider testen; deckt sich mit normalize_role 2× (T4)
- [CHECK] DUP-cross-crate-muse-p2s5:F1 (bestätigt) crates/companion-backend/src/recommendations/tier_list.rs:220-230, crates/companion-backen… | Tier-Buchstaben-Rang (`S<A<B<C<D`, sonst 9) vierfach implementiert || deckt sich mit T4 (tier_rank 4×)

### crates/companion-backend/src/recommendations/transport.rs
- [CHECK] BE-providers-terra:F3 (abgeschwächt) `crates/companion-backend/src/recommendations/transport.rs:46-74`, `crates/companion-backe… | Gemeinsamen Kalenderkern der Retry-After-Parser extrahieren || Parser verhalten sich unterschiedlich (früher geprüft); nur Kalenderkern teilbar
- [CHECK] DUP-cross-crate-muse-p2s5:F2 (bestätigt) crates/companion-backend/src/recommendations/transport.rs:46-75, crates/companion-backend/… | HTTP-Date-Parser (IMF-fixdate) zweimal implementiert || deckt sich mit DC-be-providers-muse F6

### crates/companion-backend/src/recommendations/trends.rs
- [CHECK] DUP-cross-crate-sol-p2s5:F2 (abgeschwächt) `crates/companion-backend/src/recommendations/trends.rs:54-88`; `crates/companion-backend/… | Zwei handgeschriebene JSON-Array-Scanner durch eine mechanische Parsing-Naht ersetzen || trends.rs:54 json_array_at (Bytes, Endoffset für Folgeblöcke, Fehler) und season_archive.rs:93 parse_archive (char_indices, leere Liste bei Fehler) teilen nur den Klammer-/String-/Escape-Scanner; unterschiedliche Fehlerv…

### crates/companion-backend/src/season_archive.rs
- [CHECK] DUP-backend-b-terra:F4 (bestätigt) `crates/companion-backend/src/season_archive.rs:232-249`; `crates/companion-backend/src/re… | Gleiche schwache Keyed-Lock-Tabelle doppelt implementiert || deckt sich mit source_lock/fetch_lock-Befund
- [CHECK] BE-sessions-windows-terra:F2 (bestätigt) `crates/companion-backend/src/season_archive.rs:232-250`; Gegenstück `crates/companion-bac… | Identische Single-Flight-Lockverwaltung extrahieren || = Lock-Muster
- [OK] BE-sessions-windows-muse:F2 (bestätigt) `crates/companion-backend/src/season_archive.rs:235-250` | `fetch_lock` in season_archive dupliziert `source_lock` aus recommendations || season_archive.rs:239 fetch_lock und resolver.rs:228 source_lock: der Körper ist identisch (Weak-Lock-Map mit retain). Ein gemeinsamer Helfer mit einem Map-Parameter wäre möglich.
- [CHECK] DUP-backend-b-muse:F3 (bestätigt) crates/companion-backend/src/season_archive.rs:235-250 | Weak-Lock-Coalescing (`source_lock`) in season_archive dupliziert recommendations/resolver || deckt sich mit T5 (Single-Flight-Keyed-Lock 2×)
- [OK] DC-be-sessions-muse:F2 (bestätigt) crates/companion-backend/src/season_archive.rs:235-250 (↔ crates/companion-backend/src/rec… | Weak-Lock-Coalescing-Helfer doppelt (`fetch_lock` / `source_lock`) || deckt sich mit T5 (Single-Flight-Keyed-Lock 2×: season_archive fetch_lock / resolver source_lock)

### crates/companion-backend/src/static_data.rs
- [CHECK] DC-be-providers-terra:F2 (bestätigt) `crates/companion-backend/src/static_data.rs:699-707` | Versionslisten-Adapter wird nur von Integrationstests aufgerufen || VersionsCache::versions nur tests/static_data.rs:438ff
- [CHECK] DC-be-providers-terra:F3 (abgeschwächt) `crates/companion-backend/src/static_data.rs:846-850`, `:946-949` | Cache-Reset-Helfer gelangen nur für Integrationstests in den Produktbuild || clear_*_cache nur Tests, aber Integrationstests brauchen pub; Umbau erfordert Test-Feature -> niedrige Priorität
- [CHECK] DC-be-providers-kimi-p3:F2 (abgeschwächt) `crates/companion-backend/src/static_data.rs:846-851`, `crates/companion-backend/src/stati… | Zwei Cache-Reset-Funktionen sind reine Integrationstest-Infrastruktur im Produktionsmodul || = DC-be-providers-terra F3: clear_*_cache nur Integrationstests, die pub brauchen; Umbau braucht Test-Feature -> niedrige Priorität
- [CHECK] DC-be-providers-terra:F1 (bestätigt) `crates/companion-backend/src/static_data.rs:85-116`, `:156-166`, `:232-242` | Test-only-Adapter um statische Ladevorgänge || static_data::item_db/static_meta/item_db_load/static_meta_load nur aus tests/static_data.rs aufgerufen
- [CHECK] DC-be-providers-kimi-p3:F1 (bestätigt) `crates/companion-backend/src/static_data.rs:85-118`, `crates/companion-backend/src/static… | Fünf öffentliche Convenience-Wrapper haben ausschließlich Testaufrufer || = DC-be-providers-terra F1+F2 (item_db/static_meta/*_load nur tests/static_data.rs, VersionsCache::versions nur Tests)
- [CHECK] DUP-cross-crate-muse-p2s6:F2 (abgeschwächt) crates/companion-backend/src/static_data.rs:68-82, crates/companion-backend/src/static_dat… | `data_dragon.rs` (ChampMap-Startup-Loader) dupliziert Manifest-, Locale- und Champion-Parse-Logik von `static_… || data_dragon ChampMap-Startlader vs static_data: Locale-Abbildung bewusst verschieden (siehe DUP-backend-a-muse F13), Manifest-Teil überlappt
- [CHECK] DUP-cross-crate-muse-p2s6:F5 (bestätigt) crates/companion-backend/src/static_data.rs:699-711, crates/companion-backend/src/static_d… | `VersionsCache::versions` und `clear_version_cache`/`clear_evidence_cache` sind produktiv ungenutzte Test-Ober… || deckt sich mit DC-be-providers-muse F2 (VersionsCache::versions nur tests/static_data.rs)
- [E3-TEST] DC-be-providers-muse:F2 (bestätigt) crates/companion-backend/src/static_data.rs:85-115, crates/companion-backend/src/static_da… | Test-only Wrapper und überbreite Typen in `static_data.rs` (`item_db`/`static_meta`/`*_load`/`VersionsCache::v… || deckt sich mit DC-be-providers-terra F1/F2 (item_db/static_meta/*_load nur tests/static_data.rs); Test-Umbau E3
- [E3-TEST] Q-be-net-muse:F5 (abgeschwächt) crates/companion-backend/src/static_data.rs:85-115, crates/companion-backend/src/static_da… | Dünne Wrapper-Schichten nur für Tests in `static_data.rs` || Deckt sich mit BE-providers F2: Test-Seams (E3).
- [CHECK] DUP-cross-crate-muse-p2s6:F4 (bestätigt) crates/companion-backend/src/static_data.rs:85-118, crates/companion-backend/src/static_da… | `item_db`/`static_meta`/`item_db_load`/`static_meta_load` sind test-only Wrapper über `*_load_with`/`*_answer` || deckt sich mit DC-be-providers-terra F1/F2
