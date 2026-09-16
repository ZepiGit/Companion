# Handoff — Draft-Board: EINE Champ-Select-Fläche im Live-Tab (2026-09-02)

**Agent:** Claude Fable 5.1 · **Basis:** `5e6dd71` (Build 206) · **Task:** `.agents/TASKS.md` „P1-Slice 1 Draft-Board"

## Warum

Vor diesem Slice schaltete der `champ-select`-Handler auf den Live-Tab, während Draft-Analyse
(`#sec-draft-intel`), Lobby-Scout (`#sec-lobby-scout`) und „Deine Gegner" (`#col-enemies`) im
Champions-Tab lagen — der Nutzer sah die Draft-Analyse im Champ Select nie, genau dort öffnete er
OP.GG/Blitz daneben. Zusätzlich kappte `opgg_synergies` die Lane-Matchups auf Top/Bottom-8, sodass
der konkrete Lane-Gegner meist ohne Winrate („–") blieb, obwohl op.gg die Zahl liefert.

## Was

Eine Karte `#live-draft` im Live-Tab, nur in der Gameflow-Phase `ChampSelect` (und nicht in-game),
in Lesereihenfolge je eine Entscheidung pro Blick:

1. **Vor dem Pick:** Gegner-Leiste (Kontext) → Pick-Advisor (unverändert: eigene WR + Heuristik +
   op.gg-Konsens).
2. **Nach dem Pick:** Lane-Zeile „Ich vs Lane-Gegner" (Solo) bzw. „vs Bot-Duo" (ADC/Support) mit
   op.gg-Winrate + Spielen aus der **vollen** Lane-Liste und dem Heuristik-Verdikt (Early/Late) aus
   `draft_intel`; Gegner-Leiste nur, wenn sie mehr zeigt als die Lane-Zeile; Team-Comp (Warnungen,
   Prognose, Trait-Vergleich „2 Engage 1") | Trinket & Wards + 18-Level-Plan (zwei Spalten, damit
   Runen/Skills bei 1080×720 über der Falz bleiben); Lobby-Scout (Rang · WR, Top-Mastery, i18n).
3. Draft-Analyse, Lobby-Scout und „Deine Gegner" existieren im Champions-Tab nicht mehr (kein
   zweiter Informationsort). Die champion-weite Matchup-Karte bleibt dort.

## Entscheidungen

- **Volle Lane-Liste im Synergie-Envelope** (`matchup_envelope` in `recommendations.rs`): `favored`
  und `counters` bleiben die gekappten Seiten, `matchups` trägt alle Lane-Matchups (nach Spielen
  absteigend). `pick_advisor::meta_winrate_vs` liest `matchups` zuerst (alte Cache-Einträge ohne
  das Feld fallen weiter auf favored/counters zurück). Kein neuer Netzwerkgang — die Daten kamen
  schon immer mit, sie wurden nur weggeworfen.
- **Reine Helfer in `ui/shared.js`** (node-getestet): `matchupWinRates` (Quellen-Reihenfolge
  matchups → favored → counters, erste Fundstelle gewinnt), `laneOpponents` (Solo-Lane /
  Bot-Duo, Carry zuerst; ARAM/Arena/AUTO → leer), `draftTraitCompare` (auf `draftTraitRows`).
- **Board-Sichtbarkeit** hängt an `lastPhase === "ChampSelect" && !lastLive?.inGame` plus
  „mindestens ein Block hat Inhalt" (`syncDraftBoardVisibility`). Die Blöcke blenden sich selbst
  ohne Daten aus; das Board zeigt nie leere Platzhalter. Alle Renderer lesen nur committeten
  Zustand (lastEnemies/lastEnemyPositions vom Event, lastSyn/lastDraftIntel nach recSeq-Guard).
- **Level-Plan-Zellen einheitlich schmal** (Aktionstext nur noch als `title`), damit alle 18 Level
  in die halbe Board-Breite passen.
