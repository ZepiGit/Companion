# CLAUDE.md

Leitfaden für die Arbeit an diesem Repository (Claude Code, Codex und andere Coding-Agents lesen
diese Datei; `AGENTS.md` verweist hierher). Stand: Neuaufbau des Arbeitsordners am 2026-09-03 —
die Vorgeschichte steht in `docs/HISTORY.md`, getroffene Entscheidungen in `docs/DECISIONS.md`.

## Was das ist

LoL Companion: eine leichtgewichtige, Vanguard-sichere League-of-Legends-Desktop-App für Windows
(Tauri 2). **Strikt read-only gegenüber dem Spiel** — nur lokale Riot-APIs (LCU + Live Client
Data), öffentliche Stats-Seiten und optional die Riot-Web-API mit persönlichem Key. Kein
Memory-Read, keine Injection, keine Eingabe-Automation, keine Informationen, die das Spiel selbst
nicht zeigt. Diese Grenze ist nicht verhandelbar; Änderungen an `src-tauri/src/lcu_client.rs`,
`live_client.rs`, `hold_keys.rs`, `win_overlay.rs`, `game_config.rs` besonders sorgfältig prüfen.
Bekannte Spannung: `import_runes`/`import_spells` (LCU-Write) und `set_borderless_windowed`
(schreibt `game.cfg`) existieren als nutzerausgelöste Opt-ins — siehe `docs/DECISIONS.md` D-01.

**Auftragsbezogene Ausnahme vom 2026-10-10:** Michel hat für Fullscreen-Overlays
ausdrücklich „injections und änderungen“ freigegeben und Game Bar als Lösung
verworfen. Die native DirectX-Ausgabe wird zuerst ausschließlich im eigenen
Testprogramm geprüft. League-Versuche bleiben auf die autorisierten Custom Games
beschränkt; Vanguard, Signaturprüfungen und sonstige Schutzmechanismen werden
nicht umgangen oder verändert. Diese Freigabe betrifft die Overlaydarstellung,
keine zusätzlichen verborgenen Spieldaten. Siehe D-65.

Kostenlos, Open Source (MIT), keine Werbung, keine Paywall — Grundprinzip, kein Versprechen auf Zeit.

## Rust-Rewrite (Migrationszeit)

Der Produktcode wird schrittweise nach Rust überführt (Hauptfenster Dioxus, Overlay/Loadscreen egui,
Backend ohne Tauri) — Entscheidung D-71/ADR 0001; Maßnahmenplan und verbindliche Regeln:
`.scratch/rust-rewrite/spec.md`. Während der Migration laufen die Gates über `scripts/gates.sh`
(`js`, `rust`, `win`, `live`, `supply`); die Befehle oben gelten für die bestehende App weiter.

## Befehle

```powershell
# Frontend (Repo-Wurzel). Die App hat keinen Bundler-Build; Vite ist nur Dev-Server
# für Tauri devUrl und die Playwright Live Suite.
npm test                  # check:js (node --check über ui/, tools/preview/, tests/preview/) + node --test ui/tests/*.test.mjs
npm run dev               # Vite auf :5173 (= tauri.conf.json devUrl); Szenarien: /?preview=<fixture>, Panel: /dev-preview.html
npm run test:hmr          # Vite-HMR-Smoke (startet eigenen Server)
npm run test:ui           # Playwright Live Suite (chromium, workers=1) gegen Vite :5173
npm run verify            # test + test:hmr + test:ui + standalone — DAS Pflicht-Gate vor jedem Commit
npm run test:ui -- --update-snapshots   # Screenshots NUR nach beabsichtigter Layout-Änderung; danach test:ui erneut

# Backend (Cargo-Workspace an der Repo-Wurzel; Quellcode in src-tauri/src/)
cargo check
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features   # inkl. Provider-Integrationstests (Netzwerk nötig)
cargo build --release     # NICHT shippable: cfg(dev) bleibt an → WebView lädt devUrl → ERR_CONNECTION_REFUSED

# Shippable Exe (Repo-Wurzel):
npm run live:build        # = npx tauri build --no-bundle + scripts/launch-latest.ps1 -Sync → %OUT%\lol-companion.exe
```

