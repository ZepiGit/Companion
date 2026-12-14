# CLAUDE.md

Leitfaden für die Arbeit an diesem Repository (Claude Code, Codex und andere Coding-Agents lesen
diese Datei; `AGENTS.md` verweist hierher). Die Vorgeschichte steht in `docs/HISTORY.md`,
getroffene Entscheidungen in `docs/DECISIONS.md`, die Rust-Rewrite-Entscheidung in D-71/ADR 0001.

## Was das ist

LoL Companion: eine leichtgewichtige, Vanguard-sichere League-of-Legends-Desktop-App für Windows,
geschrieben in Rust (Dioxus für das Hauptfenster, egui für die nativen Overlays). **Strikt read-only
gegenüber dem Spiel** — nur lokale Riot-APIs (LCU + Live Client Data), öffentliche Stats-Seiten und
optional die Riot-Web-API mit persönlichem Key. Kein Memory-Read, keine Injection, keine
Eingabe-Automation, keine Informationen, die das Spiel selbst nicht zeigt. Diese Grenze ist nicht
verhandelbar; Änderungen an `crates/companion-backend/src/lcu_client.rs`, `live_client.rs`,
`hold_keys.rs`, `game_config.rs` und `crates/companion-win/src/win_overlay.rs` besonders sorgfältig
prüfen. Bekannte Spannung: `import_runes`/`import_spells` (LCU-Write) und
`set_borderless_windowed` (schreibt `game.cfg`) existieren als nutzerausgelöste Opt-ins — siehe
`docs/DECISIONS.md` D-01.

**Auftragsbezogene Ausnahme vom 2026-10-10:** Michel hat für Fullscreen-Overlays
ausdrücklich „injections und änderungen“ freigegeben und Game Bar als Lösung
verworfen. Die native DirectX-Ausgabe wird zuerst ausschließlich im eigenen
Testprogramm geprüft. League-Versuche bleiben auf die autorisierten Custom Games
beschränkt; Vanguard, Signaturprüfungen und sonstige Schutzmechanismen werden
nicht umgangen oder verändert. Diese Freigabe betrifft die Overlaydarstellung,
keine zusätzlichen verborgenen Spieldaten. Siehe D-65.

Kostenlos, Open Source (MIT), keine Werbung, keine Paywall — Grundprinzip, kein Versprechen auf Zeit.

## Aufbau

Sechs Crates; `companion-app` baut aus einem eigenen Workspace (eigenes `Cargo.lock`,
`.cargo/config.toml` lenkt `target/` an die Repo-Wurzel), die übrigen fünf aus dem Wurzel-Workspace.
Dieselbe Crate wird für Windows und für das Web-Ziel (wasm) gebaut — das Web-Ziel ist der Weg, den
die Preview-Suite testet.

| Crate | Inhalt |
|---|---|
| `crates/companion-core` | Die fachliche Mitte ohne I/O: Prefs (`prefs.rs`, Keys `*_v1`), i18n (`assets/i18n.json` als eingebetteter Katalog), Items/Builds/Meta-Kette, Empfehlungen, Live-Board, Overlay-Karten-Modell, Overlay-Editor/-Profile und situative Kaufalternativen, Patchnotizen- und Champions-Notizen-Modell, Haustier (Raster, A*, Bindung), Goldens |
| `crates/companion-backend` | Die Geräte- und Netznaht: LCU-REST/WS, Live-Client-Poll, Provider (op.gg, blitz.gg, deeplol.gg, probuildstats, mobalytics, lolalytics), Data Dragon, Bildcache, SQLite-Persistenz, `host.rs` (Event-Strom, Replay), `inproc.rs` (Backend im App-Prozess) |
| `crates/companion-app` | Die Dioxus-App: Fenster, Tabs (Live, Champions, Builds, Patch, Profil, Einstellungen), View-Models, Write-Queue, Push-Effekte in die Seiten (`document::eval`), Web-Mock für das Preview-Ziel |
| `crates/companion-overlay` | Der eigene Overlay-Prozess: egui, Panels, Move-Mode, Gate-Uhr, Preview-Runner, Selbsttests |
| `crates/companion-ipc` | Die Naht selbst: `CommandName`, `EventName`, Payloads, Backend-Trait — die eine Wahrheit über den Draht |
| `crates/companion-win` | Die Win32-Schicht (Fenster, Klickdurchlass) ohne `crate::`-Referenzen nach oben — so lassen |

