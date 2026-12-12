# LoL Companion — Architektur- und Produktentscheidungen

Stand: 2026-11-11. D-56 bis D-59 dokumentieren den damaligen, noch nicht final
abgenommenen Arbeitsstand für lokalen Build 16; maßgeblicher Gate-Status im
CHANGELOG. D-66–D-68 und D-70 dokumentieren den aktuellen Overlay-Auftragsumfang,
keine neue native/live Abnahme; D-69 bleibt ausschließlich proposed im Ult-Plan.
D-71 dokumentiert den beschlossenen Rust-Rewrite (Details: ADR 0001 in `docs/adr/`).
Kompakte ADR-Sammlung, konsolidiert aus `docs/REFACTOR-ENTSCHEIDUNGEN.md`,
`docs/UEBERGABE-REFACTORING.md`, `docs/FULLSCREEN_OVERLAY_SOLUTION.md`,
`docs/DIRECTX_OVERLAY_IMPLEMENTATION.md`, `docs/TECHNICAL_DEBT_AUDIT.md`, `docs/archive/audits/AUDIT.md`, `REVIEW.md`,
`docs/TESTING_STRATEGY.md`, `docs/LIVE_SUITE.md`, `docs/ACCESSIBILITY_AUDIT.md`, README, CLAUDE.md,
den Agent-Handoffs ab 2026-08-14 und `.agents/TASKS.md`. Jede Entscheidung: Kontext / Entscheidung /
Grund / Datum. Wo Code und Dokument auseinanderlaufen, steht „Widerspruch".

## A. Produktgrenze

**D-01 Read-only, Vanguard-sicher (2026-06-11, bekräftigt 2026-08-15)**
Kontext: Blitz/OP.GG/Porofessor schreiben in den Client und nutzen Overlay-Injektion. Entscheidung:
nur lokale Riot-APIs (LCU, Live Client Data), öffentliche Stats-Seiten, optional die Riot-Web-API;
kein Memory-Read, keine Injection, keine Eingabe-Automation, keine erfundenen Spielinformationen.
Grund: Anti-Cheat-Risiko und Vertrauensmerkmal; PRs dagegen werden abgelehnt (CLAUDE.md, AGENTS.md,
REJECTED_IDEAS.md).
Widerspruch: Der Code enthält seit 2026-08-01 `import_runes`/`import_spells` (LCU POST/PATCH,
Button „Auto-Import Runes & Spells") und seit 2026-08-05 `set_borderless_windowed` (schreibt
`WindowMode=1` in `game.cfg`, mit Backup). Beide sind nutzerausgelöst und im README dokumentiert,
verletzen aber den Wortlaut „no writes to the game client". Der Header von
FULLSCREEN_OVERLAY_SOLUTION.md behauptet, Methode 3 (Config-Schreiben) sei „not adopted" — das ist
falsch. Eine ausdrückliche Entscheidung, ob diese beiden Schreibpfade bleiben, fehlt.

**D-02 Kostenlos, Open Source, werbefrei (2026-06-11)** — Grundprinzip laut README, „kein Versprechen
auf Zeit". Grund: Abgrenzung zu Ads/Premium der Wettbewerber.

**D-03 „Blitz 2.0" ist dieselbe App (2026-06-13)** — Neue datenlastige Tabs kommen ins bestehende
Tauri-Fenster; kein Web-Client, kein zweites Backend. Grund: ein Produkt, geteilte Tokens/Item-DB.

**D-04 Nichts erfinden (2026-06-16, wiederholt 2026-08-21, 2026-09-02)** — Kein Ult-Timer, keine
Jungle-Camp-Timer, kein Health-Relic-Timer, keine „angebotenen" Augmente, kein Mapping unbekannter
Queue-IDs; Panels blenden sich bei fehlenden Feldern aus statt Platzhalter zu zeigen. Grund: die
Live-Client-API liefert diese Daten nicht; Schätzungen als Timer wären Täuschung.

**D-05 Kein In-App-Updater (README, Build 203 / 2026-09-01)** — Nur GitHub-Releases-Check mit Badge
und Link. Grund: Signatur-/Schlüsselinfrastruktur (`tauri-plugin-updater`, minisign, `latest.json`)
lohnt erst bei größerer Nutzerzahl; als abgegrenzter Folgeauftrag vorgemerkt.

