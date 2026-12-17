# LoL Companion — Projekt-Chronik Juni bis September 2026

Stand: 2026-09-03. Quellen: `git log` (547 Commits, 2026-06-11 bis 2026-09-02), `git tag`,
`CHANGELOG.md`, `docs/agent-handoffs/` (56 Handoffs), `docs/SESSION_SUMMARY*.md`, `docs/FINAL_*.md`,
`docs/PHASE1_SWARM_FINAL_REPORT.md`, `docs/AUDIT-2026-07.md`, `REVIEW.md`, `.agents/*`. Genannt
werden Meilensteine, nicht jeder Commit. Commit-Verteilung: Juni 61, Juli 54, August 390, September 42.

## Phasenüberblick

| Phase | Zeitraum | Kern | Builds/Tags |
|---|---|---|---|
| 0 Spike und Overlay-Kern | 2026-06-11 – 06-16 | Tauri-2-App, Gold-Overlay, Builds, Empfehlungen, Loadscreen, i18n, Themes, Overlay-Wellen 1–3 | rollendes `latest` |
| 1 Audit und Härtung | 2026-07-08 – 07-11 | Audit-Roadmap mit 4 Fix-Wellen, Profil-Tab, Update-Check, Vollbild-Overlay per Foreground-Hook, immutable Releases | v0.1.0-build.64 – 75 |
| 2 Konzept-Prototypen | 2026-07-20 | Dashboard mit Drag & Drop, Blitz-2.0-Tabs mit Mock-Daten, Retro-Futurism-Redesign (revertiert) | build.76 – 86 |
| 3 Refactoring, SQLite, Multi-Agent-Start | 2026-08-01 – 08-02 | AppState, Modulschnitt, SQLite, Full-Project-Review, 10 parallele Agenten-Slices, Konvergenz zu v0.2.0 | build.87 – 139 |
| 4 Swarm, Quick Wins, Tech-Debt-Audit | 2026-08-05 – 08-07 | 7-Agenten-Swarm, Quick Wins 8/8, WCAG-Runde, Fullscreen-Backend (`game_config.rs`), Accessibility-/Debt-Audit | build.147 – 162 |
| 5 Live Suite und Konvergenz | 2026-08-12 – 08-15 | Browser-Preview-QA-Loop, Live Suite als Gate, 8-Bereiche-UI-Overhaul, Integration aller Agent-Branches, Recherche-Wissensbasis, R1/W3, CI-Gate | build.175 – 179 |
| 6 Design-Ports und Profil v2 | 2026-08-17 – 08-27 | Error-Watcher, Improvement-Run, freies Fenster, Blitz-Stil-Runen, OpenDesign-/Claude-Design-Ports, Profil v2, Sammlung | build.190 – 196 |
| 7 Redesign 2026 und Roadmap-Phasen 1–5 | 2026-08-28 – 09-01 | Nav-Rail-Shell, 52-Punkt-Audit, Fidelity-Polish, Stale-Cache, Riot-API, Mayhem-Live-Tiers, Pick-Advisor, Settings-Export/Onboarding, Fleet-Härtung | lokale Builds 200 – 206 |
| 8 Draft-Board, Parse.bot, EL-Weather | 2026-09-02 | Draft-Board, optionale Parse.bot-Quellen, Theme „EL Weather" + Variante „Terminal", CI-Live-Suite-Fixes | lokal 208 – 211, Tags build.220/221 |

## Juni 2026 — Spike und Overlay-Kern

Am 2026-06-11 entsteht das Repo als „Vanguard-safe LoL companion (Tauri 2)" mit Tray, konfigurierbarer
Overlay-Position und Builds pro Champion. Innerhalb von fünf Tagen folgen: Item-Set-JSON-Import,
Komponenten-Tracking mit Backport-Planung, verschiebbares Overlay mit Deckkraft, manuelles Kaufziel
als Ersatz für die nicht lesbare Shop-Auswahl, Build-Empfehlungen von op.gg/blitz/lolalytics/deeplol,
Tab-Layout nach op.gg/Blitz-Vorbild, Loadingscreen-Overlay mit Beschwörer-Stats, ProBuilds
(probuildstats.com), Ranked-Solo/Duo-Fokus mit Rang-Filter, Windows-CI mit rollendem `latest`-Release,
Favoriten-System, Mayhem-Tier-Overlay, vollständiges i18n (EN/DE/FR/KO/ES), fünf Themes inkl. OLED.
Das `BLITZ-2.0-CONCEPT.md` (2026-06-13) legt fest, dass alles in derselben App wächst. Am 2026-06-16
kommen die In-Game-Overlay-Wellen 1–3 (Objektiv-/Death-Timer, Skill-Order, Item-Wert-Differenz) samt
Machbarkeits-Review `INGAME_OVERLAYS.md`; die Augment-Overlays werden in getrennte Mayhem-/Arena-Pools
umgebaut. PRs #1 und #2 werden über `claude/`-Branches gemerged.

