# Gesamtdiff-Review: Rust-Rewrite (`bfab42f..HEAD`)

- **Basis:** `bfab42f` (Merge-Base mit `main`, „Merge pull request #2 … ponytail-pass-2")
- **Ziel:** `HEAD` von `rewrite/p0-fundament` (Review-Start: `d044576`)
- **Umfang:** 455 Commits, 1166 Dateien, +1 364 948 / −53 405
- **Soll-Zustand:** volle Parität mit dem alten Tauri/JS-Stand; Overlay eigener Prozess; glow Standard, wgpu Rückfall
- **Dateilisten je Scheibe:** `.scratch/rust-rewrite/review-sets/01..10-*.txt`; Nachzugslisten `11-nachzug-*.txt` für Rename-Ziele. Abdeckung: 1062 HEAD-Pfade (A+M+R-Ziele) + 206 gelöschte (104 D + 102 R-Quellen) — verifiziert per `comm`.
- **Methodikfehler korrigiert:** Die erste Inventur extrahierte nur `$2` der name-status-Zeilen und verlor die 103 Rename-Ziele (`R100 alt neu`) — Scheiben 03 (40→107), 02b (138→141), 04 (2→3), 05b (160→163), 06a (146→147), 06b (23→50) waren unvollständig. Die Reviews 01/02a waren trotzdem vollständig (keine Renames in ihren Mengen); Nachzug läuft als `11-nachzug-*`.

Statuswerte: `offen` → `geprüft-ok` / `Befund #n` / `generiert-plausibel`. Am Ende kein Eintrag `offen`.

## Kriterium-Referenz (aus dem Auftrag)

1. Parität (porting-map.md, mapping-check.mjs, cutover-check.mjs) · 2. Read-only LCU/Spiel ·
3. Nebenläufigkeit (Locks, LazyLock/OnceLock, Recovery-Helfer, EventBus, Pipe, Shutdown) ·
4. Fehlerpfade (unwrap/expect/panic, verschluckte Fehler, Retry/Backoff/TTL) · 5. IPC-Vertrag ·
6. Overlay (Gate-Uhr, Schriften+Hangul, Theme-Kaskade, Move-Mode, Renderer-Rückfall, Transparenz) ·
7. App (View-Models, Push-Effekte, Remount-Keys, i18n, wasm-Ziel ohne Registry) ·
8. Sicherheit (innerHTML/HTML-Injektion, Secrets/Keys in Logs, Supply-Chain) ·
9. Tests echthalten (Mutationsprobe) · 10. Wartbarkeit (toter Code, Shims, Allokationen, allow) ·
11. CI/Scripts · 12. Doku belegt.

## Inventar

| Scheibe | Dateiset | Umfang | Status |
|---|---|---|---|
| 01 IPC | `crates/companion-ipc/` (84: src 19, tests 64, Lock) | ~18.0k + | geprüft; Befunde #1,#2 (Major, README-Drift), #3–#6 (Minor), #7–#10 (Nit) |
| 02a Core src | `crates/companion-core/src` + assets + Cargo.toml (127) | ~54.7k + | geprüft; Befund #11 (Major, Parität `mode_with_map`), #12–#14 (Minor), #15–#20 (Nit) |
| 02b Core tests/fixtures | `crates/companion-core/tests` + fixtures (138) | ~1.12M + (Goldens) | geprüft; Goldens sauber (47/47, 0 Duplikate, 0 Waisen); Befunde #21–#23 (Minor, Test-Hygiene), #24–#27 (Nit) |
| 03 Backend | `crates/companion-backend/` (107: src 70, tests 10, fixtures 26+1) | ~62k + | geprüft (40 A/M tief + 67 Renames nachgezogen); READ-ONLY sauber; Befunde #28–#33 (Minor: lock.expect×7, Versions-Umlaut, Cache ohne Grenzen, Tauri-Dok-Veralteten, totes Fixture×2) + Nits |
| 04 Win | `crates/companion-win/` (3: lib, Cargo.toml, win_overlay R079) | ~0.9k + | geprüft (Orchestrator, Zeile für Zeile); geprüft-ok; Topmost-Mechanik wandert bewusst ins Overlay-Kind (NativeWindow), 3 neue Tests pinnen die Hint-Semantik |
| 05a Overlay src | `crates/companion-overlay/src` (37) | ~17.0k + | geprüft; Befund #34 (Major, EOF-Rennen im select), #35–#37 (Minor: Zombie-Fenster, Frame-Allokationen, toter Code), #38–#39 (Nit); Vanguard/Renderer/Parität sauber |
| 05b Overlay tests/assets | `crates/companion-overlay/tests` + kittest.toml (163) | ~36.7k + | geprüft; 116 PNGs (0 Waisen/Lücken, Duplikate beabsichtigt gedeckt); Befund #42 (mittel, Renderer-Rückfall abaungetestet), #40/#41/#43–#45 (mittel/niedrig), #46/#47 (info) |
| 06a App src | `crates/companion-app/src` + index.html (147) | ~50.6k + | geprüft; 5 Major (inerte i18n-Marker, html-lang, Ticket-79-Dashboard, Bridge-Duplikation), 9 Minor, 5 Nit; behoben bis auf #52/#55/#56/#58 |
| 06b App tests/assets | `crates/companion-app/{tests,fonts,ranks,assets}`, Cargo.* , .cargo (23) | ~11k + | geprüft; 3 mittel (Assets ohne dx-Manifest, SSR zementiert Marker, Settings-SSR selbstreferenziell), 6 niedrig, 2 info |
| 07 Web/Preview-Tests | `tools/`, `tests/` (60) | ~10.1k + / −2.5k | geprüft; 3 hoch (Manifest rot/nicht im Gate, 18 coverage-node, next-parity kappt 22), 4 mittel, 12 niedrig; Manifest/Parity/coverage behoben |
| 08 Scripts+CI | `scripts/`, `.github/`, `.design-sync/build.mjs` (18) | ~1.1k + / −0.4k | geprüft; 6 Major (kein JS-Gate in CI, mapping-check-Grün-Schein, Doku-Widersprüche, kein Cache, Copy-Item-Bug, deny nur Wurzel), Rest behoben |
| 09 Löschungen | `src-tauri/` (86), `ui/` (96) | −53k − | geprüft (206 Pfade); CSP-Verlust (Major, behoben), augment-probe (Major, behoben), 2 Wächtertests (behoben), 5 Beobachtungen |
| 10 Doku+Root | `docs/`, `.scratch/` (STATE, spec, contract, porting-map, report, 79 Tickets), Root-Dateien (148) | ~2.5k + / −0.2k | in Arbeit (Subagent läuft) |

Generierte/Massenkandidaten (nur Plausibilität/Herkunft/Größe/Lizenz/Brauchbarkeit):

| Gruppe | Typ | Status |
|---|---|---|
| `package-lock.json`, 2 `Cargo.lock` | Lockfiles | generiert-plausibel (06b: Cargo.lock 641 Pakete, nur crates.io; npm ci deckt den Node-Baum) |
| `companion-overlay/tests/*-snapshots/`, `tests/*-snapshots/` (~134 PNG) | Snapshot-Baselines | generiert-plausibel (05b: 116 Overlay-PNG 0 Waisen; 07: 8 Browser-Baselines (champs-continuous regeneriert, zweiter Lauf identisch), Duplikate beabsichtigt und gedeckt) |
| `companion-core/tests/golden/` (Teil der 1.12M-Zeilen-Gruppe) | Golden-JSON | generiert-plausibel (02b: 47/47 valides JSON, 0 Duplikate, 0 Waisen, 0 Secrets) |
| `companion-app/fonts/`, `ranks/`, `assets/` (ttf/png/svg) | gebündelte Assets+Schriften | geprüft (06b: JetBrains Mono + OFL, 7 Rank-Embleme, 11 CSS, 5 Icons; brand-mark-C2PA entfernt) |
| `companion-backend/fixtures/`, `companion-ipc/tests`-Fixtures, `companion-core/fixtures` | Test-Fixtures | geprüft (03/02b: alle valide, 25/27 byte-gleich, 2 tote gelöscht) |
| `.design-sync/` | Sync-Ausgabe | geprüft-ok (08: deterministisch, 11 Sheets aus SHELL_CSS) |

## Befunde

(nach Konsolidierung der Scheiben-Reviews)

| Nr. | Schwere | Pfad:Zeile | Beschreibung | Beleg | Status |
|---|---|---|---|---|---|
| 1 | Major | `crates/companion-ipc/tests/names.rs:19-49`, `README.md:304-324` | README-Events-Tabelle nennt 17/18 Events (`match-history` fehlt, emittiert in `game_watcher.rs:823`, `lcu_client.rs:865`); kein Oracle README↔Enum | diff README-Zeilen vs `EventName::as_str`; `grep -rln README crates/*/tests/ tools/` leer | behoben (README-Zeile + README↔Enum-Oracle in tests/names.rs) |
| 2 | Major | `crates/companion-ipc/src/payloads.rs:587-597`, `README.md:317` | README dokumentiert zum Event `mayhem-tiers` die Command-Payload `{ aram, arena, updated, … }`; das Event trägt `{ ready, cached, status, error }` | `mayhem.rs:398-406` Emit + Fixture `mayhem_tiers_event.json` vs README:317 | behoben (README-Zeile korrigiert) |
| 3 | Minor | `crates/companion-ipc/src/lib.rs:18-19`, `README.md:482`, `CLAUDE.md` | Doku nennt `src/names.rs` als Quelle; die Datei existiert nicht — Enums stehen in `commands.rs`/`events.rs` | `ls crates/companion-ipc/src/` | behoben (README.md/CLAUDE.md auf commands.rs/events.rs) |
| 4 | Minor | `crates/companion-ipc/src/protocol/message.rs:57-63`, `session.rs:1003-1010` | `Hello.hwnds` wird immer leer geschickt, von keinem Crate gelesen — totes Drahtfeld ohne Warum-Kommentar | `grep -rn hwnds crates/companion-{overlay,app,backend}/src/` leer | behoben (hwnds als reserviert dokumentiert) |
| 5 | Minor | `crates/companion-ipc/src/payloads/catalog.rs:241-243` | `MetaStatus::of_reply` klont die volle `get_static_meta`-Antwort (hundert KB) für fünf Statusfelder; läuft bei jedem Meta-Load | Funktionskörper; Aufrufer `static_data.rs:605`, `catalog.rs:304` | behoben (of_reply extrahiert nur Status-Keys) |
| 6 | Minor | `crates/companion-ipc/src/pipe.rs:164,219,242,247,265,270,284,351` | 8 `eprintln!` loggen den Pipe-Namen inkl. Nutzer-SID (interner Pfad) | Log-Stellen mit `self.name` | behoben (log_name ohne SID) |
| 7 | Nit | `crates/companion-ipc/src/protocol/session.rs:211-213,250,273` | Doku „Gives up after INVOKE_TIMEOUT" — real bis 2× (Write-Timeout + Warte-Timeout) | zwei `timeout(INVOKE_TIMEOUT, …).await` | behoben (Doku: zwei Fenster) |
| 8 | Nit | `crates/companion-ipc/src/protocol/session.rs:1054` | `next_line` kopiert je Zeile (Vec+drain); für 4-MiB-Snapshots zwei Extra-Durchläufe; übliche Zeilen unbedeutend | `buffer.drain(..=end).collect()` | Beobachtung (D-46, kein Live-Beleg) |
| 9 | Nit | `crates/companion-ipc/Cargo.toml:28-29` | Deutsche Dev-Dep-Kommentare, CLAUDE.md schreibt englisch vor | Zitat im Review | behoben (Cargo-Kommentare englisch) |
| 10 | Nit | `crates/companion-ipc/src/payloads.rs:355-405` | Der `Field`-Zwilling zu `companion_core::profile_history::field::Field` (streng vs. tolerant) ist nicht dokumentiert | `static_meta.rs:15-16` Alias | behoben (Field-Zwilling dokumentiert) |
| 11 | Major | `crates/companion-core/src/context.rs:111` | `mode_with_map` vergleicht `gameMode` roh; JS macht `trim().toUpperCase()` — `" classic "`+mapId 11 ohne Queue → JS „RIFT", Rust „UNKNOWN" | `ui/shared.js:35-36` vs `context.rs:111`; Golden nur exakt „CLASSIC" | behoben + Test (a_queue_less_classic_admits_rift_…) |
| 12 | Minor | `crates/companion-core/src/build.rs:455` | `component_gold_rows` sortiert mit Kontext-Preisen; JS sortiert historisch ohne Kontext (anderes Mapping für map-unpreishbare Items) | `ui/shared.js:1295` vs `build.rs:455` | behoben (Sortierschlüssel ohne Kontext) |
| 13 | Minor | `crates/companion-core/src/overlay/jungle_route.rs:267` | `tupleKey` via `format!` statt JSON-Serialize; `"`/`\` in Keys ergeben anderen Schlüssel als `JSON.stringify` | Funktionskörper | behoben (tupleKey via serde_json) |
| 14 | Minor | `crates/companion-core/src/prefs.rs:331` | `get_number` parst Blank-String als None (Aufrufer-Default); JS `Number(" " || default)` liefert 0; Doku behauptet exakte Semantik | `ui/storage.js` vs `prefs.rs:331` | behoben + Doku (Blank-String = 0) |
| 15 | Nit | `crates/companion-core/src/format.rs:111` | `{value}` ohne JS-Exponential-Fall (≥1e21, <1e-7) und `-0`-Druck; nur Extremwerte | `format!("{value}")` | behoben (Port-Limit dokumentiert) |
| 16 | Nit | `crates/companion-core/src/build.rs:449-451` | Purse filtert `!is_finite` → 0; JS lässt `Infinity` zu | `ui/shared.js` vs `build.rs` | behoben (Infinity-Purse erhalten) |
| 17 | Nit | `crates/companion-core/src/items/db.rs:395-400` | Fraktionale `mRequiredLevel`/`epicness` kollabieren auf 0; Verfügbarkeitsentscheidungen lesen `bin` direkt und bleiben korrekt | JS `?? 0` behält 99.5 | behoben (Port-Limit dokumentiert) |
| 18 | Nit | `crates/companion-core/src/context.rs:147,156` | `as_i64()` lehnt float-backte Integers (`1.0`) ab; JS `Number.isInteger(1.0)` akzeptiert | Funktionskörper | behoben + Test (float-backed queue id) |
| 19 | Nit | `crates/companion-core/src/i18n.rs:205` | `is_js_whitespace` dupliziert `context.rs:26` | zwei Definitionen | behoben (Duplikat entfernt) |
| 20 | Nit | `crates/companion-core/src/meta_chain.rs:425` | `expect("met, joined or refused")` konvertiert Enum zur Laufzeit statt Total-Exposition | Funktionskörper | behoben (erschöpfendes Match) |
| 21 | Minor | `overlay_skills.rs:29-40` u. a. (5× `prefs_of`, 3× `assert_case`, `fixture`-Paare) | Test-Helper über ~9 Testdateien dupliziert | identische Funktionskörper | behoben (Helfer in common/mod.rs) |
| 22 | Minor | `overlay_a.rs:50-51`, `overlay_augment_selection.rs:48-49` | `check`-Runner verwirft die innere Assert-Meldung (nur „case N diverges") | catch_unwind-Wrapper vs draft.rs-Stil; Mutationsprobe empfohlen | behoben (assert_case reicht Meldung weiter) |
| 23 | Minor | `context.rs:62-68` (tests) | Kommentar behauptet Fixture-Quelle „under src-tauri" — existiert seit Cutover nicht mehr | Doku vs `include_str!("fixtures/mode-context.json")` | behoben (Kommentar) |
| 24 | Nit | `overlay_b.rs:158`, `build.rs:332` | Tote Suppress-Statements (`let _ = json!(null)`) | Zitat | behoben |
| 25 | Nit | `preview_item_db.rs:20` u. a. (7 Stellen) | Umständliche `CARGO_MANIFEST_DIR/../../`-Pfade auf eigene Crate | Zitat | behoben |
| 26 | Nit | `profile.rs:189-197` (tests) | `case_result_mode` parst das 47-KB-Golden pro Fall neu (O(n²) im Test) | Zitat | behoben (HashMap einmal) |
| 27 | Nit | `loadscreen.rs:176,205` (tests) | Identische `snapshot`-Closure doppelt | Zitat | behoben (fn snapshot) |
| 28 | Minor | `crates/companion-backend/src/static_data.rs:720,750,761,835,938,965,999` | 7× `lock().expect(…)` statt Crate-Konvention `lock_recover()` | `static_data.rs:720` vs `cache.rs:88` | behoben (lock_recover) |
| 29 | Minor | `crates/companion-backend/src/static_data.rs:43` | `VERSIONS_UNAVAILABLE` verliert stillschweigend das „ü" des JS-Originals | `ui/shared.js:223` vs `static_data.rs:43` | behoben (Umlaut) |
| 30 | Minor | `crates/companion-backend/src/image_cache.rs:44-55`, `static_data.rs:1306-1315` | Neue Disk-Caches (`cache/img`, `cache/static`) ohne Größen-/Verfalls-Grenze; wachsen über Patch-Wechsel unbegrenzt | „production never clears" | behoben (Prune: 2 Patches / 512 Bilder) |
| 31 | Minor | `game_watcher.rs:379`, `storage.rs:6-8`, `state.rs:1`, `hold_keys.rs:139`, `settings.rs:4`, `lock_ext.rs:11`, `match_history.rs:1008` | Doku nennt weiter „Tauri command/shell" — seit Cutover tot | Rename-Diff-Kommentare | behoben (Doku-Pfade) |
| 32 | Nit | `crates/companion-backend/src/updates.rs:21` | Kommentar: „renamed from X to X" (derselbe Name) | Zitat; Verhalten selbst getestet | behoben (Kommentar) |
| 33 | Nit | `crates/companion-backend/src/fixtures/arena-mode-goliath.html`, `provider-blitz-mayhem-source-context.json` | Beide Fixtures ohne Referenz im Baum (Move von Leichen) | `git grep` leer | behoben (Fixtures gelöscht) |
| 34 | Major | `crates/companion-overlay/src/main.rs:790-810` | EOF-Rennen: nur der Events-Arm setzt `note_host_eof()`, der Windows-Arm bricht kommentarlos — bei gleichzeitigem Stream-Ende bleibt ein Topmost-Zombie mit eingefrorenem Stand | `select!`-Arme; Kommentar im Events-Arm nennt genau diesen Fehler | behoben (note_host_eof in beiden Armen) |
| 35 | Minor | `crates/companion-overlay/src/main.rs:626,635` | Connect-/Handshake-Fehler beim Start lässt unsichtbares Zombie-Fenster zurück (Idle-Repaint für immer) | `Err => { eprintln; return; }` | behoben (EOF auch bei Connect-Fehlern) |
| 36 | Minor | `app.rs:835,1156`, `gate.rs:369`, `store.rs`/`prefs.rs:338`, `gesture.rs:84`, `app.rs:532,656` | Vermeidbarer Per-Frame-Churn: `down_keys().clone()`, Store-Clone je Frame, `get_json` je Gate-Call, `GateInput`-Clone pro Panel | Belegstellen im Bericht | zurückgestellt (Perf-Churn ohne Live-Messung; D-46) |
| 37 | Minor | `backend_pipe.rs:91-94,110-193`, `lib.rs:48-53` | Toter Code: `PipeBackend::startup()`, komplettes unbenutztes `Backend`-Impl, `demo_panel`+Smoke-Spike | `grep`-Aufrufer leer | zurückgestellt (toter Code PipeBackend/demo_panel) |
| 38 | Nit | `crates/companion-overlay/src/speech.rs:758` | `#[allow(clippy::too_many_arguments)]` statt `Engine::prepare(&mut self, job:&Job)`-Umbau | Signatur | zurückgestellt (speech-Allow) |
| 39 | Nit | `app.rs:1326`, `backend_pipe.rs:60,67,73`, `hydration.rs:75`, `bridge_frame.rs:102`, `main.rs:422-475` | Invariante `expect`s auf Produktpfaden (faktisch unfehlbar, aber Konvention) | Stellen im Bericht | Beobachtung |
| 40 | mittel | `crates/companion-overlay/tests/panel_skills.rs:905-1794` | ~890 Zeilen Katalog-/Meta-/Backoff-Suite liegen im Skill-Panel-Test (Duplikat von `catalog.rs`) | `TestClock`/`meta_failed_once` doppelt (catalog.rs:1008/664) | zurückgestellt (Katalog-Block aus panel_skills) |
| 41 | niedrig | `crates/companion-overlay/tests/*` | Helper-Duplikation: `install_test_fonts` 12×, `repo_root` 13×, `assert_close` 2×, drei Handuhr-Varianten | Belegstellen | zurückgestellt (Helper-Duplikation Overlay-Tests) |
| 42 | mittel | `crates/companion-overlay/tests/` (fehlt) | **Renderer-Rückfall glow→wgpu ungetestet; alle Pixel-Orakel laufen auf wgpu (nicht produktiv)**; `--renderer`-Wahl/Fallback ohne Test | `grep is_glow_initialisation_error`/`--renderer` in tests = 0; `egui_kittest` default = WgpuTestRenderer | behoben (Renderer-Wahl in die Lib + tests/renderer.rs) |
| 43 | niedrig | `crates/companion-overlay/tests/hydration.rs:181` | Wanduhr-Sleep (50 ms) als Synchronisation — Flake-Quelle | `tokio::time::sleep` | Beobachtung (bounded Timeout, play_queue panikt) |
| 44 | niedrig | `crates/companion-overlay/kittest.toml` + `/home/Companion/kittest.toml` | Config gesplittet, per cwd-Suche; Windows-Threshold nur in der Crate-Datei; Root-Kommentar irreführend | beide Dateien | behoben (Root-kittest.toml trägt Threshold) |
| 45 | niedrig | `crates/companion-overlay/tests/gate.rs:912-913` | Toter Testcode (`let empty = OverlayHold::new(); let _ = empty;`) | Zitat | behoben (toter Testcode entfernt) |
| 46 | info | `crates/companion-overlay/tests/panel_jungle_route.rs:568-584` | `blue`/`red`-Snapshots byte-gleich (Golden trägt für beide Seiten dieselben Zeilen); Seiten-Tausch wird über `campId` gefangen | md5-Gleichheit | Beobachtung |
| 47 | info | `crates/companion-overlay/tests/panel_next_buy.rs` (`snapshot_ingame_full_build`) | 16×16-transparentes Raster für „nichts gemalt"; falsch platziertes Panel würde nicht auffallen | PIL `opaque==0`, Größe 16×16 | Beobachtung |
| 48 | Major | `src/titlebar.rs:74,77,95,98,115,118`, `src/topbar.rs:132,155`, `src/desktop/chrome.rs:17` | Fensterknöpfe und Mode-Gruppe tragen inerte `data-i18n-*`-Marker, setzen aber englische Literale — DE/ES/KO-Nutzer sehen/hoeren Englisch; `syncMaximized` fehlt (Knopf sagt nach Maximieren weiter „Maximize", `window.restore` unbenutzt) | alt `ui/i18n.js:57-59` wertete die Marker aus; `ui/window-chrome.js:17-22` | behoben (tr()-Labels; Restore-Sync offen) |
| 49 | Major | `crates/companion-app/index.html:9`, `src/desktop/host.rs:50`, `src/theme.rs:130-156` | `<html lang>` bleibt fest `"en"`; niemand setzt `documentElement.lang` (alt `ui/i18n.js:60` bei jedem Wechsel) — `:lang()`-CSS, Screenreader-Phonetik, axe-Regeln betroffen | `grep documentElement.lang` = 0 Treffer | behoben (use_html_lang + Preview-Assertion) |
| 50 | Major | `src/topbar.rs:132` | `#mode-control` beschriftet englisch (Unterfall von #48) | Zitat | behoben (mode.label aus tr) |
| 51 | Major | `src/live/customize.rs:70` (+ `companion-core/src/live_board/board.rs:768-795`, `dashboard.rs:345`) | **Echte Regression:** Customize-Drawer-Widget-Labels bleiben nach Sprachwechsel alt, weil `language_changed` das Dashboard nicht neu rendert (nur Setup/Tab-Wechsel) — dokumentierte Ticket-79-Fläche, hier belegt | Modulkopf `customize.rs:5-6` nennt es als bekannt | behoben + Test (dashboard.relabel, Mutationsprobe rot) |
| 52 | Major | `src/builds/escape.rs:26-143`, `src/champs/escape.rs:24-125`, `src/onboarding.rs:93-172`, `src/profile/lightbox.rs:60-141`, `src/champs/trends/mod.rs:82-140` | Fünf handgebaute Document-Bridges duplizieren die generische `use_bridge` (`live/draft/bridges.rs:26-115`); `builds/escape`/`champs/escape` zu ~80 % textgleich | Diff der Dateien | zurückgestellt (5-Bridge-Umbau; eigener Refactor-Commit) |
| 53 | Minor | `src/backend_web.rs:8-11,186-188`, `src/titlebar.rs:3-5` | Veraltete Moduldoku („until the desktop shell wires InProcBackend" — längst verdrahtet) | `desktop/backend.rs:14-33` | behoben (Doku) |
| 54 | Minor | `src/state.rs:635-643` | `log_error` maskiert nur `\`/`"`; `\n` erzeugt SyntaxError und die Meldung geht verloren (`let _ =` schluckt) | vs. `log_info` `state.rs:648-652` (serde_json) | behoben (serde_json-Quoting) |
| 55 | Minor | `src/champs/detail/web_hooks.rs:21-166`, `src/pet.rs:618,620-632` | Test-/Preview-Helfer im Desk-Release (nicht wasm-gated); `settings_store` baut JSON von Hand | `cfg`-Vergleich mit `profile/web_hooks.rs` | zurückgestellt (Release-Dead-Code, kein Verhalten) |
| 56 | Minor | `src/settings/overlay/hold.rs:26-30`, `card.rs:203,182` | `expect`/`unreachable!` auf statische Registry im Renderpfad — Registry-Drift panikt im Produkt | Zitat | zurückgestellt (Registry-Drift panikt nur im Render; Tests decken alle Karten) |
| 57 | Minor | `src/app.rs:160-171,234-244` | JS entfernt Dioxus eigenen Boot-Screen-Knoten (`loader.remove()`) — VDOM hält abgehängten Knoten; Sprachwechsel schreibt ins Leere | Zitat | zurückgestellt (die Live-Suite pinnt `toHaveCount(0)`: der Loader verlässt das DOM, wie storage.js boot() es tat; die Dioxus-Beobachtung bleibt eine Anmerkung) |
| 58 | Minor | `src/image.rs:56-75,171-190,224-240`, `src/live/board/cards.rs:77-95` | Renderpfad-Allokationen: `image_sources()`+Clone je Render, BoardView klont dashboard/panel/matchups je Karte | Belegstellen | Beobachtung (Allokationen ohne Messung) |
| 59 | Minor | `src/backend_web.rs:61-65`, `src/desktop/backend.rs:35-39`, `src/state.rs:466-472` | Replay-Fehler wird still geschluckt; leere Loading-Liste nicht von „kein Spiel" unterscheidbar | `let _ =` | behoben (Replay-Fehler geloggt) |
| 60 | Minor | `src/pet.rs:1251-1259` | `#pet-notice` ist fixiertes Overlay mit Rohfarben statt `p.settings-hint` in der Karte — Rohfarben-Verstoß + sichtbare Abweichung | alt `ui/pet.js:979-982` | behoben (Token statt Rohfarben) |
| 61 | Minor | `crates/companion-app/index.html:9-16`, `src/theme.rs:79-157` | Erster Paint ohne Autoscale (Flash): alt setzte `data-autoscale`+zoom inline vor dem Paint (`ui/index.html:18-46`) | Zitat | zurückgestellt (Inline-Skript bricht den wasm-Boot im Preview-Build — belegt per Boot-Check; der Theme-Hook setzt die Werte nach dem Mount, der Flash bleibt) |
| 62 | Nit | `src/desktop/host.rs:488-498` | Named Pipe ohne `PIPE_REJECT_REMOTE_CLIENTS` (Remote-Client könnte „show" schreiben) | `CreateNamedPipeW`-Flags | behoben (PIPE_REJECT_REMOTE_CLIENTS) |
| 63 | Nit | `src/desktop/host.rs:293` | Doppeltes `expect` für denselben WebView2-Dir-Fehler (boot behandelt ihn als Result) | Zitat | behoben (boot liefert Datadir) |
| 64 | Nit | `src/desktop/host.rs:659-684` | `wait_for_native` pollt SQLite synchron (bis 1200×) auf einem Tokio-Worker | Zitat | zurückgestellt (spawn_blocking in wait_for_native) |
| 65 | Nit | `src/desktop/paths.rs:74` | „LOCALAPPDATA ist nicht gesetzt" im sonst englischen Fehlerkanal | Zitat | behoben (englisch) |
| 66 | Nit | `src/live/board/mod.rs:611-616`, `src/pet.rs:1322-1325` | Toter Produktpfad `selection_timer_fired`; `allowed` WEB_BRIDGE statt Gate | `grep` | behoben (toter Pfad; WEB_BRIDGE-Gate) |
| 67 | mittel | `crates/companion-app` (kein `asset!`/`manganis`), `vite.next.config.mjs:117-126`, `verify.yml:172-182`, `launch-latest.ps1:146-153` | Statische Assets (Fonts, Ranks, CSS, SVG) sind in keinem dx-Manifest — `dx build` füllt `assets/` nicht; nur drei Fremdkopien kompensieren. Kein Test prüft Asset-Existenz | `grep asset!\|manganis` = 0; vite-Kommentar nennt es explizit | zurückgestellt (Assets ohne dx-Manifest) |
| 68 | mittel | `crates/companion-app/tests/ssr.rs:313-326` | Fensterknopf-Test zementiert nur den inerten Marker; ein Test nach `champs_ssr.rs:721`-Muster wäre heute rot (aria-label „Minimize" vs. `t(key,De)`) | Zitat | zurückgestellt (SSR-Test zementiert Marker) |
| 69 | mittel | `crates/companion-app/tests/settings_ssr.rs:294-341` | Settings-SSR selbstreferenziell (Markup ↔ `card_texts` aus derselben Quelle), nur En/De/Ko, kein Rohschlüssel-Gate; `settings.region/motion/autoscale/pet.*` in keiner Vier-Sprachen-Liste | Zitat | zurückgestellt (Settings-SSR selbstreferenziell) |
| 70 | niedrig | `crates/companion-app/tests/builds_ssr.rs:496-505` | Builds rendert nur Deutsch, prüft „Text irgendwo" statt am Element; es/ko/fr ungetestet | Zitat | zurückgestellt (Test-Hygiene ohne Verhaltensrisiko) |
| 71 | niedrig | `crates/companion-app/tests/live_board_ssr.rs:95`, `live_draft_ssr.rs:418,433` | Golden-Replay per `zip` ohne Längenprüfung — stilles Präfix-Vergleichen | Zitat; `overlay_chains` macht es richtig | zurückgestellt (Test-Hygiene ohne Verhaltensrisiko) |
| 72 | niedrig | `tests/common/dom_lines.rs`, `tests/live_draft_ssr.rs:20-320`, `tests/overlay_ssr.rs:38-241` | Drei Golden-Parser-Kopien, zwei semantisch divergierend (VOID-Listen, hidden-Kinder) | Zitat | zurückgestellt (Test-Hygiene ohne Verhaltensrisiko) |
| 73 | niedrig | `crates/companion-app/tests/overlay_chains.rs:967` | Toter Schleifenzweig (`[Some(true);3]`, Bedingung nur in Iteration 1 wahr) | Zitat | behoben |
| 74 | niedrig | `crates/companion-app/tests/overlay_ssr.rs:1276` | `preview_page()` endet mit `Vec::new()`, Rückgabewert ignoriert | Zitat | zurückgestellt (Test-Hygiene ohne Verhaltensrisiko) |
| 75 | niedrig | `crates/companion-app/assets/brand-mark.svg:1` | 8 139 B SVG mit 5 762 B C2PA/Anthropic-Provenienz-Metadaten (sichtbar 275 B) | `<metadata><c2pa:manifest>` | behoben (C2PA-Metadaten aus brand-mark.svg) |
| 76 | niedrig | `crates/companion-app/tests/theme_tokens.rs:200-249` | Kontrast-Gate nur `--off`/`--muted`; `--accent2-strong`/`--on-accent`/`--state-stale` und `@font-face`-Familienvertrag ungetestet | Zitat | zurückgestellt (Test-Hygiene ohne Verhaltensrisiko) |
| 77 | info | `crates/companion-app/assets/tokens.css:104-105` | Keine gebündelte Hangul-Schrift im App-Asset-Satz (System-Fallback bewusst; Overlay hat Ticket-75-Systemschriften); kein Test pinnt ko-Zeichnung | `fc-query` | Beobachtung |
| 78 | hoch | `tests/preview/interaction-manifest.js`, `interaction-contract.spec.js` | Manifest veraltet: 22 unclassified Touchpoints, 2 falsche Zählungen, 1 Selektor für bedingtes Element; der Wächter lief nicht im Gate und war rot | Nachstellung gegen dist-next | behoben (Keys/Zählungen/dynamic; Wächter registriert) |
| 79 | hoch | `tests/preview/interaction-manifest.js` | 16 `coverage:"node"`-Einträge mit gelöschten Node-Belegen (9 davon schon vor dem Cutover falsch) | git grep gegen bfab42f | behoben (18 Einträge auf automated/static; Lint in next-parity.spec.js, Mutationsprobe) |
| 80 | hoch | `tests/preview/next-parity.json` | Titellisten kappten still: 22 existierende Tests liefen nie (2 echte Verluste) | Vergleich Test-`test(`-Titel vs. Registrierung | behoben (4 registriert, 10 omitted mit Grund, Lint + Mutationsprobe) |
| 81 | mittel | `tests/preview/preview.spec.js:443-475,547,621`, `champ-detail.spec.js:99` | Tote Specs gegen gelöschte overlay.html/loadscreen.html; Snapshot-Verzeichnis leer | 404-Ziel + fehlende Baseline | behoben (5 Blöcke gelöscht; 2 gemischte Blöcke bereinigt) |
| 82 | mittel | `tools/augment-probe/run.ps1` | Probe baut gegen gelöschtes `src-tauri/Cargo.toml`; kein examples/ irgendwo | Run.ps1:16-18 | behoben (totes Tool gelöscht; README korrigiert) |
| 83 | mittel | `.github/workflows/verify.yml` | Kein JS-Gate in CI (`npm test`/Preview/Standalone nur lokal), Doku behauptete das Gegenteil | git diff der Workflow-Zeilen | behoben (npm test + gates.sh js im windows-Job; Doku angeglichen) |
| 84 | mittel | `scripts/mapping-check.mjs` | Nach dem Cutover 0/0 mit Exit 0 — Grün-Schein, den die Doku als Gate verkaufte | Lauf + LIVE_SUITE:162 | behoben (Doku-Invarianten: 1824 Referenzen, Mutationsprobe rot) |
| 85 | mittel | `.github/workflows/verify.yml` (windows) | 150-min-Job ohne Rust-Cache (als einziger) | grep rust-cache | behoben |
| 86 | mittel | `scripts/launch-latest.ps1:148-151` | `Copy-Item` schachtelt `assets/` ab dem zweiten Sync (`assets/assets/…`) | PowerShell-Verhalten; CI-Schritt korrekt | behoben (Inhalt kopieren, Ziel anlegen) |
| 87 | mittel | `scripts/gates.sh:supply` | `cargo deny` nur Wurzel-Lockfile; App-Graph (dioxus/wry/webview2) ungeprüft | Lauf | behoben (deny mit --config für App) |
| 88 | Minor | `scripts/merge-mapping.mjs:51-54` | `--check` meldete „38 ersetzt" bei null Änderungen, immer Exit 0 | Lauf | behoben (Drift-Vergleich, Exit 1) |
| 89 | Minor | `scripts/next-parity.cjs:14-19` | Jeder Nicht-Array-Wert bedeutete still „all" | Zitat | behoben (throw) |
| 90 | Minor | `tools/preview/dev-preview.html` | 19 tote Links auf /overlay.html und /loadscreen.html | Zitat | behoben (native-Hinweis statt Links) |
| 91 | Nit | `scripts/build-standalone.mjs:159-165,201/268` | Doppelte Reads, Shadowing | Zitat | behoben |
| 92 | Nit | `scripts/dev.mjs:17-28,91-111` | Cargo.toml/Lock nicht gewatcht; `host` nur im Log | Zitat | Beobachtung |
| 93 | Major | `src-tauri/tauri.conf.json` (gelöscht) vs. `crates/companion-app/src/desktop/host.rs` | **CSP ersatzlos verloren**; D-35 behauptet sie weiter; 2 CSP-Tests ohne Nachfolger | git diff; grep Content-Security-Policy = 0 | behoben (meta-CSP im Desktop-Index + 2 Wächtertests) |
| 94 | Minor | `src-tauri/src/main.rs:1014,1024,782` (gelöscht) | Fenstermaß- und Log-Retention-Wächter ohne Ersatz | grep WINDOW_WIDTH in tests = 0 | behoben (2 Tests: CSP + Fenstermaße; Log-Retention offen) |
| 95 | Minor | `docs/APP_TESTS.md:726`, `:672`, `:659` | es/ko nur indirekt; pet-„abort before bite" ohne Entscheid; pet-Skripttext als einziger Beleg | Tabellenzeilen | Beobachtung (Doku sagt es selbst) |
| 96 | Minor | `scripts/check-js.mjs` (gelöscht) | Syntax-Gate für verbleibendes JS fehlte | delete | behoben (gates.sh js + CI) |
| 97 | Nit | `docs/mapping/*` | 408 Zeilenanker >2 Zeilen neben der fn-Zeile; mapping-check prüft nur Namen | Stichprobe | Beobachtung |
| 98 | Major | `README.md:687-689` | Augment-Probe als funktionierender Diagnoseweg dokumentiert, obwohl kaputt | siehe 82 | behoben (README korrigiert) |

## Gate-Ergebnisse

| Stufe | Hash | Exit | Log |
|---|---|---|---|
| rust | Arbeitsstand = Commit-Inhalt, erneut auf Finalhash `3e8466f` | 0 | `/tmp/gates-rust-final.log` (353 s) |
| next | `3e8466f` | 0 (415/415, 48,0 min) | `/tmp/testnext7.log` |
| js (npm test) | `3e8466f` | 0 (25/25 Node-Verträge) | `/tmp/npmtest.log` |
| supply | `0897988`+ | 0 (beide Lockfiles: advisories/bans/licenses/sources ok) | `/tmp/gates-supply4.log` |
| standalone + test:standalone | `3e8466f` | 0 (Exit 0; 4/4) | `/tmp/standalone2.log`, `/tmp/teststandalone3.log` |
| design | `148f56d` | 0 (validate: clean) | `/tmp/design.log` |
| win | Arbeitsstand (vor den letzten 3 Nicht-Rust-Commits) | 0 | `/tmp/gates-win.log` |
| npm run verify | Komponenten einzeln: design 0, test 0, next:build 0, standalone 0, test:next 0, test:standalone 0 | 0 je Stufe | s. o. |
