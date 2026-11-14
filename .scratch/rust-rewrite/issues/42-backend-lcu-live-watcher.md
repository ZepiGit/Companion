# 42 — Backend: LCU, Live-Client, Game-Watcher (Vanguard-relevant)
Status: resolved
Blocked by: 41
Phase: P4
Type: task

## Ziel
`lcu_client.rs`, `live_client.rs`, `local_http.rs`, `game_watcher.rs`, `game_context.rs` und die Logik von `loadscreen_manager.rs` liegen in `companion-backend`; ihr Verhalten gegenüber Client und Spiel ist Zeichen für Zeichen dasselbe.

## Lies zuerst
- `spec.md` Regel 6 (Ausnahme für die Tickets 42 und 43) und `CLAUDE.md:7-24`
- Die sechs Dateien vollständig; markiere jede Zeile mit `AppHandle`, `State<`, `app.emit`, `app.state`, Fensteraufrufen

## Ändere/Erzeuge
- `git mv` der Dateien nach `crates/companion-backend/src/`
- `src-tauri/src/commands.rs` (Wrapper), `src-tauri/src/main.rs`, `CHANGELOG.md`

## Schritte
1. Vorher: `git stash`-frei arbeiten; sichere je Datei die Liste aller URL-Pfade, HTTP-Methoden und WebSocket-Subscriptions: `grep -n '"/\(lol-\|riotclient\|liveclientdata\)\|\.get(\|\.post(\|\.patch(\|\.delete(\|OnJsonApiEvent' <datei> > /tmp/vg-before-<datei>.txt`.
2. Verschiebe die Dateien. Die einzige inhaltliche Änderung ist der mechanische Ersatz: `AppHandle`/`State<…>` → `&Backend`, `app.emit(name, payload)` → `backend.events.publish(name, payload)`.
3. `loadscreen_manager.rs`: die Fensteraufrufe (Position, Größe, Sichtbarkeit des Tauri-Fensters `loadscreen`) bleiben in `src-tauri` als kleiner Adapter, der einen Trait `LoadscreenWindow` implementiert; die Session-Logik zieht um.
4. Nachher dieselben `grep`-Listen erzeugen und mit `diff` gegen die Vorher-Listen vergleichen: null Unterschiede außer Zeilennummern.
5. Trage unter `## Answer` jede inhaltlich geänderte Zeile ein (Datei, alte Zeile, neue Zeile).

## Orakel
`diff` der grep-Listen ist leer bis auf Zeilennummern; umgezogene Tests laufen nativ. Mutationsprobe an einem Parser-Test deiner Wahl.

## Gates
`scripts/gates.sh rust && scripts/gates.sh win && scripts/gates.sh js && scripts/gates.sh live`

## Fertig, wenn
- Die Liste der geänderten Zeilen steht im Answer; keine betrifft URL, Methode, Subscription, Header, TLS-Einstellung oder Poll-Intervall.
- Unter `## Answer` steht „Review durch Michel nötig: Vanguard-relevante Dateien verschoben".
- Commit `refactor(backend): move the lcu, live client and watcher modules`.

## Grenzen
Kein neuer Endpunkt, kein neuer Schreibzugriff, keine Intervalländerung. `import_runes`/`import_spells` bleiben nutzerausgelöste Opt-ins.

## Answer

**Umgesetzt.** `lcu_client.rs`, `live_client.rs`, `local_http.rs`, `game_watcher.rs` und `loadscreen_manager.rs` liegen per `git mv` in `crates/companion-backend/src/` (`git diff -M --stat HEAD`: fünf Renames, `local_http.rs` 6, `lcu_client.rs` 120, `live_client.rs` 158, `game_watcher.rs` 135, `loadscreen_manager.rs` 200 geänderte Zeilen, jeweils mit den im Zeilentabellenblock unten einzeln aufgeführten Zeilen). `game_context.rs` war schon mit Ticket 41 umgezogen; sein Shim in `src-tauri` hatte nach diesem Umzug keinen Nutzer mehr und entfällt. `grep -rni "tauri" crates/companion-backend/src` findet außerhalb von Kommentaren nichts mehr.

**Designentscheidung `Handle`/`Host`.** Die Module nutzten `AppHandle` nicht nur für State und `emit`, sondern auch für `async_runtime::spawn`, `run_on_main_thread`, `listen`, Tauri-Fenster und die Aufrufe in nicht verschobene Shell-Module (Tracker, Overlay, Win32-Probe). Ein geliehenes `Backend<'_>` allein reicht dafür nicht, weil die Tasks (`lcu_lifecycle`, `poll_live_client`, `run_loading`, `emit_summoner`, …) ein `'static`-Handle besitzen müssen. Darum neu `companion_backend::host`:
- `Handle` (klonbar, `'static`): `Arc<dyn Host>` plus der `tokio::runtime::Handle`, auf dem die Shell ihre Tasks laufen lässt (`tauri::async_runtime::handle()`). `app.runtime().spawn(..)` ersetzt `tauri::async_runtime::spawn(..)` und läuft damit weiter auch aus Aufrufen vom UI-Thread (`schedule_pulses`, `start_loading` aus `sync_loading_settings`); ein nacktes `tokio::spawn` würde dort paniken.
- `Host` (von der Shell einmal implementiert): `backend() -> Backend<'_>` (State und `events.publish` statt `State<…>`/`app.emit`), `run_on_main_thread`, `on_app_storage_changed`, `loadscreen_window()` und die Hooks in die Shell-Module, die erst Ticket 43 verschiebt (Win32-Probe, Overlay-Fenster, Jungle-, Relic-, Augment-Tracker, Native-Overlay-Bridge). Jeder Hook ist ein Durchreichen, keine Entscheidung. Die Hook-Liste schrumpft mit Ticket 43.
- `LoadscreenWindow` (Schritt 3): Position, Größe, Sichtbarkeit, Klick-Durchlässigkeit, Show/Hide des Tauri-Fensters `loadscreen`, dazu `probe_loading_target`, `reassert_topmost`, `reassert_hardening`. `show_at_bounds` und `hide_loadscreen` mit ihrer Entscheidungslogik bleiben im Backend und rufen nur diese Primitive. Der Adapter (`src-tauri/src/host.rs`, `TauriLoadscreen`) delegiert 1:1 an das Tauri-Fenster und an `win_overlay`. `RectPx`, `LoadingTarget`, `LoadingTargetProbe` stehen als Spiegel in `host.rs`; die Shell wandelt sie feldweise um (`win_overlay.rs` bleibt unberührt).
- `RelicReset` (vorher in `main.rs`) steht jetzt in `host.rs`; `main.rs` re-exportiert es.

**Shell.** `src-tauri/src/host.rs` (neu): `TauriHost`, `TauriLoadscreen`, `install()` (in `setup` direkt nach `manage(events)`) und `handle(app)`. `src-tauri/src/shims/{game_watcher,lcu_client,live_client,loadscreen_manager}.rs` (neu): nur was nicht verschobene Shell-Module noch aufrufen (`in_game`, `lcu_get`, `active_player`/`champion_id`, `enabled`/`finish_loading`/`start_loading`/`sync_window`/`replay_loading_screen` mit `AppHandle`-Signatur). Gelöscht: `shims/{game_context,match_history,profile_parser,season_archive}.rs` (kein Nutzer mehr; die beiden Rest-Zeilen von `match_history` waren die Brücke aus Schritt 4), `shims/data_dragon.rs` verliert nur `load`. `commands.rs`: zehn Wrapper für die `game_watcher`-Commands (Namen, Argumente, Rückgabetypen unverändert), `sync_match_history` nutzt jetzt `game_watcher::WatcherLcu`. `main.rs`: Modulliste, `generate_handler!` (`game_watcher::…` → `commands::…`, 61 Namen identisch vor/nach), `host::install`, `game_watcher::run` aus dem Backend. `ui/tests/feature-regressions.test.mjs:503`: nur der Pfad `src-tauri/src/lcu_client.rs` → `crates/companion-backend/src/lcu_client.rs`.

**Schritt 4 (LcuReader-Brücke).** `WatcherLcu` (vorher `shims/match_history.rs`) liegt jetzt in `game_watcher.rs` neben `lcu_fetch`/`lcu_detail_fetch` und bildet `lcu_client::DetailFetch` 1:1 auf `match_history::DetailFetch` ab. `lcu_client::emit_summoner` und `game_watcher::spawn_history_sync` rufen `match_history::sync(storage, &WatcherLcu(state))` direkt, kein Shell-Umweg mehr. Der Trait `LcuReader` bleibt, weil Tests der Historie (FakeLcu aus Ticket 41) ihn brauchen.

**Zusätzlich verschobene/geänderte Dateien (nicht in „Ändere/Erzeuge“, Begründung):**
- `augment_picks.rs` (reiner Parser, 270 Zeilen, ohne Tauri, hängt nur von `augment_catalog`): `lcu_client::spawn_augment_picks` ruft `picks_from_eog`/`with_catalog_names`; ohne den Umzug wäre ein weiterer Hook nötig gewesen. Einziger Nutzer, `mod augment_picks;` in `main.rs` entfällt. Reiner Rename (0 geänderte Zeilen), seine 5 Tests laufen jetzt nativ. Ticket 43 hat dadurch ein Modul weniger.
- `crates/companion-backend/Cargo.toml` + `Cargo.lock`: `tokio-tungstenite = { version = "0.23", features = ["native-tls"] }` und `native-tls = "0.2"` (gleiche Version und Features wie `src-tauri`, beide schon im Lock; Lock +2 Zeilen unter `companion-backend`, keine neuen Crates). `tokio` im Backend behält `fs,time,sync,rt`; `net`/`io-util` bringt `tokio-tungstenite` selbst mit.
- `crates/companion-backend/src/lib.rs`: sechs `pub mod`-Zeilen.
- `minimap_hud` (aus `live_client.rs`), `relic_worker_bound` und `observe_relics` (aus `live_client.rs`) samt Test `w2_relic_worker_requires_tracker_binding_of_this_session` sind Shell-Typen-Glue (`RelicTimersSnapshot`, `game_config`, `win_overlay`) und wanderten wortgleich nach `src-tauri/src/host.rs` (Hook-Implementierungen). Der Test läuft damit nur im Windows-Bin-Target (siehe „Offen bis Push“).
- Sichtbarkeit: `pub(crate)` → `pub` für `game_watcher::run`, `loadscreen_manager::{enabled, finish_loading, start_loading, sync_window, replay_loading_screen}`, `live_client::{active_player, champion_id}`, `lcu_client::lcu_get` (die Shell ruft sie jetzt aus einer anderen Crate).
- Kommentare: Zeile 1 von `game_watcher.rs` („the Tauri backend module“ → „the backend module“) und der Doc-Kommentar des `url_encode`-Re-Exports in `local_http.rs` (`companion_backend::url` → `crate::url`).

