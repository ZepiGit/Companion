# Ticket W1-app-shell

## Owned paths
- `crates/companion-app/src/app.rs`
- `crates/companion-app/src/backend_web.rs`
- `crates/companion-app/src/desktop/**`
- `crates/companion-app/src/dom_tests.rs`
- `crates/companion-app/src/i18n_ctx.rs`
- `crates/companion-app/src/image.rs`
- `crates/companion-app/src/lib.rs`
- `crates/companion-app/src/main.rs`
- `crates/companion-app/src/onboarding.rs`
- `crates/companion-app/src/pet.rs`
- `crates/companion-app/src/remount.rs`
- `crates/companion-app/src/router.rs`
- `crates/companion-app/src/settings/**`
- `crates/companion-app/src/state.rs`
- `crates/companion-app/src/state_card.rs`
- `crates/companion-app/src/theme.rs`
- `crates/companion-app/src/titlebar.rs`
- `crates/companion-app/src/toast.rs`
- `crates/companion-app/src/topbar.rs`
- `crates/companion-app/src/write_queue.rs`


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
Write `.scratch/cleanup-audit/reports/W1-app-shell.md` (create it) and repeat a short summary as your final answer:
- `## Done`: one line per item id: files changed, what was removed/moved/merged, rough lines removed and added.
- `## Deleted tests`: every deleted test by name and file, with the proof it only exercised dead code. "none" if none.
- `## Skipped`: one line per item id with the reason (already gone, contradicted by code, behavior differs, …).
- `## Needs another area`: item id, the outside file and the exact edit that is needed there.
- `## Needs test-support feature`: item id, symbol, and which integration tests or crates use it.
- `## Checks for the orchestrator`: commands or tests most likely to show a problem with your changes.

## Explicit items and orchestrator decisions
- [EXPLICIT] QAPP-001: `StaticDataState::assets()` clones the catalog map and meta on every call while a cached `Rc<Assets>` already exists (see `data/static_data.rs`, outside your paths). If callers inside your paths can read the cached `Rc` through an existing accessor without changing what they render, switch them; do not add API in `data/`. Otherwise report under "Needs another area".

## Findings by file (50 rows; several rows often describe the same item)
Format: `[TAG] id (lead verdict) location | claim || lead's verification note`

### (location not given: find by symbol)
- [CHECK] Q-app-pages-terra:QAPP-001 (bestätigt)  | Vollständige Katalogkopien bei jedem Live-Tick || StaticDataState::assets() klont BTreeMap-Katalog + Meta je Aufruf; live/board/mod.rs:84 und live/draft/mod.rs:156 rufen ihn je Tick; gecachter Rc<Assets> existiert bereits (static_data.rs:1060). Wirkung ungemessen -> ers…
- [OK] Q-app-pages-terra:QAPP-006 (bestätigt)  | Doppelte Rune-Tab-Markup-Implementierung || = runes-tab-Duplikat
- [CHECK] Q-app-pages-terra:QAPP-007 (bestätigt)  | Doppelte Scroll-Reset-Bridge für ProBuilds || = ProBuilds-Toggle/Scroll-Reset-Duplikat (FE-app-champs F3)
- [CHECK] Q-app-pages-terra:QAPP-008 (abgeschwächt)  | Viele interne Handler sind unnötig `pub` || Sichtbarkeitshygiene

### crates/companion-app/src/app.rs
- [E3-TEST] FE-app-shell-terra:F3 (bestätigt) `crates/companion-app/src/app.rs:39-51` | Test dupliziert statt prüft die ausgelieferte Stylesheet-Liste || = DUP-app-b F2
- [CHECK] DUP-app-b-terra:F2 (bestätigt) `crates/companion-app/src/app.rs:39-52,209`; `crates/companion-app/tests/theme_tokens.rs:1… | Test prüft eine zweite statt der ausgelieferten Stylesheet-Liste || SHELL_CSS app.rs:39 und theme_tokens.rs:15 byte-gleiche Listen -> Drift-Risiko
- [E3-TEST] DUP-app-b-muse:F6 (abgeschwächt) `crates/companion-app/src/app.rs:39-53`, `crates/companion-app/tests/theme_tokens.rs:15-29… | `SHELL_CSS`-Konkatenation in App und Test dupliziert || tests/theme_tokens.rs spiegelt SHELL_CSS-Reihenfolge, weil die App-Konstante privat ist; Zusammenlegung braucht pub-Export und Teständerung (E3); Drift-Risiko ist echt