- **Lobby-Scout** nutzt jetzt `el()`/`imgEl()` + i18n (`scout.loading|noData|error|unranked|
  topMastery|level`) statt Rohtext; liest `mastery[0].level` (das frühere `masteryLevel` existierte
  im Profil-Payload nie → „Level undefined"). Neuer `scoutSeq` entwertet Antworten alter Lobbys.
- **Aufgeräumt (Cutover):** `champCell`/`renderChampList`, `lastCounters`, `#live-comp`,
  `draftTraitList`/`draftMatchupRow`, zugehörige CSS (`.champ-cell*`, `.more-*`, alte
  `.scout-row`-Rohfarben) und i18n (`draft.title`, `draft.matchups`, `draft.pred.title`,
  `rec.inGame`).

## Dateien

| Datei | Änderung |
|---|---|
| `src-tauri/src/recommendations.rs` | `matchup_envelope` (volle Liste), Envelope-Test nutzt die Funktion, neuer Kappungs-Test |
| `src-tauri/src/pick_advisor.rs` | `meta_winrate_vs` liest `matchups` zuerst (+ Test) |
| `ui/index.html` | `#live-draft` vor `#live-rec`; Advisor-Karte, `#live-comp`, `#col-enemies`, `#sec-lobby-scout`, `#sec-draft-intel` entfernt |
| `ui/main.js` | Draft-Board-Renderer (`renderDraftMatchups`, `syncDraftBoardVisibility`, `renderDraftTraitCompare`), champ-select/gameflow/live-Verdrahtung, Scout-Rewrite, Cutover |
| `ui/shared.js` | `scopeMatchups.matchups`, `matchupWinRates`, `laneOpponents`, `draftTraitCompare` |
| `ui/style.css` | Board-Layout (`.draft-*`, `.scout-*`), Cutover alter Regeln |
| `ui/i18n.js` | `draft.board`, `scout.*` (en/de/es/ko) |
| `tools/preview/fixtures.js`, `mock-bootstrap.js` | `matchups` im Synergie-Mock (Lulu nur dort), Draft-Intel je Gegner, Thresh-Ally + Profil, Lulu/Thresh im Katalog |
| `tests/preview/champ-detail.spec.js` | 3 neue Specs (Board, Bot-Duo + Scout, Phasen-Gate) |
| `tests/preview/interaction-manifest.js` | `collection-champ-chips` 10 → 12 (zwei neue Katalog-Champions) |
| `ui/tests/shared.test.mjs`, `feature-regressions.test.mjs` | 7 Helfer-Tests, 1 Verdrahtungs-Contract |

## Verifikationsbelege

| Gate | Befehl | Ergebnis |
|---|---|---|
| Node | `node --test ui/tests/*.test.mjs` | 203/0 (davon shared 51, regressions 37) |
| Live Suite | `CI= VITE_PORT=5199 npm run verify` | check:js 47 · node grün · HMR grün · Playwright **58/58** (×2, davon 3 neu) · Standalone `ff147f14639c0c56` |
| Rust | `cargo +stable-x86_64-pc-windows-gnu test --all-targets --all-features` | 223/0/13 ignored |
| Rust | `clippy --all-targets --all-features -- -D warnings` · `cargo fmt --all -- --check` | 0 Warnungen · clean |
| Browser-Smoke | Vite 5199, 1080×720: champ-select-ahri/jinx/prepick, degraded-backend, dashboard, ingame-mid, end-of-game | Board 113–472 px, Runen ab 484 px; Board nur im Champ Select |

Snapshot bewusst regeneriert: `preview.spec.js-snapshots/champ-select-ahri-chromium-win32.png`
(Board ist neu im Live-Tab). `champs-continuous-ahri.png` blieb byte-identisch (die entfernten
Blöcke waren in diesem Snapshot nie sichtbar). Zweiter Lauf ohne `--update-snapshots`: 58/58.

Erster `verify`-Lauf war 57/58: `collection-champ-chips` zählt die Chips des Preview-Katalogs;
mit Lulu/Thresh sind es 12 statt 10 — Manifest erweitert, nicht gekappt.

## Non-goals / Follow-ups

- ARAM/Arena: keine Lane-Zeile (keine Lane-Semantik); Gegner-Leiste ohne Winrate, weil dort keine
  Synergie-Anfrage läuft. Bewusst — nichts erfinden.
- Der Banner-Block „· Mid vs Yasuo" behält seine eigene Ein-Gegner-Regel (Snapshot-gedeckt);
  die Lane-Zeile ist die Entscheidungsfläche, der Banner die Kontextzeile.
- Pick-Advisor-Zeilen werden beim Sprachwechsel nicht neu gebaut (Bestand).
- README verspricht ein Riot-Key-Feld in Settings › App; das existiert im Tree nicht (Key nur via
  `AppStorage.setItem('riotApiKey_v1', …)`). Separater Slice.
