# 41 — Backend: Provider, Historie, Draft
Status: resolved
Blocked by: 40
Phase: P4
Type: task

## Ziel
Alle Module ohne Spielzugriff — Provider, Match-Historie, Draft-Analyse — liegen in `companion-backend`, ihre Commands sind normale `async fn`, und ihre Tests laufen nativ auf Linux.

## Lies zuerst
- `porting-map.md` Abschnitt 9, `contract.md` Abschnitte 1 und 5
- `src-tauri/src/{recommendations,mobalytics_direct,lolalytics_direct,mayhem,season_archive,data_dragon,augment_provider,augment_catalog,jungle_route,riot_api,draft_intel,pick_advisor,match_history,profile_parser}.rs` — jeweils die `use`-Zeilen, die Command-Signaturen und jede Stelle mit `AppHandle`, `State<`, `app.emit`
- `src-tauri/src/lib.rs`, `src-tauri/src/fixtures/`

## Ändere/Erzeuge
- `git mv` der genannten Dateien und von `src-tauri/src/fixtures/` nach `crates/companion-backend/src/`
- `crates/companion-backend/src/lib.rs`, `src-tauri/src/commands.rs` (neu: die Tauri-Wrapper), `src-tauri/src/main.rs`, `CHANGELOG.md`

## Schritte
1. Je Modul: verschieben, dann jede Command-Funktion in zwei Teile trennen — die Logik als `pub async fn name(backend: &Backend, args…) -> …` im Backend, der `#[tauri::command]`-Wrapper gleichen Namens in `src-tauri/src/commands.rs`, der nur den Zustand holt und weiterreicht. Namen, Argumente und Rückgabetypen bleiben gleich.
2. `app.emit(...)` in diesen Modulen (`status` aus `data_dragon.rs`, `mayhem-tiers`, `match-history`) wird `backend.events.publish(...)` mit demselben Namen und Payload.
3. Arbeite Modul für Modul; nach jedem Modul `scripts/gates.sh rust && scripts/gates.sh win`.
4. Die 19 `#[ignore]`-Tests behalten Attribut und Begründung.

