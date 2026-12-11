# Ticket W1-core-rest

## Owned paths
- `crates/companion-core/src/assets_url.rs`
- `crates/companion-core/src/context.rs`
- `crates/companion-core/src/format.rs`
- `crates/companion-core/src/i18n.rs`
- `crates/companion-core/src/layout.rs`
- `crates/companion-core/src/lib.rs`
- `crates/companion-core/src/minimap.rs`
- `crates/companion-core/src/pet.rs`
- `crates/companion-core/src/prefs.rs`
- `crates/companion-core/src/relative_time.rs`
- `crates/companion-core/src/rune_trees.rs`
- `crates/companion-core/src/scoreboard.rs`
- `crates/companion-core/src/sequence.rs`
- `crates/companion-core/src/settings_model.rs`
- `crates/companion-core/src/shell.rs`
- `crates/companion-core/assets/** (read-only unless an item names a file)`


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
Write `.scratch/cleanup-audit/reports/W1-core-rest.md` (create it) and repeat a short summary as your final answer:
- `## Done`: one line per item id: files changed, what was removed/moved/merged, rough lines removed and added.
- `## Deleted tests`: every deleted test by name and file, with the proof it only exercised dead code. "none" if none.
- `## Skipped`: one line per item id with the reason (already gone, contradicted by code, behavior differs, …).
- `## Needs another area`: item id, the outside file and the exact edit that is needed there.
- `## Needs test-support feature`: item id, symbol, and which integration tests or crates use it.
- `## Checks for the orchestrator`: commands or tests most likely to show a problem with your changes.

## Explicit items and orchestrator decisions
- [EXPLICIT] **C-06** — orchestrator decision: delete only the items of this list that live in your paths and are fully unreferenced; verify each one.
  - Kategorie: Dead Code
  - Datei:Zeile: core build.rs:74; item_status.rs:418; live_board/dashboard.rs:606; overlay/next_buy.rs:316; overlay_control.rs:190; app data/static_data.rs:694; overlay app.rs:409, 1953; backend_pipe.rs:22; catalog.rs:552
  - Beschreibung: 10 vollständig unreferenzierte Items (Aliase, Accessoren, Konstanten), u. a. `default_plate` mit falschem Kommentar, `STARTUP_COMMANDS` mit Driftgefahr
  - Nachweis: `rg -w`: nur die Definition (auch JS/JSON/TOML/Fixtures)
  - Empfehlung: entfernen; `STARTUP_COMMANDS` alternativ von `startup_snapshots()` verwenden lassen
  - notwendige Tests: Crate-Tests, Clippy Linux + Windows
  - Quell-IDs: DC-01…06, DC-08…11
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] **C-41** — orchestrator decision: delete the type aliases only if no code, test or doc link uses them; the storage keys and JSON shape stay.
  - Kategorie: Dead Code/Schema
  - Datei:Zeile: core/src/prefs.rs:671-672, 685-688
  - Beschreibung: Typaliase für Storage-JSON-Form ohne Code-Nutzer
  - Nachweis: rg
  - Empfehlung: Owner: entfernen oder als Schema-Doku kennzeichnen
  - notwendige Tests: core `--test prefs`
  - Quell-IDs: DC-07
  - Details per source id: `C:/Users/miche/Downloads/companion-audit/findings/0*.md` (search for the source ids)

- [EXPLICIT] `pet::transforms`: the `previous` parameter is always `None` at every call site and `keep()` returns a copy of an equal value. Remove the dead parameter and branch only if every caller is inside your paths; callers in `crates/companion-app` are outside → then leave the signature, fix the misleading comment only, and report under "Needs another area".