**Vanguard-Listen vor/nach dem Umzug (Schritt 1 und 5).** Vorher (auf HEAD `42b692f`, vor der ersten Änderung) je Datei: `grep -n '"/\(lol-\|riotclient\|liveclientdata\)\|\.get(\|\.post(\|\.patch(\|\.delete(\|OnJsonApiEvent' <datei> > /tmp/vg-before-<datei>.txt`; zusätzlich Header-Liste (`header|Header|Authorization|ACCEPT|User-Agent|user_agent`), TLS-Liste (`danger_accept_invalid_certs|Certificate|add_root|native_tls|TlsConnector|Connector::|no_gzip|gzip|https://|wss://|127\.0\.0\.1`) und Timing-Liste (`Duration::from_|interval|sleep|timeout|sleep_until|Instant|_MS|_SECS|is_multiple_of|buffer_unordered|PLAYER_JOB_LIMIT|fn lcu_idle_backoff|fn live_poll_backoff`). Nachher dieselben Befehle auf den neuen Pfaden, `diff` nach `sed -E 's/^[0-9]+://'` (Zeilennummern entfernt):

| Datei | Endpunkte/Methoden/WS (Zeilen) | Header | TLS/URL | Timing |
|---|---|---|---|---|
| `lcu_client.rs` | identisch (25) | identisch (9) | identisch (10) | identisch (5) |
| `live_client.rs` | identisch (4) | identisch (0) | identisch (1) | identisch (3) |
| `local_http.rs` | identisch (0) | identisch (0) | identisch (3) | identisch (1) |
| `game_watcher.rs` | identisch (94) | identisch (7) | identisch (11) | identisch (23) |
| `loadscreen_manager.rs` | identisch (21) | identisch (0) | identisch (0) | identisch (13) |

20 Vergleiche, 20 Diffs leer (`diff` Exit 0, `/tmp/vg42/diff-*.txt` alle 0 Byte). Keine geänderte Zeile betrifft URL, HTTP-Methode, WebSocket-Subscription, Header, TLS-Einstellung, Timeout oder Poll-Intervall.

**Geänderte Zeilen (Schritt 6).** Ausgangspunkt ist `git diff -M -U0 HEAD`; die Tabelle paart je Hunk entfernte und hinzugefügte Zeilen in Reihenfolge (nach `cargo fmt` umbrochene Zeilen erscheinen als mehrere Zeilen, `(neu)` = hinzugefügt, `(entfällt)` = entfernt). Muster, die sie alle erklären:
- `app: &AppHandle` / `app: AppHandle` → `app: &Handle` / `app: Handle`; Variablenname `app` bleibt.
- `app.state::<AppState>()` → `app.backend().state` (ebenso `Storage` → `.storage`, `ChampMap` → `.champions`); danach `&state` → `state` (clippy `needless_borrow`, per `cargo clippy --fix`).
- `app.emit("name", payload)` → `app.backend().events.publish(EventName::X, payload)` (nach der Nachbesserung `publish_sync`, siehe unten); `emit_runtime_event(app, "gameflow", …)` → `EventName::Gameflow` (die String-Namen im `match` ebenso). Wire-Namen unverändert (`EventName::as_str`).
- `tauri::async_runtime::spawn(f)` → `app.runtime().spawn(f)`, `spawn_blocking` ebenso.
- Aufrufe in nicht verschobene Shell-Module → Hook (`crate::jungle_tracker::on_game_end(&app)` → `app.jungle_on_game_end()`, `crate::win_overlay::probe_loading_target(x)` → `app.loadscreen_window().probe_loading_target(x)`, …).
- `app.listen("app-storage-changed", move |event| … event.payload())` → `app.on_app_storage_changed(move |payload| … payload)`.
- `show_at_bounds`/`hide_loadscreen`: Tauri-Fenster-Aufrufe → `LoadscreenWindow`-Primitive.


**lcu_client.rs** (68 Zeilen)

| Zeile alt | alt | neu |
|---|---|---|
|  | `(neu)` | `use crate::host::Handle;` |
|  | `(neu)` | `use companion_ipc::EventName;` |
| 7 | `use tauri::{AppHandle, Emitter, Manager};` | `(entfällt)` |
| 19 | `fn emit_runtime_event(app: &AppHandle, event: &str, mut payload: Value) {` | `fn emit_runtime_event(app: &Handle, event: EventName, mut payload: Value) {` |
| 20 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 21 | `if event == "champ-select" {` | `if event == EventName::ChampSelect {` |
| 35 | `let _ = app.emit(event, payload);` | `let _ = app.backend().events.publish(event, payload);` |
| 41 | `"gameflow" => runtime.gameflow = Some(payload.clone()),` | `EventName::Gameflow => runtime.gameflow = Some(payload.clone()),` |
| 42 | `"locale" => runtime.locale = Some(payload.clone()),` | `EventName::Locale => runtime.locale = Some(payload.clone()),` |
| 43 | `"summoner" => runtime.summoner = Some(payload.clone()),` | `EventName::Summoner => runtime.summoner = Some(payload.clone()),` |
| 47 | `let _ = app.emit(event, payload);` | `let _ = app.backend().events.publish(event, payload);` |
| 328 | `pub(crate) async fn lcu_lifecycle(app: AppHandle, champs: ChampMap) {` | `pub(crate) async fn lcu_lifecycle(app: Handle, champs: ChampMap) {` |
| 329 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 429 | `pub(crate) async fn run_lcu(app: &AppHandle, lcu: &Lcu, champs: &ChampMap) -> anyhow::Result<()> {` | `pub(crate) async fn run_lcu(app: &Handle, lcu: &Lcu, champs: &ChampMap) -> anyhow::Result<()> {` |
| 430 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 447 | `emit_runtime_event(app, "gameflow", json!({ "phase": phase }));` | `emit_runtime_event(app, EventName::Gameflow, json!({ "phase": phase }));` |
| 470 | `emit_runtime_event(app, "locale", json!({ "locale": loc }));` | `emit_runtime_event(app, EventName::Locale, json!({ "locale": loc }));` |
| 497 | `tauri::async_runtime::spawn(emit_summoner(app.clone(), lcu.clone()));` | `app.runtime().spawn(emit_summoner(app.clone(), lcu.clone()));` |
| 503 | `tauri::async_runtime::spawn(fetch_queue_mode(app.clone(), lcu.clone(), generation));` | `app.runtime()` |
|  | `(neu)` | `.spawn(fetch_queue_mode(app.clone(), lcu.clone(), generation));` |
| 540 | `fn spawn_augment_picks(app: &AppHandle, lcu: &Lcu) {` | `fn spawn_augment_picks(app: &Handle, lcu: &Lcu) {` |
| 543 | `tauri::async_runtime::spawn(async move {` | `app.runtime().spawn(async move {` |
| 555 | `let _ = app.emit("augment-picks", value);` | `let _ = app.backend().events.publish(EventName::AugmentPicks, value);` |
| 561 | `pub(crate) fn handle_phase(app: &AppHandle, lcu: &Lcu, phase: &str) {` | `pub(crate) fn handle_phase(app: &Handle, lcu: &Lcu, phase: &str) {` |
| 562 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 571 | `let generation = begin_queue_session(&state);` | `let generation = begin_queue_session(state);` |
| 572 | `observe_queue_phase(&state, "ChampSelect");` | `observe_queue_phase(state, "ChampSelect");` |
| 574 | `crate::win_overlay::reset_fullscreen_hint(app);` | `app.reset_fullscreen_hint();` |
| 575 | `tauri::async_runtime::spawn(fetch_queue_mode(app.clone(), lcu.clone(), generation));` | `app.runtime()` |
|  | `(neu)` | `.spawn(fetch_queue_mode(app.clone(), lcu.clone(), generation));` |
| 577 | `observe_queue_phase(&state, phase);` | `observe_queue_phase(state, phase);` |
| 581 | `observe_queue_phase(&state, phase);` | `observe_queue_phase(state, phase);` |
| 595 | `invalidate_queue_session(&state);` | `invalidate_queue_session(state);` |
| 612 | `fn clear_champ_select(app: &AppHandle) {` | `fn clear_champ_select(app: &Handle) {` |
| 613 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 616 | `"champ-select",` | `EventName::ChampSelect,` |
| 733 | `app: &AppHandle,` | `app: &Handle,` |
| 754 | `emit_runtime_event(app, "gameflow", json!({"phase":phase}));` | `emit_runtime_event(app, EventName::Gameflow, json!({"phase":phase}));` |
| 764 | `let app_state = app.state::<AppState>();` | `let app_state = app.backend().state;` |
| 769 | `observe_draft_champion(&app_state, data);` | `observe_draft_champion(app_state, data);` |
| 781 | `emit_runtime_event(app, "champ-select", snapshot);` | `emit_runtime_event(app, EventName::ChampSelect, snapshot);` |
| 791 | `pub(crate) async fn emit_summoner(app: AppHandle, lcu: Lcu) {` | `pub(crate) async fn emit_summoner(app: Handle, lcu: Lcu) {` |
| 799 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 808 | `*app.state::<AppState>().own_puuid.lock_recover() = s["puuid"]` | `*app.backend().state.own_puuid.lock_recover() = s["puuid"]` |
| 812 | `let own = app.state::<AppState>().own_puuid.lock_recover().clone();` | `let own = app.backend().state.own_puuid.lock_recover().clone();` |
| 814 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 831 | `"summoner",` | `EventName::Summoner,` |
| 845 | `let storage = app.state::<crate::storage::Storage>();` | `let storage = app.backend().storage;` |
| 846 | `let app_state = app.state::<AppState>();` | `let app_state = app.backend().state;` |
| 847 | `let payload = match crate::match_history::sync(&storage, &app_state).await {` | `let payload = match crate::match_history::sync(` |
|  | `(neu)` | `storage,` |
|  | `(neu)` | `&crate::game_watcher::WatcherLcu(app_state),` |
|  | `(neu)` | `)` |
|  | `(neu)` | `.await` |
|  | `(neu)` | `{` |
| 851 | `let _ = app.emit("match-history", payload);` | `let _ = app` |
|  | `(neu)` | `.backend()` |
|  | `(neu)` | `.events` |
|  | `(neu)` | `.publish(EventName::MatchHistory, payload);` |
| 854 | `pub(crate) async fn lcu_get(lcu: &Lcu, path: &str) -> Option<Value> {` | `pub async fn lcu_get(lcu: &Lcu, path: &str) -> Option<Value> {` |
| 912 | `pub(crate) async fn fetch_queue_mode(app: AppHandle, lcu: Lcu, generation: u64) {` | `pub(crate) async fn fetch_queue_mode(app: Handle, lcu: Lcu, generation: u64) {` |
| 914 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 947 | `if let Some(context) = observe_gameflow_session(&state, generation, &v) {` | `if let Some(context) = observe_gameflow_session(state, generation, &v) {` |
| 948 | `if let Some(payload) = refresh_draft_context(&state, &context) {` | `if let Some(payload) = refresh_draft_context(state, &context) {` |
| 949 | `let _ = app.emit("champ-select", payload);` | `let _ = app` |
|  | `(neu)` | `.backend()` |
|  | `(neu)` | `.events` |
|  | `(neu)` | `.publish(EventName::ChampSelect, payload);` |

