# Release 195 — Profil-, Champion-Pool- und Collection-Fixes handoff

## Scope and acceptance criteria

Fünf korrigierte bzw. erweiterte Verhaltensweisen (Auftrag „Release 195"):

1. **Recently Played With**: Alle Mitspieler mit Namen und ≥2 gemeinsamen Spielen
   auf demselben Team werden aggregiert — auch solche ohne echte PUUID
   (Ersatzschlüssel `#<participantId>`). Der eigene Spieler ist ausgeschlossen,
   auch wenn er selbst unter einem Ersatzschlüssel doppelt geführt ist.
2. **Saisons**: `get_season_ranks` liefert neben aktuell + Vorjahr auch ältere
   platzierte Saisons; die laufende Saison 2026 ist im Profil-Kopf eindeutig
   als AKTIV markiert und steht nicht unter „Frühere Seasons".
3. **Layout**: Profil-Panel voll breit bis 1440px; Collection zeigt 5–8 Skin-
   Karten pro Reihe (1080er Mindestfenster ⇒ 5, 1568er Referenz ⇒ 8); der
   Champion-Pool ist ein responsives Grid statt einer gestauchten 1-Spalten-
   Liste.
4. **Champion Pool**: Jede Zeile ist eine Schaltfläche (role=button, Enter/
   Space, aria-expanded) und klappt ein Detailpanel auf: Mastery, KDA/CS/min/
   DPM/Gold/min-Schnitte, Winrate-Balken mit Bilanz, die letzten Partien auf
   genau diesem Champion und ein Schnellbutton zu Empfehlungen/Builds.
5. **Collection-Fallback**: Inventar-Fallback-Kette je Kategorie (primär
   v2-Inventare, dann Collections-/Champions-/Minimal-Endpunkte), damit Besitz
   zuverlässig erkannt wird, wenn der bisherige Solo-Endpoint leer/404 liefert.

## Design and implementation decisions

- **Selbst-Ausschluss über `participant_id IS NOT p.participant_id`** (SQLite-
  NULL-sicher), nicht über den `#`-Präfix: Der Präfixfilter traf auch legitime
  Mitspieler ohne PUUID. Der Ersatzschlüssel trägt per Datenmodell die echte
  participant_id — darüber wird die eigene Schattenzeile (`#1`) zuverlässig
  erkannt, während `p.puuid <> ?1` die reguläre eigene Zeile fängt.
- **Ältere Saisons ehrlich statt erfunden**: Die LCU kennt (ohne Riot-Web-API-
  Key) nur aktuell + `previousSeasonEnd*`. Ältere Jahre kommen aus der lokalen
  `rank_history` (Migration v6): pro Queue/Kalenderjahr zählt der jüngste
  platzierte Snapshot als Saison-Endstand. Jahres-Rechnung ohne chrono-Dep
  (Hinnants `civil_from_days`). Realistisch enthält die Tabelle heute nur
  2026er Snapshots — der Mechanismus greift, sobald Historie über Saison-
  grenzen wächst; LCU-Career/Regalia liefern KEINE per-Saison-Tiers und wurden
  deshalb bewusst nicht angezapft.
- **Layout-Wurzel statt Symptom**: Gemessene Ursache der „2 Karten pro Reihe"
  war `margin: 0 auto` auf der Profil-Karte in einem Spalten-Flex-Tab
  (`.tab-panel.active`) — auto Quermargin schaltet dort auf shrink-to-fit, die
  Karte schrumpfte auf Inhaltsbreite (~640px). Fix: `width: 100%` + `max-width:
  1440px` + `margin: 0 auto`. Grid-Minimum `minmax(128px, 1fr)` ergibt messbar
  5 Spuren @1080 und 8 @1568.
- **Detailpanel ohne neue Fetches**: Alle Werte kommen aus bereits geladenen
  Daten (`get_profile_stats`-Aggregat + Profil-Mastery + Profil-Matchliste).
  `goldPerMin` ist neu im Backend-Aggregat (`champion_performance`), bleibt
  aber weg, wenn die Zeilen kein `gold_earned` tragen (Altsynchronisat) —
  Degradationsregel wie überall.
- **Build-Sprung über bestehende Globals**: `selectChampion` + `switchTab` aus
  main.js/tab-router.js mit `typeof`-Guard (klassische Scripts, Node-Tests
  ohne UI bleiben lauffähig).
- **Skin-Parser deckt alle Formate der Kette**: flache Int-Listen (lol-
  collections), Objekte mit `id`/`itemId` + `ownership`, `{"items":[…]}`
  (v2-Inventar) und verschachtelte `champ.skins` (owned-champions-minimal);
  Doppelte dedupliziert, Basis-Skins (num 0) und `owned:false` gefiltert.
  Dieselbe Kette läuft für Icons/Wards/Emotes (`parse_id_inventory` versteht
  zusätzlich flache Ints und ownership-Filter).
- Erste nicht-leere Zerlegung gewinnt (`first_skins_inventory` /
  `first_id_inventory`) — ein Endpoint mit leerer Antwort (nicht nur 404)
  springt weiter.

## Changed files

| Datei | Verantwortung |
|---|---|
| `src-tauri/src/match_history.rs` | recently_played_with-SQL; `goldPerMin` in champion_performance; Test-Seed mit participant_ids; Tests erweitert |
| `src-tauri/src/game_watcher.rs` | `older_season_ends_from_history` + `unix_year`; get_season_ranks-Historie-Merge; Inventar-Fallback-Ketten + Parser-Verallgemeinerung; neue Tests |
| `ui/profile-view.js` | seasonRankStripe (chronologisch + AKTIV-Chip); championPoolView klickbar; `championPoolDetail` |
| `ui/profile.css` | champ-pool-Grid + Detailpanel-Styles; col-grid 128px; season-active-chip |
| `ui/style.css` | `.profile-panel { width:100%; max-width:1440px }` (Shrink-to-Fit-Fix) |
| `ui/i18n.js` | `profile.season.title`→„Saisons", `profile.season.active` neu, `profile.pool.*` neu |
| `tools/preview/fixtures.js` | `goldPerMin` in championPerformance (4 von 5 Einträgen — fehlender Wert bleibt sichtbar geprüft) |
| `tests/preview/interaction-manifest.js` | neue `pool`-Sektion (5 Zeilen) |
| `tests/preview/profile-v2-contract.spec.js` | Pool-Flow-Test (Stripe/Panel/Build-Sprung) + Grid-Spuren-Gate 5–8 |
| `ui/tests/feature-regressions.test.mjs` | Release-195-Regressionstest (SQL, Endpoints, Stripe, Pool, CSS) |
| `.agents/TASKS.md` | Task claimed/done |

## Verification

- **Rust** (GNU-Toolchain `+stable-x86_64-pc-windows-gnu`, Git-Bash-Link-Falle):
  `cargo check` ✓ · `cargo test --all-targets --all-features` **177 passed /
  0 failed / 10 ignored** (172→177: unix_year, older_season_ends ×2,
  Skin-Formate, ID-Inventar-Formate) · `cargo clippy --all-targets
  --all-features -- -D warnings` ✓ · `cargo fmt --all -- --check` ✓.
- **Frontend**: `npm test` **172/172** (171→172) · `npm run verify`
  **40/40 Playwright** (38→40) inkl. HMR-Smoke, Overflow-Gates 1080/1568,
  axe-WCAG (Overview+Detail+Sammlung), neue Pool-Interaktion und Grid-Spuren.
- **Visuell 1568×1029** (`/?preview=dashboard`, Vite-Preview): Overview breit
  mit Season-Stripe 2024/2025/2026 + ACTIVE-Chip am 2026er Badge; Champion
  Pool als 5-spaltiges Grid, Jinx-Panel aufgeklappt (M7, 64%-Balken 9W 5L,
  Averages 3.4 KDA/8.1 CS·min/612 DPM/403 GPM, 3 Recent-Games-Chips, Build-
  Button); Build-Button springt auf den Champions-Tab mit Jinx (DOM-Check
  `activeTab:"recs"`, `recChamp:"Jinx"`); Collection: Panel 1440px, 8 Grid-
  Spuren (`getComputedStyle`), Rail + Suche intakt, kein Overflow.
- Gemessene Layoutwerte: 1080×720 ⇒ Panel 1056, Content 722, **6 Spuren**;
  1568×1029 ⇒ Panel 1440, Content 1106, **8 Spuren**.

## Manual review / rebuild steps

1. `npm run dev` → `/?preview=dashboard` → Profile-Tab: Stripe prüfen
   (2026 = AKTIV-Chip), Pool-Zeile klicken/enteren, Build-Button klicken.
2. Collection-Tab: Kategorien wechseln, „Alle Skins anzeigen", Suche.
3. Mit laufendem LCU-Client (Produktivbetrieb): Profil öffnen — Sammlung muss
   jetzt selbst dann Skins zeigen, wenn `/lol-champions/v1/inventories/…/skins`
   leer antwortet (Fallback-Kette); Mitspieler-Karte zeigt auch PUUID-lose
   Mitspieler.

## Limitations and non-goals

- Mehrsaisonige Rang-Historie vor App-Installation bleibt unerreichbar (kein
  Riot-Web-API-Key; LCU liefert keine alten Tiers) — dokumentiert im Code.
- `owned-champions-minimal` liefert nur dann Skins, wenn der Client sie
  verschachtelt mitschickt; sonst trägt die Kette der letzte Ring und die
  Kategorie bleibt ehrlich weg.
- Kein `.exe`-Release-Build in diesem Task (Auftrag verlangt Gates + visuelle
  Prüfung; `%OUT%`-Build/Archiv bleibt der Ship-Lane überlassen).
- Snapshots der Live Suite unverändert (Profil ist nicht snapshottet; die
  neuen Gates messen Geometrie statt Pixel).

## Integration notes and conflict map

- Touchierte Shared-Seams: `ui/style.css` (nur `.profile-panel`-Block),
  `ui/i18n.js` (nur Profil-Sektion), `ui/profile-view.js`/`profile.css`
  (Profileigentum). MOA-Orchestrator-Tab kollidiert nur, wenn parallel an
  denselben Blöcken gearbeitet wird.
- Backend-Contract ergänzend (rückwärtskompatibel): `championPerformance[]`
  kann jetzt `goldPerMin` tragen; `get_season_ranks` kann mehr Einträge
  liefern (Frontend sortiert selbst chronologisch).
- `get_collection` Antwortform unverändert; nur die Befüllung wird robuster.

## Reviewer checklist

- [ ] `recently_played_with`: `IS NOT`-Semantik bei NULL-participant_id
      nachvollziehen (beide NULL ⇒ Zeile fällt weg — bewusst, siehe Kommentar).
- [ ] Fallback-Ketten-Reihenfolge gegen echte LCU-Client-Revision testen
      (Produktivbetrieb mit Client).
- [ ] Pool-Detailpanel: Tastaturbedienung (Tab/Enter/Space), aria-expanded.
- [ ] 1568×1029-Übersicht: Matchliste bleibt auf 860px gedeckelt (bewusst).
- [ ] Node-/Playwright-Gates lokal erneut laufen lassen (`npm run verify`).
