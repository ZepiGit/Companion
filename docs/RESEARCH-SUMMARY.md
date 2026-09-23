# LoL Companion — Konsolidierte Produkt- und Konkurrenzrecherche

Stand: 2026-09-03. Dieses Dokument fasst die Recherche-Dokumente aus `docs/product-research/`,
`docs/research/`, `COMPETITOR_FEATURE_ANALYSIS.md`, `docs/UX_OPPORTUNITIES.md`,
`docs/BLITZ-2.0-CONCEPT.md` und `docs/INGAME_OVERLAYS.md` zusammen. Es ersetzt diese Einzeldokumente.
Alle Aussagen stammen aus den Quellen; wo der Code heute etwas anderes zeigt als die Recherche
behauptet, steht das im Abschnitt „Widersprüche".

## 1. Recherche-Wellen im Überblick

| Datum | Dokument(e) | Fragestellung | Ergebnis in einem Satz |
|---|---|---|---|
| 2026-06-13 | `BLITZ-2.0-CONCEPT.md` | Wohin soll die App wachsen? | „Blitz 2.0" ist der Reifegrad derselben App (neue Tabs im Tauri-Fenster), kein zweites Produkt; zwei harte Grenzen: keine Live-Augment-Erkennung read-only, Tier-Listen brauchen eine Datenpipeline. |
| 2026-06-16 | `INGAME_OVERLAYS.md` | Welche der 8 vorgeschlagenen Overlays sind mit `allgamedata` baubar? | Vier baubar (Objektiv-/Death-/Inhibitor-Timer, Skill-Order, Item-Wert-Differenz), zwei bereits vorhanden, zwei nicht baubar (Ult-Timer, Jungle-Camps). |
| 2026-08-02 | `COMPETITOR_FEATURE_ANALYSIS.md` | Funktionsinventar OP.GG / Blitz / Porofessor vs. Companion, inkl. lokaler Prüfung der installierten Blitz-App | Kern-Parität bei Empfehlungen, Overlays, Loadscreen; Abstand bei Auto-Import, Jungle-Tracking, Web-Plattform, Coaching — teils bewusst. |
| 2026-08-02 | `docs/research/2026-08-02-last30days-*.md` | Öffentliches Nutzer-Feedback und Feature-Requests der letzten 30 Tage | Nutzer beklagen RAM-Verbrauch und Werbung der Overwolf-/Electron-Apps; Trend zu schlanken Standalone-Apps; für Companion zählen Zuverlässigkeit von Zustand, Patch-Frische und erklärbare Empfehlungen mehr als neue Breite. |
| 2026-08-05 | `UX_OPPORTUNITIES.md` | UX-Audit ohne Codeänderung | Hauptrisiko ist nicht fehlende Funktion, sondern dass der Nutzer den Wert über zu viele Flächen zusammensetzen muss; Loop „Kontext → Empfehlung → speichern → im Spiel → lernen". |
| 2026-08-15 | `docs/product-research/*` (Feature Landscape, Opportunities, Competitor Matrix, Overlay Providers) | 35–50 Anbieter, 8 Domänen, Feature-Gaps | 7 als „unique" eingestufte Companion-Features; 17 Opportunities (6 stark, 11 interessant); 12 abgelehnte Ideen. |
| 2026-08-15 | `docs/research/*` (FINAL_REPORT, RECOMMENDATIONS, SOURCES, ecosystem/league/projects) | Wissensbasis LCU/Riot Client/CDragon/Data Dragon + Referenzprojekte (Joi, LeagueJax, LeaguePrank, …) | Vier konkrete Verbesserungskandidaten (R1, R2, W3, W4), davon R1/W3 noch am selben Tag umgesetzt. |

## 2. Wettbewerber-Matrix