**live_client.rs** (108 Zeilen)

| Zeile alt | alt | neu |
|---|---|---|
| 1 | `use crate::data_dragon::{ChampInfo, ChampMap};` | `use crate::data_dragon::ChampInfo;` |
|  | `(neu)` | `use crate::host::Handle;` |
| 4 | `use crate::relic_tracker::RelicTracker;` | `(entfällt)` |
|  | `(neu)` | `use companion_ipc::EventName;` |
| 10 | `use tauri::{AppHandle, Emitter, Manager};` | `(entfällt)` |
| 13 | `use crate::overlay_window::{assert_overlay_on_top, hide_overlay, show_overlay};` | `(entfällt)` |
| 18 | `pub(crate) async fn poll_live_client(app: AppHandle) {` | `pub(crate) async fn poll_live_client(app: Handle) {` |
| 19 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 31 | `let jungle_ticket = crate::jungle_tracker::poll_ticket(&app);` | `let jungle_ticket = app.jungle_poll_ticket();` |
| 37 | `ticket: crate::relic_tracker::generation(&app.state::<RelicTracker>()),` | `ticket: app.relic_generation(),` |
| 43 | `crate::jungle_tracker::on_game_end(&app);` | `app.jungle_on_game_end();` |
| 56 | `\|\| !live_reply_is_current(&state, request_generation, request_queue_generation)` | `\|\| !live_reply_is_current(state, request_generation, request_queue_generation)` |
| 60 | `crate::jungle_tracker::on_game_end(&app);` | `app.jungle_on_game_end();` |
| 71 | `let champs = app.state::<ChampMap>();` | `let champs = app.backend().champions;` |
| 102 | `if !live_reply_is_current(&state, request_generation, request_queue_generation) {` | `if !live_reply_is_current(state, request_generation, request_queue_generation) {` |
| 103 | `crate::jungle_tracker::on_game_end(&app);` | `app.jungle_on_game_end();` |
| 115 | `&& live_reply_is_current(&state, request_generation, request_queue_generation)` | `&& live_reply_is_current(state, request_generation, request_queue_generation)` |
| 137 | `crate::jungle_tracker::on_game_end(&app);` | `app.jungle_on_game_end();` |
| 138 | `app.state::<crate::native_overlay_bridge::NativeOverlayBridge>()` | `app.native_overlay_invalidate();` |
| 139 | `.invalidate();` | `(entfällt)` |
| 149 | `if crate::win_overlay::league_game_is_foreground() {` | `if app.league_game_is_foreground() {` |
| 150 | `show_overlay(&app);` | `app.show_overlay();` |
| 155 | `if !crate::win_overlay::reassert_and_check(&app) {` | `if !app.reassert_and_check() {` |
| 156 | `assert_overlay_on_top(&app);` | `app.assert_overlay_on_top();` |
| 188 | `if !live_reply_is_current(&state, request_generation, request_queue_generation) {` | `if !live_reply_is_current(state, request_generation, request_queue_generation) {` |
| 189 | `crate::jungle_tracker::on_game_end(&app);` | `app.jungle_on_game_end();` |
| 210 | `crate::augment_overlay::on_live(` | `app.augment_overlay_on_live(` |
| 211 | `&app,` | `(entfällt)` |
| 252 | `let hud = minimap_hud();` | `let hud = app.minimap_hud();` |
| 257 | `crate::jungle_tracker::on_live(&app, &v, &context);` | `app.jungle_on_live(&v, &context);` |
| 258 | `if live_reply_is_current(&state, request_generation, request_queue_generation) {` | `if live_reply_is_current(state, request_generation, request_queue_generation) {` |
| 259 | `observe_relics(&app, &v, &context, relic_request.ticket);` | `app.observe_relics(&v, &context, relic_request.ticket);` |
| 261 | `let evidence_binding = crate::native_overlay_bridge::record_live(` | `let evidence_binding = app.native_overlay_record_live(` |
| 262 | `&app,` | `(entfällt)` |
| 268 | `let _ = app.emit(` | `let _ = app.backend().events.publish(` |
| 269 | `"live",` | `EventName::Live,` |
| 303 | `if !live_reply_is_current(&state, request_generation, request_queue_generation) {` | `if !live_reply_is_current(state, request_generation, request_queue_generation) {` |
| 304 | `crate::jungle_tracker::on_game_end(&app);` | `app.jungle_on_game_end();` |
| 310 | `app.state::<crate::native_overlay_bridge::NativeOverlayBridge>()` | `app.native_overlay_invalidate();` |
| 311 | `.invalidate();` | `(entfällt)` |
| 316 | `crate::jungle_tracker::on_game_end(&app);` | `app.jungle_on_game_end();` |
| 324 | `hide_overlay(&app);` | `app.hide_overlay();` |
| 325 | `crate::augment_overlay::on_game_end(&app);` | `app.augment_overlay_on_game_end();` |
| 326 | `let _ = app.emit("live", json!({ "inGame": false }));` | `let _ = app` |
|  | `(neu)` | `.backend()` |
|  | `(neu)` | `.events` |
|  | `(neu)` | `.publish(EventName::Live, json!({ "inGame": false }));` |
| 470 | `/// Read-only HUD metadata and the real client geometry. The existing parser caches` | `(entfällt)` |
| 471 | `/// game.cfg for five seconds. A missing value stays null on purpose.` | `(entfällt)` |
| 472 | `fn minimap_hud() -> Option<Value> {` | `(entfällt)` |
| 473 | `let bounds = crate::win_overlay::league_game_client_bounds()?;` | `(entfällt)` |
| 474 | `let path = crate::game_config::find_lol_config_path().ok()?;` | `(entfällt)` |
| 475 | `let config = crate::game_config::parse_game_config(&path).ok()?;` | `(entfällt)` |
| 476 | `Some(json!({` | `(entfällt)` |
| 477 | `"gameClientRectPx":{"x":bounds.left,"y":bounds.top,` | `(entfällt)` |
| 478 | `"width":bounds.right-bounds.left,"height":bounds.bottom-bounds.top},` | `(entfällt)` |
| 479 | `"gameForeground":crate::win_overlay::league_game_is_foreground(),` | `(entfällt)` |
| 480 | `"flipMinimap":config.flip_minimap,"minimapScaleMilli":config.minimap_scale_milli,` | `(entfällt)` |
| 481 | `"globalScaleMilli":config.global_scale_milli` | `(entfällt)` |
| 482 | `}))` | `(entfällt)` |
| 483 | `}` | `(entfällt)` |
| 516 | `) -> Option<crate::RelicReset> {` | `) -> Option<crate::host::RelicReset> {` |
| 522 | `Some(crate::RelicReset::Invalidate(match failure {` | `Some(crate::host::RelicReset::Invalidate(match failure {` |
| 528 | `fn relic_failure(app: &AppHandle, request: RelicRequest, failure: LiveFailure) {` | `fn relic_failure(app: &Handle, request: RelicRequest, failure: LiveFailure) {` |
| 529 | `let current = crate::relic_tracker::generation(&app.state::<RelicTracker>());` | `let current = app.relic_generation();` |
| 530 | `if let Some(reset) = relic_failure_reset(&app.state::<AppState>(), request, current, failure) {` | `if let Some(reset) = relic_failure_reset(app.backend().state, request, current, failure) {` |
| 531 | `crate::reset_relic_tracker(app, reset);` | `app.reset_relic_tracker(reset);` |
| 545 | `/// The worker starts only when relic_tracker has accepted this reply as a binding (master,` | `(entfällt)` |
| 546 | `/// raw Map12 = mapId, ARAM or KIWI, queue, terrain, session, positive clock, geometry).` | `(entfällt)` |
| 547 | `/// There is no second, different gate here.` | `(entfällt)` |
| 548 | `fn relic_worker_bound(` | `(entfällt)` |
| 549 | `snapshot: &crate::relic_tracker::RelicTimersSnapshot,` | `(entfällt)` |
| 550 | `context: &Value,` | `(entfällt)` |
| 551 | `) -> bool {` | `(entfällt)` |
| 552 | `snapshot.session_key.as_deref().is_some_and(\|session\| {` | `(entfällt)` |
| 553 | `!session.trim().is_empty() && context["sessionKey"].as_str() == Some(session)` | `(entfällt)` |
| 554 | `})` | `(entfällt)` |
| 555 | `}` | `(entfällt)` |
| 557 | `fn observe_relics(app: &AppHandle, raw: &Arc<Value>, context: &Value, ticket: u64) {` | `(entfällt)` |
| 558 | `if let Some(snapshot) = crate::relic_tracker::on_live(app, raw, context, ticket) {` | `(entfällt)` |
| 559 | `crate::publish_relic_snapshot(app, &snapshot);` | `(entfällt)` |
| 560 | `}` | `(entfällt)` |
| 561 | `let tracker = app.state::<RelicTracker>();` | `(entfällt)` |
| 562 | `if app.state::<AppState>().overlay_snapshot().enabled` | `(entfällt)` |
| 563 | `&& relic_worker_bound(&crate::relic_tracker::get_snapshot(&tracker), context)` | `(entfällt)` |
| 564 | `{` | `(entfällt)` |
| 565 | `// relic_tracker owns the singleton guard and the repeated context and resource checks.` | `(entfällt)` |
| 566 | `crate::relic_tracker::spawn_observer(app.clone(), crate::publish_relic_snapshot);` | `(entfällt)` |
| 567 | `}` | `(entfällt)` |
| 568 | `}` | `(entfällt)` |
| 625 | `pub(crate) fn active_player(data: &Value) -> Option<&Value> {` | `pub fn active_player(data: &Value) -> Option<&Value> {` |
| 648 | `pub(crate) fn champion_id(player: &Value, champs: &HashMap<i64, ChampInfo>) -> Option<i64> {` | `pub fn champion_id(player: &Value, champs: &HashMap<i64, ChampInfo>) -> Option<i64> {` |
| 1877 | `Some(crate::RelicReset::Invalidate("live_unavailable"))` | `Some(crate::host::RelicReset::Invalidate("live_unavailable"))` |
| 1881 | `Some(crate::RelicReset::Invalidate("invalid_live_clock"))` | `Some(crate::host::RelicReset::Invalidate("invalid_live_clock"))` |
| 1913 | `Some(crate::RelicReset::GameEnd)` | `Some(crate::host::RelicReset::GameEnd)` |
| 1918 | `#[test]` | `(entfällt)` |
| 1919 | `fn w2_relic_worker_requires_tracker_binding_of_this_session() {` | `(entfällt)` |
| 1920 | `let mut snapshot = crate::relic_tracker::RelicTimersSnapshot::default();` | `(entfällt)` |
| 1921 | `let context = json!({"sessionKey":"live:3"});` | `(entfällt)` |
| 1922 | `assert!(!relic_worker_bound(&snapshot, &context));` | `(entfällt)` |
| 1923 | `snapshot.session_key = Some("live:2".into());` | `(entfällt)` |
| 1924 | `assert!(!relic_worker_bound(&snapshot, &context));` | `(entfällt)` |
| 1925 | `snapshot.session_key = Some("live:3".into());` | `(entfällt)` |
| 1926 | `assert!(relic_worker_bound(&snapshot, &context));` | `(entfällt)` |
| 1927 | `assert!(!relic_worker_bound(&snapshot, &json!({"sessionKey":null})));` | `(entfällt)` |
| 1928 | `snapshot.session_key = Some(" ".into());` | `(entfällt)` |
| 1929 | `assert!(!relic_worker_bound(&snapshot, &json!({"sessionKey":" "})));` | `(entfällt)` |
| 1930 | `}` | `(entfällt)` |