## Findings by file (33 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### crates/companion-core/src/assets_url.rs
- [CHECK] DUP-cross-crate-sol-p3:F10 (bestätigt) - `crates/companion-core/src/assets_url.rs:275` — `Assets::ability_icon_url` - `crates/com… | Weitere 22 interne Exporte werden ausschließlich von Tests verwendet || 22 test-only Exporte, deckt sich mit T1/T2; Sol beziffert selbst 0 Nettozeilen
- [CHECK] DC-core-rest-terra:F6 (bestätigt) `crates/companion-core/src/assets_url.rs:274-278`, `crates/companion-core/src/pet.rs:889-8… | Test-only-Wrapper umgehen bereits vorhandene Produktfunktionen || ability_icon_url/next_gesture/sanitized_for_write: 0 Prod-Refs
- [CHECK] DC-core-rest-kimi-p1:F8 (bestätigt) `crates/companion-core/src/assets_url.rs:275-281` | ID-Wrapper um den produktiven Ability-Icon-Helfer || ability_icon_url nur Golden-Dispatch (= terra F6)
- [CHECK] DUP-cross-crate-muse-p3:F13 (abgeschwächt) crates/companion-core/src/assets_url.rs:164, crates/companion-core/src/items/db.rs:244, cr… | Patch-Präfix (`major.minor`) auf drei Arten extrahiert, mit divergierender Strenge || wie DUP-backend-a-muse F2 (Patch-Präfix mit abweichender Strenge)
- [CHECK] DUP-cross-crate-muse-p3:F5 (bestätigt) crates/companion-core/src/assets_url.rs:275 (`ability_icon_url`), crates/companion-core/sr… | Sammel-Finding — pub-Items ohne Produktaufrufer (tot oder nur von Tests benutzt) || Sammel-Finding deckt sich mit DC-core-rest-muse/DC-core-models-muse (ability_icon_url, default_container u. a.)
- [CHECK] DC-core-rest-muse:F7 (bestätigt) crates/companion-core/src/assets_url.rs:275-278 | `ability_icon_url` (ID-Pfad) nur vom Golden-Test benutzt || ability_icon_url nur tests/assets_url.rs; Produkt nutzt ability_icon_url_of