Naht-Regeln: Command-/Event-Namen, Storage-Keys, JSON-Formen und SQLite-Migrationen sind byte-gleich
zu halten; Erweiterungen additiv. Neue Commands gehören in `companion-ipc` (Name + Args/Payload),
in die Handler von `companion-backend` und, wenn Nutzer-Doku betroffen ist, in die Tabellen von
`README.md`.

## Befehle

```bash
# Frontend/Build (Repo-Wurzel; Node, kein Bundler für die App selbst)
npm run dev               # wasm-Build (dx) + Vite auf :5173; Szenarien /?preview=<fixture>, Panel /dev-preview.html
npm run next:build        # dx-Build des Web-Ziels → dist-next/ (was die Preview-Suite ausliefert)
npm test                  # node --test: Wire-Contract, Grenzen, Live-Suite-Fixture, next-parity
npm run test:next         # Playwright-Familie "app" gegen dist-next (Port 5174, workers=1)
npm run standalone        # eine HTML-Datei mit wasm, Assets und Preview-Backend (+ --check: deterministisch)
npm run test:standalone   # Playwright-Projekt "standalone" öffnet die Datei per file://
npm run design            # Token-Sync in das Claude-Design-Projekt
npm run verify            # design + test + next:build + standalone + test:next + test:standalone — DAS Pflicht-Gate vor jedem Commit
npm run live:build        # Release-Build von App und Overlay + scripts/launch-latest.ps1 -Sync → %OUT%

# Rust (Wurzel-Workspace)
cargo check
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --workspace                      # die App-Tests laufen aus ihrem eigenen Workspace
cargo test --all-targets --all-features

# Rust (App-Crate, eigenes Workspace)
cd crates/companion-app && cargo fmt --all && cargo clippy --all-targets --all-features -- -D warnings && cargo test

# Die gesammelten Stufen (ein Kommando je Stufe, `all` für alle)
scripts/gates.sh rust     # fmt --check, clippy -D warnings und Tests beider Workspaces (Linux: kein Ziel, Root-Clippy scheitert dort)
scripts/gates.sh js       # node --check über Tooling, Preview-Specs und Skripte
scripts/gates.sh win      # clippy für das Windows-GNU-Triple, beide Workspaces
scripts/gates.sh next     # dx-Web-Build + Playwright-Familie "app" (432 Fälle)
scripts/gates.sh supply   # cargo deny check (beide Lockfiles; nur die Ziele Windows + wasm)
```

Einzelne Tests: `cargo test -p companion-core --test build <name>` ·
`cd crates/companion-app && cargo test --test theme_tokens`.

**Windows/Git-Bash-Falle:** coreutils `link` verschattet MSVC `link.exe` → check/clippy/test aus
Git Bash als `cargo +stable-x86_64-pc-windows-gnu <cmd>`; `cargo fmt` läuft mit dem MSVC-Default.
Node + npm (kein Bun). Vite 8, Playwright 1.62, Dioxus 0.7.

CI (`.github/workflows/verify.yml`) gated Merges mit vier Jobs (kein Linux-Job: Linux ist kein Ziel):
- `windows` (windows-latest): fmt, Clippy und Tests des **Wurzel-Workspace**, `npm ci` plus die
  Node-Verträge (`npm test`) und der Design-Bundle-Check — die Prüfung auf der Zielplattform,
  ohne das App-Crate (der Workflow kommentiert, warum `companion-app` dort nicht teilnimmt).
- `windows-app` (windows-latest): fmt, Clippy (`-D warnings`) und Tests des App-Crates für
  `x86_64-pc-windows-msvc` — der einzige Lauf, der `DesktopBackend` und die Desktop-Shell
  (`#[cfg(windows)]`) prüft.
- `native-smoke` (windows-latest): `npm ci`, Build der App-Exe, beide
  Overlay-Renderer, der Sprach-Selbsttest (jeweils über das `overlay`-Subkommando derselben
  ausgelieferten Exe), beide `--smoke`-Läufe, der Desktop-CDP-Smoke und der
  Upload der einen Exe.
- `supply-chain`: `cargo deny check` beider Lockfiles (`deny.toml` ist die einzige Ausnahmeliste).
Die Playwright-Familie `app` läuft **nicht** in der CI — sie ist ein lokales Gate
(`scripts/gates.sh next`, 432 Fälle); die Node-Verträge darunter (`npm test`, Sekunden)
laufen im `windows`-Job. CI-Kommandos vor dem Push exakt so lokal ausführen.