**local_http.rs** (3 Zeilen)

| Zeile alt | alt | neu |
|---|---|---|
| 12 | `/// 'url_encode' lives in 'companion-backend', next to the history and provider` | `/// 'url_encode' lives in 'url', next to the history and provider modules that` |
| 13 | `/// modules that also need it; the LCU callers keep this path.` | `/// also need it; the LCU callers keep this path.` |
| 14 | `pub(crate) use companion_backend::url::url_encode;` | `pub(crate) use crate::url::url_encode;` |

**game_watcher.rs** (91 Zeilen)

| Zeile alt | alt | neu |
|---|---|---|
| 1 | `//! Game watcher: the Tauri backend module that follows the League client and the game.` | `//! Game watcher: the backend module that follows the League client and the game.` |
|  | `(neu)` | `use crate::backend::Backend;` |
|  | `(neu)` | `use crate::host::Handle;` |
|  | `(neu)` | `use crate::match_history::LcuReader;` |
|  | `(neu)` | `use companion_ipc::EventName;` |
| 43 | `use tauri::Emitter;` | `(entfällt)` |
| 44 | `use tauri::{AppHandle, Manager};` | `(entfällt)` |
| 51 | `pub(crate) fn emit_status(app: &AppHandle, source: &str, status: &str) {` | `pub(crate) fn emit_status(app: &Handle, source: &str, status: &str) {` |
| 53 | `let app_state = app.state::<AppState>();` | `let app_state = app.backend().state;` |
| 64 | `let _ = app.emit("status", json!({ "source": source, "state": status }));` | `let _ = app.backend().events.publish(` |
|  | `(neu)` | `EventName::Status,` |
|  | `(neu)` | `json!({ "source": source, "state": status }),` |
|  | `(neu)` | `);` |
| 68 | `let _ = app.emit("status", json!({ "source": source, "state": status }));` | `let _ = app.backend().events.publish(` |
|  | `(neu)` | `EventName::Status,` |
|  | `(neu)` | `json!({ "source": source, "state": status }),` |
|  | `(neu)` | `);` |
|  | `(neu)` | `/// The LCU access of the match-history sync, backed by the watcher's credential lookup.` |
|  | `(neu)` | `pub struct WatcherLcu<'a>(pub &'a AppState);` |
|  | `(neu)` | `impl LcuReader for WatcherLcu<'_> {` |
|  | `(neu)` | `async fn fetch(&self, path: &str) -> Option<Value> {` |
|  | `(neu)` | `lcu_fetch(self.0, path).await` |
|  | `(neu)` | `}` |
|  | `(neu)` | `async fn fetch_detail(&self, path: &str) -> crate::match_history::DetailFetch {` |
|  | `(neu)` | `match lcu_detail_fetch(self.0, path).await {` |
|  | `(neu)` | `crate::lcu_client::DetailFetch::Available(detail) => {` |
|  | `(neu)` | `crate::match_history::DetailFetch::Available(detail)` |
|  | `(neu)` | `}` |
|  | `(neu)` | `crate::lcu_client::DetailFetch::Permanent => {` |
|  | `(neu)` | `crate::match_history::DetailFetch::Permanent` |
|  | `(neu)` | `}` |
|  | `(neu)` | `crate::lcu_client::DetailFetch::Transient => {` |
|  | `(neu)` | `crate::match_history::DetailFetch::Transient` |
|  | `(neu)` | `}` |
|  | `(neu)` | `}` |
|  | `(neu)` | `}` |
|  | `(neu)` | `}` |
| 326 | `fn record_rank_snapshots(app: &AppHandle, profile: &Value) {` | `fn record_rank_snapshots(backend: &Backend<'_>, profile: &Value) {` |
| 336 | `&app.state::<Storage>(),` | `backend.storage,` |
| 351 | `#[tauri::command]` | `pub async fn get_profile(backend: &Backend<'_>) -> Option<Value> {` |
| 352 | `pub async fn get_profile(app: AppHandle) -> Option<Value> {` | `match fetch_profile(backend.state).await {` |
| 353 | `match fetch_profile(&app.state::<AppState>()).await {` | `(entfällt)` |
| 356 | `record_rank_snapshots(&app, &val);` | `record_rank_snapshots(backend, &val);` |
| 390 | `#[tauri::command]` | `pub async fn get_match_detail(backend: &Backend<'_>, game_id: i64) -> Option<Value> {` |
| 391 | `pub async fn get_match_detail(app: AppHandle, game_id: i64) -> Option<Value> {` | `match fetch_match_detail(backend.state, game_id).await {` |
| 392 | `match fetch_match_detail(&app.state::<AppState>(), game_id).await {` | `(entfällt)` |
| 547 | `#[tauri::command]` | `pub async fn get_match_timeline(backend: &Backend<'_>, game_id: i64) -> Option<Value> {` |
| 548 | `pub async fn get_match_timeline(app: AppHandle, game_id: i64) -> Option<Value> {` | `match fetch_match_timeline(backend.storage, backend.state, game_id).await {` |
| 549 | `let storage = app.state::<Storage>();` | `(entfällt)` |
| 550 | `match fetch_match_timeline(&storage, &app.state::<AppState>(), game_id).await {` | `(entfällt)` |
| 679 | `#[tauri::command]` | `pub async fn search_summoner(backend: &Backend<'_>, query: String) -> Option<Value> {` |
| 680 | `pub async fn search_summoner(app: AppHandle, query: String) -> Option<Value> {` | `match fetch_summoner_search(backend.state, query).await {` |
| 681 | `match fetch_summoner_search(&app.state::<AppState>(), query).await {` | `(entfällt)` |
| 753 | `#[tauri::command]` | `pub async fn get_profile_for(backend: &Backend<'_>, puuid: String) -> Option<Value> {` |
| 754 | `pub async fn get_profile_for(app: AppHandle, puuid: String) -> Option<Value> {` | `match fetch_foreign_profile(backend.state, puuid).await {` |
| 755 | `match fetch_foreign_profile(&app.state::<AppState>(), puuid).await {` | `(entfällt)` |
| 784 | `pub(crate) fn spawn_history_sync(app: &AppHandle) {` | `pub(crate) fn spawn_history_sync(app: &Handle) {` |
| 786 | `tauri::async_runtime::spawn(async move {` | `app.runtime().spawn(async move {` |
| 789 | `let storage = app.state::<crate::storage::Storage>();` | `let storage = app.backend().storage;` |
| 790 | `let app_state = app.state::<AppState>();` | `let app_state = app.backend().state;` |
| 791 | `match crate::match_history::sync(&storage, &app_state).await {` | `match crate::match_history::sync(storage, &WatcherLcu(app_state)).await {` |
| 795 | `let _ = app.emit("match-history", res);` | `let _ = app.backend().events.publish(EventName::MatchHistory, res);` |
| 800 | `let _ = app.emit("match-history", json!({ "error": error }));` | `let _ = app` |
|  | `(neu)` | `.backend()` |
|  | `(neu)` | `.events` |
|  | `(neu)` | `.publish(EventName::MatchHistory, json!({ "error": error }));` |
| 938 | `#[tauri::command]` | `(entfällt)` |
| 940 | `app: tauri::AppHandle,` | `backend: &Backend<'_>,` |
| 947 | `let state = app.state::<crate::state::AppState>();` | `let state = backend.state;` |
| 963 | `#[tauri::command]` | `pub async fn import_spells(backend: &Backend<'_>, spell1: i64, spell2: i64) -> Result<(), String> {` |
| 964 | `pub async fn import_spells(app: tauri::AppHandle, spell1: i64, spell2: i64) -> Result<(), String> {` | `(entfällt)` |
| 966 | `let state = app.state::<crate::state::AppState>();` | `let state = backend.state;` |
| 1143 | `#[tauri::command]` | `pub async fn get_season_ranks(backend: &Backend<'_>, puuid: Option<String>) -> Value {` |
| 1144 | `pub async fn get_season_ranks(app: AppHandle, puuid: Option<String>) -> Value {` | `(entfällt)` |
| 1146 | `let state = app.state::<AppState>();` | `let state = backend.state;` |
| 1218 | `let entries: Vec<Value> = app` | `let entries: Vec<Value> = backend` |
| 1219 | `.state::<Storage>()` | `.storage` |
| 1607 | `#[tauri::command]` | `pub async fn get_collection(` |
| 1608 | `pub async fn get_collection(app: AppHandle, puuid: Option<String>, catalog: Option<bool>) -> Value {` | `backend: &Backend<'_>,` |
|  | `(neu)` | `puuid: Option<String>,` |
|  | `(neu)` | `catalog: Option<bool>,` |
|  | `(neu)` | `) -> Value {` |
| 1610 | `let state = app.state::<AppState>();` | `let state = backend.state;` |
| 1717 | `#[tauri::command]` | `pub async fn get_collection_asset(backend: &Backend<'_>, url: String) -> Result<String, String> {` |
| 1718 | `pub async fn get_collection_asset(app: AppHandle, url: String) -> Result<String, String> {` | `(entfällt)` |
| 1731 | `let _ = &app;` | `let _ = &backend;` |
| 1779 | `pub(crate) async fn run(app: AppHandle, champs: ChampMap) {` | `pub async fn run(app: Handle, champs: ChampMap) {` |
| 1780 | `tauri::async_runtime::spawn(crate::data_dragon::load(champs.clone(), app.clone()));` | `let loader = app.clone();` |
| 1781 | `tauri::async_runtime::spawn(poll_live_client(app.clone()));` | `app.runtime()` |
|  | `(neu)` | `.spawn(async move { crate::data_dragon::load(&loader.backend()).await });` |
|  | `(neu)` | `app.runtime().spawn(poll_live_client(app.clone()));` |