## Orakel
Die umgezogenen Modultests laufen nativ: `cargo test -p companion-backend`. Der Namens-Test aus Ticket 20 bleibt grün (62 Commands). Mutationsprobe an einem Provider-Parser deiner Wahl.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js && scripts/gates.sh live`

## Fertig, wenn
- Testzahlen je Modul vor und nach dem Umzug stehen im Answer und sind gleich.
- `git diff -M --stat` zeigt die Dateien als Renames.
- Commit `refactor(backend): move providers, history and draft modules out of the tauri shell`.

## Grenzen
Kein Provider-Verhalten ändert sich: gleiche URLs, gleiche Timeouts, gleiche Cache-Dateien. `lcu_client.rs`, `live_client.rs`, `game_watcher.rs` bleiben für Ticket 42.

## Answer

**Umgesetzt.** Die 14 genannten Module plus `fixtures/` (ohne `mode-context.json`, siehe unten) liegen per `git mv` in `crates/companion-backend/src/`; `git diff -M --stat HEAD` zeigt sie als Renames (Fixtures 0 Zeilen, `lolalytics_direct`, `mobalytics_direct`, `augment_tiers`, `augment_vision` ebenfalls unverändert oder mit reinem Pfad-/Import-Diff). Jeder Command ist im Backend eine `pub async fn name(backend: &Backend<'_>, …)`, der `#[tauri::command]`-Wrapper gleichen Namens steht in `src-tauri/src/commands.rs` (Namen, Argumente, Rückgabetypen unverändert; `generate_handler!` in `main.rs` zeigt jetzt auf `commands::…`, der Namens-Test aus Ticket 20 liest die letzten Pfadsegmente und bleibt bei 62 grün). `grep -rn "tauri" crates/companion-backend/src` ist leer.

**Designentscheidung `Backend`.** Tauri verwaltet jeden Zustand unter seinem eigenen Typ, und die nicht verschobenen Module (Watcher, LCU-Client, Loadscreen, Overlay) lösen `State<AppState>`/`State<Storage>` weiter pro Typ auf. Ein besitzendes `Backend` kann deshalb nicht gleichzeitig verwaltet und an die Command-Logik gereicht werden. `Backend<'a>` ist darum ein geliehener Blick (`Copy`, nur Referenzen auf `state`, `settings`, `storage`, `events`, `champions`, `rec_cache`, `mayhem_tiers`, `augment_tiers`, `jungle_route`); die Shell baut ihn je Aufruf aus den verwalteten Zuständen (`commands::backend(&app)`), das spätere Standalone-Backend (Ticket 44) aus Teilen, die es selbst besitzt. Der besitzende Aggregat aus Ticket 40 heißt jetzt `BackendParts` (Inhalt unverändert: state, settings, storage, events); `main.rs` baut ihn wie bisher im setup-Hook und reicht die Teile einzeln an `manage(…)`. Die Provider-Caches und die `ChampMap` behalten ihre `.manage(…)`-Zeilen in der Builder-Kette.

**Zusätzlich verschobene Dateien (nicht in „Ändere/Erzeuge“, Begründung je Datei):**
- `augment_tiers.rs`, `augment_vision.rs` (beide reine Parser/Bildanalyse, in der Lib von `src-tauri`): `mayhem` und `recommendations` rufen `parse_mode_tiers`/`parse_champion_tiers`, der Test in `augment_catalog` nutzt `catalog_from_mode_metadata`/`match_card`. Ohne sie wäre eine Abhängigkeit des Backends auf `lol_companion` (Tauri) nötig gewesen.
- `game_context.rs` (23-Zeilen-Forwarder auf `companion_core::context`): `mobalytics_direct`, `profile_parser`, `match_history` brauchen ihn.
- `url_encode` (samt Test) von `local_http.rs` nach `crates/companion-backend/src/url.rs`: `season_archive`, `riot_api`, `match_history` brauchen ihn; `local_http.rs` re-exportiert ihn, `local_client()` (LCU-Client) bleibt unberührt.
- `src-tauri/src/shims/{augment_catalog,augment_provider,augment_tiers,augment_vision,data_dragon,game_context,match_history,profile_parser,recommendations,season_archive}.rs`: Re-Export-Shims, eingebunden per `#[path = "shims/…"]` in `main.rs`/`lib.rs`. Sie liegen bewusst nicht am alten Pfad, sonst kann `git diff -M` die Verschiebung nicht als Rename erkennen (alter Pfad existiert weiter). `lcu_client.rs`, `live_client.rs`, `game_watcher.rs`, `hold_keys.rs`, `win_overlay.rs`, `game_config.rs` sind unberührt (`git diff --stat HEAD` auf diese sechs Dateien: leer). Module ohne verbleibende Nutzer in `src-tauri` (`draft_intel`, `pick_advisor`, `riot_api`, `mayhem`, `mobalytics_direct`, `lolalytics_direct`, `jungle_route`) haben keinen Shim.
- `crates/companion-backend/Cargo.toml` und `Cargo.lock`: `futures-util = "0.3"` (gleiche Version wie `src-tauri`, schon im Lock; Lock +1 Zeile, `cargo update -w --offline`).
- `ui/tests/feature-regressions.test.mjs`: Pfadfolge für `profile_parser.rs`, `riot_api.rs`, `pick_advisor.rs`, `recommendations.rs` und die drei `main.rs`-Treffer (`riot_api::…`/`pick_advisor::…` → `commands::…`); Inhalt der Prüfungen unverändert.
- `src-tauri/src/augment_overlay.rs`: drei `include_str!`-Pfade der Tests auf `crates/companion-backend/src/fixtures/blitz-json-regressions.json`.
- `mode-context.json` bleibt in `src-tauri/src/fixtures/`: kein Backend-Modul liest sie, ihre Leser sind `crates/companion-core/tests/context.rs` (Ticket 47 arbeitet dort), `ui/tests/shared.test.mjs` und `tools/oracle/cases/context.mjs`.

**Geänderte Zeilen in den verschobenen Dateien** (alles Vanguard-frei; URLs, Timeouts, Cache-Dateinamen, SQL und Event-/Command-Namen zeichenidentisch):
- Command-Signaturen: `State<…>`/`AppHandle` → `backend: &Backend<'_>`, `app.state::<X>()` → `backend.x`, `#[tauri::command]` entfällt (je Datei im Diff sichtbar). Fünf zuvor synchrone Commands (`get_match_history`, `get_match_details`, `get_profile_stats`, `get_rank_history`, `get_draft_intel`) sind jetzt `async fn` ohne `await`, wie das Ticket vorgibt; ihre Wrapper sind ebenfalls `async` und laufen damit auf der Tokio-Runtime statt auf dem Hauptthread.
- `app.emit(...)` → `backend.events.publish(EventName::…, …)`: `status` (3 Stellen in `data_dragon::load`) und `mayhem-tiers` (`mayhem::preload`), gleicher Name, gleiches Payload-JSON. `match-history` wird weiterhin im Watcher/LCU-Client emittiert (nicht in diesen Modulen).
- `tauri::async_runtime::spawn` → `tokio::spawn` (`augment_provider::cached_fetch`): beide Aufrufer laufen innerhalb der Tauri-Runtime.
- `lol_companion::augment_tiers/augment_vision` → `crate::…`, `crate::local_http::url_encode` → `crate::url::url_encode`.
- `match_history`: die LCU-Zugriffe (`game_watcher::lcu_fetch`, `lcu_detail_fetch`, `lcu_client::DetailFetch`) sind Spielzugriff und bleiben für Ticket 42 in der Shell. Das Backend definiert dafür `trait LcuReader { fetch, fetch_detail }` und `enum DetailFetch` (Varianten wie in `lcu_client`); `sync(storage, &impl LcuReader)` und `sync_match_history(backend, &impl LcuReader)` nehmen sie als Parameter. `src-tauri/src/shims/match_history.rs` liefert `WatcherLcu`, das auf `game_watcher::lcu_fetch`/`lcu_detail_fetch` abbildet, und behält `sync(&Storage, &AppState)` für Watcher und LCU-Client. Ticket 42 ersetzt `WatcherLcu` durch den Backend-LCU.
- Sichtbarkeit: `pub(crate)` blieb, wo kein Aufrufer außerhalb des Crates existiert; nur was die Shims und der Watcher brauchen, ist `pub` (`recommendations::http`, `season_archive::{fetch, to_rows, ArchiveEntry}`, `augment_provider::{general_tiers, champion_tiers, generated_at}`, alles in `game_context` und `profile_parser`). `augment_provider::normalize_sample` (bisher `#[cfg(test)]`) ist jetzt `#[cfg(any(test, feature = "test-util"))] pub`, weil die Overlay-Tests in `src-tauri` es nutzen (dort ist `test-util` schon als Dev-Dependency an).
- `jungle_route`: neue `get_jungle_route(backend, key, side)` (Logik des bisherigen Commands aus `main.rs`, mit `recommendations::http()`); Moduldoc angepasst („Client wird bei `fetch_route` injiziert").
- `match_history::get_profile_stats` Doc-Block: Codeblock `text` statt Rust (in der Lib prüft rustdoc ihn als Doctest).
- Clippy `needless_borrow` in `recommendations.rs`/`riot_api.rs`: `&cache` → `cache` (mechanisch, `cargo clippy --fix`), weil `cache` jetzt `&RecCache` ist statt `State`.

**Tests vor/nach dem Umzug** (vorher: `#[test]`/`#[tokio::test]` je Datei auf HEAD gezählt, weil das Bin-Target unter Wine nicht startet, D1; nachher: `cargo test -p companion-backend --lib -- --list`, nativ):

| Modul | vorher | nachher | davon `#[ignore]` |
|---|---|---|---|
| recommendations | 77 | 77 | 13 |
| match_history | 29 | 29 | 0 |
| jungle_route | 20 | 20 | 0 |
| draft_intel | 18 | 18 | 0 |
| augment_provider | 17 | 17 | 3 |
| riot_api | 13 | 13 | 0 |
| lolalytics_direct | 10 | 10 | 0 |
| profile_parser | 10 | 10 | 0 |
| pick_advisor | 9 | 9 | 0 |
| data_dragon | 7 | 7 | 0 |
| mayhem | 7 | 7 | 1 |
| mobalytics_direct | 5 | 5 | 1 |
| season_archive | 4 | 4 | 1 |
| augment_catalog | 3 | 3 | 0 |
| **Summe der 14 Ticket-Module** | **229** | **229** | **19** |
| augment_vision (zusätzlich verschoben) | 13 | 13 | 0 |
| augment_tiers (zusätzlich verschoben) | 19 | 19 | 0 |
| url_encode (aus `local_http`) | 1 | 1 | 0 |

`cargo test -p companion-backend`: 289 passed, 0 failed, 19 ignored (lib; vorher 46) plus die bestehenden Integrationstests (1 paths, 13 static_data, 2 storage). Alle 19 `#[ignore]` behalten Attribut und Begründung (zeichenidentisch). Neue Tests: siehe „Nachbesserung (Review)“; die Verdrahtung (`commands.rs`, `shims/`) läuft nur im Bin-Target, das auf Linux nicht startet.

**Orakel.** `cargo test -p companion-backend` nativ grün (oben). Ticket-20-Namens-Test: `command_names_match_the_registered_handler` und `command_names_match_the_contract` grün (62 Commands). **Mutationsprobe** am Provider-Parser `season_archive::division_label` (`4 => "IV"` → `"VI"`): `archive_rows_become_season_ends_with_subordinate_splits` FAILED (`left: "VI"`, `right: "IV"`, Exit 101), zurückgestellt (Datei byte-gleich aus der Sicherung), 3 passed, 1 ignored.

**Gates.** `rust` Exit 0 (fmt, clippy `-D warnings`, Tests der neutralen Crates + `companion-app`); `win` Exit 0 (clippy `--workspace --target x86_64-pc-windows-gnu --all-targets --all-features -D warnings`, übersetzt `src-tauri` samt Bin-Tests); beide liefen nach jeder Modulgruppe (Reine Parser/Helfer, Data Dragon, Provider-Gruppe, Historie/Draft/Advisor) und zuletzt nach den Kommentar-Nachträgen. `js` Exit 0 (720/720 + `oracle:check`). `live` mit `VITE_PORT=6301`: HMR-Smoke grün, Playwright 174/183, Exit 1; die neun Fehlschläge (champ-detail:63, preview.spec 15/267/365/443/456, settings-previews 29 bei 1080 und 1568, 315) stehen alle in `baseline.md`, kein neuer. Der erste `live`-Lauf scheiterte an `ENOSPC` (Platte voll, geteilt mit den anderen Worktrees); nach `rm -rf target/debug/incremental` im eigenen Worktree lief er sauber. Die vom Lauf geschriebenen `*-chromium-linux.png`-Snapshots der fehlschlagenden Baseline-Tests habe ich wieder gelöscht (nicht Teil des Commits).

**Offen bis Push:** erster echter Lauf des Bin-Targets unter Windows (Wrapper in `commands.rs`, Shims, `WatcherLcu`, Bus-Weg für `status` und `mayhem-tiers` zu den Webviews); die fünf zuvor synchronen DB-Commands laufen nun auf der Tokio-Runtime statt dem Hauptthread; `tokio::spawn` in `augment_provider::cached_fetch` setzt die Tauri-Runtime als Kontext voraus. `CLAUDE.md` (Modulkarte, „Fixtures in `src/fixtures/`") nennt noch die alten Pfade; die Doku-Runde gehört in die Doku-Phase des Cutovers.

### Nachbesserung (Review)

- **Blocker, Log-Targets:** `tracing` nimmt den Modulpfad als Target; seit dem Umzug loggen `augment_provider` (info/warn), `events` (warn) und `storage` (2× warn, schon seit Ticket 40) unter `companion_backend::…`, der Standardfilter `off,lol_companion=info,…` unterdrückte sie ohne `RUST_LOG`. Fix: `companion_backend::LOG_DIRECTIVE = "companion_backend=info"` (Pegel wie vorher, kein Modul hatte einen eigenen), `main.rs` hängt sie in der neuen `default_log_filter()` an; die Konstante steht im Backend, damit der Test nativ läuft. Das grep über `crates/companion-backend/src` findet genau diese drei Module mit `tracing`-Aufrufen, mehr gibt es nicht.
- **Blocker, Test:** `crates/companion-backend/tests/log_filter.rs` installiert einen echten `EnvFilter` (neue Dev-Dependency `tracing-subscriber` 0.3 mit `env-filter`/`fmt`, gleiche Version und Features wie `src-tauri`, schon im Lock; `Cargo.lock` +1 Zeile `tracing-subscriber` unter `companion-backend`, keine neuen Crates) und prüft, dass info der drei Module durchkommt, debug nicht, und dass der alte Standardfilter sie verwarf. Rot zuerst (E0432, `LOG_DIRECTIVE` fehlte), dann grün; Mutationsprobe `companion_backend=info` → `=warn`: `the_shell_default_lets_backend_info_lines_through` FAILED (left (0, 0), right (3, 0)), zurückgestellt grün. Dazu `default_log_filter_names_the_backend_crate` im Bin-Target (Windows-CI), das die Komposition in `main.rs` pinnt.
- **Major, LCU-Naht:** drei native Tests in `match_history::tests` mit einem skriptbaren `FakeLcu: LcuReader` (In-Memory-`Storage` über `initialize_in_memory`): `sync_requests_the_documented_paths_and_reports_what_it_stored` (exakte Request-Reihenfolge inkl. `%20`-kodierter puuid, Seitenpfade `begIndex/endIndex`, Detailpfade, Rückgabe `{synced,total,detailBackfilled}`, 10 Teilnehmer je Spiel), `sync_without_a_client_or_with_broken_pages_fails_cleanly` (`disconnected` ohne weitere Requests, Abfragefehler, falsches Format) und `a_permanent_detail_miss_is_cooled_down_but_a_transient_one_is_retried` (zweiter Lauf fragt nur das `Transient`-Spiel erneut ab, das `Permanent`-Spiel ruht im 24-h-Cooldown). Mutationsprobe Permanent/Transient vertauscht: Test FAILED (left `…/9201`, right `…/9202`), zurückgestellt (byte-gleich) grün. Die Übersetzung der drei `DetailFetch`-Varianten in `shims/match_history.rs` bleibt eine reine 1:1-Abbildung im Bin-Target (Windows-CI), Ticket 42 ersetzt sie.
- **Zur Kenntnis:** die fünf vormals synchronen Commands führen SQLite samt blockierendem Storage-Mutex jetzt auf Tokio-Workern aus; siehe Offen bis Push.
- **Gates:** `rust` Exit 0 (`companion-backend` lib 292 passed, 19 ignored; dazu `log_filter` 2, `paths` 1, `static_data` 13), `win` Exit 0, `js` Exit 0 (720/720). `live` nicht neu gefahren (nichts an UI/Events geändert).

Offen bis Push (Ergänzung): die fünf zuvor synchronen Commands (`get_match_history`, `get_match_details`, `get_profile_stats`, `get_rank_history`, `get_draft_intel`) laufen mit blockierendem SQLite-Zugriff unter dem Storage-Mutex auf Tokio-Workern; bei Konkurrenz mit Sync/Backfill ist Latenz möglich, kein Await-Deadlock (kein `std`-Mutex über ein `await`). Bewusst nicht geändert. Die Windows-CI beweist außerdem erstmals `default_log_filter()` im Bin-Target und `WatcherLcu`.

CHANGELOG-Zeile: - **Provider ins Backend (Ticket 41):** Provider (`recommendations`, `mobalytics_direct`, `lolalytics_direct`, `mayhem`, `season_archive`, `data_dragon`, `augment_provider`, `augment_catalog`, `jungle_route`), Match-Historie (`match_history`, `profile_parser`, `riot_api`) und Draft-Analyse (`draft_intel`, `pick_advisor`) samt Fixtures wohnen jetzt in `companion-backend`; dazu `augment_tiers`, `augment_vision`, `game_context` und `url_encode`, die sie brauchen. Jeder Command ist dort eine `async fn` über das neue geliehene `Backend<'_>` (der besitzende Aggregat aus Ticket 40 heißt `BackendParts`), die Tauri-Wrapper stehen in `src-tauri/src/commands.rs` mit unveränderten Namen, Argumenten und Rückgabetypen; `status` und `mayhem-tiers` laufen über den Event-Bus, der LCU-Zugriff der Historien-Synchronisation über den Trait `LcuReader` (Brücke in der Shell bis Ticket 42). **Warum:** die Provider- und Historienlogik ist damit ohne Tauri nativ auf Linux testbar und für `InProcBackend` (Ticket 44) aufrufbar, ohne dass sich URLs, Timeouts, Cache-Dateien oder das Verhalten der App ändern. **Gates:** rust/win/js Exit 0; live 174/183, alle neun Fehlschläge stehen in `baseline.md`. 229 Modultests (davon 19 `#[ignore]`) vor und nach dem Umzug gleich, jetzt nativ statt nur im Windows-Bin-Target; dazu 33 Tests aus `augment_vision`, `augment_tiers` und `url_encode`; Mutationsprobe an `season_archive::division_label` rot/gegrünt.
