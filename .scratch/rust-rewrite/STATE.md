# STATE — Rust-Rewrite

Stand: 2026-11-11 · Branch: `rewrite/p0-fundament` (gestapelt auf `chore/ci-supply-chain-gates`, PR #3, CI grün, offen)

## Vorgaben von Michel

- Umsetzung durch `worker-glm`-Subagenten (GLM-5.3-Flash, effort max); ist GLM nicht erreichbar, Fallback claude-sonnet-5-5 (high). Reviews durch gpt-6.1-sol, Fallback grok-4.7-fast. Die Hauptsitzung orchestriert und committet für Worker ohne Git-Schreibrecht.
- Kein Push. Tickets enden bei lokalen Gates und Commit.
- Overlay als eigener Prozess. Volle Parität, nichts entfällt.

## Entscheidungspunkte

| Nr | Frage | Entschieden durch | Ergebnis |
|---|---|---|---|
| D1 | Laufen die Backend-Tests (`src-tauri`) lokal, etwa unter wine? | Ticket 02 | nein — Lib-Tests 133/0/0 unter wine, Bin-Target scheitert an fehlender WebView2Loader.dll (c0000135). Folge: Tickets 40–44 vor Phase 2, Ticket 07 nach Ticket 40. |
| D2 | egui-Renderer: wgpu oder glow | Ticket 08 + Windows-CI | offen |
| D4 | `cargo check --workspace` nativ auf Linux bricht in `windows-future` 0.2.1 (`IMarshal` fehlt), ausgelöst durch `windows` 0.61.3 neben `windows` 0.62.2 aus dem egui-Lock (Ticket 08). Betrifft nur `lol-companion`, die neutralen Crates bauen. Die Gates prüfen das Windows-Target und sind grün. | offen, vor Ticket 04 zu klären | offen |
| D3 | `companion-app` im selben Workspace wie `src-tauri` (wry/tao-Konflikt)? | Ticket 09 | nein — webkit2gtk-sys `links`-Konflikt degradiert tauri auf 2.9.5, tauri-runtime-wry 2.9.3 kompiliert nicht gegen wry 0.53.5. `companion-app` ist aus dem Workspace excluded und hat ein eigenes Lockfile (`rewrite/t09`, `3134e48`). |

Fällt D1 negativ aus, zieht der Orchestrator Phase 4 (Tickets 40–44) vor Phase 2, damit das Backend
nativ auf Linux testbar wird, bevor Ticket 21 es ändert. Ticket 07 wartet dann auf Ticket 40.

## Nachträge zum Plan

| Ticket | Grund | Blocked by |
|---|---|---|
| 67 Item-DB-Frische über die Host-Naht | Review-Befunde aus Ticket 28 (Patch-Fallback, dauerhaft gecachte leere Evidenz), betreffen Overlay und App-Datenlayer | 28, 47 |
| 68 Overlay-Gate-Uhr | `received_at` in Unix-ms gegen egui-Zeit: unter Windows ist kein gegatetes Panel frisch (Fund aus Ticket 38) | 28 |
| 70 Overlay-Schriften einbetten | `install_fonts` liest JetBrains Mono zur Laufzeit vom Quellbaum-Pfad; im ausgelieferten Binary fehlt die Schrift (Fund aus Ticket 30) | 29, 30, 31, 32 |
| 71 Overlay-Theme wie im Overlay-Dokument | `ui/overlay.html` trägt kein `data-theme`, der Terminal-Block greift dort nicht; `Theme` übernimmt seit Ticket 26 Terminal-Werte (Fund bei der Integration von 31, mit Playwright gemessen) | 29, 30, 31, 32 |
| 72 Runen-Bäume über die Host-Naht | `parse_meta` flacht `runesReforged.json` ab, der App-Katalog kennt keine Bäume; volles Runen-Board der Match-Details (Review-Befund 6 aus Ticket 58) und der Champion-Seite (Ticket 52) brauchen sie | 58 (52 wartet auf 72) |
| 69 Move-Mode zeigt Panelinhalt | Shell zeichnet im Move-Mode Rahmen statt Inhalt für alle Panels (Review-Befund aus Ticket 29, Shell-Thema) | 29, 30, 31, 32 |

Ticket 58 trägt seit dem Review von Ticket 57 zusätzlich Schritt 5 (Recap-Quellenregel, Performance-Diagramm, Fremdprofil-Liste). Ticket 63 legt die Produktversion auf eine Quelle fest (`crates/companion-app/Cargo.toml`, 0.2.0 seit Ticket 48).

## Fortschritt

| Ticket | Status | Commit | Notiz |
|---|---|---|---|
| 01 VM-Umgebung + Gates | resolved | `25e1064` | gcc 13.3, mingw-w64, Playwright; `rust`, `win` (1 min 55 s), `js` (709/709), `supply` grün. Vom Orchestrator nachgeprüft. |
| 02 Baseline + D1 | resolved | `e739563` | `backend-tests-lokal: nein` — Lib-Tests unter wine 133/0/0, Bin-Target stirbt an fehlender `WebView2Loader.dll` (c0000135). Live Suite flaky, drei settings-previews-Tests in beiden vollen Läufen rot (Timeout 30 s). |
| 03 Cargo-Workspace | resolved | `0db370c` | Lockfile/deny/Toolchain an der Wurzel, Renames 100 %. Gates vom Orchestrator nachgeprüft: rust, win, supply, js (709/709) je Exit 0. Mutationsprobe offline belegt. |
| 05 ADR, D-71, Glossar | resolved | `be3466f` | ADR 0001, D-71, GLOSSARY.md, Doku-Drift mit grep-Belegen. Gate `js` 709/709. Merge konfliktfrei (`5435adc`). |
| 06 Update-URL + Float-Sortierung | resolved | `502e764` | Branch `rewrite/t06`, Merge steht aus. Cross-Clippy grün; Tests im Bin-Target, offen bis Push. Achte `partial_cmp`-Stelle (Tier-Sortierung) mitgezogen. |
| 10 Orakel + companion-core | resolved | `9bdf0a8` | 12 Golden-Fälle, 41 Szenario-Fixtures. Gates rust/win/js grün, Mutationsprobe beidseitig. |
| 20 companion-ipc | resolved | `29020f2` | 18 Events, 59 Commands, trait Backend. Gates rust/win/wasm grün, 13 Tests. Merge konfliktfrei, Lock nur um den Crate-Eintrag gewachsen. |
| 08 egui-Overlay-Spike | resolved | `c2b3d1d` | kittest-Smoke nativ grün, Windows-Binary linkt. `--selftest` offen bis Push (entscheidet D2). Merge-Konflikt in Cargo.toml/gates.sh/Cargo.lock vom Orchestrator aufgelöst (beide Mitglieder behalten), `rust`-Gate danach grün. |
| 09 Dioxus-Shell-Spike | resolved | `68d3e72` | `companion-app` excluded (D3), eigenes Lockfile, dx 0.7.10. Gates rust/win/next/js grün. |
| 23 Named-Pipe | resolved | `3d90cea` | Benutzergebundene Pipe; Nachbesserung: `accept` wartet nach fehlgeschlagenem `connect` weiter, PID-Test verlangt `ClosedDuringHandshake`. Cross-Clippy grün. |
| 24 Overlay-Host | resolved | `27e60f0` | Host spiegelt Anker über `serve_with_windows` als echte `Window`-Nachricht (Nachbesserung); 8 Protokoll-Tests grün. |
| 26 Overlay-Shell | resolved | `4fb73d5` | Store, Gate, Theme, Pipe-Backend. 15 Gate-, 9 Store-Tests, 1 Snapshot grün. |
| 04 CI-Ausbau | resolved | `c58f0cc` | `linux-core` und `native-smoke` in verify.yml, companion-app aus seinem eigenen Verzeichnis gebaut. Offen bis Push: erste CI-Läufe. |
| 25 Statische Daten | resolved | `260763d` | Locale-Kette, Versions-TTL/Backoff ab Fehlzeitpunkt, Retry-After via max(), In-Flight-Merge; zwei sol-Review-Runden (erste CHANGES_REQUIRED, zweite APPROVED). 13 Tests, rust/win grün. |
| 46 Dioxus-Shell | resolved | `cad25b5` | Shell, Router, Topbar, WebMockBackend, Paritäts-Manifest. Vier Review-Runden: Titelselektion exakt (empirisch verifizierte Titelzeile), Formfeld-Ausnahme mit nativer Eingabewirkung, Höhenkette gebunden. 9 Specs im next-Gate, 720 js-Tests. |
| 40 Backend-Gerüst | resolved | `7cf13f8` | state/settings/storage/lock_ext nach companion-backend; EventBus mit ReemitFilter (Identität statt Thread-local), ein geordneter Storage-Auslieferungsweg, `spawn_forwarder` mit Startgrenzen-Orakel. Vier sol-Review-Runden. 62 Backend-Tests. |
| 27 Overlay-Fenster | resolved | `2e8847c` | Window-Nachrichten per Win32, Move-Mode mit FIFO-Schreibkette, Hold-Gating; Host auf `serve_with_windows` umgestellt (die Ticket-24-Verpackung als move-mode-Event ist weg). Drei sol-Review-Runden. Offen bis Push: erweiterter `--selftest`, Hello-HWNDs (an Ticket 38 übergeben). |
| 43 Tracker + Win32-Schicht | resolved | `564e5d6` | `companion-win`, Tracker/Vision/Config/Bridge im Backend, `OverlayWindows` (Webview/Native), Spiegel entfernt. Zwei sol-Review-Runden (Vollbild-Hinweis ohne HWND, Zustandsübergabe beim Wechsel). **Review durch Michel nötig** (Vanguard). Offen bis Push: Windows-Laufzeit (Hook, Fensterreihenfolge, nativer Wechsel), Z-Order-Signal braucht Hello-HWNDs. |
| 29 Skill-Panel | resolved | `5236b84` | `companion_core::overlay::skills` (103 Golden), Katalog mit unabhängigen Ladern `ItemLoad`/`MetaLoad`. Vier sol-Review-Runden. |
| 48 Einstellungen + Onboarding | resolved | `0614545` | `settings_model` (51 Golden), Backup mit Sequenz, Fokusfalle über `document::eval`-Brücke, Version 0.2.0. Fünf sol-Review-Runden. Merge-Konflikte mit 57 (lib/router/app) vereinigt. Zentrales next-Gate danach rot: `champ-detail.spec.js:412` (Onboarding) fängt eine abgebrochene Profil-Icon-Anfrage aus 57 — Integrationsfix läuft (`rewrite/fix-48-57`). |
| 68 Overlay-Gate-Uhr | resolved | `ac9140e` | Eine monotone Uhr (`PageClock`) für Stempel und Frame; Frische-Regel je Panel aus dem JS (`Freshness`, `Bound`, `Deadlines`), Relikt-Highwater. Vier sol-Review-Runden. Phase/Dialog/Vordergrund-Bedingungen der Augment-Badges bleiben bei Ticket 37. |
| 57 Profil-Übersicht | resolved | `aaec077` | Übersicht, Konten, Suche, Sparkline, Recap, Mitspieler; `companion_core::profile_overview` (96 Golden-Fälle). Drei sol-Review-Runden (Bild-Retry inkl. Quellenwechsel und Hero-Hintergrund, lokales Jahr ohne UTC-Zwischenstand, `wins: null`, Slug-Test). Recap-Quellenregel, Performance-Diagramm, Fremdprofil-Liste an Ticket 58 (Schritt 5) übergeben. Zentrales next-Gate nach dem Merge: 34/35, `profile.spec.js:418` (axe) lief unter Last (Load ~25) ins 30-s-Timeout, einzeln grün in 15 s — lastempfindlich, kein Defekt. Offen bis Push: Desktop-Backend (Stub), WebView2-`Intl`. |
| 42 LCU/Live-Client/Watcher ins Backend | resolved | `77f547f` | Vanguard-Umzug, grep-Listen 20/20 identisch. Drei sol-Review-Runden: asynchrone Bus-Zustellung brach Relic-Reset und Draft-Board-Reihenfolge → `publish_sync` mit synchroner Senke (Gate, Reentrancy-Check); Replay-Fehler erreichen den Command wieder. **Review durch Michel nötig** (Vanguard). Offen bis Push: Senke im `setup`, inline `app.emit`, Relic-Reset mit echtem Client unter Windows. |
| 28 Next-Buy-Panel | resolved | `f717f98` | Model in `companion_core::overlay::next_buy` (166 Golden-Fälle aus dem laufenden JS), Katalog mit Generation/Claim, Hotkeys beim Event, Teilkatalog-Retry. Fünf sol-Review-Runden. Merge-Konflikt mit 38 in app.rs/main.rs/store.rs vom Orchestrator vereinigt (`lang_of` strikt wie `I18N.getLang()`), Overlay- und Core-Tests danach grün. Befunde der Runde 5 (Patch-Fallback gilt als `Ready`; Backend cached unbrauchbare Evidenz dauerhaft) liegen an der Host-Naht aus Ticket 25 und betreffen auch den App-Datenlayer: übergeben an das neue Ticket 67. Offen bis Push: Pipe-Verdrahtung in main.rs nur per Cross-Clippy; doppelte Hotkey-Verarbeitung durch `ui/main.js:5887` bis zum Cutover. |
| 38 Loadscreen-Fenster | resolved | `cc716e2` | Zweites egui-Viewport, Spuren-Layout und Revisionsregel in companion-core (46 Golden-Fälle), Einflug als Core-Zustand ab dem logischen Render. Vier sol-Review-Runden (Reduced Motion, Selbsttest-Phasen, dauerhaftes Einflug-Ende je Generation, Renderübergänge vor dem ersten Frame); die Render-Quittung entfiel. Offen bis Push: `--selftest` mit den Loadscreen-Phasen, Transparenz/Click-through/versteckter Start unter Win32, 100 % Skalierung angenommen. Fund am Rand: das Gate vergleicht `received_at` (Unix-ms) mit egui-Zeit — eigener Bugfix nach Ticket 28. |
| 07 rusqlite 0.41 | resolved | `4a07ead` | 0.41 statt 0.39: erst 0.41 zieht `libsqlite3-sys` 0.39 (RUSTSEC-2026-0459). `cargo audit` ohne Ignore 0 Vulnerabilities. Review-Fixes vom Orchestrator: Fehlertext bei negativem `user_version` wie unter 0.32 (Test + Mutationsprobe), `deny.toml` mit vier Linux/BSD-only-unmaintained-Ignores aus eframe und Lizenz-Ausnahme für `epaint_default_fonts` — das Supply-Gate war seit Ticket 08 rot, ohne dass es lief. |
| 41 Provider ins Backend | resolved | `42b692f` | Provider, Match-Historie, Draft-Analyse samt Fixtures nach companion-backend; `Backend<'_>`/`BackendParts`, Wrapper in `src-tauri/src/commands.rs`, Trait `LcuReader` (Shell-Brücke bis Ticket 42). Zwei sol-Review-Runden: Log-Filter `companion_backend=info`, `FakeLcu`-Tests der Sync-Pfade. Offen bis Push: `default_log_filter()` im Bin-Target und `WatcherLcu` in der Windows-CI; vier früher synchrone SQLite-Commands laufen jetzt auf Tokio-Workern (Latenz unter Last möglich, kein Deadlock). |
| 30 Item-Wert-Panel | resolved | `759a377` | `companion_core::overlay::item_diff::view` (96 Golden-Fälle), Porträts aus der unabhängigen Champion-Tabelle, `AssetVersions` im Katalog auch bei Item-Fehler. Drei sol-Review-Runden; Integration mit 29 und 68 durch den Umsetzer. Neuester Manifest-Patch ohne Item-Tabelle an Ticket 67, Schrift-Einbettung an Ticket 70. Offen bis Push: Consolas unter Windows, Snapshots unter Windows, `get_image` live. |
| 50 Builds-Tab | resolved | `4c87135` | `companion_core::builds_model` (178 Golden), globale FIFO-Schreibqueue `write_queue.rs`, `companion_core::relative_time` (180 Golden), Escape-Brücke für beide Renderer, `FallbackImg` mit Retry. Mehrere sol-Review-Runden; Item-Namen der Pro-Karte aus dem Katalog als letzte Nachbesserung. Zentrale Gates rust/win/next (100/100)/js danach grün. Speicherfehler-Hinweis an Ticket 60, `recPos` an die Integration von 51. Offen bis Push: WebView2 (`window.prompt`, Drag), Desktop-Backend (Stub). |
| 44 InProc-Backend | resolved | `5a2036e` | 62/62 Commands, Tauri-gleiche Argumentbindung und Fehlertexte (`command_args.rs`), verlustfreier `subscribe()`, synchrone Lifecycle-Senke (Relikt-Reset wie Ticket 42), `shell_commands` gemeinsam mit `main.rs`. Vier sol-Review-Runden; Befund der vierten (fremdes `publish()` zwischen `gameflow` und Reset) vom Orchestrator verworfen, weil die Tauri-Shell dieselbe Verzahnung hat (Begründung im Ticket). **Review durch Michel nötig** (Startpfad Watcher/Hold-Keys). Offen bis Push: Windows-Zweige von `startup`/`shell_commands`, Poller/Observer/Bridge unter `InProcBackend`. |
| 51 Champs-Tab links | resolved | `77f0864` | `companion_core::champs_model` (635 Golden), `companion_core::meta_chain` (Sperre je Sprache, Abschluss nach gewünschter Sprache, Meta-Hälfte je Versuch), `Field<T>` für `null`-treue Payloads, Escape-Brücke, Sortierung im WebView. Sieben sol-Review-Runden. Runde 7 (Versionswechsel des Manifests zwischen überlappenden Ladungen derselben Sprache: JS-Schlüssel `version:locale`) an Ticket 67 übergeben, weil die Host-Naht von `get_static_meta` dafür den Patch auch im Fehlerfall liefern muss. Integration: Merge mit 48/57/50, `recPos` für die Builds-Schnellwahl. Offen bis Push: WebView2-Laufzeit der `document::eval`-Brücken, Desktop-Backend. |
| 31 Control-Ward-Zähler | resolved | `c657653` | `companion_core::overlay::wards` (74 Golden), Faltung jedes `live`-Ticks beim Eintreffen, Porträts/Icon unabhängig von der Item-Tabelle. Zwei sol-Review-Runden. Merge mit 32 vom Orchestrator vereinigt (app/store/panels), rust/win/js danach grün (1536 Tests). Fund bei der Integration: Overlay-Dokument ohne `data-theme` → Ticket 71 (die Umstellung von `muted` auf den Terminal-Wert in dieser Runde folgt der falschen Annahme und wird dort korrigiert). |
| 32 Overlay-Zeitachse | resolved | `18695d0` | Model in companion-core (127 + 30 Golden), Frist je Zeile aus `Panel::freshness()` (Ticket 68), gezieltes Neuzeichnen zum Evidenzablauf. Zwei sol-Review-Runden, die zweite bei der Integration mit 68 (Vertrag `fresh(None)`, `Remaining` bei Restzeit 0 abgelaufen, Grenztests je Variante). Offen bis Push: Windows-Ansicht mit JetBrains Mono. |
| fix-48-57 Rail-Icon | resolved | `508289c` | Profil-Icon der Tab-Leiste fragt erst mit bekanntem Patch an (`updateProfileChip`); behebt die abgebrochene Icon-Anfrage im Onboarding-Fall `champ-detail.spec.js:412`. Icon beim Katalog-Nachladen behalten → Ticket 67 (Punkt 5); Profilbilder ohne Quellenwechsel bei später Meta → Fix-Runde von 58. |
| 47 App-Datenlayer | resolved | `d173b98` | Item-DB und Meta über den `Backend`-Trait mit Sequenzzähler (auch für späte `Err`), Champion-Auswahl und Builds im `PrefStore`; `companion-core::assets_url` (66 Golden-Fälle) und `::sequence`. Zwei sol-Review-Runden. Verworfener Befund: eine `StateCard` für Lade-/Fehlerzustände gehört zu den Tab-Tickets 48–61, nicht zum Datenlayer. Offen bis Push: der Windows-Desktop-Build nutzt `StubBackend`, bis das Desktop-Backend (Ticket 44/62) steht. |

## Wartet auf Windows-CI (bis Michel pusht)

| Ticket | Punkt |
|---|---|