### crates/companion-app/src/backend_web.rs
- [CHECK] DUP-app-b-muse:F5 (abgeschwächt) `crates/companion-app/src/backend_web.rs:43-70` (wasm), `crates/companion-app/src/backend_… | Replay-nach-Listener-Registrierung dreimal implementiert (inkl. tote Stub-Variante) || Replay nach Listener-Registrierung: wasm-Mock (backend_web.rs) ist Test-/Preview-Pfad, Desktop eigener Pfad; nicht gegenseitig ersetzbar, nur nativer Stub fraglich

### crates/companion-app/src/desktop/backend.rs
- [CHECK] ARCH-seam-sol-p1:F4 (bestätigt) `crates/companion-app/src/desktop/backend.rs:60-97`; `crates/companion-app/src/desktop/hos… | Desktop-Eventadapter enthalten redundante Zustands- und JSON-Schritte || desktop/backend.rs:94 DesktopSource: beide Varianten gleicher Typ, äußeres unfold nur zum Durchreichen; desktop/host.rs:852 parst gültige RawValue erneut (.ok()? unerreichbar, würde sonst Stream beenden). ~18 Z., nur Win…
- [CHECK] DUP-cross-crate-sol-p1s2:F1 (bestätigt) `crates/companion-app/src/desktop/backend.rs:61-97`; Vergleich: `crates/companion-backend/… | Desktop-Adapter implementiert den vorhandenen Backend-Eventstrom erneut || desktop/backend.rs:61-90 baut subscribe_lossless + Arc::try_unwrap-Kopie nach, die InProcBackend::subscribe/EventStream (inproc.rs:281,711-733) schon liefert; ergänzt ARCH-seam-sol-p1 F4 (DesktopSource). Delegation an in…

### crates/companion-app/src/desktop/mod.rs
- [CHECK] ARCH-seam-muse-p1:F4 (abgeschwächt) crates/companion-app/src/desktop/mod.rs:17-28,44; crates/companion-app/src/desktop/autosta… | `pub`-Re-Exports und Methoden, die nur Integrationstests bzw. die eigene Datei brauchen || Re-Exporte, die Integrationstests brauchen; pub ist dort nötig.

### crates/companion-app/src/image.rs
- [CHECK] Q-app-state-muse:F5 (bestätigt) `crates/companion-app/src/image.rs:17-275`, `crates/companion-app/src/champs/mod.rs:526-60… | Zwei parallele Bild-Fallback-Implementierungen (`FallbackImg` in `image.rs` vs. `GameImg` in `champs/mod.rs`) || Deckt sich mit dem bestätigten Befund 'Item-Icon-Fallbackkette 4×' bzw. GameImg gegen FallbackImg. Die URL-Semantik weicht ab (searchParams gegen naives Anhängen), also bei Vereinheitlichung beachten.
- [CHECK] DC-app-live-kimi-p1:F2 (bestätigt) `crates/companion-app/src/image.rs:187` | Zweite, abweichende Bild-Retry-State-Machine neben `FallbackImg` || champs/mod.rs:526-588 ImgPhase + eigene retry_url (hängt nur an) vs image.rs:38 (normalisiert _lolc_retry); 10 GameImg-Treffer. Deckt sich mit DUP-app-a-terra/FE-app-champs-terra. Risiko mittel (DOM-Lifecycle), Tests nöt…
- [CHECK] DUP-app-b-muse:F3 (bestätigt) `crates/companion-app/src/image.rs:268-273`, `crates/companion-app/src/champs/mod.rs:496-5… | `sleep_ms` als JS-`setTimeout`-eval dreimal implementiert || sleep_ms 2× als Funktion (image.rs:268, champs/mod.rs:496) plus Overlay-Host-Implementierung; deckt sich mit T4
- [OK] DC-app-live-muse:F2 (bestätigt) crates/companion-app/src/image.rs:17, crates/companion-app/src/image.rs:23, crates/compani… | Überweite `pub`-Sichtbarkeit für dateilokale Items (Sammel-Finding) || Stichprobe TOAST_MS/recent_chips/CUSTOMIZE/IN_TARGET/image_sources/flush_errors nur eigene Datei; check_waits zusätzlich in draft/chain_tests (Untermodul) -> pub(crate) statt privat
- [OK] ARCH-app-muse:F3 (bestätigt) crates/companion-app/src/image.rs:268-274, crates/companion-app/src/data/static_data.rs:81… | Vierfache DOM-/Zeit-Hilfsfunktionen (sleep, Wall-Clock, Fokus) || sleep_ms existiert zweimal: image.rs:268 (u64) und champs/mod.rs:496 (u32), mit fast gleichem Eval-Skript (grep). Dazu kommen Fokus-Helfer mehrfach (deckt sich mit focus_element 2×).
- [OK] DUP-cross-crate-muse-p1s2:F2 (bestätigt) crates/companion-app/src/image.rs:268-275 | Zwei identische `sleep_ms`-Helfer (Dokument-Timer) || deckt sich mit T4 (sleep_ms 2×)
- [OK] DC-app-live-muse:F8 (bestätigt) crates/companion-app/src/image.rs:38 | Cross-Crate-Duplikat `retry_url` (App-intern) || deckt sich mit DC-app-live-kimi-p1 F2 (retry_url-Kopie in champs/mod.rs, normalisiert nicht)
- [CHECK] FE-app-live-muse:F3 (bestätigt) crates/companion-app/src/image.rs:38, crates/companion-app/src/image.rs:187 (Partner außer… | `GameImg` (champs) dupliziert `FallbackImg`/`retry_url` aus `image.rs` — mit abgespeckter, abweichender Retry-… || Deckt sich mit Q-app-state F5 und ARCH-app F2.
- [CHECK] DUP-cross-crate-muse-p1s2:F1 (bestätigt) crates/companion-app/src/image.rs:38-76, crates/companion-app/src/image.rs:187-263 | `GameImg` ist eine zweite, primitivere Bild-Retry-Implementierung neben `FallbackImg` || deckt sich mit DC-app-live-kimi-p1 F2 (GameImg champs/mod.rs:545 neben FallbackImg image.rs:187; Muse nennt falsche Datei für GameImg)

### crates/companion-app/src/onboarding.rs
- [CHECK] DUP-cross-crate-muse-p1s2:F4 (bestätigt) crates/companion-app/src/onboarding.rs:89-162 | Fokus-Fallen-Brücken (Onboarding/Lightbox) duplizieren den allgemeinen Bridge-Frames aus draft/bridges || deckt sich mit DUP-app-a-muse F1/F7 (Bridge-Hüllen, Fokusfalle)

### crates/companion-app/src/pet.rs
- [OK] DC-app-live-terra:F1 (bestätigt) `crates/companion-app/src/pet.rs:607-610`, `crates/companion-app/src/pet.rs:759-782` | Pet-Testhelfer werden unnötig in Produktbuilds exportiert || pose_along-Wrapper (pet.rs:607) nur in cfg(test)-Modul ab :2226 aufgerufen (:3469,:3482); settings_store/meals_after_two_offers nur :3539ff im Testmodul
- [OK] FE-app-live-terra:F1 (bestätigt) `crates/companion-app/src/pet.rs:607-610`, `crates/companion-app/src/pet.rs:759-782` | Test-Orakel des Pets aus dem Produkt-Build nehmen || pet pose_along/meals_after_two_offers test-only
- [CHECK] Q-app-state-terra:F3 (bestätigt) `crates/companion-app/src/pet.rs:607-610`, `crates/companion-app/src/pet.rs:759-783` | Pet-Testhelfer und Re-Exports stehen im Produktmodul || = pet test-only Wrapper
- [CHECK] DUP-cross-crate-sol-p1s3:F4 (bestätigt) `crates/companion-app/src/pet.rs:607–610,759,776–782`; `crates/companion-app/src/profile/h… | Test-Wrapper und Cache-Inspektoren stehen unnötig in der Produktoberfläche || = Pet-/Cache-Testhelfer im Produkt (DC-app-live-terra F1, DC-app-profile-terra F1)
- [CHECK] DUP-cross-crate-sol-p1s3:F1 (bestätigt) `crates/companion-app/src/pet.rs:761–774`; `crates/companion-app/src/settings/appearance.r… | Pet-Einstellungen werden zweimal identisch serialisiert || pet.rs:761 settings_store und settings/appearance.rs:204 settings_json formatieren wörtlich dasselbe Pet-Settings-JSON (settings_store selbst nur Testcode, DC-app-live-terra F1). Persistierte Form muss byte-gleich bleibe…
- [CHECK] DC-app-live-muse:F1 (bestätigt) crates/companion-app/src/pet.rs:607, crates/companion-app/src/pet.rs:759-783 | Tote Test-Wrapper und Re-Exports in `pet.rs` || deckt sich mit DC-app-live-kimi-p2 F1 (pet.rs-Testwrapper/Re-Exports)
- [E3-TEST] FE-app-live-muse:F1 (abgeschwächt) crates/companion-app/src/pet.rs:607-610, crates/companion-app/src/pet.rs:759-782, crates/c… | Pet-Orakel-Helfer ohne Produktionsaufrufer in `pet.rs` (Wrapper, Re-Exports, ihre Tests) || Pet-Orakel-Helfer haben nur Testaufrufer. Golden-Paritäts-API (E3).
- [CHECK] DUP-cross-crate-muse-p1s3:F6 (bestätigt) crates/companion-app/src/pet.rs:607-610, crates/companion-app/src/pet.rs:776-782, crates/c… | Nur von Tests benutzte `pub`-Helfer in pet.rs und history/state.rs || deckt sich mit DC-app-live-kimi-p2 F1 und DC-app-profile-muse F1

### crates/companion-app/src/settings/app.rs
- [CHECK] DUP-cross-crate-muse-p1s3:F5 (abgeschwächt) crates/companion-app/src/settings/app.rs:73 | Kanonische Repo-URL dupliziert den Repo-Slug des Backends || CANONICAL_REPOSITORY_URL ist laut Kommentar settings/app.rs:68-72 bewusst getrennt (Schreibweise, Trailing Slash für valid_release_url) -> nur gemeinsame Konstante, wenn Tests beider Seiten bleiben

### crates/companion-app/src/settings/log.rs
- [CHECK] DUP-cross-crate-muse-p1s4:F11 (abgeschwächt) crates/companion-app/src/settings/log.rs:25-52, crates/companion-app/src/settings/overlay/… | `DiagLog::push` und `push_with_time` sind zwei Wege zum selben Ziel; die Zeitbeschaffung ist dupliziert (`toLo… || DiagLog push/push_with_time: zwei Einstiege, Zeitformat zweimal; klein