Einzelne Tests: `node --test ui/tests/shared.test.mjs` · `cargo test <name>` an der Repo-Wurzel.

**Windows/Git-Bash-Falle:** coreutils `link` verschattet MSVC `link.exe` → check/clippy/test aus
Git Bash als `cargo +stable-x86_64-pc-windows-gnu <cmd>`; `cargo fmt` läuft mit dem MSVC-Default.
Node + npm (kein Bun). Vite 8, Playwright 1.62, jsdom 26.

CI (`.github/workflows/verify.yml`) gated Merges: `windows` (windows-latest: `npm ci`,
Playwright-Chromium, `npm run verify`, danach `cargo check --locked`, `fmt --check`,
`clippy -D warnings`, `test --all-targets --all-features`, abschließend Design-Bundle-Check) und
`supply-chain` (ubuntu: `cargo deny check`, `cargo audit`). CI-Kommandos vor dem Push exakt so
lokal ausführen.

## Verifikation — verbindliche Regeln

1. **Jede Programmänderung wird durch Testen des Builds verifiziert.** Frontend/Preview/Config:
   `npm run verify`. Rust: `cargo check`, `cargo test`, `clippy -D warnings`, `fmt --check`.
2. **Die Live Suite deckt ALLE Pages ab** (Hauptfenster-Tabs, Overlay, Loadscreen). Layout-Änderungen
   ⇒ Tests, `MAIN_TABS` und `tests/preview/interaction-manifest.js` ERWEITERN, nie kappen. Jedes
   interaktive Element muss im Manifest klassifiziert sein (Contract-Test scannt `/?preview=dashboard`).
3. **Snapshots** bewusst regenerieren und Stabilität per zweitem Lauf belegen.
4. **Simulation nur im Test**: der Mock-Client (`Zeptarus#EUW`, `tools/preview/fixtures.js` +
   `mock-bootstrap.js`) existiert ausschließlich für Vite/Playwright — niemals im Produktbetrieb.
5. **Richtige Instanz testen** (`PLAYWRIGHT_BASE_URL`/`VITE_PORT`), nie gegen einen alten Release.
6. **Kein Fix auf Verdacht**: Befunde ohne Live-Beleg bleiben Beobachtung (siehe DECISIONS D-46).
7. **Ein Strang:** Arbeit landet am Ende auf `main`; keine liegengebliebenen Branches. Nichts wird
   gepusht, ohne dass Michel es freigibt.
8. Nach jeder Änderung `CHANGELOG.md` pflegen (Build-Nummer, Was/Warum, Gates). Neue Events/Commands
   in `README.md` nachziehen (Tabellen dort sind die Nutzer-Doku; `invoke_handler!` in `main.rs`
   ist die Source of Truth).

## Architektur

**Rust-Backend (`src-tauri/src/`), Vanilla-JS-Frontend (`ui/`), kein Frontend-Build.** Die UI ist
reines HTML/CSS/JS, das der Tauri-WebView direkt lädt (`frontendDist: "../ui"`,
`devUrl: http://127.0.0.1:5173`). Kein React, kein Bundler, keine Transpilation — Syntax muss
Node-kompatibel sein (`check:js` ist buchstäblich `node --check`).

### Backend → Frontend: Events, kein Polling

Das Backend pusht Zustand per Tauri-Events (`app.emit(...)`), das Frontend lauscht. Events: `status`,
`summoner`, `gameflow`, `champ-select`, `locale`, `live` (1-s-Poll der Live Client Data API, Port
2999), `loading-screen`, `move-mode`, `overlay-hint`, `overlay-control`, `global-key`,
`mayhem-tiers`, `augment-selection`, `jungle-tracker`, `relic-timers`, `augment-picks`,
`match-history`, `app-storage-changed`. Payloads: Tabelle in `README.md`. Meist fließt die
benötigte Information schon durch ein bestehendes Event — vor einem neuen Event dort nachsehen.