**loadscreen_manager.rs** (110 Zeilen)

| Zeile alt | alt | neu |
|---|---|---|
|  | `(neu)` | `use crate::host::{Handle, LoadingTarget, LoadingTargetProbe, RectPx};` |
| 15 | `use crate::win_overlay::{LoadingTarget, LoadingTargetProbe, RectPx};` | `use companion_ipc::EventName;` |
| 22 | `use tauri::{AppHandle, Emitter, Listener, Manager};` | `(entfällt)` |
| 48 | `pub(crate) fn enabled(state: &AppState) -> bool {` | `pub fn enabled(state: &AppState) -> bool {` |
| 72 | `pub(crate) fn request_ticket(app: &AppHandle) -> LoadingRequestTicket {` | `pub(crate) fn request_ticket(app: &Handle) -> LoadingRequestTicket {` |
| 73 | `ticket(&app.state::<AppState>().loading.lock_recover())` | `ticket(&app.backend().state.loading.lock_recover())` |
| 76 | `pub(crate) fn request_is_current(app: &AppHandle, expected: LoadingRequestTicket) -> bool {` | `pub(crate) fn request_is_current(app: &Handle, expected: LoadingRequestTicket) -> bool {` |
| 77 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 82 | `fn emit_and_sync(app: &AppHandle, value: Value) {` | `fn emit_and_sync(app: &Handle, value: Value) {` |
| 83 | `let _ = app.emit("loading-screen", value);` | `let _ = app` |
|  | `(neu)` | `.backend()` |
|  | `(neu)` | `.events` |
|  | `(neu)` | `.publish(EventName::LoadingScreen, value);` |
| 88 | `app: &AppHandle,` | `app: &Handle,` |
| 92 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 114 | `pub(crate) fn replay_loading_screen(app: &AppHandle) {` | `pub fn replay_loading_screen(app: &Handle) {` |
| 115 | `let value = payload(&app.state::<AppState>().loading.lock_recover());` | `let value = payload(&app.backend().state.loading.lock_recover());` |
| 116 | `let _ = app.emit("loading-screen", value);` | `let _ = app` |
|  | `(neu)` | `.backend()` |
|  | `(neu)` | `.events` |
|  | `(neu)` | `.publish(EventName::LoadingScreen, value);` |
| 139 | `fn finish_matching(` | `fn finish_matching(app: &Handle, expected: Option<LoadingRequestTicket>, cause: LoadingEndCause) {` |
| 140 | `app: &AppHandle,` | `let state = app.backend().state;` |
| 141 | `expected: Option<LoadingRequestTicket>,` | `(entfällt)` |
| 142 | `cause: LoadingEndCause,` | `(entfällt)` |
| 143 | `) {` | `(entfällt)` |
| 144 | `let state = app.state::<AppState>();` | `(entfällt)` |
| 160 | `pub(crate) fn finish_loading(app: &AppHandle) {` | `pub fn finish_loading(app: &Handle) {` |
| 161 | `if !enabled(&app.state::<AppState>()) {` | `if !enabled(app.backend().state) {` |
| 229 | `pub(crate) fn observe_loading_start(app: &AppHandle, evidence: LoadingStartEvidence<'_>) -> bool {` | `pub(crate) fn observe_loading_start(app: &Handle, evidence: LoadingStartEvidence<'_>) -> bool {` |
| 230 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 249 | `pub(crate) fn arm_loading_draft(app: &AppHandle, draft: &Value) {` | `pub(crate) fn arm_loading_draft(app: &Handle, draft: &Value) {` |
| 250 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 289 | `pub(crate) fn observe_loading_phase(app: &AppHandle, lcu: &Lcu, phase: &str) {` | `pub(crate) fn observe_loading_phase(app: &Handle, lcu: &Lcu, phase: &str) {` |
| 290 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 401 | `pub(crate) fn start_loading(app: &AppHandle, lcu: &Lcu) {` | `pub fn start_loading(app: &Handle, lcu: &Lcu) {` |
| 402 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 403 | `let data_enabled = enabled(&state);` | `let data_enabled = enabled(state);` |
| 512 | `let _ = app.emit("loading-screen", value);` | `let _ = app` |
|  | `(neu)` | `.backend()` |
|  | `(neu)` | `.events` |
|  | `(neu)` | `.publish(EventName::LoadingScreen, value);` |
| 519 | `tauri::async_runtime::spawn(run_loading(handle, generation));` | `app.runtime().spawn(run_loading(handle, generation));` |
| 523 | `fn current(app: &AppHandle, generation: u64) -> bool {` | `fn current(app: &Handle, generation: u64) -> bool {` |
| 524 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 531 | `fn request_context(app: &AppHandle, generation: u64) -> Option<(Lcu, LoadingRequestTicket)> {` | `fn request_context(app: &Handle, generation: u64) -> Option<(Lcu, LoadingRequestTicket)> {` |
| 532 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 549 | `app: &AppHandle,` | `app: &Handle,` |
| 565 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 578 | `if crate::lcu_client::replace_loading_gameflow(&state, expected.queue_generation, session) {` | `if crate::lcu_client::replace_loading_gameflow(state, expected.queue_generation, session) {` |
| 801 | `async fn collect_roster(app: &AppHandle, generation: u64) {` | `async fn collect_roster(app: &Handle, generation: u64) {` |
| 807 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 878 | `&state,` | `state,` |
| 893 | `async fn collect_identity(app: &AppHandle, generation: u64) {` | `async fn collect_identity(app: &Handle, generation: u64) {` |
| 898 | `let own = app.state::<AppState>().own_puuid.lock_recover().clone();` | `let own = app.backend().state.own_puuid.lock_recover().clone();` |
| 905 | `.state::<AppState>()` | `.backend()` |
|  | `(neu)` | `.state` |
| 956 | `fn player_current(app: &AppHandle, expected: LoadingRequestTicket, key: &LoadingPlayerKey) -> bool {` | `fn player_current(app: &Handle, expected: LoadingRequestTicket, key: &LoadingPlayerKey) -> bool {` |
| 957 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 968 | `app: &AppHandle,` | `app: &Handle,` |
| 979 | `app: &AppHandle,` | `app: &Handle,` |
| 996 | `app: &AppHandle,` | `app: &Handle,` |
| 1193 | `async fn enrich_roster(app: &AppHandle, generation: u64) {` | `async fn enrich_roster(app: &Handle, generation: u64) {` |
| 1200 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 1235 | `fn run_loading(app: AppHandle, generation: u64) -> impl Future<Output = ()> + Send {` | `fn run_loading(app: Handle, generation: u64) -> impl Future<Output = ()> + Send {` |
| 1262 | `async fn supervise(app: &AppHandle, generation: u64) {` | `async fn supervise(app: &Handle, generation: u64) {` |
| 1268 | `if !enabled(&app.state::<AppState>()) {` | `if !enabled(app.backend().state) {` |
| 1277 | `let previous = remembered_target(&app.state::<AppState>().loading.lock_recover());` | `let previous = remembered_target(&app.backend().state.loading.lock_recover());` |
| 1278 | `let probe = crate::win_overlay::probe_loading_target(previous);` | `let probe = app.loadscreen_window().probe_loading_target(previous);` |
| 1280 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 1336 | `fn initialize_calibration(app: &AppHandle) {` | `fn initialize_calibration(app: &Handle) {` |
| 1337 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 1343 | `app.listen("app-storage-changed", move \|event\| {` | `app.on_app_storage_changed(move \|payload\| {` |
| 1344 | `let Ok(change) = serde_json::from_str::<Value>(event.payload()) else {` | `let Ok(change) = serde_json::from_str::<Value>(payload) else {` |
| 1351 | `.state::<AppState>()` | `.backend()` |
|  | `(neu)` | `.state` |
| 1358 | `tauri::async_runtime::spawn_blocking(move \|\| {` | `app.runtime().spawn_blocking(move \|\| {` |
| 1360 | `.state::<crate::storage::Storage>()` | `.backend()` |
|  | `(neu)` | `.storage` |
| 1372 | `let state = handle.state::<AppState>();` | `let state = handle.backend().state;` |
| 1544 | `fn schedule_pulses(app: &AppHandle, token: PulseToken) {` | `fn schedule_pulses(app: &Handle, token: PulseToken) {` |
| 1548 | `tauri::async_runtime::spawn(async move {` | `app.runtime().spawn(async move {` |
| 1552 | `let state = app.state::<AppState>();` | `let state = app.backend().state;` |
| 1556 | `if matches!(crate::win_overlay::probe_loading_target(Some(token.target)),` | `if matches!(app.loadscreen_window().probe_loading_target(Some(token.target)),` |
| 1558 | `crate::win_overlay::reassert_loading_topmost(&app);` | `app.loadscreen_window().reassert_topmost();` |
| 1559 | `crate::win_overlay::reassert_hardening(&app);` | `app.loadscreen_window().reassert_hardening();` |
| 1566 | `pub(crate) fn sync_window(app: &AppHandle) {` | `pub fn sync_window(app: &Handle) {` |
| 1569 | `let state = handle.state::<AppState>();` | `let state = handle.backend().state;` |
| 1574 | `let probe = crate::win_overlay::probe_loading_target(previous);` | `let probe = handle.loadscreen_window().probe_loading_target(previous);` |
| 1603 | `if let Some(value) = value { let _ = handle.emit("loading-screen", value); }` | `if let Some(value) = value { let _ = handle.backend().events.publish(EventName::LoadingScreen, value); }` |
| 1615 | `if !matches!(crate::win_overlay::probe_loading_target(target),` | `if !matches!(handle.loadscreen_window().probe_loading_target(target),` |
| 1631 | `crate::win_overlay::reassert_hardening(&handle);` | `handle.loadscreen_window().reassert_hardening();` |
| 1635 | `fn show_at_bounds(app: &AppHandle, bounds: RectPx) -> Result<bool, String> {` | `fn show_at_bounds(app: &Handle, bounds: RectPx) -> Result<bool, String> {` |
| 1636 | `let w = app` | `let w = app.loadscreen_window();` |
| 1637 | `.get_webview_window("loadscreen")` | `if !w.exists() {` |
| 1638 | `.ok_or("Loadscreen-Fenster fehlt")?;` | `return Err("Loadscreen-Fenster fehlt".into());` |
|  | `(neu)` | `}` |
| 1646 | `.map(\|p\| p.x != bounds.left \|\| p.y != bounds.top)` | `.map(\|(x, y)\| x != bounds.left \|\| y != bounds.top)` |
| 1650 | `.map(\|s\| s.width != width \|\| s.height != height)` | `.map(\|(inner_width, inner_height)\| inner_width != width \|\| inner_height != height)` |
| 1654 | `let _ = w.set_position(tauri::PhysicalPosition::new(bounds.left, bounds.top));` | `w.set_position(bounds.left, bounds.top);` |
| 1657 | `let _ = w.set_size(tauri::PhysicalSize::new(width, height));` | `w.set_size(width, height);` |
| 1660 | `let _ = w.set_ignore_cursor_events(true);` | `w.set_ignore_cursor_events(true);` |
| 1663 | `w.show().map_err(\|e\| e.to_string())?;` | `w.show()?;` |
| 1666 | `crate::win_overlay::reassert_loading_topmost(app);` | `w.reassert_topmost();` |
| 1667 | `crate::win_overlay::reassert_hardening(app);` | `w.reassert_hardening();` |
| 1671 | `pub fn hide_loadscreen(app: &AppHandle) {` | `pub fn hide_loadscreen(app: &Handle) {` |
| 1672 | `if let Some(w) = app.get_webview_window("loadscreen") {` | `let w = app.loadscreen_window();` |
| 1673 | `if w.is_visible().unwrap_or(true) {` | `if w.exists() && w.is_visible().unwrap_or(true) {` |
| 1674 | `let _ = w.hide();` | `w.hide();` |
| 1675 | `}` | `(entfällt)` |