**D-06 Riot-Web-API nur optional mit persönlichem Dev-Key (2026-09-01)** — Backfill und Match-v5-
Timeline; Key bleibt lokal, wird aus dem Settings-Export redigiert, ein `replace`-Import löscht ihn
nicht. Grund: Export ist ein teilbares Backup. Unklar: Build 205 entfernte die Riot-Key-Karte aus den
Settings („Import/Backfill bleiben"); README beschreibt weiterhin die Eingabe im App-Tab.

**D-07 Datenquellen (2026-06-12 bis 2026-09-02)** — Provider op.gg, blitz.gg, deeplol.gg,
probuildstats.com; lolalytics am 2026-07-11 entfernt, u.gg/League of Graphs blocken per Cloudflare.
Parse.bot (dpm.lol/Mobalytics/LoG per Key) lief vom 2026-09-02 bis 2026-09-08 und ist ersetzt:
Mobalytics und Lolalytics laufen seither keyless (D-50), Lolalytics ist damit wieder Provider.
op.gg-Parse-Scraper für Builds bewusst nicht gebaut: liefert Namen statt IDs. Provider-Nennungen
nur noch als Herkunftsangabe an den Daten, nie als Auswahl (D-50).

**D-08 Modi als eigene Zustände (2026-08-29 bis 2026-09-01; teilweise abgelöst 2026-09-23)** —
Rift/ARAM/Mayhem/Arena bleiben eigene Moduswerte. **D-56 ersetzt** die früheren
Aussagen „Augments nur Arena“, „ARAM ohne Runen“ und „Mayhem nutzt ARAM-Itemdaten“.
Normales ARAM hat im Spiel Runen; Mayhem/Arena nicht. Die bestehende ARAM-
Oberfläche blendet ihre Runen-Sektion bewusst weiterhin aus und verwendet die
Fläche für Build-Varianten (Nutzerentscheid 2026-09-01). Das ist eine UI-
Entscheidung, **keine** Behauptung, ARAM-Runen seien im Spiel deaktiviert;
die normalisierte ARAM-Rune-Payload bleibt verfügbar. Mayhem→ARAM ist kein
zulässiger Datenfallback. Auch ein früherer GLOBAL-Fallback bei 4xx ist keine
pauschale Freigabe anderer Populationen; aktueller
Kontext und Herkunft müssen nach D-56 geprüft und offengelegt werden.

**D-09 Compare-Tab entfernt (2026-08-15)** — REVIEW CR-05: nur ein Champion-Paar als Mock hinterlegt,
als vollständiges Feature präsentiert. Entscheidung: Tab und Mock-Daten gelöscht statt Feature-Flag.

**D-10 Rangverlauf-Graph entfernt (2026-08-15)** — Explizite Nutzeranweisung, in einen Chart zu
mergen; alle exklusiven Helfer inkl. TDZ-Regressionstest gelöscht (Handoff ui-overhaul-8areas).

**D-11 Redesign 2026 (2026-08-29/30)** — 72-px-Icon-Rail statt horizontaler Tabs; Live-Board als
gleichbreites Zwei-Spalten-Grid; Entscheidung D1: „Tiers"- und „Mayhem"-Rail-Einträge in
Champions › Overview konsolidiert; proportionaler CSS-Zoom nur beim Vergrößern über 1440 px
(Overlay/Loadscreen bleiben 1:1) — der Body-Zoom ist seit 2026-09-04 durch D-48 abgelöst. Begründete Ausnahmen: Settings-Obergliederung bleibt bei zwei
Subtabs; ARAM-Rollenfilter-Labels nicht als Fake-Filter eingeführt (keine Datenquelle).

**D-12 Fenstergröße (2026-08-02, revidiert 2026-08-22)** — Erst 9:16-Portrait (musste auf 1080p
passen: 480×854 / 360×640), dann frei skalierbar mit Mindestgröße 1080×720 (3:2) für
Zweitbildschirm-Szenarien. Grund: Portrait-Fenster passte nicht auf 1080p (Release-Blocker R-1).

## B. Architektur

**D-20 Tauri 2 + Rust-Backend, Vanilla-JS-Frontend ohne Bundler (2026-06-11; abgelöst durch D-71)** — Grund: kleiner
Speicherbedarf, kein Overwolf/Electron; `check:js` ist `node --check`, Vite nur als Dev-Server für
Tauri `devUrl` und die Live Suite. Mit dem Cutover (Ticket 63) sind `src-tauri/` und `ui/`
gelöscht; siehe D-71.

**D-21 Events statt Polling Backend→Frontend (2026-06)** — Backend emittiert `status`, `summoner`,
`gameflow`, `champ-select`, `live` (1 s Live-Client-Poll), `overlay-hint` usw.; Frontend lauscht.
Ergänzt 2026-08-15 durch `replay_runtime_snapshot`, weil Startereignisse vor dem verzögerten Laden
der Skripte verloren gingen (REVIEW CR-02).

**D-22 `AppState` mit einem Lock pro Feld (2026-08-01; teilweise abgelöst durch D-71)** — Statt modulweiter Statics ein Tauri-State;
kein Sammel-`Mutex<Inner>`, weil das unabhängige Sperren zusammenlegte und eine Deadlock-Fläche
schaffte. Locks kurz, nie über `await`. Commands nehmen `AppHandle`, nicht `State<'_>`, damit async
Commands kein `Result` zurückgeben müssen. Bewusst nicht migriert: `win_overlay::APP_HANDLE`
(Win32-Callback ohne user-data) und die `OnceLock<reqwest::Client>`-Pools. Seit dem Rewrite ist
`AppState` (`companion-app/src/state.rs`) Dioxus-Signal-Zustand ohne `Mutex<Inner>`; Tauri-State
und `AppHandle` sind entfallen — die Lock-Disziplin (kurz, nie über `await`) bleibt für die
Backend-`Mutex`e bestehen.

**D-23 Eine Laufzeitquelle für Schalter (2026-08-01)** — `AppState` ist Quelle für z. B.
`loadscreen_on`; `settings.json`/`OverlayPos` nur Persistenzform. Grund: zuvor zwei von Hand
synchronisierte Wahrheiten, die drifteten.

**D-24 SQLite statt localStorage (2026-08-01)** — `state.sqlite3` mit forward-only `MIGRATIONS`
(nie editieren, nur anhängen), einmalige Altwert-Migration; Init per `spawn_blocking` mit
30–60 s Timeout, weil Windows-Defender-Erstzugriff den Event-Loop einfror. 2026-08-15 Boot-Watchdog
mit degradiertem Fallback. Frontend wartet `AppStorage.init()` ab, bevor Entry-Skripte laden
(Fix aus build.97).

**D-25 Modulschnitt mit zwei zusätzlichen Blattmodulen (2026-08-01)** — `local_http.rs`
(`local_client`, `url_encode`) und `overlay_window.rs` waren nötig, weil der Split von
`game_watcher.rs` sonst Zyklen erzeugt hätte (`game_watcher → live_client → game_watcher`).
`win_overlay.rs` trägt keine `crate::`-Referenz. Der gemeldete Zyklus `game_watcher ↔ win_overlay`
existierte nicht; `lazy_static` und `meta.rs` aus der Aufgabenstellung gab es nicht.

**D-26 JS bleibt klassische Skripte, keine ES-Module (2026-08-01) — abgelöst durch D-71** — Split von `main.js` über die
`ENTRYPOINTS`-Liste in `storage.js`. Grund: alle UI-Dateien teilen den globalen Scope, kein Test führt
`main.js` aus (Regex-Tests), eine kaputte Modulauflösung wäre grün und die App tot. Ehrlich benannt:
Gewinn ist Lesbarkeit, nicht Kapselung. Top-Level-`let` ist nicht gehoistet — Ladereihenfolge zählt.
Mit dem Cutover (Ticket 63, 2026-11-27) ist `ui/` gelöscht; die Frage stellt sich für den Rust-Code
nicht mehr. Siehe D-71.

**D-27 Sechs Commands bleiben `Option<T>` statt `Result` (2026-08-01)** — Frontend wertet `null` als
„Client getrennt"; `get_match_detail` fällt bei `null` auf die SQLite-Kopie zurück. Für Schritt 3
(Typsicherheit) verbindlich.

**D-28 Overlay über Fenstermanager, nicht über Injection (2026-07-09, bekräftigt 2026-08-05)** —
`WS_EX_NOACTIVATE/TOOLWINDOW/TOPMOST` + `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` statt reinem
Polling; exklusives Vollbild wird erkannt (`exclusive_fullscreen_signal`) und per `overlay-hint`
gemeldet. DirectX/Vulkan-Hooks (MinHook, ImGui, DLL-Injection) als Plan dokumentiert und verworfen
(`status: rejected`). Ergänzend seit 2026-08-05 der Opt-in-Command, `game.cfg` auf Borderless zu
stellen (siehe Widerspruch in D-01). Der Fenstermanager lebt heute im nativen Overlay-Prozess
(`companion-overlay`, D-71); die DirectX-Frage steht in D-65.

**D-29 Loadscreen-Overlay (2026-06-16, 2026-07-10)** — Sofort beim Ladebeginn anzeigen, Mindestdauer
garantieren, bei echtem Spielstart ausblenden; Multi-Monitor. Grund: Porofessor-Parität ohne Warten
auf Spielerdaten.

**D-30 Riot-Zertifikate (offen)** — `local_http` akzeptiert Riots selbstsignierte Zertifikate;
Produktiv-TODO: Root-Zertifikat pinnen.

**D-31 Provider-Retry (2026-08-21; abgelöst durch D-57 am 2026-09-23)** —
Historisch: bis zu zwei Wiederholungen (400/900 ms), keine Behandlung von429 außer
Abbruch. Nicht mehr der aktuelle Vertrag: D-57 trennt begrenzten Transport-Retry,
Retry-After/Cooldown, negative Quellcaches und expliziten Offline-Stale-Zustand.

**D-32 Build-Nummer als Teil der Versionsidentität (REVIEW CR-01 2026-08-01, umgesetzt bis
2026-08-15)** — CI setzt `LOLCOMPANION_BUILD_NUMBER`, Updater vergleicht (semver, build). Grund:
`v0.1.0-build.N`-Releases wurden sonst nie als neuer erkannt. Releases sind seit 2026-07-09
versioniert/immutable statt rollendem „latest".

**D-33 Shippable Exe nur über `npm run live:build` (2026-08-20; teilweise abgelöst durch D-71)** — `cargo build --release` bleibt auf
`cfg(dev)` und lädt die Vite-devUrl; Konvention: neueste Exe immer direkt in `%OUT%`. Der
`cfg(dev)`-/Vite-devUrl-Teil ist mit dem Tauri-Cutover entfallen; `npm run live:build` bleibt der
Release-Weg und die neueste Exe liegt direkt in `%OUT%` (siehe `CLAUDE.md`).

**D-34 Fehlerbehandlung im Backend (2026-08-05)** — `thiserror`-Fehlertypen (zuerst `GameConfigError`),
`tracing` statt `println`, `tokio::fs`, 5-s-Cache für Config-Reads, Registry-Lookup für den
LoL-Pfad.

**D-35 CSP aktiv (2026-07-08; abgelöst 2026-11-30)** — `csp` in `tauri.conf.json` gesetzt
(`default-src 'self'`, Data Dragon/CDragon in `img-src`). Mit dem Cutover (`1474460`) ging die
Datei; der Gesamtdiff-Review hat die Policy als `<meta>` im Desktop-Index
(`crates/companion-app/src/desktop/index.rs`) wiederhergestellt und mit zwei Tests gepinnt.
Nachtrag 2026-12-03: Die wiederhergestellte Policy (`script-src 'self'`, `connect-src` ohne
`ws:`) blockierte den Lader, den Dioxus 0.7.10 selbst in die Seite schreibt: zwei Inline-Module mit
instanzeigenem Edits-Pfad (kein Nonce/Hash möglich), die Edits-WebSocket auf `ws://127.0.0.1:*`
und `document::eval` über `new AsyncFunction`. Das Hauptfenster blieb leer. `script-src` trägt
deshalb `'unsafe-inline' 'unsafe-eval'`, `connect-src` zusätzlich `ws://127.0.0.1:*`; Remote-Skripte
bleiben ausgeschlossen, alle anderen Direktiven unverändert. Test:
`the_shipped_csp_admits_the_dioxus_desktop_loader`.

## C. Qualität, Tests, Prozess

**D-40 Test-Pyramide (2026-08-05)** — Unit (`npm test`, jsdom), Rust-Tests inkl. Provider-Fixtures,
Clippy `-D warnings` + rustfmt, manuelle Kritischer-Pfad-Tests, DevTools, später E2E. Netzwerk-
abhängige Provider-Tests bleiben (TD-13: Fixtures aufnehmen, HTTP mocken — offen).

**D-41 Live Suite als verpflichtendes Gate (2026-08-12/15)** — Vite + Browser-Mock-Tauri-Runtime +
Fixtures + HMR-Smoke + Playwright (Runtime-/Netzwerkfehler, Invoke-/Event-Parität, Axe A/AA,
Visual-Baselines). Jede UI-/Preview-/Config-Änderung läuft `npm run verify`; kein LoL-Client und
kein Tauri-Build nötig. Native Themen (Tray, Hooks, Overlay-Fenster) nur im Integrations-Worktree.

**D-42 CI-Gate vor Release (2026-08-15)** — `build` läuft erst nach `test-js`, `check-rust`,
`test-live-suite`; Duplikat `ci.yml` entfernt. Grund: REVIEW CR-08 (Releases wurden unabhängig von
Testergebnis publiziert). Workflow-Policy in `docs/WORKFLOW_POLICY.md`.

**D-43 Barrierefreiheit WCAG 2.1/2.2 AA (2026-08-05 → 2026-09-01)** — Audit 2026-08-05: ~65 %
Konformität, 8 kritische Verstöße (Fokusverlust in Tier-Listen, Kontraste, fehlende Tastatur-
Alternativen). Entscheidungen: Roving-Tabindex, fehlende Theme-Tokens definiert, `--off` ≥ 4.5:1,
Skip-Links/ARIA-Rollen, Fokusfalle in Drawer/Onboarding; Untertab-Höhe 32 px trotz Design-Vorgabe
28 px (Touch-Ziel). Build 203: volle AA-Kontraste über alle Themes; Build 206: `--accent2-strong`
für kleinen Text auf `--accent-dim`.

**D-44 Multi-Agent-Koordination (2026-08-02 bis 2026-09-02)** — Jeder Worker in eigenem Worktree
und `agent/*`-Branch; Claim in `.agents/TASKS.md` vor dem Editieren; Handoff-Dokument nach
Template; ein Integrator merged; Evidence-Gate (PASS/FLAG/BLOCK) statt Automerge; „Agenten-Status
ist kein Beweis". Recherche ist Input, kein Implementierungszwang. Ab 2026-09-03 Single-Agent-
Arbeit (siehe HISTORY.md).

**D-45 Snapshot-Regenerierung nur mit Doppellauf (2026-08-20/21)** — Visual-Baselines werden nach
Redesigns bewusst neu erzeugt; Stabilität per zweitem Lauf belegt.

**D-46 Kein Fix auf Verdacht (2026-09-01)** — Fleet-Audit-Befunde ohne Live-Beleg (Mayhem-Tier-
Segment, Match-V5-Degradation) bleiben als Beobachtung im Task-Board statt als Änderung.

**D-47 Deterministische Heuristiken (2026-09-01/02)** — Pick-Advisor mit stabilem Tie-Break über
`championId`; Draft-Board liest die volle Lane-Liste aus dem bestehenden Synergie-Envelope
(kein zusätzlicher Netzwerkgang); Badges im Profil sind lokale Schwellen ohne Team-Vergleich.

**D-48 Design-Handoff 2026-09-04: Terminal-Straffung, Fensterskalierung, Begleiter (2026-09-04)** —
Kontext: Das Handoff-Paket `design_handoff_lol_companion/` (README dort) ließ drei Standards offen.
Entscheidungen (Michel, Auftrag vom 2026-09-04):
1. **Tight ist eine Theme-Option, kein Ersatz** — Key `themeTight_v1`, `theme.js` setzt
   `data-tight` auf `:root`, **Standard an**. Das bisherige Terminal (ohne Straffung) bleibt per
   Schalter erreichbar; `terminal.css` greift ausschließlich unter
   `[data-theme="terminal"][data-tight="1"]`, andere Themes bleiben unberührt. Mit dem Handoff
   wird „Terminal" (vormals EL Weather) zugleich Default-Theme und Default-Variante; `elweather`
   wird beim Lesen migriert, damit gespeicherte Auswahlen gültig bleiben.
2. **Fensterskalierung Standard an, Obergrenze 2×** — Einstellung „Layout skaliert mit
   Fenstergröße" (Key `uiAutoscale_v1`), CSS `zoom` am `<html>` mit
   `clamp(1, 0.4·(w/1080) + 0.6·(h/720), 2)`. Nur das Hauptfenster; Overlay und Loadscreen tragen
   weder Skript noch Attribut. Das Inline-Skript in `index.html` läuft vor dem ersten Paint
   (kein Flash), `theme.js` zieht die Persistenz nach. Playwright-Baselines wurden bewusst
   regeneriert (D-45). Zwei bewusste Abweichungen vom Handoff: (a) der D-11-Body-Zoom aus
   `window-chrome.js` (ab 1440 px) entfällt — der Prototyp trug beide, sie multiplizierten
   sich (1568×1029: 1.44 × 1.089 = 1.57, Profil-Überlauf im Live-Suite-Gate); (b) Deckel
   `zoom ≤ w/1080`, damit die effektive Breite nie unter die 1080-px-Basis fällt (Beleg:
   1080×1400 → Formel 1.57 → Layout auf 688 px gequetscht; CLAUDE.md verlangt Layouts ab 1080 px).
   Folge für CSS: Breakpoints, die oberhalb von 1080 px liegen, müssen die effektive Breite messen
   — `@media` sieht unter Zoom nur das physische Fenster. Bislang betrifft das genau eine Regel
   (`.col-body` 1400 px → `@container` auf `.col-page`); alle übrigen Breakpoints liegen ≤ 900 px
   und können durch den Deckel nie greifen.
3. **Begleiter Standard an** (`petSettings_v1`), Opt-out in Settings › Darstellung, eigene Karte
   wird von `pet.js` eingehängt. Grenze bleibt D-01: kein Spielwissen, keine Netzwerkzugriffe,
   nur DOM-Geometrie des eigenen Fensters. `prefers-reduced-motion` → statische Pose.
Grund: Der Prototyp lief in allen drei Punkten mit „an"; die Nutzerentscheidung bestätigt das und
hält jede Änderung reversibel (Schalter statt Umbau). `?tight=`/`?scale=`/`?pet=` bleiben als
Preview-/Debug-Overrides — Tauri lädt ohne Query, dort gilt allein die Einstellung.

**D-49 Terminal ist das feste Design (2026-09-08)** — Alle Paletten, Design-Varianten und der
Tight-Schalter aus D-48 (1) sind entfernt; `data-theme="terminal" data-tight="1"` steht statisch
im Markup, `theme.js` verwaltet nur noch Animationen und Fensterskalierung und räumt die alten
Keys (`uiTheme_v1`, `uiVariant_v1`, `themeTight_v1`) einmalig ab. Kein Alias, kein
Zurückschalten (Michel: „neue Designs kommen später eventuell erneut dazu"). Onboarding fragt
nur noch Sprache und Datenregion; die Region-Auswahl liegt unter Settings › App.

**D-50 Automatische Providerwahl statt Nutzerauswahl (2026-09-08; Auswahlregel durch D-56
präzisiert und ersetzt 2026-09-23)** — Parse.bot (Key, Settings-
Karte, `parsebot.rs`) ist ersatzlos entfernt; Mobalytics (`mobalytics_direct.rs`, öffentliche
Widget-GraphQL) und Lolalytics (`lolalytics_direct.rs`) laufen keyless. Das Backend wählt pro
Anfrage aus belegbar kompatiblen Quellen; **nicht mehr** „frischeste vollständige
Antwort über alle Provider“ ohne harte Zulassung. D-56 erhält auch kompatible
Teilantworten und untersagt modübergreifende Ersatzdaten. Die UI zeigt Herkunft
je Sektion als standardmäßig geschlossene, aufklappbare
Provenienz (`.data-provenance`), nie als Schalter. Das Settings-Untertab „Recommendations" entfällt.
dpm.lol und League of Graphs bleiben aus (kein verifizierter keyloser Zugang, Handoff 2026-09-06).

**D-51 Ladebildschirm als Session, nicht als Timer (2026-09-08)** — `loadscreen_manager.rs`
bindet den Ladebildschirm an die Sitzung: `generation` pro Partie, `revision` pro Snapshot,
Start mit der Gameflow-Phase GameStart, Ende sobald der Live-Client das Spiel meldet
(`game_started`/`live_game_started`); keine Mindest-/Maximaldauer mehr. Eine 200-ms-Aufsicht
prüft alle fünf Ticks die Gameflow-Phase und beendet die Sitzung, wenn der Client eine andere
Phase meldet oder dreimal in Folge weder antwortet noch ein Spielfenster existiert.
Event `loading-screen` (`active/generation/revision/players[team,slot,self,…]`) versorgt das
native Fenster (Konzept „Spur", `loadscreen.js`) und die neue Live-Tab-Ansicht (`loading-view.js`,
Schalter `set_loadscreen_live_enabled`). Das native Raster ist an die 16:9-Client-Geometrie
gebunden und fällt bei anderen Formaten geschlossen aus, sofern der Nutzer kein kalibriertes
Raster (`loadingCalibration_v1`, Settings › Overlay) einschaltet.

**D-52 Draft-Board aus dem vollständigen LCU-Snapshot (2026-09-08)** — `lcu_client.rs` emittiert
`champ-select` bei jeder Sitzungsänderung mit `myTeam/theirTeam/actions/bans/timer` und
monotoner `seq`; das Frontend rendert Teams, Bans, Timer und Pick-Karte synchron
(`renderDraftBoard`), lokale Uhr zwischen Snapshots, und startet teure Analysen (Empfehlung,
Intel, Scout, Advisor) nur bei geändertem Eingabeschlüssel. Unaufgedeckte Gegner bleiben
„verdeckt", nie geraten.

**D-53 Saison-Archiv aus der öffentlichen op.gg-Profilseite (2026-09-08)** — Die LCU kennt nur
aktuellen Stand und Vorjahresende. `season_archive.rs` liest die Solo/Duo-Endstände aller
abgeschlossenen Saisons (inkl. Splits, alte Nummerierung → Jahr) aus dem RSC-Datenstrom der
Profilseite — gleiche Quelle und Read-only-Politik wie die op.gg-Build-Adapter, 6 h Cache,
Region aus `region-locale`. Lokale Rang-Snapshots ergänzen nur, was das Archiv nicht kennt (Flex).
Das Profil zeigt je Saison den Endstand, Splits untergeordnet; ohne Client bleibt das zuletzt
gespeicherte Profil samt Favoriten stehen (`profile_own_account_v1`, `profile_favorites_v1`).

**D-54 Lokale Scuttler-Beziehung ohne Rendererwechsel (2026-09-16)** — In der
Arbeitskopie bleibt der 24×14-Graustufen-Kompositor samt begehbaren Flächen erhalten.
Grafik und Effekte bleiben im durchklickbaren, dekorativen Pet-Layer. Eine getrennte,
zugängliche Ebene enthält ausschließlich kollisionsgeprüfte Gras-/Pet-Trefferflächen;
sie nimmt weder Karten- noch Fenster-Controls in Besitz. Pointer Capture, Klickfolge
und native Tastatur-Buttons führen dieselben fachlichen Befehle aus. `petBond_v1`
ergänzt den stabilen `petSettings_v1` über AppStorage; nur der erste angenommene Bissen
schreibt Mahlzeit/Meilenstein, nicht ein Animationsende. Grasbestand und Gesten sind
flüchtig. Unbekannte Schema-Versionen werden nicht überschrieben. Match-Pause nutzt
bereits empfangene `gameflow`/`live`-Informationen ohne eigene League-Abfrage.
Grund: Wiedererkennen und freiwillige Interaktion statt Pflegepflicht; bestehendes
Terminal-Design, Pixelidentität und Vanguard-Grenze bleiben unangetastet.

**D-55 Augment-Tiers über den Karten per Fensteraufnahme statt Injection (2026-09-23)** —
Angebotene Augments stehen weder in LCU noch Live-Client; Blitz liest sie per DirectX-Hook aus
dem Spielprozess. Companion zeigt das, was das Spiel sichtbar zeigt: Windows Graphics Capture
genau des League-Fensters (Klasse, Titel, Prozesspfad), lokale Windows-OCR, exakter
Katalogabgleich, Badges im durchklickbaren Overlay. Nur in Arena/Mayhem, nur mit Schalter
„Augmente“, nur bei Spiel im Vordergrund; kein Prozessspeicher, keine Eingaben, keine
gespeicherten oder hochgeladenen Bilder. Der gelbe Windows-Rahmen entfällt nur über die
dokumentierte Borderless-Freigabe (`GraphicsCaptureAccess`), sonst bleibt er sichtbar.
Löst die frühere Einordnung „Screen-Capture/OCR verworfen“ (BLITZ-2.0-CONCEPT §0) ab.
Keine Riot-/Vanguard-Freigabe wird behauptet.

**D-56 Kontext vor Provider-Rangfolge, Teilantwort statt falscher Vollständigkeit (2026-09-23)** —
Kontext: Eine Modus-URL oder ein API-Alias ist allein kein Beleg für die
Population der gelieferten Daten. Eine vollständig wirkende Oberfläche darf
fehlende oder fremde Quellabschnitte nicht als passende Evidenz ausgeben.
Entscheidung: Champion, normalisierter Modus und Rift-Rolle sind harte
Zulassungsbedingungen vor Auswahl, Cache-/Stale-Rückgabe und Abschnittsergänzung.
Varianten und tatsächliche Region/Rangpopulation bleiben Teil der Provenienz.
Die IPC-Anfrage führt `modeVariant: string | null` optional mit; `null` bleibt
unbekannt. Eine explizite Variante wird nur bei exakt passendem Quellbeleg
zugelassen; `null` ist kein Wildcard für eine anders benannte Quellvariante.
Serialisierte Cacheidentitäten halten `null`, benannte Varianten und Namen mit
Trennzeichen auseinander; Anfragewerte erfinden keine Quellenidentität.
Unbekannte Queue/Identität wird nicht geraten. Technisches `CLASSIC` plus Map11
ist nicht `project_jade`/League Classic. Rollen gibt es nur in Rift; ARAM hat
Runen, Mayhem/Arena nicht. Browse und Live sind unabhängig, Antworten durch
Kontext-/Sequenz-/Sitzungsprüfung geschützt. D-08/D-50 sind insoweit abgelöst.

Fehlende optionale Abschnitte verwerfen keine kompatible Teilantwort. Blitz
`aram_mayhem_champion` belegt am 2026-09-23 für Diana 132 Item-Tiers mit Patch16.18,
aber keine Core-Reihenfolge, Varianten, Kaufquoten oder Trends. Provider-Tier
bleibt Provider-Tier; weder Preis noch summierte, möglicherweise überlappende
Core-Samples sind Einzelitem-Popularität. ARAM-/Arena-Trends dürfen nur aus
entsprechenden Quellen kommen. `sourcePatch:null` bleibt unbekannt; es gibt keine
Mayhem/Arena-Frischeausnahme und keine erfundene Umrechnung16.x↔26.x. Herkunft und
Fehler bleiben in geschlossenen Details; keine Providerwahl. Grund: eine präzise
Teilantwort ist nützlicher als ein vollständig aussehender falscher Modus.
Belege: `crates/companion-backend/src/recommendations.rs`,
`crates/companion-backend/src/lolalytics_direct.rs`, `crates/companion-core/src/trends*` und die
minimalen `provider-*-live`-/Mayhem-Fixtures unter `crates/companion-core/tests/fixtures/`.

**D-57 Item-Erwerb und Assetversion sind keine Statistik (2026-09-23)** —
Entscheidung: `itemAvailability(id,context,purpose)` ist die gemeinsame Grenze
für Suche, Imports, Empfehlungen, gespeicherte Buildnutzung und Kaufziele.
Explizite Kartenflags, Championbeschränkung, Variante, Assetversion und Erwerb
müssen passen. `project_jade`-Icon/Markup schließt Classic-Items aus den vier
unterstützten Modi aus; Map12 alleine reicht nicht. Gleiche Namen sind keine
ID-Aliase. Transformationen behalten `specialRecipe` getrennt von Komponenten;
Arena-Angebote werden anhand tatsächlicher ItemData-Felder klassifiziert
(16.18: `epicness=9`, `mRequiredLevel=99`, DD-Map30), nicht anhand einer ID-Range.
Nur direkte Käufe werden als Ziele verrechnet; historische IDs bleiben lesbar
und gespeichert. Arena-Item- und Augment-Ergebnismetriken werden entfernt,
Championmetriken und belegte Einzelitem-Kauf-/Pickhäufigkeiten bleiben getrennt.

App-/Buildversion, beobachteter Spielpatch, Quellpatch und Assetversion sind
verschiedene Werte. Ein altes gespeichertes Build-Versionsfeld ohne Herkunft ist
nur eine gespeicherte Version, kein Statistikpatch oder Aktualitätsbeleg; der
Vergleich mit Data Dragon wäre eine falsche Namespace-Annahme. Neue ProBuild-
Übernahmen speichern den gelieferten Matchpatch oder keinen Patch, nie einen
ersatzweise gewählten Assetpatch. Veränderliches DD-Manifest: `no-cache`, sechs Stunden TTL,
Dedup; versionierte Assets: `force-cache`. Locale-/Patch-Wechsel committen
Snapshots atomar, ältere Antworten dürfen nicht zurückschreiben. Installierte
`itemVersion`/`metaVersion` bleiben mit ihren Icons verbunden; Offlinezustände
sind ausdrücklich stale, optionale fehlende CDragon-Evidenz ist kein Kaufbeleg.
D-31 ist abgelöst: Backend-Quellen haben einen begrenzten transienten Retry,
12-s-Request-/15-s-Quellgrenze, keinen sofortigen429-Retry und Retry-After-
Cooldown mit numerischem/HTTP-Datum (30–3600s). Gleiche Abrufe werden geteilt,
Quellfehler kurz negativ gecacht. Der separate Assetpfad hat höchstens drei
Versuche, respektiert Retry-After und plant keinen rekursiven15s-Item-Timer.
Belege: `ui/shared.js`, `recommendations.rs`; echte DD/CDragon16.18-Fixtures
unter `ui/tests/fixtures/items-16.18.1.json` und `items-preview-16.18.1.json`.

**D-58 Profilstatistiken brauchen identische Identität, Population und Messprobe (2026-09-23)** —
Tatsächliche PUUID/Teilnehmer-ID, Teams, Arena-Subteams/Platzierung und historische
Loadouts bleiben erhalten. Fehlender Wert ist nicht Null, fehlender Ausgang ist
keine Niederlage; Queue-Populationen und gültige Messproben werden nicht vermischt.
Wiederkehrende Mitspieler benötigen mindestens zwei DISTINCT gemeinsame Matches
im selben neuesten Fenster von höchstens 50 Account-Matches; Filter vor Limit,
keine Gegner/Selbst, stabile Reihenfolge. Eine echte PUUID benötigt keinen Namen;
nur historische Ersatzschlüssel benötigen vollständige Name+Tag-Identität.
Sparse Re-Syncs dürfen reichere Daten nicht löschen; Migration v10 ergänzt
Felder vorwärtsgerichtet. Pro-Minute-Raten nutzen je Kennzahl ausschließlich
vollständige nichtnegative Messungen mit 60–10800 Sekunden Dauer; fehlende
Messungen verdünnen den Nenner nicht. KDA ist das rohe Verhältnis, ohne
Mittelwertverschiebung oder Abschneiden; unbekannte Werte unterbrechen jede
Serie unabhängig. Lokale Auszeichnungen ersetzen keinen belegten Team-MVP.

Profil-DOM: Identität/Aktionen → historische Ränge → eigene Tabs → Favoriten →
Inhalt; Fremdprofile haben keine eigenen Untertabs. Lange IDs, hohe KDA und Runen
bleiben im normalen Grid/Flex-Fluss statt abgeschnitten zu werden. Optionale
CDN-Metadaten dürfen lokale Profil-/Detailabrufe nicht blockieren. Späte
Metadaten füllen nur den Assetbestand; kein asynchroner Vollaufbau darf aktive
Tabs, Suchtexte oder Fokus verwerfen. Sichtbare Fehlerzustände sind lokalisiert,
die unveränderte Backend-Diagnose steht standardmäßig geschlossen daneben.
Belege: `match_history.rs`, `profile_parser.rs`, `riot_api.rs`,
`ui/profile-view.js`; Regressionen in `ui/tests/profile-data.test.mjs`,
`ui/tests/released-interactions.test.mjs` und `tests/preview/profile-repair.spec.js`.

**D-59 Kartenbeleg statt altem Listenpanel, native Abnahme separat (2026-09-23)** —
D-55 bleibt Beobachtungsweg; es wird kein zweiter Detektor eingeführt. Nur das
alte separate Augmentlistenpanel samt exklusiven Pfaden entfällt; gemeinsame
Kataloge/Provider und `mayhemTier_v1`-Opt-in bleiben. Drei kleine Badges benötigen
frische, sitzungsgebundene Kartenidentität aus SelectionState. Einklappen ist
kein Pick; EOG-Picks sind keine angebotenen Karten. Unbekannte/missverständliche
Identität hat keine Default-S-/D-Stufe. Eine unbekannte Variante verwirft nicht
schon beobachtete Auswahlkarten; zwei unbekannte Varianten (`null` gegen
`null`) sind aber kein positiver Bewertungsbeleg. Nur auf dokumentierten
Arena-Queues 1700/1710 sowie Mayhem-Queue 2400 kann eine **frisch** als
Moduspopulation deklarierte Quelle desselben Modus (`sourceVariant:null`,
`scope:mode`, Schema v2) ein Basistier liefern. Das behauptet keine
Champion- oder optionale Spieler-Variante; Queues 1740/3270 ohne Beleg einer
kompatiblen Quelle bleiben unbewertet. Alte `standard`-Cacheeinträge dürfen
nicht nachträglich als Modusdaten umetikettiert werden. Champion-Basis,
allgemeine Modusliste und situative Bewertung sind verschiedene Scopes;
Seltenheit ist kein Leistungstier.
Quelleninformationen stehen außerhalb der durchklickbaren Badges.

Eine fehlende Live-API-Spiel-ID darf durch eine echte positive LCU-ID ergänzt
werden, aber nur bei verbundenem Client, aktueller Kontextgeneration und
aktiver Phase (GameStart/InProgress/Reconnect). Erforderlich sind ein belegter
eigener finaler Draft-Übergang oder ein eindeutiger eigener PUUID-Rostertreffer,
kompatibler Live-Champion/Modus/Karte ohne expliziten Feldkonflikt sowie die
bestehende LiveSession-/Partiegrenzenprüfung. Fehlender Beleg bleibt `null`;
es wird keine lokale Ersatz-ID zu einer Riot-ID erklärt. Varianten kommen nur
aus expliziten Feldern, nicht aus Queue1740/3270. Belege: `lcu_client.rs`,
`live_client.rs`, `state.rs` und fokussierte State-/Overlay-Tests. Ein
Nulltreffer im Loadscreen-Testfilter belegt nur Kompilierung, keine ausgeführten
Loadscreen-Tests und keinen nativen Start.

Native Geometrie, Mehr-DPI, Fokus, Click-through und Laufzeitlatenz sind eigene Gates:
Offline-Fixtures oder Browsertests ersetzen sie nicht. Für Build 16 sind sie
noch nicht belegt. Ein Capture-Probelauf mit zwei Frames, Vordergrundfenster und
DPI 96 hatte keine drei erkannten Namen und blieb unverified. Nur dieser
WGC-Probelauf speicherte/lud keine Bilder. Eine davon getrennte manuelle
Desktop-Vollbildaufnahme wurde lokal temporär gespeichert, nicht hochgeladen
oder als öffentliche Fixture verwendet; sie zeigt eine aktive League-Partie
ohne Drei-Karten-Auswahl. Eine schwarze Einzel-Fensteraufnahme bleibt
nicht aussagekräftig. Ohne Eingabe oder Fokusänderung aufgenommen; kein Beleg
für positive Auswahlerkennung oder komplette native Abnahme. R2-Opus-Reviews
verlangten Änderungen; R4 wurde durch das Claude-Usage-Limit unterbrochen.
R5 verlangte erneut Korrekturen; R6 wurde nach deren Umsetzung mit Opus-5.5
Effort `medium` gestartet und erneut durch das Claude-Usage-Limit gestoppt.
Auf identischem Build-16-Stand liegt weiterhin kein finales Review-PASS vor.

**D-60 Abschnitts-Spender über Ränge in Alt-Modi, SR bleibt strikt (2026-09-24)** —
Kontext: ARENA wählt den rang-exakten Kandidaten (Lolalytics bedient den
angefragten Rang ehrlich über `?tier=` in der URL); dieser Quelle fehlen aber
Core-Bucket und Skill-Priority, die op.gg als all-rank-ARENA-Quelle liefert.
Der bisherige Spender-Fill verlangte Populationsgleichheit inklusive Rang
(`same_population`) und ließ die fehlenden Sektionen deshalb dauerhaft leer
(„No Data Yet", Nutzerbefund 2026-09-24). Entscheidung: `donor_compatible`
erlaubt im Abschnitts-Fill für ARAM/ARENA/MAYHEM einen Spender mit
abweichendem Rang, wenn Champion, Modus, Variante, Patch und Region
übereinstimmen; SR bleibt bei `same_population` (dort ist der Rang ein echtes
Quellenfilter). Die Abschnitts-Provenance deklariert Provider und Rang des
Spenders sichtbar (UI „Data status“); Arena-Ergebnismetriken werden weiterhin
durch `strip_restricted_outcomes` entfernt. Kein Modus- und kein
Region-Fallback: Modus/Queue und Region bleiben harte Grenzen, Mayhem→ARAM
bleibt unzulässig (D-56/D-08). Grund: eine gelabelte Teilantwort aus
all-rank-Daten ist ehrlicher als eine ganz fehlende Sektion; die Alternative —
die rang-exakte Quelle insgesamt zu verwerfen — würde vorhandene
Starter-/Boots-Daten opfern. Belege: `recommendations.rs`
(`donor_compatible`, Test
`choose_candidate_borrows_missing_sections_across_tiers_in_alt_modes`),
Abschnitts-Provenanz im Champions-Tab. ARENA-Spells werden als
`not-applicable` ausgeblendet statt „No Data Yet“ zu zeigen: Arena vergibt
seine Spell-Slots als feste Vorgabe (Flash dauerhaft, Arena-eigenes „Flee“,
austauschbar nur über Augmente) — keine Wahlfreiheit, keine
Statistikverteilung; alle Quellen veröffentlichen dazu keine Verteilung.
Nachschärfung aus dem Astra-Gesamtreview (Build 20): die Relaxation gilt
bewusst **nur** für den Rang — `population` muss übereinstimmen (ein
Item-Tier-Pool spendet keine Build-Reihen, `champion-item-tiers` ≠
`provider-recommendation`/`ARENA`) — und die verbundene Antwort altert nach
dem ältesten verwendeten Spender-Abschnitt (`fetchedAt` = Minimum, `stale`
wird danach neu berechnet), damit `auto_cached` geliehene Abschnitte nicht
über die Spender-TTL hinaus frisch hält.

**D-62 Gemeinsame Overlay-Freigabe, getrennte Datenansichten (2026-10-10)** —
Der Hauptschalter betrifft alle nativen Overlayfenster einschließlich Augment-
Aufnahme und Ladebildschirm; Einzelmodulpräferenzen bleiben erhalten. Der
Live-Tab ist eine getrennte Ausgabe und bleibt bei eigener Freigabe nutzbar.
`settings.json` persistiert den Schalter, `AppState` hält den autoritativen
Laufzeitsnapshot `{enabled, revision}`. Events, Getter und Setter verwenden
denselben Revisionsvertrag. Native Fenster prüfen die Freigabe erst im
ausgeführten UI-Auftrag; Aus beendet Vorschau/Verschieben. Augment-Startversuche
sind eindeutig, Aufnahme-/OCR-Arbeit ist abbrechbar. Ein Tier-Refresh bindet sich
an die aktive Generation und verlängert niemals die Auswahl-Sichtbarkeit.
Grund: zuverlässig gemeinsam abschalten und Abruffehler während derselben
Partie beheben, ohne einen zweiten Detektor oder neue Spieldatenquellen.
Belege und Validierungsgrenzen: `docs/research/overlays/`.

**D-63 Augment-Quellen und Kartenidentität (2026-10-10)** —
Die vertiefte Provideranalyse belegt öffentliche Blitz-JSON-Antworten mit
Champion-/Moduspopulation, Patch und Erzeugungszeit. Auswahl-Badges und Live-Liste
verwenden diesen Vertrag (Schema 3), unabhängig vom bestehenden HTML-Hub.
Die unbekannte Spieler-Variante sperrt keine ausdrücklich allgemeine
Champion-/Modusbewertung und wird nicht als `standard` erfunden. Championwerte
haben Vorrang; fehlende Zeilen erlauben einen beschrifteten Modusrückfall,
explizit unbewertete oder widersprüchliche Zeilen nicht. Metadaten bestimmen
Moduszugehörigkeit; die alte ID-Grenze 1000 ist durch echte Arena-Einträge widerlegt.
Der im Custom belegte Reroll mit ähnlicher Bildsignatur erfordert eine exakte
OCR-Nachprüfung nach einer Sekunde. Nulltreffer/Fehler warten mindestens 500 ms
ab Abschluss, bevor sie wiederholt werden. Kein Fuzzy-Match und kein zusätzlicher
Prozesszugriff. Belege: `docs/research/overlays/augment-implementation-validation.md`.

**D-64 Vollbildhinweis und Fenstermodus (2026-10-10)** —
Der Video-Menütest bestätigt Borderless als `WindowMode=2` und Fullscreen als `0`;
die bisherige Zuordnung und der Randlos-Opt-in waren falsch. Fehlende Angaben
werden als Fehler behandelt. Die mögliche Konfliktanzeige wird erst nach dem
ausgeführten Topmost-Reassert geprüft, gebunden an dasselbe aktive Spielfenster.
Shell-Benachrichtigungszustand und Z-Reihenfolge beweisen weder exklusiven Scanout
noch tatsächliche Unsichtbarkeit. Companion bleibt ein externes Fenster;
Blitzs native Renderer-Anbindung wird nicht übernommen. Der vorhandene Datei-Opt-in
wurde im Audit ausschließlich gegen temporäre Testdateien geprüft; am echten
Spiel erfolgten Änderungen des Anzeigemodus nur über die Video-Einstellungen.

**D-65 Native Fullscreen-Ausgabe nach ausdrücklicher Freigabe (2026-10-10)** —
Michel hat Game Bar als Lösungsweg verworfen und anschließend ausdrücklich
Injections und Änderungen für die Fullscreen-Unterstützung erlaubt. Damit wird
die bisherige No-Injection-Grenze auftragsbezogen für einen nativen Renderer
geöffnet. Die Datenquellen bleiben unverändert: bestehende öffentliche Stats,
Riot-Live-Daten und sichtbare Kartenaufnahme. Der Renderer empfängt ausschließlich
begrenzte Darstellungssnapshots; er liest keine verborgenen Spielzustände.
Ein eigener DirectX-11-Testprozess muss Hook, Resize, Zustandserhaltung und
Vollbildausgabe belegen, bevor ein autorisierter Custom-Test erfolgt. Eine
Blockierung durch Vanguard oder Signaturprüfungen wird nicht umgangen.
Der Game-Bar-Versuch wurde aus dem Produktcode entfernt; die eigens registrierte
App und der für diesen Versuch installierte Host wurden wieder entfernt.

**D-66 Overlay-Werte und sichtbare Beobachtungsgrenzen (2026-10-17, accepted)** —
Kontext: Live-Items/-Events und sichtbare Aufnahmen belegen unterschiedliche
Sachverhalte (L-03/04/05/06, korrigierend L-11/L-14). Entscheidung: Inventarwert
ist DD-Itemwert×count, kein tatsächliches Teamgold; unbekannte Items/Inventare
bleiben unvollständig ohne Delta. Wards zählen beobachtete 2055-Nettorückgänge
seit Baseline, keine nachgewiesenen Platzierungen (Verkäufe/Pollinglücken bleiben).
Inhibitoren verwenden normalisierte Riot-Eventzeiten und 300 s auf Map11/12;
parsebares InhibRespawned beendet nur denselben Team/Lane-Timer. Relikte starten
nur nach sichtbarem present→absent mit pickup+90+2.5 und expliziter
`wiki-beam-2.5s`-Annahme; keine Erstspawn-/manuellen Healstarts. Neue Mapwege
verlangen numerisches mapNumber und identisches mapId, passende Kalibrierung,
Anker und frische Session-/Geometrie-/Fokusevidenz. Grund/Folgen: D-04 bleibt
maßgeblich; unbekannt wird nicht zu 0 oder einer geratenen Deadline. Kein GEP-,
Memory-, CS- oder HP-Ersatz. Echte WGC-Klassifikation, Map12-Ankerpixel,
2.5-s-Annahme, InhibRespawned-Auslieferung und Anbieter-Pixelparität sind live
unbestätigt; synthetische Tests schließen diese Grenzen nicht.

**D-67 Arena-PR bleibt nullable Quellenstatistik (2026-10-17, accepted)** —
Kontext: Arena-Championquellen enthalten Pickrate und numerische Tier-ID
(L-09/L-14, T2.7/8); Stringtier und Quellenpopulation bleiben eigenständig.
Entscheidung: nur endlicher Anteil 0…1 aus Arena-Championpopulation bleibt
backendseitig ungerundet, UI zeigt Anteil×100 mit zwei Dezimalstellen. Numeric
`tierId:1…5|null` kommt aus derselben Row, niemals aus dem Label rückgerechnet;
nur PR-Zahl farbig, null neutral. Mayhem/general/ungültig ergeben PR-null;
ein gültiges Tier bleibt dann bewertet. Unbewertete Angebote erhalten kein
Badge. Grund/Folgen: keine erfundene Winrate, Rang-/Situationsbewertung oder
universelle PR. Provenienz-, Patch-, Scope- und TTL-Gates gelten unverändert;
keine native Rendererweiterung und kein neuer Datenzugriff.

**D-68 Statische Jungle-Route getrennt vom Gegnertracker (2026-10-17, accepted)** —
Kontext: L-07/T3.1/2/5 liefern öffentliche Empfehlungen, keine Spielobjekte.
Entscheidung: Backend-GET `https://utils.iesdev.com/static/json/lol/junglePaths`
über bestehenden Client, Cache 30 min nach monotoner Uhr; Fetchzeit bleibt die
erfolgreiche Quellenzeit. Fehler nutzt letzten erfolgreichen Root, unbekanntes
Champion/Side-Paar unavailable mit leeren Schritten, ungültige Side Rejection.
Tauri 2.11 verwendet AppHandle statt async-Referenz-State gemäß D-22; der
Frontendvertrag bleibt gleich. Ausgabe nur Opt-in/Master + Map11/mapId-Konsistenz,
genau ein eigener isMe mit gültigen Keys/rohem Smite, ORDER→blue/CHAOS→red und
frischen Livebelegen. `expectedTime` sind Sollzeiten; der Uhrvergleich beobachtet
keinen Campabschluss. Grund/Folgen: kein Fortschritts-/Ahead-/Behind-/Stolenbeleg,
kein OP.GG-/GEP-/Spielobjektfallback und kein Routeevent. Der bestehende Gegner-
tracker bleibt separat. Echte Ausgabe im Spiel ist weiterhin live offen.

D-69 bleibt ausschließlich **proposed** im
[Ult-Planungsdokument](research/overlays/2026-10-16/ult-memory-read-plan.md), gemäß
L-15 nur Planung/Risikoanalyse, kein angenommener Produkt-ADR. Keine Ultkarte,
kein Memory-Read-/Implementierungs-/Testauftrag; auch WGC-Alternativen sind
nicht automatisch umgesetzt. D-01/D-65 werden dadurch nicht geöffnet.

**D-70 Overlay-Auftrag: Fenster und Borderlesshinweis (2026-10-17, accepted)** —
Kontext: Michels aktuelle Umfangsentscheidung L-13, präzisiert durch L-19.
Entscheidung: externes Fensteroverlay plus ehrliche Fullscreen-Infokarte im
Terminal-Grid, ohne Schalter/Modul-/Holdzustand. Bestehende Check-/Borderless-/
Restore-Opt-ins ausschließlich nach Nutzerklick über einen gemeinsamen Writer;
kein Autoapply bei Mount, Refresh, Preflight oder Sprachwechsel. Grund/Folgen:
keine neue native Renderer-/League-Fullscreen-Unterstützung. D-64 und D-65 bleiben
unveränderte Historie (eigener DX11-Harness und verweigerter League-Zugriff),
kein neuer Auftragstest. Automatische Proxynachweise sind keine echten game.cfg-
oder Win32-Belege. Neue Release-/read-only-CDP-Smokes und tatsächliche HWND-/
Loadscreen-Timingnachweise stehen aus; WebView2-UserData isoliert nicht Tauri-
Settings/SQLite, APPDATA-Overrides ersetzen diese Isolation nicht.

**D-71 Produktcode wird Rust: Dioxus-Hauptfenster, egui-Overlay (2026-11-11, accepted)** —
Kontext: 48.787 Zeilen Rust-Backend, 30.458 Zeilen Vanilla-JS in drei WebView-Fenstern; D-26
(klassische Skripte, kein Frontend-Build) begrenzt die UI-Weiterentwicklung. Entscheidung:
voller Rewrite in Rust — Hauptfenster in Dioxus 0.7, Overlay und Loadscreen in egui 0.37 als
eigener Prozess, Backend ohne Tauri; Strangler über sechs Phasen, der IPC-Vertrag bleibt
byte-gleich die Naht; Details in [ADR 0001](adr/0001-rust-rewrite-dioxus-egui.md) und
`.scratch/rust-rewrite/spec.md`. Grund/Folgen: D-26 galt nur bis zum Cutover (erledigt,
Ticket 63: `src-tauri/` und `ui/` sind gelöscht); `native-overlay/` bleibt eingefroren (D-70), die
Preview-Mocks bleiben das Node-Orakel der Web-Fassung, die read-only-Grenze (D-01) gilt unverändert.

**D-72 Offizielle Patchnotizen nur vom Allowlist-Host; private Notizen bleiben lokal (2026-12-12, accepted)** —
Kontext: Der Patch-Tab soll die offiziellen Patchnotizen zeigen, ohne eine neue
Drittquelle oder ein HTML-Rendering zu öffnen; das Champions-Notizbuch hält
persönliche Einträge, die nicht in fremde Hände wandern dürfen. Entscheidung:
(1) Patchnotizen kommen ausschließlich textbasiert von
`www.leagueoflegends.com` (kein Scraping bei Drittanbietern, keine vom Aufrufer
gelieferte URL), mit festem Zeitbudget für den gesamten Abruf einschließlich
Index, Artikel und Sprachrückfall; geantwortet wird typisiert als Textblöcke
(frisch, gecacht, veraltet oder nicht verfügbar mit Grund), der Platten-Cache
liegt im Datenverzeichnis der App. „Öffnen“ heißt nur Index oder bereits
geprüften Artikel im Systembrowser (`open_patch_notes`), nie beliebige Links.
(2) `championNotes_v1` (und ebenso der „Patch gesehen“-Wasserstand
`patchSeen_v1`) ist installationslokal: Der Settings-Export enthält diese
Schlüssel nicht, ein Import überspringt eingehende Einträge auch dann
nebenwirkungsfrei, wenn lokal noch kein Wert existiert, schützt vorhandene
Einträge beim Ersetzen und lässt sie beim Mergen unangetastet. Grund/Folgen:
Die amtliche Quelle bleibt die einzige Quelle — dafür ist sie auch die einzige
Anlaufstelle bei Formatänderungen; private Notizen können nie versehentlich
per Backup geteilt oder fremd überschrieben werden, und ein Gerätewechsel
kopiert sie bewusst nicht mit.

## D. Offene Punkte

### Aus `.agents/TASKS.md` (Abschnitt „Open", Stand 2026-09-02)

| # | Punkt | Scope |
|---|---|---|
| 1 | Asset-/Datenquellen-Härtung: alle API-, Datei- und Bildpfade auditieren; fehlende Mitspieler-/Skill-Icons; Runenwahl symmetrisch; Item-Icon-Überlagerungen (beansprucht 2026-09-02, Arbeitsbaum enthält uncommittete Änderungen) | data_dragon, match_history, profile_parser, recommendations, ui |
| 2 | op.gg-Summoner-Lookup ohne LCU-Kontext als Rückfall der Profil-Suche (Parse.bot-Pfad entfallen, D-50; das Saison-Archiv D-53 liest dieselbe Seite) | season_archive.rs, profile-view.js, Fixtures |
| 3 | dpm.lol / League of Graphs bleiben ohne verifizierten keylosen Zugang aus (Handoff 2026-09-06) — erneut prüfen, sobald ein öffentlicher Endpunkt belegt ist | recommendations.rs |
| 4 | Match-V5-Backfill: `rejected` zählen, Early-Stop nicht bei verworfener Seite, `truncated`-Flag bei 200er-Deckel, `needs_damage_backfill` begrenzen | match_history.rs, riot_api.rs |
| 5 | Riot-Web-API: 403/429 als Fehler durchreichen; Pacing gegen Dev-Key-Limit (100 req/120 s) | riot_api.rs |
| 6 | Beobachtung: op.gg liefert für Mayhem alte Patch-Generation (16.15) mit winziger Stichprobe — Mindeststichprobe oder Patch-Kennzeichnung erst nach Beleg | recommendations.rs, main.js |
| 7 | Mayhem-Tier-Zuordnung der letzten Karte läuft bis `html.len()` — erst mit Live-Abgriff belegen | mayhem.rs |

### Aus TECHNICAL_DEBT_AUDIT (2026-08-05) und REVIEW (2026-08-01), soweit nicht erledigt

- ~290 `unwrap()`-Aufrufe im Rust-Code (Audit zählte 149; heute mehr), keine zentrale Fehlerstrategie (A-1).
- Netzwerkabhängige Provider-Tests statt Fixtures (TD-13); keine Frontend-Coverage-Messung (TD-12).
- Gemischte Kommentarsprache Deutsch/Englisch (TD-15); README-Event-Doku periodisch veraltet (TD-14).
- `rebuild_history.ps1`/`rerun_actions.ps1` (REVIEW CR-09/CR-10: destruktive Skripte ohne Guards), `db_dump.txt`, `agent_memory.json`, `extract.py`, `fix_imports.py` — beim Neuaufbau des Arbeitsordners am 2026-09-03 aus dem Repo entfernt (erledigt).
- Riot-Root-Zertifikat pinnen (D-30).
- Entscheidung zu den Schreibpfaden `import_runes`/`import_spells`/`set_borderless_windowed` (D-01).
- Riot-Key-Eingabe nach Entfernung der Settings-Karte (D-06) — unklar.
- Roadmap-Punkt „Phase 4: Auto-Update, Code-Signing, NSIS-Installer" im README offen (Auto-Update per D-05 bewusst verschoben).
- Recherche-Gaps ohne Umsetzung: Vision/KP- und CS/min-Overlay, Rollenverteilung (siehe RESEARCH-SUMMARY.md §4.2).