Frontend-ausgelöste Arbeit läuft über `#[tauri::command]`-Funktionen, registriert im
`invoke_handler!` in `main.rs`. Neuer Command ⇒ dort registrieren UND README-Tabelle ergänzen.

### Zustand — drei bewusst getrennte Schichten

1. **`state::AppState`** — Laufzeitzustand im Speicher, ein `Mutex`/`Atomic` pro Feld. Nicht zu
   einem `Mutex<Inner>` zusammenlegen (Modul-Doc in `state.rs`): enge Lock-Scopes, keine neue
   Deadlock-Fläche. Locks kurz halten, nie über `.await`. Kein `.lock().unwrap()` —
   `lock_recover()/read_recover()/write_recover()` aus `lock_ext.rs`. `app.emit` nie unter
   gehaltenem Lock (Snapshot klonen, dann emitten).
2. **`settings::Settings`** — kleines persistiertes JSON (`settings.json` im App-Config-Dir), beim
   Start einmal in `AppState` geladen. `AppState` ist die einzige Laufzeitquelle (z. B.
   `loadscreen_on`); `settings.json`/`OverlayPos` nur Persistenzform — nie beide unabhängig
   schreiben, sonst driften sie (Kommentare in `main.rs` um `set_loadscreen_enabled`).
3. **`storage::Storage`** — versioniertes SQLite (`state.sqlite3` im App-Config-Dir) für
   Frontend-Zustand und Match-Historie. Forward-only `MIGRATIONS` in `storage.rs`: ausgelieferte
   Migration nie editieren, nur anhängen. Init per `spawn_blocking`, weil der Erstzugriff durch
   Windows Defender sonst den Tauri-Event-Loop einfriert.

### Modulkarte `src-tauri/src/`

- `game_watcher.rs` — Orchestrator: LCU-WebSocket + Live-Client-Poll; treibt die meisten Events,
  leitet `in_game`/`gameflow` ab.
- `lcu_client.rs` / `live_client.rs` — LCU-REST/WS und Live-Client-Data-Clients (die read-only-Fläche).
- `local_http.rs` — gemeinsamer reqwest-Client für alle 127.0.0.1-Riot-APIs; absichtlich ohne
  `crate::`-Abhängigkeiten (Zyklus `lcu_client ↔ loadscreen_manager`). Akzeptiert Riots
  selbstsignierte Zertifikate; offenes TODO: Root-Zertifikat pinnen.
- `game_config.rs` — findet/parst die lokale LoL-`game.cfg` (Registry, Cache, `thiserror`, `tracing`).
- `recommendations.rs` — Provider-Fetcher (op.gg, blitz.gg, deeplol.gg, probuildstats.com) und
  Normalisierung in eine Form; größtes Backend-Modul, eigene Netzwerk-Tests; Fixtures in `src/fixtures/`.
- `mobalytics_direct.rs`, `lolalytics_direct.rs` — keylose Provider (Widget-GraphQL bzw. HTML); Auswahl/Fallback in `recommendations.rs`.
- `season_archive.rs` — Saison-Endstände aller früheren Saisons aus der öffentlichen op.gg-Profilseite (Solo/Duo, Splits).
- `loadscreen_manager.rs` — session-gebundener Ladebildschirm (Generation/Revision), speist natives Fenster und Live-Tab-Ansicht.
- `match_history.rs`, `profile_parser.rs` — lokale Match-Historie (Sync/Parsing, SQLite).
- `riot_api.rs` — optionale Riot-Web-API: Key-Status, Backfill, Match-v5-Timelines (Gold-Kurve).
- `pick_advisor.rs` — Champ-Select-Pick-Advisor (eigene WR, Matchup-Heuristik, op.gg-Konsens).
- `draft_intel.rs`, `mayhem.rs`, `data_dragon.rs` — Draft-Analyse, Arena-/Mayhem-Augment-Tiers,
  Data-Dragon-ID→Name.