**augment_picks.rs** (0 Zeilen)

| Zeile alt | alt | neu |
|---|---|---|

**Hinzugefügte Tests (kein Bestandteil der Zeilentabelle).** `host::fake` (Test-Double `FakeHost`/`FakeWindow`, schreibt jeden Hook-Aufruf in ein Log) und 8 neue native Tests: `loadscreen_manager::window_tests` (6: verstecktes Fenster wird in der Reihenfolge `set_position`, `set_size`, `set_ignore_cursor_events`, `show`, `reassert_topmost`, `reassert_hardening` bedient; unverändertes Fenster ist ein Geometrie-No-op, aber nie ein Z-Order-No-op; unlesbare Geometrie zählt als geändert; fehlendes Fenster und leerer/invertierter Spielbereich sind Fehler ohne Fensteraufruf; `hide_loadscreen` fasst nur ein nicht bekannt verstecktes Fenster an; `replay_loading_screen` geht auf den Event-Bus) und `host::tests` (2: der Leerlauf-Status `lcu` wird einmal veröffentlicht, andere Quellen jedes Mal, mit exakten Payload-Bytes; das `Handle` spawnt von einem fremden Thread auf seiner Runtime).

**Tests vor/nach dem Umzug** (vorher `#[test]`/`#[tokio::test]` je Datei auf HEAD gezählt, weil das Bin-Target unter Wine nicht startet; nachher `cargo test -p companion-backend --lib -- --list`, nativ):

| Modul | vorher | nachher (Backend) | davon `#[ignore]` |
|---|---|---|---|
| lcu_client | 15 | 15 | 0 |
| live_client | 41 | 40 | 0 |
| game_watcher | 39 | 39 | 0 |
| loadscreen_manager | 25 | 25 (+6 neu) | 0 |
| augment_picks | 5 | 5 | 0 |
| local_http | 0 | 0 | 0 |
| host (neu) | – | 2 | 0 |
| **Summe umgezogen** | **125** | **124 + 1 in der Shell** | **0** |

Der eine Unterschied ist `w2_relic_worker_requires_tracker_binding_of_this_session`, der mit `relic_worker_bound` nach `src-tauri/src/host.rs` ging (Shell-Typ `RelicTimersSnapshot`). `cargo test -p companion-backend`: lib 424 passed, 0 failed, 19 ignored (vorher 292 passed + 19 ignored: 292 + 124 + 8 = 424, die 19 `#[ignore]` sind die aus Ticket 41, unverändert), dazu `log_filter` 2, `paths` 1, `static_data` 13, `storage` 2.

**Orakel.** `diff` der Vanguard-Listen leer (oben); umgezogene Tests laufen nativ grün. **Mutationsproben** (beide zurückgestellt, `cmp` gegen die Sicherung byte-gleich):
1. Parser `live_client::parse_inhib_prefix`: `'2' => "top"` → `'2' => "bot"`. Rot: `inhib_prefix_table_covers_all_team_lane_combinations_and_aram_aliases` (left `Some(("ORDER", "bot"))`, right `Some(("ORDER", "top"))`), `inhib_respawn_events_require_own_parsable_target` und `inhib_kill_events_keep_raw_field_and_add_normalized_target` FAILED. Zurückgestellt: `cargo test -p companion-backend --lib live_client` 40 passed.
2. Naht `loadscreen_manager::show_at_bounds`: `x != bounds.left` → `x == bounds.left`. Rot: `an_unchanged_window_is_a_geometry_no_op_but_never_a_z_order_no_op` FAILED (5 passed, 1 failed). Zurückgestellt: 6 passed.

**Gates** (im Worktree, `/home/laptop/wt2/companion-t42`):
- `scripts/gates.sh rust` Exit 0 (fmt, clippy `-D warnings` mit `--all-targets` für `companion-core/-overlay/-ipc/-backend`, Tests aller vier, dazu `companion-app`).
- `scripts/gates.sh win` Exit 0 (clippy `--workspace --target x86_64-pc-windows-gnu --all-targets --all-features -D warnings`, übersetzt `src-tauri` samt Bin-Tests, auch `host.rs`, die Shims und die vier Wrapper).
- `scripts/gates.sh js` Exit 0 (`npm test` inkl. `feature-regressions`, `oracle:check`).
- `scripts/gates.sh live` mit `VITE_PORT=6342`: HMR-Smoke grün, Playwright 172 passed, 11 failed, Exit 1. Bewertet gegen `baseline.md`: champ-detail:63, preview.spec 15/267/365/443/456, settings-previews 29 (1080 und 1568), 315 und jungle-pulse:57 stehen alle in der Baseline. Neu gegenüber der Baseline ist nur jungle-pulse:29; im Einzellauf (`--retries=0`) grün, also dieselbe Klasse wie jungle-pulse:57 (im Einzellauf in drei Läufen einmal grün, zweimal rot: reines CSS-Animationstiming, die Änderung berührt kein `ui/`, `tests/` oder `tools/`). preview:621 aus der Baseline war diesmal grün. Die vom Lauf geschriebenen `*-chromium-linux.png`-Snapshots habe ich wieder gelöscht (nicht Teil des Commits).

**Offen bis Push:** Das Bin-Target startet auf Linux nicht (D1), darum beweist erst die Windows-CI beziehungsweise ein Start unter Windows: (a) `host::install` und `Handle` im `setup`-Hook (`tauri::async_runtime::handle()` vor dem ersten Task), (b) die Adapter `TauriHost`/`TauriLoadscreen` (insbesondere `listen("app-storage-changed")` und `run_on_main_thread`), (c) die vier Shims und die zehn Wrapper in `commands.rs`, (d) der Test `w2_relic_worker_requires_tracker_binding_of_this_session` in `src-tauri/src/host.rs`. Verhalten, das erst ein Lauf mit echtem League-Client bestätigt: `status`, `gameflow`, `locale`, `summoner`, `champ-select`, `match-history`, `augment-picks`, `live` und `loading-screen` gehen über die direkte Senke des Event-Bus (`publish_sync`, in `main.rs` an `EventTap::forward_bus_event` gebunden) zu Rust-Listenern, Pipe und Webviews: im Aufruf, im selben Thread, in Aufrufreihenfolge, wie das frühere direkte `app.emit` (gleicher Name, gleiches Payload-JSON; siehe Nachbesserung). Dass der Relic-Reset über `app.listen("gameflow")` in `main.rs` das terminale Event mit dem damals gültigen Runtime-Zustand sieht, beweist nativ der Fake-Host-Test; unter Windows bestätigt es erst ein Lauf mit echtem Client (Reentranz von `app.emit` aus der Senke, kein Lock-Halten über den Aufruf). `import_runes`/`import_spells` laufen unverändert nur auf den expliziten Klick des Nutzers.