Quellen: `COMPETITOR_MATRIX.md`, `OVERLAY_PROVIDERS_MAP.md`, `OVERLAY_RESEARCH_SUMMARY.md`,
`COMPETITOR_FEATURE_ANALYSIS.md` (inkl. lokaler Blitz-Prüfung), `FEATURE_OVERLAP_ANALYSIS.md`.
Speicherwerte sind Angaben aus Anbieter-/Vergleichsartikeln, nicht selbst gemessen.

| Tool | Plattform / Technik | Vanguard-Grenze | Overlay-Kern | Besonderheiten | Geschäftsmodell |
|---|---|---|---|---|---|
| **LoL Companion** | Standalone, Tauri 2 (Rust + WebView), ~200 MB laut Recherche | LCU + Live Client Data (Port 2999) + öffentliche Stats-Seiten; kein Memory-Read, keine Injection, kein Input | Item-Progress, Objektiv-/Death-/Inhibitor-Timer, Skill-Order-Hinweis, Item-Wert-Differenz, Mayhem/Arena-Augment-Tiers, Loadscreen-Stats | 4 Build-Provider, Draft-Intelligence, SQLite-Historie mit Item-Timeline, Profil-Hintergrund aus Splash | kostenlos, Open Source, werbefrei |
| **Blitz.gg** | Electron + native Overlay-/Injector-Komponenten (Dateinamen lokal gesichtet), ~800 MB | Client-Write: Auto-Import Runen/Items/Spells; Overlay-Technik nicht belegt | Minimap-/Jungle-Timer, Ultimate-Timer, Benchmarking, Jungle Pathing, ARAM Health Timer, Trinket Reminder, Augment-Overlay | umfangreichste Overlay-Galerie; Werbung + „Remove Ads with Premium" sichtbar | Free (Ads) + Premium |
| **Porofessor.gg** | Overwolf und Standalone-Variante, ~1000 MB | Client-Write (Import), Overwolf-Overlay | Gold-/CS-Tracking, Jungle-Timer, Live Stats | stärkstes Pre-Game-Scouting (Player Tags, Pre-made-Erkennung), LFG | Free (Ads) |
| **Mobalytics** | Overwolf, ~1400 MB | Overwolf-Overlay | Gold/CS/Vision/KP-Tracker, GPI-Score | Coaching/GPI; Kritik: Ratschläge ohne Spielkontext | Free + Pro |
| **OP.GG Desktop** | Standalone Multi-Game-Launcher, ~600 MB, Windows-only | Client-Write (Auto-Config); „Enhanced Overlay" nur Fenster/Borderless | Gold-/Item-Vergleich, Jungle-/Inhibitor-Timer, Spell Tracker, Ward-/Heal-Tracker | öffentliche Web-Datenbank, Multisearch, News/Events | Free (Ads) |
| **U.GG App** | Standalone, ~500 MB | Build-Import; Vorwürfe zu Netzwerk-Scans in Nutzerreviews | Live Stats, importierte Builds | Cross-Game (Valorant, TFT), sauberste UI laut Reviews | Free + Plus |
| **iTero AI Coach** | Electron, ~650 MB | unklar | Gold Tracker, Matchup-Stats pro Level | AI-Coaching/Drafting, Trendsetter Richtung Standalone | unklar |
| **Zar.gg** | Standalone, ~400 MB | unklar | CS/Gold/KP-Tracker, Playstyle-Reminder | AI-Coaching | Free + Prime |
| **Facecheck** | Overwolf | Overwolf | minimalistisch | Matchup-Tipps | Free |
| Weitere Overlay-Apps | MetaBot.GG, Sigma LoL, Team Advisor, Nemo.gg, buildzcrank, TH.GL, Tracker.gg, Proview, LeagueBroadcast, Open League Overlay, Orca, LeagueTools, Hexgate | — | — | Hexgate/buildzcrank: „adaptive Builds ohne Overwolf" als Trend | — |
| Stat-Websites | OP.GG, U.GG, Blitz, Porofessor, League of Graphs, Deeplol, Champion.gg, LoLalytics, Runes.lol, Mobafire, ProBuilds, Counterstats, WhatIsMyMMR | — | — | u.gg, League of Graphs und LoLalytics blocken externe Clients per Cloudflare (README, Commit 2026-07-11 „lolalytics entfernt") | — |
| Referenzprojekte (Open Source) | LeagueJax (Tauri, nächster Verwandter), Joi, LeaguePrank, LeagueStats, LoL_DDragon, LeagueClientDebugger, Pengu Loader, Deceive u. a. | — | — | Quellen für LCU-Verhalten; Manipulations-Fähigkeiten nur zum Protokollverständnis | — |

Vanguard-Einordnung: Nur Companion (und laut Recherche TH.GL/buildzcrank) verzichten auf
Overwolf und Client-Writes. Für die Blitz-Overlays gilt: Funktionsgleichheit bedeutet nicht
gleiche Sicherheitsgrenze; die lokale Prüfung fand Injector-Komponenten, die Laufzeittechnik ist
damit nicht bewiesen.

### 2.1 Feature-Vergleich Overlay (Stand der Recherche 2026-08-15)

| Feature | Companion | Blitz | Porofessor | Mobalytics | OP.GG | U.GG | Zar |
|---|---|---|---|---|---|---|---|
| Item-Progress / Kaufhilfe | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Objektiv-/Death-Timer | ✓ | ✓ | ✓ | ✓ | ✓ (Jungle/Inhib) | ✗ | ✓ |
| Gold-/Item-Differenz | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Skill-Order-Hinweis live | ✓ (als „unique" bewertet) | statisch | ✗ | ✗ | ✓ laut Feature-Analyse | ✗ | ✗ |
| Vision/KP-Tracker | ✗ | ✓ | ✓ | ✓ | ✓ | ✗ | ✓ |
| CS/min-Tracker | ✗ (nur Profil) | ✓ | ✓ | ✓ | ✓ | ✗ | ✓ |
| Ultimate-Timer | ✗ (nicht baubar) | ✓ | ✗ | ✗ | Spell Tracker | ✗ | ✗ |
| Jungle-Camp-Timer / Pathing | ✗ (nicht baubar) | ✓ | ✓ | ✗ | ✓ | ✗ | ✗ |
| ARAM Health-Relic-Timer | ✗ | ✓ | ✗ | ✗ | ✓ | ✗ | ✗ |
| Mayhem-Augment-Tiers champion-spezifisch | ✓ | global | ✗ | ✗ | ✗ | teilweise | ✗ |
| Loadscreen-Spielerstatistik | ✓ | ✓ | ✓ | ✓ | ✓ | ✗ | ✗ |

Die Widersprüche zwischen den Recherche-Dokumenten (COMPETITOR_MATRIX nennt den Skill-Order-Hinweis
„unique", COMPETITOR_FEATURE_ANALYSIS bescheinigt OP.GG und Blitz dieselbe Funktion) sind in der
Tabelle sichtbar belassen.

### 2.2 Champ Select, Profil, Match History

| Bereich | Companion hat | Wettbewerber zusätzlich | Bewertung in den Quellen |
|---|---|---|---|
| Champ Select | LCU-WS-Erkennung, Empfehlungen (Provider wählbar), Gegner-Matchups, Synergien/Counter, Team-Traits, Lobby-Scout, seit 09/2026 Pick-Advisor + Draft-Board | Auto-Apply Runen/Spells/Items (OP.GG, Blitz, Porofessor), externe Historie aller 10 Spieler | Auto-Apply als bewusste Grenze deklariert; strukturierter Draft-Assistent als P1-Chance (umgesetzt) |
| Profil | Riot-ID, Level, Ranked Solo/Flex, Mastery, Rang-Trend, Splash-Hintergrund, Sammlung, Champion-Pool, Performance (50 Spiele) | Rollenverteilung, Mastery-Gesamtscore, öffentliche Suche ohne Client | Rollenverteilung und Collection-Summary als „Sprint 1" empfohlen |
| Match History | SQLite-Persistenz, Queue-Filter, Item-/Skill-Timeline, KDA/CS/Schaden, Gold-Kurve (Riot-Key) | Performance-Trends-Graphen, Damage-Charts, Heatmaps, Replay-Bibliothek | Performance-Trends als starke Erweiterung; Coaching-Produkt als größtes sinnvolles Gap |
| Tier-Listen | Rift/ARAM/Arena, Mayhem-Augment-Hub, Rang-/Regionsfilter, Trends über Patches | Tier-Liste nach Rang/Region mit Win/Pick/Ban-Spalten | teils über Parse.bot-Quellen (dpm.lol, Mobalytics, LoG) seit 2026-09-02 abgedeckt |

## 3. Nutzer-Feedback im Ökosystem (Last30Days, Fenster 2026-07-03 bis 2026-08-02)

Die Lane-A-Recherche (Reddit/Community) wurde ohne Ergebnis abgebrochen; Lane B (Produkt-Feedback,
20 Belege) und Lane C (GitHub/Foren, 23 Belege) liegen vor. Kernaussagen:

- Blitz: hoher RAM-Verbrauch, Frame-Drops, aufdringliche Werbung; gleichzeitig geschätzt für „set and forget"-Auto-Import.
- OP.GG: Overlay erscheint nicht (Focus Mode, Admin-Rechte), nur Fenster-/Borderless-Modus, Windows-only.
- Porofessor: bestes Pre-Game-Scouting, Overwolf-Abhängigkeit als Kritikpunkt.
- Allgemein: Trend zu schlanken Standalone-Apps (iTero, Hexgate); Wunsch nach adaptivem Coaching statt statischen Imports.
- Für Companion abgeleitete Prioritäten (Lane C): deterministische LCU-/Prozess-Erkennung mit Fail-closed, Patch-/Frische-Kennzeichnung, erklärbare Empfehlungen, Fail-safe-Overlays, Settings auch offline erreichbar, Keys lokal.

## 4. Bewertete Feature-Ideen — Status

Status gegen den Code-/Changelog-Stand vom 2026-09-02 geprüft. „Umgesetzt" heißt: im Repo belegt;
„offen": in der Recherche empfohlen, keine Umsetzung gefunden; „verworfen": mit Grund abgelehnt.

### 4.1 Umgesetzt

| Idee | Quelle / Empfehlung | Umsetzung |
|---|---|---|
| Objektiv-, Death-, Inhibitor-Timer; Skill-Order; Item-Wert-Differenz | INGAME_OVERLAYS Wellen 1–3 | Commits 2026-06-16 (Overlay-Wellen 1–3) |
| Mayhem-/Arena-Augment-Tiers getrennt | INGAME_OVERLAYS Welle 4, Blitz-Vergleich | 2026-06-16 Rebuild; champion-spezifische Live-Tiers Build 203 (2026-09-01) |
| R1 Gegner-Positionen im Champ Select lesen | docs/research RECOMMENDATIONS | 2026-08-15 (`enemy_positions`, `deriveBotDuo`) |
| W3 `position` aus role/lane ableiten | RECOMMENDATIONS | 2026-08-15 (`roleid_position`, Lane-Chip im Profil) |
| R2 `backgroundSkinId = championId*1000+skinNum` verifizieren | RECOMMENDATIONS | als Doku bestätigt (SUMMONER_PROFILE.md) |
| Strukturierter Draft-Assistent / Pick-Advisor | COMPETITOR_FEATURE_ANALYSIS P1; UX_OPPORTUNITIES „match workspace" | Pick-Advisor Build 203, Draft-Board Build 208 (2026-09-02) |
| Champion-Pool mit Stats (OPP-5) | FEATURE_OPPORTUNITIES | Champion-Pool-Detailpanel im Profil (2026-08-23) |
| Collection Summary (OPP-1) | FEATURE_OPPORTUNITIES | Sammlung-Tab (Skins, Icons, Ward-Skins, Emotes) 2026-08-22, Rarity-Ordnung 2026-09-01 — geht über die Empfehlung hinaus |
| Performance-Trends (OPP-4) | FEATURE_OPPORTUNITIES | Profil-Performance über die letzten 50 Spiele, Trend-Charts (Profil v2, 2026-08-22); Umfang gegenüber Empfehlung unklar |
| Zustandsklarheit, Rec-Action-Row, „nie eine leere Karte" | UX_OPPORTUNITIES P0/P1 | Improvement-Run 2026-08-20, Redesign-Audit P24 (2026-08-29) |
| Datenherkunft/Stale sichtbar | Lane C, UX P2 | `[Offline-Cache]`-Stale-Kennzeichnung (Build 203), Parse.bot-Statuszeile |
| Overlay-Setup-Preflight in Settings | UX_OPPORTUNITIES P2 | Preflight-Box, Inline-Preview (Audit 45/47, 2026-08-29) |
| Multi-Provider-Tier-Listen (dpm.lol, Mobalytics, LoG) | COMPETITOR_MATRIX „nicht eingebunden" | optional per Parse.bot-Key (Build 208, 2026-09-02) |
| Vollbild-Erkennung mit Hinweis statt Injection | COMPETITOR_FEATURE_ANALYSIS Compliance-Hinweis 2 | `win_overlay.rs` + `overlay-hint` (2026-07-09) |

### 4.2 Offen (empfohlen, nicht umgesetzt)

| Idee | Quelle | Bewertung dort | Anmerkung |
|---|---|---|---|
| Vision-Score-/KP-Tracker-Overlay (OPP-3) | FEATURE_OPPORTUNITIES, RESEARCH_COMPLETE Priorität 1 | 6–10 h, Daten liegen im `live`-Event | keine Umsetzung im Code gefunden |
| CS/min-Tracker-Overlay (OPP-16) | RESEARCH_COMPLETE Priorität 2 | 3–6 h | nur Profil-Durchschnitt vorhanden |
| Rollenverteilung im Profil (OPP-2) | FEATURE_OPPORTUNITIES „Sprint 1" | 4–8 h, Daten in SQLite | unklar — kein i18n-/Code-Beleg gefunden |
| Meta-Shift-Alerts / Patch-Impact-Ansicht (OPP-6, OPP-15, P2 „Patch-Änderungsansicht") | FEATURE_OPPORTUNITIES, COMPETITOR_FEATURE_ANALYSIS | mittel | Trends existieren, keine Benachrichtigung |
| Matchup-Tipps (Text), Counter-Picks als eigene Ansicht (OPP-7) | FEATURE_OVERLAP | externe Daten nötig | offen |
| Build-Erfolgs-Tracking pro gespeichertem Build (OPP-8), Lern-Loop | FEATURE_OPPORTUNITIES, UX P2 | Build-zu-Match-Zuordnung komplex | offen |
| Post-Game-Coaching aus eigenen Daten | COMPETITOR_FEATURE_ANALYSIS P1 | „größtes sinnvolles Gap" | nur Bausteine (Performance, Trends) |
| Web-Export teilbarer Match-/Build-Reports | COMPETITOR_FEATURE_ANALYSIS P1 | Opt-in, ohne Hosting | nur Settings-Export vorhanden |
| Queue-/Champion-Performance-Analyse (OPP-11/12), Teammate Deep Dive (OPP-10), Skin-Galerie (OPP-14) | FEATURE_OPPORTUNITIES | „interessant" | offen |
| Champion-spezifische Arena-Augment-Tiers (OPP-13) | FEATURE_OPPORTUNITIES | externe Quelle nötig | offen |
| op.gg-Summoner-Lookup ohne LCU-Kontext via Parse.bot | Handoff 2026-09-02 | Follow-up | in `.agents/TASKS.md` offen |
| W4 event-getriebene Profil-Aktualisierung | RECOMMENDATIONS | Nutzen gering | bewusst nur dokumentiert |
| Agent-Skills `lol-lcu-research` u. a. | FINAL_REPORT | erst bei Bedarf | nicht angelegt |

### 4.3 Bewusst verworfen

| Idee | Grund | Quelle |
|---|---|---|
| Ultimate-/Spell-Cooldown-Tracker (eigene und gegnerische) | Live Client Data liefert keine Cooldowns/Cast-Events; nur per Memory-Read möglich; Riot-DevRel-Verbot für Enemy-Ult-Tracking | INGAME_OVERLAYS #7 |
| Jungle-Camp-Timer, Minimap-Positionierung, Jungle Pathing | keine Camp-Events, keine Koordinaten in der API | INGAME_OVERLAYS #4, COMPETITOR_FEATURE_ANALYSIS |
| ARAM Health-Relic-Timer | keine Aufnahme-Events, Timer würde driften; höchstens als markierte Schätzung | INGAME_OVERLAYS #1 |
| Live-Erkennung angebotener Augmente (Arena/Mayhem) | nicht in der API; Screen-Capture/OCR zunächst verworfen, seit 2026-09-23 per read-only Fensteraufnahme umgesetzt (DECISIONS D-55) | BLITZ-2.0-CONCEPT §0, D-55 |
| DirectX-/Vulkan-Overlay-Injection für exklusives Vollbild | Injection in den LoL-Prozess, Vanguard-Risiko; Fenster-Manager-Lösung plus Hinweis gewählt | DIRECTX_OVERLAY_IMPLEMENTATION (status: rejected), FULLSCREEN_OVERLAY_SOLUTION |
| Profil-Hintergrund setzen (POST), Auto-Accept, Auto-Ban/Pick, Skin-Changer, Client-Bypass, Hooks | Client-/Account-Mutation bzw. Gameplay-Automation, Vanguard | REJECTED_IDEAS.md, FEATURE_OPPORTUNITIES „Rejected" |
| MMR-Rechner, Account-Alter | kein LCU-Endpunkt / Riot-Key nötig | FEATURE_OPPORTUNITIES |
| Duo-Partner-Statistik, Club/Team, LFG, öffentliche Web-Profile, Multi-Game-Launcher, News/Events | außerhalb der Produktgrenze; Hosting/Moderation/Datenschutz wären ein eigenes Programm | FEATURE_OPPORTUNITIES, COMPETITOR_FEATURE_ANALYSIS Abschnitt B |
| CommunityDragon `champion-splashes` als Bildquelle | jetzt metadata-only; Data Dragon bevorzugt | REJECTED_IDEAS.md |
| Feature-Sammelsurium („alles übernehmen") | Produktidentität | REJECTED_IDEAS.md |
| Compare-Tab mit Mock-Daten | nur ein Champion-Paar hinterlegt, als vollständiges Feature präsentiert (Review CR-05) | REVIEW.md; Entfernung 2026-08-15 |
| Auto-Import von Runen/Spells/Items als beworbene Kernfunktion | widerspricht dem Read-only-Versprechen laut Feature-Analyse | COMPETITOR_FEATURE_ANALYSIS Abschnitt B — siehe Widerspruch unten |

## 5. Technische Erkenntnisse aus der Wissensbasis (docs/research, 2026-08-15)

- `backgroundSkinId = championId*1000 + skinNum`; Splash über Data Dragon, CDragon `champion-splashes` unbrauchbar.
- Zuverlässigste Rollenquelle im Spiel ist Live-Client `position`; post-game nur `role`/`lane` (roleid-Tabelle); im Champ Select `assignedPosition` je Team.
- Gameflow-State-Machine und LCU-WebSocket-Events sind in `ecosystem/LCU.md` und `league/GAMEFLOW.md` katalogisiert; maschinenlesbar in `resources/knowledge/*.json`.
- Source-of-Truth-Reihenfolge: reales Client-Verhalten > aktuelle LCU-/Riot-Doku > CommunityDragon > aktive Open-Source-Projekte > alte Projekte.
- `allgamedata` (1×/s) enthält alles, was die Live-Overlays brauchen: `activePlayer.abilities`, `allPlayers[].items[].price`, `respawnTimer`, `events`, `gameData.gameMode`.

## 6. Quellen

Primärquellen: LCU Docs (lcu.kebs.dev), Riot Client Docs (riotclient.kebs.dev), KebsCS lcu-and-riotclient-api (Swagger), CommunityDragon-Dokumentation, Data Dragon, Riot Developer Portal (Live Client Data, Match-v5).
Referenzprojekte: LeagueJax, Joi, LeaguePrank, LeagueStats, LoL_DDragon, LeagueClientDebugger, league-profile-tool, riot-api-libraries (roleid).
Wettbewerber-Seiten: op.gg/desktop (Features, Status, Patch Notes, Help Center), blitz.gg/lol und blitz.gg/overlays/lol, porofessor.gg/download, mobalytics.gg/lol-overlay, u.gg/app, zar.gg, th.gl/companion-app, Overwolf-App-Verzeichnis, iTero- und buildzcrank-Vergleichsartikel; lokal installierte Blitz-App (2.1.606 / v3.0.0-beta) am 2026-08-02.
Nutzer-Feedback: Last30Days-Engine 3.18.4 (GitHub, HN, Reddit, keyless), 23 GitHub-Issues/PRs 2026-07-03 bis 2026-08-02, OP.GG-Zendesk, Hexgate/buildzcrank/eloking/1v9-Artikel; vollständige URL-Listen in den Original-Ledgern (`docs/research/2026-08-02-last30days-requests-forums.md`, `OVERLAY_RESEARCH_SUMMARY.md` Scrape-IDs).

## 7. Widersprüche und veraltete Aussagen

1. **Read-only vs. Auto-Import:** COMPETITOR_FEATURE_ANALYSIS führt „Runen/Spells automatisch anwenden: Nein, absichtlich". Der Code hat jedoch seit 2026-08-01 die Commands `import_runes`/`import_spells` (LCU POST/PATCH auf `/lol-perks/v1/pages`) und einen Button „Auto-Import Runes & Spells" (`ui/index.html`, `btn-auto-import`), im README als Command dokumentiert. Die Recherche und CLAUDE.md („no writes to the game client") beschreiben den Code nicht korrekt.
2. **„Unique"-Bewertungen** der COMPETITOR_MATRIX (Skill-Order-Hinweis, SQLite-Persistenz, 4 Provider) stehen im Widerspruch zur Feature-Analyse (OP.GG/Blitz haben Skill-Order-Hilfe) und sind teils Marketing-Zuspitzungen; sie sollten nicht weiterverwendet werden.
3. **Abgelehnte Sammlungs-Ideen wurden umgesetzt:** FEATURE_OPPORTUNITIES lehnt Ward-Skin-, Emote- und Chroma-Zählung als „low value" ab; der Sammlung-Tab zeigt seit 2026-08-22 Ward-Skins und Emotes.
4. **Compare-Tab:** UX_OPPORTUNITIES (2026-08-05) diskutiert Compare ausführlich; der Tab wurde am 2026-08-15 entfernt.
5. **Navigationsvorschlag Prepare/Live/Review** (UX_OPPORTUNITIES) wurde nicht übernommen; stattdessen Redesign 2026 mit Nav-Rail Live/Champions/Builds/Profil/Settings.
6. **Speicherwerte** (~200 MB Companion, ~800 MB Blitz …) stammen aus Anbieter-/Blog-Artikeln, nicht aus eigener Messung; OVERLAY_RESEARCH_SUMMARY und RESEARCH_COMPLETE nennen unterschiedliche Zahlen für MetaBot/TH.GL.
7. **Provider-Zahl:** README nennt op.gg, blitz.gg, deeplol.gg (3) plus probuildstats; Recherche zählt 4 Provider; mit Parse.bot kommen dpm.lol und Mobalytics hinzu.