- `overlay_window.rs`, `win_overlay.rs`, `loadscreen_manager.rs`, `hold_keys.rs` — Always-on-top-
  Overlays + Loadscreen-Fenster inkl. Win32-Foreground-Hook (kein Fokusdiebstahl, Alt-Tab-sicher).
  `win_overlay.rs` ist reine Win32-Schicht ohne `crate::`-Referenzen — so lassen.
- `updates.rs` — GitHub-Releases-Update-Check; CI bettet `LOLCOMPANION_BUILD_NUMBER` ein.
- `settings.rs`, `state.rs`, `storage.rs`, `lock_ext.rs`, `main.rs` — siehe oben.

### Frontend `ui/`

Klassische Skripte, gemeinsamer globaler Scope, **keine ES-Module** zwischen ui-Dateien
(Begründung: DECISIONS D-26). `storage.js` ist der Bootloader: wartet `AppStorage.init()` (SQLite)
ab und lädt dann die Skriptkette aus `ENTRYPOINTS` (`main` → shared, i18n, theme, dom, probuilds,
window-chrome, tab-router, live-matchup, profile-view, main, trends · `overlay` → shared, theme,
i18n, overlay · `loadscreen` → shared, dom, loadscreen). Ladereihenfolge trägt Bedeutung
(Top-Level-`let` ist nicht gehoistet).