### crates/companion-app/src/settings/mod.rs
- [OK] DUP-cross-crate-muse-p1s4:F2 (bestätigt) crates/companion-app/src/settings/mod.rs:143-151, crates/companion-app/src/builds/mod.rs:3… | DOM-Fokus-Helfer existiert zweimal (`settings::focus_element` vs. `builds::focus_element`) mit fast gleichem J… || wie DUP-app-a-muse F4 (focus_element 2×)

### crates/companion-app/src/settings/overlay/calibration.rs
- [OK] DUP-cross-crate-sol-p1s4:F5 (bestätigt) `crates/companion-app/src/settings/overlay/calibration.rs:20–21,35–38,71–79`; Duplikatpart… | Ladefelddefinition und Auswertung zwischen Settings und Core vereinheitlichen || Feldliste rank/champwr/form/kda/role 3x (calibration.rs:21, overlay_cards/model.rs:551, implizit FieldSwitches loadscreen.rs:274ff); "0"-Regel doppelt in calibration.rs:37 und loadscreen.rs:277 -> FieldSwitches::from_loo…

### crates/companion-app/src/settings/overlay/globals.rs
- [OK] DUP-cross-crate-muse-p1s4:F5 (bestätigt) crates/companion-app/src/settings/overlay/globals.rs:84-125 | Preflight-Zeilen werden im rsx! dreimal identisch gerendert (modules/hold/fullscreen) || Preflight-Zeilen in globals.rs:84-125 dreimal gleiches rsx-Muster; Markup gleich halten (SSR/Playwright)