## Verifikation — verbindliche Regeln

1. **Jede Programmänderung wird durch Testen des Builds verifiziert.** Frontend/Build/Preview:
   `npm run verify`. Rust: `cargo fmt --all -- --check`, `clippy -D warnings`, `cargo test` in
   beiden Workspaces (oder `scripts/gates.sh rust`).
2. **Die Preview-Suite deckt ALLE Seiten ab** (Hauptfenster-Tabs, Overlay, Loadscreen; Familie
   `app` in `playwright.config.js`, Auswahl über `tests/preview/next-parity.json`). Neue Tabs,
   Panels oder interaktive Elemente ⇒ Tests und `tests/preview/interaction-manifest.js` ERWEITERN,
   nie kappen.
3. **Snapshots** bewusst regenerieren und Stabilität per zweitem Lauf belegen; die Linux-Baselines
   sind die Referenz, es gibt keine zweite Projektfamilie mehr.
4. **Simulation nur im Test**: die Preview-Mocks (`tools/preview/fixtures.js`,
   `mock-bootstrap.js`, `tools/standalone/backend.js`) existieren ausschließlich für Vite/Playwright
   und die eine Standalone-Datei — niemals im Produktbetrieb.
5. **Richtige Instanz testen** (`NEXT_PORT`/`NEXT_BASE_URL`), nie gegen einen alten Build.
6. **Kein Fix auf Verdacht**: Befunde ohne Live-Beleg bleiben Beobachtung (siehe DECISIONS D-46).
7. **Ein Strang:** Arbeit landet am Ende auf `main`; keine liegengebliebenen Branches. Nichts wird
   gepusht, ohne dass Michel es freigibt (Freigabe 2026-11-27 für `rewrite/p0-fundament`).
8. Nach jeder Änderung `CHANGELOG.md` pflegen (Was/Warum, Gates). Neue Commands/Events in `README.md`
   nachziehen; `crates/companion-ipc` ist die Source of Truth (`src/commands.rs`, `src/events.rs`),
   `crates/companion-ipc/tests/names.rs` prüft beide Tabellen gegen die Enums.

## Architektur

**Ein Prozess für das Hauptfenster, ein zweiter für das Overlay.** `lol-companion` startet den
Backend im selben Prozess (`companion-backend::inproc`), öffnet das rahmenlose 1080×720-Fenster,
den Tray und die Dioxus-Oberfläche; das Overlay läuft als eigener Prozess derselben Exe
(`lol-companion.exe overlay --pipe --host-pid <pid>`, Code in `companion-overlay`) daneben und wird
über eine Pipe versorgt (`crates/companion-overlay/src/backend_pipe.rs`). Schließen beendet die App;
nur `minimizeTray_v1 = "1"` legt sie in den Tray (Default aus), Beenden beendet beide. Der Overlay-Renderer ist `glow` (per-Pixel-
Alpha auf Windows), `wgpu` ist der automatische Rückfall und der Renderer der CI.

### Backend → App: Events, kein Polling

Das Backend pusht Zustand als `AppEvent`s (`companion-ipc::EventName`: `status`, `summoner`,
`gameflow`, `champ-select`, `locale`, `live`, `loading-screen`, `move-mode`, `overlay-hint`,
`overlay-control`, `global-key`, `mayhem-tiers`, `augment-selection`, `jungle-tracker`,
`relic-timers`, `augment-picks`, `match-history`, `scoreboard-geometry`, `app-storage-changed`), die App hängt je Event
einen Handler aus `companion-app/src/state.rs` daran. App-ausgelöste Arbeit läuft über
`CommandName` (Storage, Daten-Dragon-Kataloge, Bilder, Update-Check, Settings-Export/-Import und die
Overlay-Abrufe). Beide Enums stehen in `crates/companion-ipc/src/commands.rs` und `src/events.rs`; die Tabelle in
`README.md` beschreibt sie für Nutzer.

### Zustand — drei bewusst getrennte Schichten

1. **`AppState` (`companion-app/src/state.rs`)** — Laufzeitzustand als Dioxus-Signale, ein Feld je
   Belang, dazu das Speicher-Verdikt (`StorageVerdict`). Ein `Mutex<Inner>` gibt es nicht; wer ein
   Feld anlegt, legt ein Signal an. Boot füllt den `PrefStore` aus `storage_initialize` und setzt
   das Verdikt (`Initialised`/`Failed`), die erste zurückgerollte Schreibung stuft auf `MemoryOnly`.