### crates/companion-core/src/context.rs
- [WAVE2-JS] DUP-cross-crate-sol-p3:F2 (bestätigt) - `crates/companion-core/src/context.rs:26-40` - `crates/companion-core/src/profile_overvi… | Die ECMAScript-Whitespace-Menge wird mehrfach unabhängig definiert || = ECMAScript-Whitespace 2x (T4)
- [OK] DUP-cross-crate-sol-p3:F7 (bestätigt) - `crates/companion-core/src/context.rs:46-54` - `crates/companion-core/src/trends.rs:41-4… | Rollen-Normalisierung und Rollen-i18n-Zuordnung sind jeweils doppelt vorhanden || = role_key-Duplikat; zusätzlich trends::normalize_role ≡ context::normalize_role
- [WAVE2-JS] DC-core-rest-kimi-p1:F5 (bestätigt) `crates/companion-core/src/context.rs:26-40` | Exakt doppelte ECMAScript-Whitespace-Klassifikation || = T4; tatsächlich drei Kopien (auch draft.rs:29)
- [WAVE2-JS] DUP-core-b-terra:F3 (bestätigt) `crates/companion-core/src/context.rs:26-40`, `crates/companion-core/src/profile_overview/… | ECMAScript-Whitespace aus einer Definition verwenden || siehe DC-core-rest-terra F7; settings_model.rs:132 weitere Variante
- [WAVE2-JS] DUP-cross-crate-muse-p3:F8 (bestätigt) crates/companion-core/src/context.rs:26, crates/companion-core/src/profile_overview/mod.rs… | ECMAScript-Whitespace/`js_trim` vierfach definiert (eine Fassung ist die `is_whitespace`-Näherung) || deckt sich mit T4 (ECMAScript-Whitespace), hier 4 Fassungen

### crates/companion-core/src/format.rs
- [CHECK] DUP-cross-crate-muse-p3:F10 (abgeschwächt) crates/companion-core/src/format.rs:19 (`fmt_time`), crates/companion-core/src/overlay/jun… | `m:ss`-Uhr vierfach gebaut (ceil/floor/clamp-Varianten derselben Schleife) || wie DUP-core-a-muse F4 (Rundung je Uhr golden-relevant)
- [CHECK] DUP-core-a-muse:F4 (abgeschwächt) crates/companion-core/src/format.rs:19-24, crates/companion-core/src/overlay/timers.rs:22-… | Drei `m:ss`-Formatierer mit unterschiedlicher Rundung plus Inline-Varianten || m:ss-Formatierer mit unterschiedlicher Rundung (format.rs, timers, jungler, jungle_route::format_clock) -> Rundung ist Teil des Golden-Verhaltens; nur mit Goldens zusammenlegen
- [CHECK] DUP-cross-crate-muse-p3:F15 (abgeschwächt) crates/companion-core/src/format.rs:30-45, crates/companion-core/src/relative_time.rs:44-6… | Zeit-Bucket-Ableitung (`sec/min/hour/day`) in `format::time_ago` und `relative_time::elapsed` doppelt || wie DUP-core-b-muse F12 (verschiedene Schwellen)
- [CHECK] DUP-core-b-muse:F12 (abgeschwächt) crates/companion-core/src/format.rs:30-79, crates/companion-core/src/relative_time.rs:35-5… | Zeit-Bucket- und Tausendergruppierung in format.rs vs. relative_time.rs/builds_model gekoppelt dupliziert || Zeit-Bucket/Tausendergruppierung: grouped_number deckt sich mit T4, Zeit-Buckets format.rs vs relative_time.rs mit verschiedenen Schwellen

### crates/companion-core/src/i18n.rs
- [E3-TEST] DC-core-rest-muse:F8 (bestätigt) crates/companion-core/src/i18n.rs:130-137, crates/companion-core/src/i18n.rs:173-175 | i18n-Zählhelfer nur für den Golden-Count-Test (`key_count`, `Dictionary::len`, `Dictionary::is_empty`) || key_count nur tests/i18n.rs; Golden-Zählung -> Test-Feature oder cfg, E3

### crates/companion-core/src/layout.rs
- [CHECK] DC-core-rest-kimi-p1:F2 (bestätigt) `crates/companion-core/src/layout.rs:46-84` | `FlatLayout` und `flat_apply` sind reine Golden-Harness-Infrastruktur || flat_apply nur tests/profile.rs; FlatLayout nur von flat_apply (= terra F4)
- [CHECK] DC-core-rest-terra:F4 (bestätigt) `crates/companion-core/src/layout.rs:47-84` | Flat-Layout-Fallback wird nur vom Golden-Test simuliert || flat_apply nur Tests; FlatLayout nur von flat_apply
- [OK] DC-core-rest-muse:F1 (bestätigt) crates/companion-core/src/layout.rs:49-86 | `flat_apply`/`FlatLayout` – JS-Fallback ohne Produktaufrufer || deckt sich mit T1 (layout::flat_apply nur tests/profile.rs)

### crates/companion-core/src/minimap.rs
- [CHECK] DC-core-rest-terra:F3 (bestätigt) `crates/companion-core/src/minimap.rs:48-77`, `:144-180`, `:386-407` | Minimap-Weltprojektion und rohe Referenztabelle leben nur für Tests im Produkt || project_world/world_size/MAP11_WORLD_SIZE/OPGG_ARAM_HEAL_ANCHORS_280 nur Tests bzw. intern untereinander
- [OK] Q-core-terra:F3 (bestätigt) `crates/companion-core/src/minimap.rs:49-77,385-409` | Ausschließlich testgenutzte World-Projektion aus der Produkt-API auslagern || = minimap project_world test-only

### crates/companion-core/src/pet.rs
- [CHECK] Q-core-terra:F2 (bestätigt) `crates/companion-core/src/pet.rs:429-455` | Pet-Transforms versprechen eine Vermeidung von Schreibvorgängen, die sie nicht leisten || keep() liefert bei Gleichheit eine Kopie des gleichen Inhalts -> kein Effekt; previous-Parameter wirkungslos, Kommentar irreführend
- [CHECK] DC-core-rest-kimi-p1:F1 (bestätigt) `crates/companion-core/src/pet.rs:892-895,1084-1119,1152-1157` | Pet: ausschließlich testseitige Helfer und redundanter Gesten-Wrapper || next_gesture nur Unit-Tests (core pet.rs:1530ff); grass_after/hour_override/anim_restored_keeps_reduce nur Tests + App-Reexport pet.rs:759; meals_after_two_offers (app pet.rs:780, nicht cfg(test)) nur Test :3576; deckt s…
- [OK] Q-core-muse:F6 (bestätigt) crates/companion-core/src/pet.rs:432-458 | `pet::transforms` trägt einen nie genutzten `previous`-Parameter samt `keep()`-Optimierung mit sich || pet::transforms wird überall mit previous=None aufgerufen (app pet.rs:676, Tests :3148/:3870). keep() ist zusätzlich sinnlos: es gibt bei Gleichheit eine Kopie desselben Werts zurück. Ein toter Parameter samt Zweig.
- [CHECK] DC-core-rest-muse:F2 (bestätigt) crates/companion-core/src/pet.rs:892, crates/companion-core/src/pet.rs:1092-1119, crates/c… | Pet-Testoberfläche in core ohne Produktaufrufer (`next_gesture`, `grass_after`, `second_offer`, `hour_override… || next_gesture nur pet.rs-Unit-Tests (ab :1412 cfg(test)); grass_after/hour_override usw. deckt sich mit DC-app-live-kimi-p2 F1