### crates/companion-app/src/settings/overlay/host.rs
- [CHECK] DUP-cross-crate-sol-p1s4:F3 (bestätigt) `crates/companion-app/src/settings/overlay/host.rs:67–71`; Duplikatpartner: `crates/compan… | Drei dokumentbasierte Timer auf einen App-Helfer zusammenführen || = sleep_ms/Timer-Duplikate (DUP-cross-crate-sol-p1s1 F5)

### crates/companion-app/src/settings/overlay/mod.rs
- [OK] DUP-cross-crate-muse-p1s4:F1 (bestätigt) crates/companion-app/src/settings/overlay/mod.rs:71-80, crates/companion-app/src/settings/… | `ViewCtx` wird an vier Stellen von Hand gebaut statt durch einen gemeinsamen Konstruktor || ViewCtx { .. } 4× von Hand gebaut (settings/overlay mod.rs/runtime.rs); Konstruktor ~20 Zeilen

### crates/companion-app/src/settings/overlay/runtime.rs
- [CHECK] DUP-cross-crate-sol-p1s4:F2 (bestätigt) `crates/companion-app/src/settings/overlay/runtime.rs:83–85,103,145–148,721–733`; tatsächl… | Ungelesenen Live-Page-Spiegelzustand der Overlay-Anbindung entfernen || = live_page_peek test-only (DUP-app-b-terra F6, DC-app-shell-sol F2); Signal live_page nur gespiegelt
- [CHECK] DC-app-shell-kimi-p3:F1 (bestätigt) `crates/companion-app/src/settings/overlay/runtime.rs`:82-85,103,144-148,721-734 | Ungenutzter `live_page`-Spiegel samt reinem Test-Getter || OverlayHandle.live_page nur geschrieben (runtime.rs:731-732); einziger Leser live_page_peek in tests/overlay_chains.rs:719. loading.rs liest OverlayModel direkt. take_events() muss bleiben. Deckt sich mit DC-app-shell-so…
- [CHECK] DUP-cross-crate-muse-p1s4:F7 (bestätigt) crates/companion-app/src/settings/overlay/runtime.rs:146-148 (Getter), runtime.rs:85 (Feld… | `live_page_peek` ist eine Ein-Zeiler-Doppelung zum öffentlichen Feld `live_page` und wird nur vom Test gelesen || deckt sich mit DC-app-shell-kimi-p3 F1 (live_page nur Test)
- [CHECK] DUP-cross-crate-muse-p1s4:F12 (abgeschwächt) crates/companion-app/src/settings/overlay/runtime.rs:256-300, crates/companion-app/src/set… | `with_ctx`/`with_model`/`read_overlay_with` bauen denselben `ViewCtx` UND rufen denselben `overlay.read`/`peek… || with_ctx/with_model/read_overlay_with: Schichtung, teilweise zusammenfassbar
- [CHECK] ARCH-app-muse:F8 (abgeschwächt) crates/companion-app/src/settings/overlay/runtime.rs:258-301 | `with_ctx` und `with_model` bauen denselben `ViewCtx` zweimal || with_ctx und with_model bauen ViewCtx aus unterschiedlichen Quellen (State gegen Host), sonst gleich. Kleiner Helfer möglich.
- [E3-TEST] DC-app-shell-muse:F4 (bestätigt) crates/companion-app/src/settings/overlay/runtime.rs:85, crates/companion-app/src/settings… | Totes `live_page`-Signal im OverlayHandle (nur Test liest es) || deckt sich mit Kimi p3 F1 (live_page nur tests/overlay_chains.rs:719); E3