2. **`PrefStore` (`companion-core/src/prefs.rs`)** — der synchrone Spiegel der Persistenz plus die
   Write-Queue (`companion-app/src/write_queue.rs`): ein FIFO, je Schreibung ein Ticket, Rollback
   bei Fehler. Wer das Ergebnis braucht, wartet über `store_set_tracked`/`store_set_expected` auf
   genau sein Ticket (`Result<(), WriteError>`). Kein Pfad schreibt am Queue vorbei.
3. **SQLite (`companion-backend/src/storage.rs`)** — versioniert (`state.sqlite3` im App-Config-Dir),
   forward-only `MIGRATIONS`: ausgelieferte Migration nie editieren, nur anhängen. Settings-JSON
   (`settings.json`) und Overlay-Positionen sind reine Persistenzformen, die Laufzeitquelle ist
   immer der `AppState`.

### View-Models und Push-Effekte

Jeder Tab rechnet seine Ansicht in einem View-Model aus `companion-core` (`champs_model`,
`builds_model`, `live_board`, `profile_*`, `overlay_cards`) und rendert sie als `rsx!`; Tests
prüfen das View-Model direkt und die gerenderte Seite über SSR (`crates/companion-app/tests/*_ssr.rs`).
Was die Seite nicht in Markup ausdrücken kann (Messung der echten Rechtecke, Pointer-Capture,
Fokusfallen, `prefers-reduced-motion`), läuft als Hook-Maschine über `document::eval` — die
Skripte stehen als benannte Konstanten in der jeweiligen Moduldatei (`pet.rs` `machine_script`,
`image.rs`, `remount.rs`), und die Tests pinnen ihre Entscheidungen.

### i18n

Sichtbare Texte laufen über `i18n_ctx::tr(lang, key)`; die Schlüssel stehen in
`crates/companion-core/assets/i18n.json` mit `{en,de,es,ko}` (fr ist Easter-Egg). Neue Schlüssel in
alle vier Sprachen; die SSR-Tests rendern jede Sprache und schlagen bei Rohschlüsseln im Markup fehl.

### Web-Ziel

Dieselbe Crate baut als wasm (`dx build --platform web`); `crates/companion-app/src/backend_web.rs`
liefert den Mock, der auf `tools/preview/*` zugreift. Das ist der Weg, den `npm run verify` testet —
der Desk-Build hat seine eigenen Rust-Tests und den Windows-CI-Lauf.

## Konventionen

- **Kommentare englisch**, erklären das *Warum* (Invarianten, Contract, Workarounds); keine Banner, keine Ticket- oder Build-Nummern.
- **Keine Rohfarben für Zustände**: semantische Token (`--state-success|warning|danger|live|heuristic|stale|disabled`) aus `crates/companion-app/assets/tokens.css`; Terminal ist das feste Design (`data-theme="terminal"`, `themes.css`, `terminal.css`). Kontrast ≥ 4.5:1 — die Token-Tests rechnen es, axe prüft den gerenderten Text.
- **Persistenz-Keys stabil**: `PrefKeys::*` sind versioniert (`recProvider_v1`, `builds_v2`, `liveLayout_v1`, …) — nie umbenennen; neue Felder optional und rückwärtskompatibel.
- **Goldens**: `crates/companion-core/tests/golden/` und `crates/companion-overlay/tests/*-snapshots/` sind eingefroren. Ändern nur mit beabsichtigter Verhaltensänderung, Beleg und zweitem Lauf.
- **Rust**: Fehler als `Result<_, String>`/`thiserror` nach außen; keine `unwrap()` außerhalb bewusster Init-`expect()`. `#[cfg(target_arch = "wasm32")]` für Seitencode, `desktop/` für die Windows-Shell.
- **Keine neuen Dependencies ohne Not**: bewusste Pins in `Cargo.toml`/`deny.toml`; npm-devDeps minimal.
- **Nichts erfinden** (DECISIONS D-04): keine Timer/Werte, die die Live-Client-API nicht liefert.
- **Fenster**: Basis und Mindestgröße 1080×720 (3:2), frei skalier- und maximierbar; Layouts ab 1080 px ohne horizontales Scrollen.

## Build-Ausgabe (nach jedem lokalen Release-Build)