- `main.js` (~5k Zeilen) — Hauptfenster: Nav-Rail-Tabs Live, Champions, Builds, Profil, Einstellungen.
- `shared.js` — `LolData`: Item-DB, Builds-Modell, Gold-Logik, Meta-Loader (Hauptfenster + Overlays).
- `storage.js` — `AppStorage`, Wrapper um die `storage_*`-Commands.
- `overlay.js`/`.html` — In-Game-Gold-Overlay · `loadscreen.js`/`.html` — Loadscreen-Overlay.
- `live-matchup.js`, `trends.js`, `probuilds.js`, `profile-view.js`, `onboarding.js` — Feature-Module.
- `tokens.css` (+ `themes.css`, `variants.css`, `style.css`, `settings.css`, `profile.css`, `index.css`).
- `tab-router.js`, `dom.js`, `i18n.js`, `theme.js`, `window-chrome.js` — Infrastruktur.
- `chart.umd.js` — vendored Chart.js per `<script>`. `loading-view.js`/`.css` — Ladephase im Live-Tab; `draft.css` — Live-Draft-Board; `loadscreen.js` — natives Fenster (Konzept „Spur").
- `tauri-types.d.ts` — Typen der Commands (Doku, kein Build-Schritt).

Tests: `ui/tests/*.test.mjs` (node:test, jsdom/vm); Playwright Live Suite in `tests/preview/`
(Runtime-Contract, Tauri-Config, Interaction-Contract, WCAG/axe, Visual-Snapshots). Die UI muss
in Tauri UND als Browser-Seite unter Vite laufen — Tests decken bewusst die Browser-Fallbacks ab.

## Konventionen

- **Kommentare englisch**, erklären das *Warum* (Invarianten, Contract, Workarounds); keine Banner, keine Ticket- oder Build-Nummern.
- **DOM nur über Helfer** `el()/imgEl()/svgEl()/stateCard()` aus `ui/dom.js`; nie `innerHTML` mit
  Daten (`innerHTML = ""` nur zum Leeren). `stateCard(kind, titleKey, bodyKey, action?)` ist DAS
  Muster für Lade-/Leer-/Fehler-Zustände.
- **Semantische Zustands-Token** (`ui/tokens.css`): `--state-success|warning|danger|live|heuristic|
  stale|disabled` + `.state-chip--*`; nie Rohfarben für Zustände. Terminal ist das feste Design
  (`data-theme="terminal"` statisch im Markup, Token in `themes.css`, Regeln in `terminal.css`).
  Kontrast ≥ 4.5:1 (axe prüft es).
- **i18n**: sichtbare Strings über `data-i18n`/`I18N.t()`; neue Keys in `ui/i18n.js` mit
  `{en,de,es,ko}` (fr = Easter-Egg). Dynamische Texte in `onI18nApply()` nachziehen. `const I18N`
  ist KEIN `window.I18N` → `typeof I18N !== "undefined"` prüfen.
- **Seq-Guards**: jede async Renderkette trägt eine Sequenznummer (`recSeq`, `historySeq`, …) — nur
  die jüngste Antwort rendert.
- **Persistenz-Keys stabil**: `AppStorage`-Keys sind versioniert (`recProvider_v1`, `builds_v2`,
  `liveLayout_v1`, …) — nie umbenennen; neue Felder optional und rückwärtskompatibel.
- **Rust**: Fehler als `Result<_, String>`/`thiserror`; Init-`expect()` auf Fenster/Tray bewusst.
  Sechs Commands bleiben `Option<T>` (Frontend liest `null` als „Client getrennt", DECISIONS D-27).
- **Keine neuen Dependencies ohne Not**: Cargo hält bewusste Pins/Patches (`plist`, bundled
  SQLite); npm-devDeps minimal (kein `dependencies`-Block).
- **CSP** (`tauri.conf.json`): Bilder nur von ddragon.leagueoflegends.com, raw.communitydragon.org,
  blitz-cdn(-plain).blitz.gg.
- **jsdom-Falle**: `scrollIntoView` fehlt dort — `el.scrollIntoView?.(...)`.
- **Fenster**: Basis und Mindestgröße 1080×720 (3:2), frei skalier- und maximierbar; Layouts ab
  1080 px ohne horizontales Scrollen; Preview-Viewports mindestens 1080×720 und 1568×1029.
- **Nichts erfinden** (DECISIONS D-04): keine Timer/Werte, die die Live-Client-API nicht liefert.

## Build-Ausgabe (nach jedem lokalen Exe-Build)

Fester, git-ignorierter Live-Ordner mit dem wörtlichen Namen `%OUT%`:

```
<repo>\%OUT%\lol-companion.exe          ← immer die neueste, direkt startbar
<repo>\%OUT%\WebView2Loader.dll         ← nur falls vorhanden: aktuelle MSVC-Builds linken den Loader statisch (kein DLL-Import)
<repo>\%OUT%\LoL Companion (latest).lnk
<repo>\%OUT%\build-<nr>\                ← nummeriertes Archiv
```

Nur die Tauri-CLI erzeugt eine shippable Exe (`npm run live:build`); `cargo build --release` allein
lädt die Vite-devUrl. Die Live Suite testet den Browser-Preview, nicht die native Exe.

## Doku-Karte

| Datei | Inhalt |
|---|---|
| `README.md` | Nutzer-Doku: Features, Events-/Commands-Tabellen, Bauen, manueller Test |
| `CHANGELOG.md` | Build-Historie ab Build 200 (davor: `docs/HISTORY.md` + git log) |
| `docs/HISTORY.md` | Projekt-Chronik Juni–September 2026 inkl. Arbeitsweise |
| `docs/DECISIONS.md` | Architektur-/Produktentscheidungen (ADR-Stil) + offene Punkte |
| `docs/RESEARCH-SUMMARY.md` | Konkurrenz-/Produktrecherche, bewertete Feature-Ideen |
| `docs/DEVELOPMENT.md` | Preview-Szenarien, Ports, Test-Kommandos, Troubleshooting |
| `docs/LIVE_SUITE.md` | Architektur und Gate-Regeln der Live Suite |
| `docs/reference/`, `docs/archive/reference/` | Technische Referenzen (Overlays, Fullscreen, DirectX-Plan [verworfen], A11y-Audit, Teststrategie) |
| `docs/architecture/` | Runtime-Architekturdiagramm + UI-Architektur-Annotationen (HTML) |
| `docs/archive/handoffs/` | Rohtext der Agent-Handoffs 2026-08-14 bis 2026-09-02 |
| `docs/mockups/` | Design-Referenzbilder |
| `.design-sync/` | Token-Sync in das Claude-Design-Projekt (`build.mjs`, `NOTES.md`) |

## Arbeitsweise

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