### crates/companion-app/src/state.rs
- [E3-TEST] DC-app-live-kimi-p3:F3 (bestätigt) `crates/companion-app/src/state.rs`:1470-1481 | Standalone-Fullscreen-Test wiederholt bereits abgesicherte Event- und UI-Pfade || the_fullscreen_hint_shows_the_badge_and_modal (1470-1481) ist Teilmenge von the_overlay_events_reach_... (1159ff), Badge/Modal in topbar.rs-Tests. Testlöschung nur per E3.
- [E3-TEST] DC-app-live-kimi-p3:F2 (bestätigt) `crates/companion-app/src/state.rs`:828-839, 1483-1498 | Update-Test prüft nur eine manuelle Signalzuweisung; Fake-Host-Sonderzweig ist unerreichbar || Test state.rs:1483-1498 setzt state.update selbst und liest ihn zurück (tautologisch); CheckUpdate-Zweig im FakeHost (828) hängt an SendWrite der WriteQueue, die nur Storage sendet → unerreichbar. Teständerung nur per E3…
- [OK] DC-app-live-kimi-p3:F1 (bestätigt) `crates/companion-app/src/state.rs`:85-86, 120-121, 199, 211, 315-318, 561-562, 598-605 | Ungenutzte `phase`- und `game_id`-Signale im `AppState` || NEU (nur Kimi): AppState.phase nur geschrieben (state.rs:561-562), phase() (317) ohne Aufrufer; game_id nur geschrieben (602), kein Leser. Topbar liest banner aus live.session. gameflow-Weiterleitung (563) bleibt. ~20 Ze…
- [E3-TEST] DC-app-live-muse:F4 (bestätigt) crates/companion-app/src/state.rs:1484-1496, crates/companion-app/src/live/loading.rs:390-… | Tautologische Tests ohne Produktverhalten || deckt sich mit Kimi p2 F2/p3 F2 (tautologische Tests); Änderung nur mit E3
- [CHECK] FE-app-live-muse:F2 (bestätigt) crates/companion-app/src/state.rs:86, crates/companion-app/src/state.rs:121, crates/compan… | Zwei AppState-Signale werden gesetzt, aber nirgends gelesen (`phase`, `game_id`) || Das Signal AppState.phase wird gesetzt (state.rs:561-562), aber der Accessor phase() (:316) hat keinen Aufrufer; die Topbar bekommt die Phase über live.gameflow. AppState.game_id wird nur geschrieben und zum Vergleich ge…