### crates/companion-core/src/prefs.rs
- [CHECK] DC-core-rest-kimi-p1:F3 (bestätigt) `crates/companion-core/src/prefs.rs:111-115,331-335,360-365,592-605` | Testseitige Schreib- und Sanitizing-Helfer im PrefStore || rec_elem/set_bool/set_json/sanitized_for_write 0 Prod-Refs (= terra F5/F6); Äquivalenz sanitized_for_write≡normalized_for_storage vor Umschreiben des Tests per Test belegen
- [CHECK] DC-core-rest-terra:F8 (bestätigt) `crates/companion-core/src/prefs.rs:112-115`; Referenzen: `crates/companion-core/src/rec_m… | Parametrischer Pref-Key wird doppelt erzeugt || Key-Format recElem_{elem}_v1 dreifach: prefs.rs:113, visibility.rs:27 (element_key), app champs/picker.rs:507
- [CHECK] DC-core-rest-terra:F5 (bestätigt) `crates/companion-core/src/prefs.rs:332-335`, `:360-365`, `:664-672`, `:678-688` | Unbenutzte Pref-Typen und reine Test-Schreibhelfer || set_bool/set_json nur Tests; OverlayPanelPositions/MinimapCalibrations 0 Refs; RelicTrackerSettings nur Tests
- [CHECK] DC-core-rest-kimi-p1:F4 (bestätigt) `crates/companion-core/src/prefs.rs:663-689` | Ungenutzte Pref-Positions-, Kalibrierungs- und Relic-Typen || OverlayPanelPositions/MinimapCalibrations 0 Refs, LoadingCalibration nur Alias+Doc-Kommentar loadscreen.rs:294+Tests, RelicTrackerSettings nur Tests; Kimi-Risiko mittel angemessen (Storage-Doku-Funktion), relicTracker_v1…
- [E3-TEST] DC-core-rest-muse:F3 (bestätigt) crates/companion-core/src/prefs.rs:113, crates/companion-core/src/prefs.rs:333, crates/com… | PrefStore-Testhelfer ohne Produktaufrufer (`rec_elem`, `set_bool`, `set_json`, `sanitized_for_write`) || rec_elem/set_bool/set_json/sanitized_for_write nur tests/prefs.rs; Test-Umbau E3
- [CHECK] DC-core-rest-muse:F4 (bestätigt) crates/companion-core/src/prefs.rs:672, crates/companion-core/src/prefs.rs:680, crates/com… | Tote Typ-Aliase und nur testgenutzter `RelicTrackerSettings`-Typ || OverlayPanelPositions/MinimapCalibrations: nur Definition (tot); RelicTrackerSettings nur tests/prefs.rs

### crates/companion-core/src/settings_model.rs
- [WAVE2-JS] DC-core-rest-kimi-p3:F2 (bestätigt) `crates/companion-core/src/settings_model.rs`:240-263; Duplikat: `crates/companion-core/sr… | `js_string` ist in `settings_model` und `draft` zweimal implementiert || = DC-core-cards-kimi-p1 F4 / T4; Number-Fallback unterscheidet sich (to_string vs NaN) -> beim Vereinen entscheiden und testen
- [CHECK] DC-core-rest-kimi-p3:F1 (bestätigt) `crates/companion-core/src/settings_model.rs`:565-611 | Cutover-Rest `extra_text` bildet weiterhin einen zweiten i18n-Katalog || extra_text (settings_model.rs:569) = zweiter Katalog für 5 Desktop-Shell-Schlüssel, die in i18n.json fehlen; Begründungskommentar verweist auf ui/i18n.js, das es nicht mehr gibt (Migrationsrest). Umzug berührt eingebette…