### Nachbesserung (Review)

Ursache beider Befunde: `events.publish` → broadcast → Forwarder-Task → `app.emit` stellte die Runtime-Events später zu als das frühere direkte `app.emit` (Zeitpunkt und Reihenfolge gegenüber Rust-Listenern, Replay und Webview-Warteschlange verschoben).

- [blocker] Relic-Reset geht verloren (`lcu_client.rs:48`): die Runtime-Events der umgezogenen Module gehen jetzt über `EventBus::publish_sync` an eine synchrone Senke, die `main.rs` an `EventTap::forward_bus_event` bindet; der Listener `app.listen("gameflow")` läuft im Aufruf, bevor `emit_runtime_event` zurückkehrt, also vor `WaitingForStats` und vor dem `runtime.gameflow = None` des Disconnects.
- [blocker] Replay überholt die Warteschlange (`lcu_client.rs:36`): `replay_runtime_snapshot` (Logik jetzt `companion_backend::host::replay_runtime_snapshot`, der Tauri-Command in `main.rs` ist ein Einzeiler) und alle Runtime-Events laufen über denselben synchronen Weg in einer Reihenfolge; es gibt keine Warteschlange mehr, in der ein älteres Event hinter dem Replay-Zustand wartet.

**Bus.** `crates/companion-backend/src/events.rs`: `EventBus::set_sink(Fn(DeliveredEvent))` (einmalig, ein zweiter Aufruf wird abgelehnt) und `EventBus::publish_sync`. `publish_sync` kodiert die Payload einmal (`RawValue`, gleiche Bytes wie `publish`), nimmt ein `Mutex<()>`-Tor, das alle Senkenaufrufe serialisiert (eine Gesamtreihenfolge für Pipe und Webviews), und ruft die Senke inline im Thread des Aufrufers auf. Der Kanal ist nicht beteiligt: kein `Lagged`, kein Verwerfen. Ein `publish_sync` aus der Senke heraus (Listener, der publiziert) findet das eigene Tor über einen Thread-Local und wird inline zugestellt, statt auf sich selbst zu warten (so wie ein verschachteltes `app.emit` zugestellt hätte). Ohne Senke (Backend ohne Shell) fällt `publish_sync` auf den Kanal zurück, Subscriber sehen das Event weiter. Die Senke kann gegenüber der Vorgabe `Fn(&AppEvent)` ein `Arc<AppEvent>` nehmen, weil `forward_bus_event` den `Arc` für den Pipe-Kanal klont. Umgestellt auf `publish_sync` sind alle 15 Aufrufstellen in `lcu_client.rs`, `live_client.rs`, `game_watcher.rs`, `loadscreen_manager.rs` (Liste unten); `data_dragon`, `mayhem` und der Storage-Pfad bleiben auf `publish`.

**Shell.** `src-tauri/src/main.rs`: `start_bus_forwarder` setzt die Senke (`forward_bus_event` im Aufruf) vor dem Forwarder und vor allem, was publizieren kann; der Command `replay_runtime_snapshot` ruft die Backend-Funktion (Signatur ohne `State`, für JS und Overlay-Pipe unverändert), `dispatch_overlay` ebenso. `ui/tests/feature-regressions.test.mjs:477`: der Quelltext-Test der Replay-Reihenfolge liest jetzt `host.rs` und prüft `EventName::Gameflow` → `Locale` → `Summoner` → `ChampSelect` statt der String-Namen in `main.rs` (gleiche Reihenfolge-Aussage; sonst rot, siehe Gate js).

**Storage-Pfad unverändert (Beleg).** Nicht angefasst: `storage.rs`, `event_tap.rs`, `ReemitFilter`, `spawn_forwarder`, der Forwarder-Start (`git status`: keine Änderung an diesen Dateien; `main.rs` ändert nur die Senke davor). `publish` sendet dieselben Bytes über denselben Kanal (nur der Kodierungsschritt ist als `encode` herausgezogen). Die Garantien gelten damit unverändert: Publish unter dem Storage-Lock (`publish` ruft keinen Listener, nur `send`), Identitätsfilter (`ReemitFilter`-Tests grün), Empfangsbereitschaft vor dem ersten Forwarder-Lauf (`a_forwarder_publish_to_before_its_first_scheduling…` grün; die Senke ersetzt die Subscription nicht, `spawn_forwarder` läuft wie vorher). Neu belegt: `publish_stays_on_the_channel_when_a_sink_is_installed` (mit Senke gehen `publish`-Events weiter nur an den Receiver, nie an die Senke); `tests/storage.rs` 2 passed.

**Deadlock-Prüfung (Listener in `main.rs`/Shell).** (1) `app.listen("gameflow")`: nimmt kurz `AppState.runtime`, danach das Relic-Tracker-Lock und `app.emit("relic-timers")` (direkt, nicht über den Bus). Alle `gameflow`-Publishes (`emit_runtime_event` an zwei Stellen, Replay) laufen ohne gehaltenes `runtime`- oder `queue_mode`-Lock (die Blöcke enden vor `publish_sync`); der Replay klont den Snapshot unter dem Lock und publiziert danach. (2) `listen("app-storage-changed")` (Loadscreen-Kalibrierung): läuft nur auf dem Forwarder-Thread (Storage-Pfad), nimmt `loading_calibration_enabled` und ruft `sync_window` (`run_on_main_thread`), kein Bus-Tor. (3) `listen_any` des Event-Taps: `ReemitFilter` und `broadcast::send`, kein Backend-Lock. (4) Die Senke hält nur das Tor; `app.emit` wartet nicht auf den Main-Thread: in `tauri-runtime-wry` 2.11.2 ist `eval_script` ohne das `tracing`-Feature (das `src-tauri` nicht aktiviert) `send_user_message`, also eine Nachricht an die Event-Loop (auf dem Main-Thread selbst inline), sodass ein Main-Thread-`publish_sync`, das auf das Tor wartet, nie auf eine Senke trifft, die ihrerseits auf den Main-Thread wartet. Der Fake-Host-Harness meldet einen Listener, der das `runtime`-Lock nicht bekommt, als `<runtime locked>` statt zu hängen.

**Regressionstests** (nativ im Backend; `host::fake::wire_shell` verdrahtet den Bus wie die Shell: Senke für `publish_sync`, Forwarder-Task für `publish`, beide schreiben mit dem zur Zustellzeit gültigen Runtime-`gameflow`-Phase in eine Liste):
1. `lcu_client::tests::a_terminal_gameflow_is_seen_with_the_runtime_phase_it_was_published_under` und `…_is_seen_before_a_disconnect_clears_the_runtime`: terminales `EndOfGame`, danach `WaitingForStats` bzw. `runtime.gameflow = None`; der Listener sieht `EndOfGame` mit Runtime-Phase `EndOfGame` (Relic-Reset-Bedingung der `main.rs`-Prüfung).
2. `host::tests::a_replay_is_delivered_in_order_with_the_events_around_it`: älteres `Lobby`, Zustand ChampSelect/Draft seq 7, Replay, danach `GameStart`; Reihenfolge strikt `Lobby, Status, ChampSelect-Gameflow, champ-select seq 7, loading-screen, GameStart`.
3. `lcu_client::tests::a_burst_of_runtime_events_reaches_the_shell_without_loss` (1000 Events, mehr als das Vierfache der Kanalgröße) und `events::tests::publish_sync_loses_nothing_under_load_and_never_lags_a_receiver`.
Dazu auf Bus-Ebene `events::tests`: `publish_sync_reaches_the_sink_before_it_returns_and_in_call_order`, `concurrent_publishers_are_serialized_and_keep_their_own_order` (4 Threads, Senke nie doppelt betreten, Reihenfolge je Thread), `a_publish_from_inside_the_sink_is_delivered_inline_and_does_not_deadlock` (Timeout statt Hängen), `publish_sync_without_a_sink_falls_back_to_the_channel`, `a_second_sink_is_refused`, `publish_stays_on_the_channel_when_a_sink_is_installed`. Backend-Lib jetzt 435 passed, 19 ignored (vorher 424: +11). Zusätzlich in `loadscreen_manager.rs` (Test `the_loading_screen_replay_goes_out_on_the_event_bus`) `event.payload.get()` → `event.payload.to_string()`, weil `RawValue::get()` die Endpunkt-Liste (`\.get(`) um eine Testzeile verlängert hatte (kein HTTP-Aufruf).

**Mutationsproben** (je zurückgesetzt, `cmp` gegen die Sicherung byte-gleich):
1. Senke zurück auf den asynchronen Kanal (`publish_sync` ignoriert die Senke: `self.sink.get().filter(|_| false)`): rot `a_terminal_gameflow_is_seen_with_the_runtime_phase…` (`the terminal event saw Some("WaitingForStats")`), `…_before_a_disconnect_clears_the_runtime` (`saw None`), `a_burst_of_runtime_events…` (left 256, right 1000, also `Lagged`), dazu fünf Bus-Tests (`…reaches_the_sink_before_it_returns`: `the event 0 must be delivered inside its own publish_sync call`, `…loses_nothing_under_load` 0 von 2048, `concurrent_publishers…` 0 von 1600, `a_second_sink_is_refused`, `a_publish_from_inside_the_sink…`): 8 failed, 14 passed.
2. Replay auf den Kanal (`backend.events.publish_sync(event, payload)` → `publish` in `replay_runtime_snapshot`): rot `a_replay_is_delivered_in_order_with_the_events_around_it` (das spätere `GameStart` erreicht die Senke vor dem Replay-Zustand `ChampSelect`/`champ-select seq 7`).
3. Tor entfernt (`let _turn = ();`): rot `concurrent_publishers_are_serialized…` (`two publishes ran in the sink at the same time`).
4. Reentranz-Erkennung entfernt (`if false {`): rot `a_publish_from_inside_the_sink…` (`a nested publish_sync deadlocked on its own gate: Timeout`).