## Juli 2026 — Audit, Profil, Vollbild

2026-07-08: `docs/AUDIT-2026-07.md` liefert eine vollständige Bug- und Improvement-Roadmap; vier
Fix-Wellen folgen am selben Tag (Backend-Panics in Provider-Parsern, Frontend-Guards, CSP, README,
konsolidierter Item-Renderer, Offline-Fixture-Tests). Dazu Profil-Übersicht mit Account-Erkennung,
Profil-Recap und der GitHub-Release-Update-Check (PR #3, #4). 2026-07-09: Design-Overhaul
„Esports-Instrument", Event-Deduplizierung, adaptives Idle-Backoff, versionierte statt rollende
Releases (erster Tag `v0.1.0-build.64`), und die Vollbild-Lösung per `SetWinEventHook` plus
Vollbild-Erkennung mit Hinweis-Badge (PR #8). 2026-07-10/11: Multi-Monitor, echter Spielstart,
Profil-Tab statt Popup mit Match-Detail-Tiefe und Rangverlauf, Settings-Sub-Tabs, Beschwörer-Suche,
Champions-Tab mit Autocomplete, lolalytics entfernt, Overlay-Panels einzeln verschiebbar mit
Hold-to-Show (Tab). Draft Intelligence (Team-Traits, Matchups, Trinket/Wards, 18-Level-Plan,
Game Prediction) wird am 2026-07-11 entwickelt, aber erst am 2026-08-01 gemerged.
2026-07-20: Dashboard mit 2D-Drag&Drop, Blitz-2.0-Prototyp-Tabs (Tier Lists, ARAM Mayhem Hub, Quick
Compare, Focus Mode, Deep-Dive-Drawer) mit Mock-Daten; ein „Retro-Futurism"-Redesign wird noch am
selben Tag revertiert.

## August 2026 — Multi-Agent-Betrieb

### 01.–02.08.: Refactoring, SQLite, Review, Konvergenz zu v0.2.0
Am 2026-08-01 laufen mehrere Stränge parallel: tokens.css-Regression behoben, Cleanup-PR #10,
`feat(storage): migrate persisted state to SQLite` mit anschließenden Fixes für die
Initialisierungs-Race (AV-Scan, 30 s Timeout, Hintergrund-Thread, Startbildschirm), Match-Historie
in `state.sqlite3` mit Auto-Sync, Profil-Metriken, Refactoring Schritt 1 (`AppState`) und Schritt 2
Teil 1 (drei Blattmodule) mit `REFACTOR-ENTSCHEIDUNGEN.md`/`UEBERGABE-REFACTORING.md`,
Compare-Seite mit Mock-Daten, fünf Design-Varianten, `REVIEW.md` (Full-Project-Review: 10 Blocker,
u. a. build-blinder Updater, Startereignis-Race, Runen-Import ohne Fehlerprüfung, Mock-Compare,
Release ohne CI-Gate). Rund 30 Tags `v0.1.0-build.87` bis `.120` fallen auf diesen einen Tag.
Am 2026-08-02 arbeiten Claude (Integrator/Reviewer/Worker), Codex (Sol/Luna/Terra), Kimi K3 und
Antigravity in getrennten Worktrees; zehn „Slices" werden integriert (Customize-Drawer, Compare mit
Live-Lane-Erkennung, Settings-IA mit Item-Hotkeys und Portrait-Fenster, lokaler Multi-Account-Viewer,
Tier-Listen-Icon-Reihen mit Per-Champion-Mayhem-Augments, Champion Trends via op.gg, A11y-Fixes,
Portrait-Fenster auf 1080p). Drei Last30Days-Recherche-Lanes und `COMPETITOR_FEATURE_ANALYSIS.md`
entstehen. Vier Review-Swarms (A–D) liefern Completion-Audit, Regressions-, A11y- und
Integrationssequenz-Berichte; `release: v0.2.0 — first converged multi-agent version`
(`v0.2.0-build.131`). Kimi-Loop liefert Vertragstests Backend↔Frontend. 2026-08-03: `CLAUDE.md`.

### 05.–07.08.: Swarm-Setup, Quick Wins, Audits
2026-08-05 (drei Session-Summaries, FINAL_STATUS, PHASE1_SWARM_FINAL_REPORT): 7-Agenten-Swarm
konfiguriert (Fable 5, Opus 5, Sonnet 5, Luna, Terra, Sol, Kimi K3); Profil-TDZ-Bug (`RANK_TIERS`)
behoben (PR #19); Fullscreen-Backend `game_config.rs` mit Registry-Lookup und Borderless-Umschaltung
(PR #20); Customize-Fix (PR #21); Quick Wins 8/8 (thiserror, tracing, async I/O, Tests,
Registry, Cache, Tooltips, Fokus-Stile) und Phase 1 4/6 (WCAG-Runde, 15 Tests) als PR #22;
`TECHNICAL_DEBT_AUDIT.md`, `ACCESSIBILITY_AUDIT.md` (~65 % AA) and the earlier test strategy,
`UX_OPPORTUNITIES.md`. 2026-08-06/07: Orca-Watcher, ops/agent-vm (Mock-LCU-Server, CI-Watcher),
Stabilisierung von Profil-Historie und Customize-Drawer (PR #287, #288). Builds 147–162.

### 12.–15.08.: Live Suite, UI-Overhaul, Integration
2026-08-12/13: Live-Preview-QA-Loop (Vite + Mock-Tauri-Runtime), `LIVE_SUITE.md` macht die Suite zum
verpflichtenden Gate; Runtime-Failure-Enforcement; UI-Reparaturen (Remote-Font entfernt, Navigation
bei nativen Breiten); League-API-Engineering-Skill v2. 2026-08-14: Overlay-Resync, Timeline-Cache,
Branch-Konsolidierungs-Audit, `convergence-plan`-Handoff. 2026-08-15: 8-Bereiche-UI-Overhaul
(Nav-Modi, Live-Matchup, Overlay-Gating, Profil-Rework, Compare entfernt, Rangverlauf entfernt),
Live Suite auf das neue Design angepasst (`npm run verify` grün), 17 `merge: integrate …`-Commits
führen alle Agent-Branches auf `main` zusammen, Recherche-Wissensbasis `docs/research` +
`docs/product-research` (Claude + GLM-5 + DeepSeek), R1 (Gegner-Positionen) und W3 (Position aus
role/lane) umgesetzt, `test-live-suite`-Job gated den Build, Storage-Boot-Watchdog, GLM-5-Fixtures,
DeepSeek-Optimierungspass, Build-Ausgabe-Konvention. Builds 175–179.

### 17.–27.08.: Watcher, Improvement-Run, Design-Ports, Profil v2
2026-08-17: persistenter Error-Watcher für die Herdr-Session, Qwen-Lane mit Full-Auto-Orchestrator.
2026-08-20: Improvement-Run (semantische Zustände, Rec-Action-Row), Fix „shippbare Exe ist
`tauri build`, nicht `cargo --release`", SQLite-v5-Timeline-Reparatur. 2026-08-21: Superdesign-
Projekt, op.gg-5xx-Retry, JADE-Champion-Resolver, freies Fenster, Blitz-Profil mit LP-Historie,
Build-Detail-Redesign. 2026-08-22 (Builds 189–195): Runen-/Skill-Order-Panel im Blitz-Stil, Profil v2
aus OpenDesign (50-Spiele-Fenster, Match-Row-Runen-Preview, Detail-Board), Sammlung v2, Basisfenster
1080×720 (3:2). 2026-08-23: Release-195-Fixes (Mitspieler über `participant_id`, ältere Saisons,
Champion-Pool-Detailpanel), Build 196. 2026-08-25/26: Design-Sync-Tokens, Claude-Design-Port
(Topbar-Merge, Loadout-Split, Match-Row v2; PR #294–296). 2026-08-27: Qwen-Fixes, Merge-Regression
im Profil rückgängig. 2026-08-28: 48 Planungsdokumente in `.planning` ingestiert.

### 29.–31.08.: Redesign 2026
2026-08-29 in neun Steps: Rarity-Tokens, 72-px-Icon-Rail mit Kontextleiste, gleichbreites Live-Grid,
Einzelkarten mit Komponenten-Gold, geteilte Matchups-Karte, Modi Rift/ARAM/Mayhem/Arena,
Builds-Drag/Quick-Pick/Active-Build, Settings mit Datenquelle nur in Empfehlungen. `docs/archive/audits/AUDIT.md`
prüft 52 Spec-Punkte mit Laufzeitmessung; Phase-2-Reparaturen und Entscheidung D1 (Tiers/Mayhem in
Champions › Overview) bringen 52/52 OK plus proportionale Fenster-Skalierung; Merge 2026-08-30
(lokaler Build 200). 2026-08-31: Fidelity-Polish (Build 201), Continuous-Scroll-Champions,
ProBuilds-Toggle, zweistufiger Modus-Selektor (Build 202).

## September 2026 — Roadmap-Phasen, Fleet, letzte Multi-Agent-Tage

2026-08-31/09-01: Roadmap-Phasen 1–5 als ein Release (Build 203): WCAG-AA-Kontraste über alle
Themes, Offline-Stale-Cache, 13 Regionen; optionaler Riot-Dev-Key mit Match-V5-Backfill und
Gold-Kurve (Migration v7); champion-spezifische Mayhem-Live-Tiers; Pick-Advisor (eigene WR 40 %,
Heuristik 25 %, op.gg-Konsens 35 %); Settings-Export/Import, Erststart-Onboarding, Update-Badge.
GLM-Fleet (10 GLM-5.3-Worker + Gemini-Watcher) führt die Härtung der Phasen 2–5 durch (Riot-Key aus
Export redigiert, Riot-API-URLs repariert, Onboarding-A11y, deterministischer Pick-Advisor,
`gameDuration`-Normalisierung, 717 i18n-Keys in vier Sprachen vollständig). Build 205: 12 gemeldete
Bugs (Alt-Modi ohne Runen, ProBuilds-Retry, Runen-Tabs, Riot-Key-Karte entfernt, Mitspieler-
Backfill). Sammlung: Rarity-Ordnung. Build 206: ARAM/Arena/Mayhem-Build-Vielfalt
(`distinct_item_builds`), CI-HMR-Blocker (8.3-Kurzname `RUNNER~1`) behoben, Kontrast-Fix.
2026-09-02: Draft-Board als eine Champ-Select-Fläche im Live-Tab (Build 208), Parse.bot-Quellen
(dpm.lol, Mobalytics, League of Graphs), CI-Timeouts und Snapshot-Determinismus, Theme „EL Weather"
mit Variante „Terminal" (Build 209), Polish (210), Runen-Entstapelung (211). Letzter Commit:
„chore: claim asset integration audit"; der Arbeitsbaum enthält dazu 34 uncommittete Änderungen
(Rust-Module, UI, Preview-Tests, Snapshots) plus drei neue Dateien.

## Builds 200–211 (CHANGELOG, lokale Produktions-Exes via `npm run live:build`)

| Build | Datum | Inhalt |
|---|---|---|
| 200 | 08-30 | Redesign 2026: Nav-Rail-Shell, Live-Board 2 Spalten/6 Karten, Settings-4er-IA, Builds-Split |
| 201 | 08-31 | Fidelity-Polish: Champ-View-Default, Header-Aktionen, Tier-Tabelle 9 Zeilen, Build-Live-Button, 2. Rune-Page, CDN-Image-Route |
| 202 | 08-31 | Champs Continuous-Scroll mit Sprungankern, ProBuilds 6/15-Toggle, zweistufiger Modus-Selektor, Dropdown-Stacking-Fix, ARAM-Runen |
| 203 | 09-01 | Roadmap-Phasen 1–5 (Stabilität, Riot-API, Mayhem-Live-Tiers, Pick-Advisor, Distribution) + Härtung der Phasen 2–5 |
| 205 | 09-01 | 12 Bugs: Modus-Empfehlungen, Alt-Modi ohne Runen/ProBuilds/Matchups, Runen-Tabs, ProBuilds-Retry, Settings-Bereinigung, Mitspieler-Backfill |
| 206 | 09-01 | ARAM/Arena-Build-Vielfalt, CI-Live-Suite-Blocker, Kontrast `--accent2-strong` |
| 208 | 09-02 | Draft-Board, Lane-Gegner-Winrate aus voller Lane-Liste, Lobby-Scout i18n; Parse.bot-Datenquellen, Empfehlungs-Cache 24 h |
| 209 | 09-02 | Theme „EL Weather" + Variante „Terminal" (reversibel, Default bleibt `pro`) |
| 210 | 09-02 | EL-Weather-Polish: eine Rune-Page im DOM, OLED-Schwarz, JetBrains Mono, CLI-Chrom |
| 211 | 09-02 | Champions-Runen im Terminal-Look entstapelt, CLI-Banner entfernt |

Builds 204 und 207 fehlen im CHANGELOG (Nummern wurden nachträglich auf die tatsächlich gebauten
korrigiert). Parallel existieren CI-Tags `v0.2.0-build.220`/`.221` (2026-09-02) mit eigener
Nummerierung (`github.run_number`); die Zuordnung lokaler Build-Nummern zu CI-Tags ist unklar.

## Handoffs als Meilenstein-Liste (`docs/agent-handoffs/`)

08-01 full-project-review · 08-02 (27 Dateien) ca37180-retrospective, champion-trends, compare-live-lane,
compare-tab-bug-review, completion-audit, core-uncommitted-changes, fix-compare-loldata,
fix-portrait-window, fix-theme-tokens, fix-tier-a11y, full-test-suite-verification,
gamewatcher-loadscreen-review, integration-lane-matrix, last30days (3 Lanes), local-multi-account-
viewer, product-feature-analysis, settings-hotkeys-window, settings-preview-assets,
storage-lcu-review, swarm-a/b/c/d, tier-list-mayhem, ui-polish-live-search · 08-05 ux-opportunities ·
08-12 live-preview-autonomous-qa · 08-14 convergence-plan, ui-overhaul-8areas · 08-15 deepseek-
behavior-preserving-optimization, glm5-livesuite-hardening, lolcompanion-research,
worker-pairing-setup · 08-16/17 error-watcher (+false-positive-fix) · 08-20 improvement-run ·
08-21 free-resize-profile-blitz-build-detail, runtime-bugfixes, superdesign-lolcompanion-project ·
08-22 opendesign-endstand-port · 08-23 release-195-profile-fixes · 08-25 design-sync-tokens-refresh ·
08-26 claude-design-port · 08-30 redesign-2026-audit-repair · 09-01 12-bugfixes, aram-arena-build-
variants, aram-mayhem-build-variants, collection-rarity-order, phase-2-5-hardening · 09-02 draft-board,
elweather-terminal, parsebot-sources · Unterordner `kimi-loop/`.

## Arbeitsweise bis 2026-09-02

Vom 2026-06-11 bis 2026-09-02 wurde das Projekt fast ausschließlich von KI-Agenten bearbeitet, ab
2026-08-02 von vielen parallel: Claude (Integrator, Reviewer, Worker), Codex-Sitzungen in den Rollen
Sol/Luna/Terra, Kimi K3 (`pi`), Antigravity (Design/QA), GLM-5 und DeepSeek V4 Flash (omp),
Qwen Coder/Reviewer mit deterministischem Bash-Orchestrator, zeitweise ein Watcher (Orca, Error-
Watcher, Gemini). Terminal-Arbeitsbereich war Herdr; jeder Worker hatte einen eigenen Worktree und
`agent/*`-Branch, Aufgaben wurden in `.agents/TASKS.md` beansprucht, Ergebnisse als Handoff
dokumentiert, Merges von einem Integrator nach Evidence-Gate durchgeführt. Ab 2026-09-01 lief
zusätzlich die GLM-Fleet (10 Worker, Dispatch-Template mit dateidisjunkten Scopes, Watcher-
Supervisor). Kennzeichen dieser Phase: hohe Commit-Dichte (390 Commits im August, davon viele
`chore: claim`-, `docs(board)`- und Graphify-Commits), Doppelimplementierungen und
Integrationskollisionen (Review-Findings F-7, F-8, F-11, H-7), umfangreiche Prozess-Dokumentation in
`.agents/` und `docs/`. Die Autorenzeile im Git zeigt 491 Commits unter `ZepiGit`, 33 unter
`Claude`, 23 unter `Michel`.

Ab 2026-09-03 wird das Projekt von einem einzelnen Agenten aus einem neuen Ordner weitergeführt;
die Koordinationsdokumente für den Multi-Agent-Betrieb verlieren damit ihre Funktion, die
inhaltlichen Entscheidungen sind in `DECISIONS.md` und `RESEARCH-SUMMARY.md` zusammengefasst.
