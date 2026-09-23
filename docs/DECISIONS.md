# LoL Companion — Architektur- und Produktentscheidungen

Stand: 2026-09-04. Kompakte ADR-Sammlung, konsolidiert aus `docs/REFACTOR-ENTSCHEIDUNGEN.md`,
`docs/UEBERGABE-REFACTORING.md`, `docs/FULLSCREEN_OVERLAY_SOLUTION.md`,
`docs/DIRECTX_OVERLAY_IMPLEMENTATION.md`, `docs/TECHNICAL_DEBT_AUDIT.md`, `AUDIT.md`, `REVIEW.md`,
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

**D-08 Modi als eigene Zustände (2026-08-29 bis 2026-09-01)** — Rift/ARAM/Mayhem/Arena sind eigene
Modus-Werte (`mode_v1`), Mayhem kein ARAM-Flag; Tier-Skala modusabhängig; Augments nur Arena.
Nutzerentscheid 2026-09-01: ARAM ohne Runen-Sektion (obwohl op.gg Runen liefert; Payload bleibt).
Mayhem nutzt ARAM-Itemdaten, weil op.gg keine Mayhem-Items hat. Arena mit GLOBAL-Fallback bei 4xx.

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

**D-20 Tauri 2 + Rust-Backend, Vanilla-JS-Frontend ohne Bundler (2026-06-11)** — Grund: kleiner
Speicherbedarf, kein Overwolf/Electron; `check:js` ist `node --check`, Vite nur als Dev-Server für
Tauri `devUrl` und die Live Suite.

**D-21 Events statt Polling Backend→Frontend (2026-06)** — Backend emittiert `status`, `summoner`,
`gameflow`, `champ-select`, `live` (1 s Live-Client-Poll), `overlay-hint` usw.; Frontend lauscht.
Ergänzt 2026-08-15 durch `replay_runtime_snapshot`, weil Startereignisse vor dem verzögerten Laden
der Skripte verloren gingen (REVIEW CR-02).

**D-22 `AppState` mit einem Lock pro Feld (2026-08-01)** — Statt modulweiter Statics ein Tauri-State;
kein Sammel-`Mutex<Inner>`, weil das unabhängige Sperren zusammenlegte und eine Deadlock-Fläche
schaffte. Locks kurz, nie über `await`. Commands nehmen `AppHandle`, nicht `State<'_>`, damit async
Commands kein `Result` zurückgeben müssen. Bewusst nicht migriert: `win_overlay::APP_HANDLE`
(Win32-Callback ohne user-data) und die `OnceLock<reqwest::Client>`-Pools.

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

**D-26 JS bleibt klassische Skripte, keine ES-Module (2026-08-01)** — Split von `main.js` über die
`ENTRYPOINTS`-Liste in `storage.js`. Grund: alle UI-Dateien teilen den globalen Scope, kein Test führt
`main.js` aus (Regex-Tests), eine kaputte Modulauflösung wäre grün und die App tot. Ehrlich benannt:
Gewinn ist Lesbarkeit, nicht Kapselung. Top-Level-`let` ist nicht gehoistet — Ladereihenfolge zählt.

**D-27 Sechs Commands bleiben `Option<T>` statt `Result` (2026-08-01)** — Frontend wertet `null` als
„Client getrennt"; `get_match_detail` fällt bei `null` auf die SQLite-Kopie zurück. Für Schritt 3
(Typsicherheit) verbindlich.

**D-28 Overlay über Fenstermanager, nicht über Injection (2026-07-09, bekräftigt 2026-08-05)** —
`WS_EX_NOACTIVATE/TOOLWINDOW/TOPMOST` + `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` statt reinem
Polling; exklusives Vollbild wird erkannt (`exclusive_fullscreen_signal`) und per `overlay-hint`
gemeldet. DirectX/Vulkan-Hooks (MinHook, ImGui, DLL-Injection) als Plan dokumentiert und verworfen
(`status: rejected`). Ergänzend seit 2026-08-05 der Opt-in-Command, `game.cfg` auf Borderless zu
stellen (siehe Widerspruch in D-01).

