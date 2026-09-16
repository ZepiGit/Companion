# Handoff: Freies Fenster + Blitz-Profil + Build-Detail-Redesign (2026-08-21)

**Agenten:** Claude (Orchestrator + Profil-Frontend-Kern, Verdrahtung, Tests), DeepSeek V4 Flash 0731 über `TokenRouter🐳`: ds-window (w57:p1), ds-backend (w57:p2), ds-build (w57:p3). Wellen-Plan mit disjunkten Datei-Paketen im gemeinsamen Worktree.

## 1. Fenster wieder frei skalierbar (ds-window + Claude)

- `src-tauri/src/main.rs`: `MAIN_ASPECT_*`, `is_portrait_ratio`, `portrait_size`, Resized-Korrektur + `last_size` ersatzlos entfernt; window_tests auf Config-Checks reduziert (Min-Größe 360×640 bleibt, 1080p-Fit bleibt).
- `tauri.conf.json`: `maximizable: true`; Start 477×848 unverändert.
- Titlebar-Maximize-Button reaktiviert (Claude): `aria-disabled` + `window.aspectLocked` entfernt — window-chrome.js synct Maximize↔Restore selbst; i18n-Key `window.aspectLocked` gelöscht.
- `ui/tests/feature-regressions.test.mjs`: Titlebar-Test auf den neuen Vertrag (maximizable true, kein Ratio-Gate, `portrait_size` darf nicht zurückkommen).
- AGENTS.md-Passus aktualisiert: responsiv von 360px bis Desktop-breit.

## 2. Profil im Blitz-Layout

**Backend (ds-backend):**
- Migration **v6** `rank_history` (angehängt, nichts gesquasht) + Index (puuid, queue, captured_at).
- Neue Commands in `match_history.rs`: `get_profile_stats(puuid?, limit)` → `{championPerformance, recentlyPlayedWith, queueRecords, recentByQueue}` (SQL-Aggregation über matches/match_participants); `record_rank_snapshot(...)` → schreibt nur bei geändertem (tier, division, lp), `{stored: bool}`; `get_rank_history(puuid, queue, limit)` aufsteigend, camelCase, Degradationsregel (fehlende Felder weggelassen). Unit-Tests: Aggregation, Mitspieler-Filter, Snapshot-Dedup, Reihenfolge.
- Registrierung in main.rs + **Snapshot-Hook** in `game_watcher.rs::get_profile` (Claude): Queue-Keys sind die kurzen Profil-Keys `"solo"`/`"flex"`; nur das EIGENE Profil schreibt; Best-Effort.

**Frontend (Claude):**
- `ui/profile-view.js`: Sidebar-Modul (`profileSidebarSections`): LP-Sparkline (Inline-SVG) + „View full history", Queue-Bilanzen, Recent-8-Strip (Win/Loss-Ring), Champion-Performance (4 ↔ 20, Show more), Recently Played With; Untertabs `profileSubTabs` (Overview/Champion Pool/LP History, tablist + Roving Focus); Vollansichten `championPoolView`, `lpHistoryView`; `matchBadges` (MVP/CS Master/Good Damage/Cash Money — konservative Eigenwert-Heuristiken, max. 2 Chips) + DPM/GPM in `matchRow`.
- `ui/main.js::renderProfile`: eigenes Profil = Untertabs + `.profile-layout` (Grid: Sidebar 300px | Matchliste ab 900px Fensterbreite, darunter gestapelt); Aggregat-Fetch parallel mit profileSession-Seq-Guard; Fremdprofil unverändert einspaltig.
- `ui/profile.css` (NEU, in index.html verlinkt): gesamtes Profil-Layout; überschreibt die 640px-Deckelung von `.profile-panel` ab 900px (→1100px). Zustandsfarben nur über Token.
- i18n: ~23 neue Keys (profile.tabs.*, profile.side.*, badge.*, profile.dpm/gpm/csmin …) in {en,de,es,ko} + im Sprachen-Vollständigkeitstest gelistet.

## 3. Build-Detail-Redesign (ds-build)

- Volles Runen-Board je Runenseite: Primärbaum mit allen Slot-Reihen (gewählt = farbig+Ring, ungewählt = grayscale/gedimmt), Sekundärbaum, Stat-Shard-Spalte; WR/Pick/Games-Chips bleiben. `LolData.runeTrees` (rohe runesReforged) additiv in shared.js.
- Spells: Zeile je Kombination mit WR% + Games.
- Items: Sektionen Starting/Build Order (Pfeil-Separator)/Completed/Situational aus vorhandenen rec-Feldern.
- Skill Order: Max-Order-Kopf (Q→W→E + WR/Games) + 18-Level-Grid (Q/W/E/R, Ability-Farbtoken).
- Genutzt von Champions- UND Live-Tab (klappt bei 360px um).

## Preview/Test-Infrastruktur

- `tools/preview/`: Responder für die 3 neuen Commands (ds-backend), `ownProfile`-Fixture (Claude) — `get_profile` liefert in verbundenen Szenarien jetzt ein Profil (disconnected bleibt null → Leerzustand gedeckt); Mock-Champion-Katalog um Sivir/Janna/Caitlyn/Katarina erweitert.
- `tests/preview/interaction-manifest.js`: neue Klasse `quick-pick-favorites` (5 qp-Sterne, rendern erst seit der Profil-Fixture).
- Bottom-Sheet-Geometrie-Test entflakt (Transition: erst messen, wenn Position 2 Frames stabil).
- **Snapshots bewusst regeneriert** (Rec-Redesign + Profil + Titlebar); Stabilität per Doppellauf belegt (31/31, 31/31).

## Verifikation

- `npm run verify` (node 157 + HMR + Playwright 31) und Rust-Gate (test/clippy/fmt) — Ergebnisse im Sitzungsprotokoll; Browser-verifiziert: 477×848 (einspaltig), 1200×900 (Zweispalter, keine Overflows, kein hScroll), Champ-Select-Board, Profil-Untertabs.

## Offen / Notizen

- LP-Historie füllt sich erst ab jetzt (Snapshots beim Profil-Laden); Leerzustände sind gedeckt.
- Badges sind lokale Eigenwert-Heuristiken (Schwellen in `matchBadges`) — bewusst ohne Team-Vergleich (Teamdaten lädt erst das Detail-Panel).
- Teilnehmer-Namen INLINE in der Match-Zeile (Blitz zeigt 2×5 Spalten) wurden bewusst NICHT ergänzt: pro Zeile ein zusätzlicher DB-Read; die aufklappbaren Details zeigen beide Teams bereits.
- GitHub-CI weiterhin durch Account-Billing blockiert (Jobs starten nicht).