### crates/companion-app/src/titlebar.rs
- [CHECK] DC-app-shell-kimi-p3:F3 (bestätigt) `crates/companion-app/src/titlebar.rs`:45,50,55,62 | Inerte `data-tauri-drag-region`-Attribute nach nativem Dioxus-Ersatz || NEU (nur Kimi): 4x data-tauri-drag-region (titlebar.rs:45-62) ohne Leser (Kommentar Z.19 sagt selbst: Dioxus liest es nicht); Drag via onmousedown→window().drag(). Nur SSR-Assertion ssr.rs:301. cfg(windows)-Pfad → window…
- [E3-TEST] DC-app-shell-kimi-p3:F2 (bestätigt) `crates/companion-app/src/titlebar.rs`:67-71 | Permanent versteckte Patch-Pill ohne Datenquelle || NEU (nur Kimi): #patch-pill (titlebar.rs:71) immer hidden, kein Schreiber in Rust/JS/Playwright; nur SSR-Existenzassertion tests/ssr.rs:42. Zusätzlich tote CSS-Regeln style.css:102,217ff,428. SSR-Assertion anpassen = E3.

### crates/companion-app/src/topbar.rs
- [CHECK] DUP-cross-crate-muse-p1s4:F9 (bestätigt) crates/companion-app/src/topbar.rs:330-332 | `mode_is_alt` (topbar) ist ein drittes Prädikat für „ARAM/Mayhem/Arena“ neben core `is_alt_game_mode`/`mode_hi… || is_alt_game_mode und mode_hides_runes (core visibility.rs:55/61) haben identischen Körper; topbar::mode_is_alt ist dritte Variante ohne Lane-Prüfung