**Vanguard-Listen erneut** (`/tmp/vg42/compare.sh`, dieselben vier Listen je Datei, Zeilennummern entfernt): 20 Vergleiche, 20 Diffs leer, Zeilenzahlen unverändert (25/9/10/5, 4/0/1/3, 0/0/3/1, 94/7/11/23, 21/0/0/13). Zwischenstand: der erste Lauf zeigte in `loadscreen_manager.rs` eine zusätzliche Zeile in der Endpunkt-Liste (die Testzeile mit `payload.get()`, siehe oben); nach der Umschreibung leer. Keine geänderte Zeile betrifft URL, HTTP-Methode, WebSocket-Subscription, Header, TLS-Einstellung, Timeout oder Poll-Intervall.

**Zeilentabelle-Ergänzung** (weitere inhaltlich geänderte Zeilen der Vanguard-Dateien; jede ersetzt die gleichnamige Zeile der Tabellen oben, einziger Unterschied `publish` → `publish_sync`, mit dem von `cargo fmt` erzwungenen Umbruch; `(neu)` = hinzugefügt):

**lcu_client.rs** (5 Zeilen)

| Zeile alt | alt | neu |
|---|---|---|
| 35 | `let _ = app.emit(event, payload);` | `let _ = app.backend().events.publish_sync(event, payload);` |
| 47 | `let _ = app.emit(event, payload);` | `let _ = app.backend().events.publish_sync(event, payload);` |
| 555 | `let _ = app.emit("augment-picks", value);` | `let _ = app` |
|  | `(neu)` | `.backend()` |
|  | `(neu)` | `.events` |
|  | `(neu)` | `.publish_sync(EventName::AugmentPicks, value);` |
| 851 | `let _ = app.emit("match-history", payload);` | `let _ = app` / `.backend()` / `.events` / `.publish_sync(EventName::MatchHistory, payload);` (vier Zeilen) |
| 949 | `let _ = app.emit("champ-select", payload);` | `let _ = app` / `.backend()` / `.events` / `.publish_sync(EventName::ChampSelect, payload);` (vier Zeilen) |

**live_client.rs** (2 Zeilen)

| Zeile alt | alt | neu |
|---|---|---|
| 268 | `let _ = app.emit(` | `let _ = app.backend().events.publish_sync(` |
| 326 | `let _ = app.emit("live", json!({ "inGame": false }));` | `let _ = app` / `.backend()` / `.events` / `.publish_sync(EventName::Live, json!({ "inGame": false }));` (vier Zeilen) |

**game_watcher.rs** (4 Zeilen)

| Zeile alt | alt | neu |
|---|---|---|
| 64 | `let _ = app.emit("status", json!({ "source": source, "state": status }));` | `let _ = app.backend().events.publish_sync(` / `EventName::Status,` / `json!({ "source": source, "state": status }),` / `);` |
| 68 | `let _ = app.emit("status", json!({ "source": source, "state": status }));` | `let _ = app.backend().events.publish_sync(` / `EventName::Status,` / `json!({ "source": source, "state": status }),` / `);` |
| 795 | `let _ = app.emit("match-history", res);` | `let _ = app` / `.backend()` / `.events` / `.publish_sync(EventName::MatchHistory, res);` (vier Zeilen) |
| 800 | `let _ = app.emit("match-history", json!({ "error": error }));` | `let _ = app` / `.backend()` / `.events` / `.publish_sync(EventName::MatchHistory, json!({ "error": error }));` (vier Zeilen) |

**loadscreen_manager.rs** (4 Zeilen)

| Zeile alt | alt | neu |
|---|---|---|
| 83 | `let _ = app.emit("loading-screen", value);` | `let _ = app` / `.backend()` / `.events` / `.publish_sync(EventName::LoadingScreen, value);` (vier Zeilen) |
| 116 | `let _ = app.emit("loading-screen", value);` | `let _ = app` / `.backend()` / `.events` / `.publish_sync(EventName::LoadingScreen, value);` (vier Zeilen) |
| 512 | `let _ = app.emit("loading-screen", value);` | `let _ = app` / `.backend()` / `.events` / `.publish_sync(EventName::LoadingScreen, value);` (vier Zeilen) |
| 1603 | `if let Some(value) = value { let _ = handle.emit("loading-screen", value); }` | `if let Some(value) = value { let _ = handle.backend().events.publish_sync(EventName::LoadingScreen, value); }` |

`local_http.rs` ist von der Nachbesserung nicht berührt. Die drei Tests in `lcu_client.rs` samt Hilfsfunktion `terminal_matches_runtime` sind Testcode (kein Bestandteil der Zeilentabelle).

**Gates (Nachbesserung, Worktree `/home/laptop/wt2/companion-t42`).** `scripts/gates.sh rust` Exit 0 (435 + 2 + 1 + 13 Backend, dazu `companion-app`). `scripts/gates.sh win` Exit 0 (clippy `-D warnings` übersetzt `src-tauri` mit der neuen Senke und dem Replay-Wrapper). `scripts/gates.sh js` Exit 0 (720/720; der erste Lauf war rot an `feature-regressions.test.mjs:475` durch die verschobene Replay-Logik, siehe oben, nach der Anpassung grün; `oracle:check` ok). `VITE_PORT=6342 scripts/gates.sh live`: HMR-Smoke grün, Playwright 174 passed, 9 failed, Exit 1. Bewertung gegen `baseline.md` (Lauf 1: 174/183, 9 rot): exakt dieselben neun Tests rot (champ-detail:63, preview.spec 15/267/365/443/456, settings-previews 29 ×2 (1080, 1568) und 315), nichts Neues; jungle-pulse war diesmal grün. Die vom Lauf geschriebenen sieben `*-chromium-linux.png`-Snapshots sind gelöscht.

**Offen nach der Nachbesserung.** Windows-Laufzeit (Senke im Tauri-`setup`, `app.emit` inline aus der Senke, Relic-Reset unter echtem Client) bleibt unbewiesen, wie die übrige Shell-Naht (D1). Vorbestehend und unverändert: Replay liest den Snapshot unter dem Runtime-Lock und publiziert danach; ein LCU-Event, das zwischen Lesen und Publizieren denselben Zustand weiterschreibt, kann wie zuvor vom Replay-Event überholt werden (das Frontend verwirft es über `seq`).

#### Runde 2

[major] Replay-Fehler wurden verschluckt: die Senke von `publish_sync` gibt jetzt `Result<(), String>` zurück (`events.rs`), `EventTap::forward_bus_event` liefert den Fehler des `app.emit` (Pipe-Feed bleibt `let _ =`, wie vorher; das `tracing::warn!` des Queue-Forwarders steht nun in dessen Closure in `main.rs`), `replay_runtime_snapshot` reicht ihn per `?` bis zum Command (Basis: `.map_err(|e| e.to_string())?`, Abbruch vor dem Ladebildschirm-Replay), die 15 übrigen Aufrufstellen sind in der Basis wie jetzt `let _ =` und bleiben so; neue Tests `host::tests::a_failed_*` (Fake-Senke schlägt bei Status, Gameflow bzw. ChampSelect fehl: Fehler kommt zurück, nichts folgt) und `events::tests::publish_sync_returns_the_error_of_the_sink`/`a_nested_publish_gets_the_sink_error_too`, Mutationsprobe (`let _ = sink(event); Ok(())` in `publish_sync`: 5 rot; `?` → `let _ =` im Replay: 2 rot; beides zurückgestellt, `cmp` gleich), Vanguard-Listen erneut (`/tmp/vg42/compare.sh`: 20 von 20 identisch, Zeilenzahlen unverändert, Vanguard-Dateien in dieser Runde nicht berührt, daher keine Zeilentabelle-Ergänzung), Gates rust/win/js Exit 0 (Backend-Lib 440 passed, +5; js 720/720); der Satz „`event_tap.rs` nicht angefasst“ oben gilt für Runde 1, jetzt ändert nur die Rückgabe von `forward_bus_event`, die Storage-Zustellung bleibt gleich.

Review durch Michel nötig: Vanguard-relevante Dateien verschoben

CHANGELOG-Zeile: - **LCU-Client, Live-Client und Game-Watcher ins Backend (Ticket 42):** `lcu_client`, `live_client`, `local_http`, `game_watcher` und die Session-Logik von `loadscreen_manager` (dazu `augment_picks`) wohnen jetzt in `companion-backend`; sie arbeiten über das klonbare `Handle` und den Trait `Host` statt über `AppHandle` (State über `Backend`, Runtime-Events über `events.publish_sync` an eine synchrone Senke, die die Shell an den Event-Tap bindet und die im Aufruf, im selben Thread und in Aufrufreihenfolge zustellt wie das frühere `app.emit`; Replay und Live-Events laufen über denselben Weg; Fenster des Ladebildschirms hinter `LoadscreenWindow`, Tracker- und Overlay-Aufrufe als Hooks bis Ticket 43), die Tauri-Wrapper der zehn `game_watcher`-Commands stehen in `src-tauri/src/commands.rs` mit unveränderten Namen, Argumenten und Rückgabetypen, und die Historien-Synchronisation liest den LCU über `WatcherLcu` im Backend statt über eine Shell-Brücke. **Warum:** Die Vanguard-relevante Fläche (LCU-REST und -WebSocket, Live Client Data, Ladebildschirm-Sitzung) ist damit ohne Tauri nativ testbar und für `InProcBackend` (Ticket 44) aufrufbar, ohne dass sich ein Endpunkt, eine Methode, eine Subscription, ein Header, die TLS-Einstellung, ein Timeout oder ein Poll-Intervall ändert (20 grep-Listen vor/nach dem Umzug, Diffs leer). **Gates:** rust/win/js Exit 0; live 174 von 183, alle neun Fehlschläge stehen in der Baseline; 124 Tests aus den Modulen laufen jetzt nativ (+8 für die Fensternaht und den Event-Bus, +11 für die synchrone Senke, den Replay und den Relic-Reset), Mutationsproben an `parse_inhib_prefix`, `show_at_bounds` und der Senke (asynchroner Kanal, Replay auf dem Kanal, Tor, Reentranz) rot und zurückgestellt.