**D-29 Loadscreen-Overlay (2026-06-16, 2026-07-10)** — Sofort beim Ladebeginn anzeigen, Mindestdauer
garantieren, bei echtem Spielstart ausblenden; Multi-Monitor. Grund: Porofessor-Parität ohne Warten
auf Spielerdaten.

**D-30 Riot-Zertifikate (offen)** — `local_http` akzeptiert Riots selbstsignierte Zertifikate;
Produktiv-TODO: Root-Zertifikat pinnen.

**D-31 Provider-Retry (2026-08-21)** — `get_with_retry`: bis zu 2 Wiederholungen (400/900 ms) bei
5xx/Timeout/Connect, nie bei 4xx inkl. 429. Offline-Stale-Cache mit `stale: true` (Build 203).

**D-32 Build-Nummer als Teil der Versionsidentität (REVIEW CR-01 2026-08-01, umgesetzt bis
2026-08-15)** — CI setzt `LOLCOMPANION_BUILD_NUMBER`, Updater vergleicht (semver, build). Grund:
`v0.1.0-build.N`-Releases wurden sonst nie als neuer erkannt. Releases sind seit 2026-07-09
versioniert/immutable statt rollendem „latest".

**D-33 Shippable Exe nur über `npm run live:build` (2026-08-20)** — `cargo build --release` bleibt auf
`cfg(dev)` und lädt die Vite-devUrl; Konvention: neueste Exe immer direkt in `%OUT%`.

**D-34 Fehlerbehandlung im Backend (2026-08-05)** — `thiserror`-Fehlertypen (zuerst `GameConfigError`),
`tracing` statt `println`, `tokio::fs`, 5-s-Cache für Config-Reads, Registry-Lookup für den
LoL-Pfad.

**D-35 CSP aktiv (2026-07-08)** — `csp` in `tauri.conf.json` gesetzt (`default-src 'self'`, Data
Dragon/CDragon in `img-src`). TECHNICAL_DEBT_AUDIT meldete `csp: null` — heute nicht mehr zutreffend.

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

**D-50 Automatische Providerwahl statt Nutzerauswahl (2026-09-08)** — Parse.bot (Key, Settings-
Karte, `parsebot.rs`) ist ersatzlos entfernt; Mobalytics (`mobalytics_direct.rs`, öffentliche
Widget-GraphQL) und Lolalytics (`lolalytics_direct.rs`) laufen keyless. Das Backend wählt pro
Anfrage die frischeste vollständige Antwort (Patch, Kontext, Vollständigkeit) über alle Provider
und fällt geordnet zurück; die UI zeigt die tatsächliche Herkunft je Sektion als aufklappbare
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
- 19 Tauri-`listen()`-Aufrufe ohne `unlisten()` (TD-5); Single-Writer-per-Key über drei Fenster nicht erzwungen (A-2).
- Netzwerkabhängige Provider-Tests statt Fixtures (TD-13); keine Frontend-Coverage-Messung (TD-12).
- Gemischte Kommentarsprache Deutsch/Englisch (TD-15); README-Event-Doku periodisch veraltet (TD-14).
- `rebuild_history.ps1`/`rerun_actions.ps1` (REVIEW CR-09/CR-10: destruktive Skripte ohne Guards), `db_dump.txt`, `agent_memory.json`, `extract.py`, `fix_imports.py` — beim Neuaufbau des Arbeitsordners am 2026-09-03 aus dem Repo entfernt (erledigt).
- Riot-Root-Zertifikat pinnen (D-30).
- Entscheidung zu den Schreibpfaden `import_runes`/`import_spells`/`set_borderless_windowed` (D-01).
- Riot-Key-Eingabe nach Entfernung der Settings-Karte (D-06) — unklar.
- Roadmap-Punkt „Phase 4: Auto-Update, Code-Signing, NSIS-Installer" im README offen (Auto-Update per D-05 bewusst verschoben).
- Recherche-Gaps ohne Umsetzung: Vision/KP- und CS/min-Overlay, Rollenverteilung (siehe RESEARCH-SUMMARY.md §4.2).