Fester, git-ignorierter Live-Ordner mit dem wörtlichen Namen `%OUT%`:

```
<repo>\%OUT%\lol-companion.exe          ← immer die neueste, direkt startbar
<repo>\%OUT%\WebView2Loader.dll         ← nur falls vorhanden: aktuelle MSVC-Builds linken den Loader statisch
<repo>\%OUT%\LoL Companion (latest).lnk
<repo>\%OUT%\build-<nr>\                ← nummeriertes Archiv (eine Exe; Bilder und Schriften sind eingebettet)
```

Eine ausgelieferte Exe: der Overlay-Prozess ist dieselbe Binärdatei mit dem
`overlay`-Subkommando (früh in `main.rs`, vor Single-Instance/Backend/Dioxus);
die CLI dazu lebt in `companion-overlay::cli`. `npm run live:build` baut den
App-Crate als Release und synct nach `%OUT%`. Der Installer entsteht
separat über `dx bundle` aus `crates/companion-app` (NSIS, `Dioxus.toml`); die Version hat genau eine
Quelle: `version` in `crates/companion-app/Cargo.toml`.

## Doku-Karte

| Datei | Inhalt |
|---|---|
| `README.md` | Nutzer-Doku: Features, Events-/Commands-Tabellen, Bauen, manueller Test |
| `CHANGELOG.md` | Build-Historie ab Build 200 (davor: `docs/HISTORY.md` + git log) |
| `docs/HISTORY.md` | Projekt-Chronik Juni–September 2026 inkl. Arbeitsweise |
| `docs/DECISIONS.md` | Architektur-/Produktentscheidungen (ADR-Stil) + offene Punkte |
| `docs/RESEARCH-SUMMARY.md` | Konkurrenz-/Produktrecherche, bewertete Feature-Ideen |
| `docs/DEVELOPMENT.md` | Dev-Server, Preview-Szenarien, Ports, Test-Kommandos, Troubleshooting |
| `docs/LIVE_SUITE.md` | Architektur und Gate-Regeln der Preview-Suite |
| `docs/APP_TESTS.md` | Zuordnung aller 680 alten Node-Fälle auf ihre heutigen Tests |
| `docs/OVERLAY_TESTS.md` | Zuordnung der alten Overlay-Fälle und der Szenario-Snapshots |
| `docs/mapping/` | Die Zuordnungszeilen je Quelldatei (Rohmaterial zu `APP_TESTS.md`) |
| `docs/reference/`, `docs/archive/reference/` | Technische Referenzen (Overlays, Fullscreen, DirectX-Plan [verworfen], A11y-Audit, Teststrategie) |
| `docs/architecture/` | Runtime-Architekturdiagramm + UI-Architektur-Annotationen (HTML) |
| `docs/mockups/` | Design-Referenzbilder |
| `.design-sync/` | Token-Sync in das Claude-Design-Projekt (`build.mjs`, `NOTES.md`) |

## Arbeitsweise

**Offene Prüfung (2026-12-14):** `opt-level = 3` für die Exe und das optimierte Backend in
Dev-/Test-Builds sind nur unter Linux gemessen. Wer unter Windows arbeitet, prüft sie nach
`.scratch/perf-10x/issues/01-verify-release-profile-and-test-opt.md` und nimmt sie zurück, wenn
sie nicht halten.

Seit 2026-09-03 arbeitet ein Agent allein in diesem Ordner. Es gibt keine allgemeine
Handoff-Pflicht. Aussagekräftige Commits und ein `CHANGELOG.md`-Eintrag je Build bleiben
die Arbeitsdokumentation. Die Engineering-Skills verwalten offene Arbeit als lokale
Markdown-Tickets gemäß `docs/agents/issue-tracker.md`; Claims erfolgen nur in Workflows,
die sie ausdrücklich verlangen. Bestehende Architekturentscheidungen und offene Punkte
in `docs/DECISIONS.md` bleiben relevant; neue Domain-ADRs folgen `docs/agents/domain.md`.

## Agent skills

### Issue tracker

Issues und Specs werden lokal unter `.scratch/<feature>/` verwaltet. See `docs/agents/issue-tracker.md`.

### Triage labels

Die fünf Standardrollen werden unverändert als Ticket-Status verwendet. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` und `docs/adr/` an der Repo-Wurzel; bestehende Entscheidungen in `docs/DECISIONS.md` mitlesen. See `docs/agents/domain.md`.
