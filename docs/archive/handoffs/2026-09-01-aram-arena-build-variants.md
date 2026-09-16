# Handoff — ARAM und Arena: echte Item-Build-Vielfalt (2026-09-01)

**Agent:** Codex Terra · **Plan:** `local://lolcompanion-aram-arena-build-variants-plan.md` · **Basis:** `a113c20`

## Scope

Arena und normales ARAM zeigen jetzt dasselbe Ergebnis wie ARAM-Mayhem seit `a113c20`: bis zu vier
klar verschiedene Item-Builds mit eigenem Profil-Namen, eigenen Spielen und eigener Winrate statt
Permutationen desselben Itembilds.

## Belegte Ausgangslage (op.gg, Patch 16.17, Olaf, HTTP 200)

1. **Auswahlregel bevorzugte Randfälle.** `distinct_item_builds` lockerte die Überlappungsschranke
   stufenweise und brach ab, sobald `limit` voll war. Gegen die echten Arena-Daten wählte sie
   496 / 447 / 74 / 40 Spiele — der eigenständige 282-Spiele-Build `[223153,223073,220007]` fiel
   zugunsten eines 74-Spiele-Randfalls heraus.
2. **Nichts bewies ARAM/Arena.** Der Preview-Mock lieferte nur für `MAYHEM` vier Builds; ARAM und
   Arena bekamen zwei handgeschriebene Sets aus Items **ohne** `tags`, und der Live-Suite-Contract
   fror diesen Zustand mit `toHaveCount(2)` ein.

## Entscheidungen

- **Gewichtete Greedy-Auswahl statt Stufen-Lockerung** (`src-tauri/src/recommendations.rs`):
  `score = games × (1 − maximale Überlappung mit bereits gewählten Builds)`. Popularität und
  Verschiedenheit werden gemeinsam gewichtet; bei Punktgleichstand entscheidet `games`.
  Ein Kandidat mit Überlappung `>= 1.0` (Teil-/Obermenge) ist dasselbe Itembild und fliegt raus —
  damit verschwindet die 205-Spiele-4er-Obermenge `[223153,223073,220007,226333]` aus Arena.
  Merge-Block (Kanonisierung, `bestGames`, Summen, `orderings`, `winRate`) und die abschließende
  Sortierung nach `games` sind unverändert; die lokale `max_items` entfiel ersatzlos.
- **Preview-Mock trägt echte Data-Dragon-Tags (16.17.1)** für alle Modus-Items. Die sechs
  `773xxx`-Mayhem-Items trugen zuvor erfundene Tags — im Mock gilt jetzt genau ein Tag-System,
  weshalb auch die vierte Mayhem-Karte ein Profil bekommt (`Build 4` → `Attack speed`).
- **Prismatic bleibt `top_rates`:** op.gg liefert dort Einzel-Items ohne Reihenfolge-Permutationen —
  die Liste läuft bewusst nicht durch `distinct_item_builds`.
- **Bewusste Grenze:** die schmale Live-Karte `#live-variants-list` zeigt weiterhin `slice(0, 3)`
  (`ui/main.js`); kein Contract prüft sie, dieser Plan ändert daran nichts.

## Dateien

| Datei | Änderung |
|---|---|
| `src-tauri/src/recommendations.rs` | Auswahlblock in `distinct_item_builds` ersetzt; zwei Fixture-Konstanten; vier neue Tests |
| `src-tauri/src/fixtures/opgg_aram.json` | neu — erste zehn `core_items` des Live-Abrufs 2026-09-01 |
| `src-tauri/src/fixtures/opgg_arena.json` | neu — erste zehn `core_items` + `prism_items` |
| `tools/preview/mock-bootstrap.js` | `itemData` mit echten Tags + ARAM/Arena-Items; `mayhemCore` → `modeCore`-Tabelle |
| `tests/preview/champ-detail.spec.js` | ARAM/Arena 2 → 4 Karten, Namensketten je Modus, Mayhem-Kette korrigiert |
| `ui/tests/shared.test.mjs` | `fixtureItems()` auf echte Tags; Mayhem-Kette korrigiert; neuer ARAM/Arena-Labeltest |

Keine neuen i18n-Keys: `build.profile.*` und `build.fallbackAram` existieren seit `a113c20` in allen
vier Sprachen.

## Verifikationsbelege

| Gate | Befehl | Ergebnis |
|---|---|---|
| Rot zuerst | `CI= VITE_PORT=5211 npx playwright test --grep "Alt-Modi ersetzen Runen"` | 1 failed — `Expected: 4 / Received: 2` im ARAM-Zweig (Zeile 171) |
| Backend | `cargo +stable-x86_64-pc-windows-gnu test recommendations::tests` | 33 passed, 12 ignored (vorher 30/11) |
| Frontend-Einheiten | `node --test ui/tests/shared.test.mjs ui/tests/feature-regressions.test.mjs` | 80 pass, 0 fail |
| Sichtbares Verhalten | `CI= VITE_PORT=5212 npx playwright test --grep "Alt-Modi ersetzen Runen"` | 1 passed — ARAM `["AD","Tank","Haste","Attack speed"]`, Mayhem `["Sustain","AD","Attack speed","Tank"]`, Arena `["AD","Attack speed","Tank","Sustain"]` |
| Pflicht-Gate | `CI= npm run verify` | check:js 47 Dateien · node-Tests grün · HMR grün · Playwright **55/55** · standalone `c2357b5f5cc6e758` |
| Rust-Gate | `cargo fmt --all` → `clippy --all-targets --all-features -- -D warnings` → `cargo fmt --all -- --check` | 0 Warnungen, fmt sauber |
| Rust-Suite | `cargo +stable-x86_64-pc-windows-gnu test --all-targets --all-features` | **220 passed**, 13 ignored |

Keine Snapshot-Regenerierung nötig: `champs-continuous-ahri.png` und `champ-select-ahri.png` laufen
im Rift-Modus, den dieser Plan nicht anfasst — die Live Suite lief ohne `--update-snapshots` grün.

## Erwartete Zahlen (gegen die eingecheckten Fixtures)

- ARAM: `ids` `[[6631,3073,6333],[6631,3073,3065],[3074,3073,6333],[6631,3073,6610]]`,
  `games` `[183,42,23,21]`, `orderings` `[3,2,1,2]`, `winRate[0] = 116/183`.
- Arena: `games` `[496,402,282,74]`, `builds[1].ids = [223074,223153,223073]` mit `orderings = 3`,
  kein Build mit vier IDs.
- Regressionsnachweis unverändert grün: `distinct_item_builds_merges_permutations` `[242,166,68,44]`,
  `..._picks_visibly_different_sets`, `..._fills_limit_when_data_is_thin` (3 Builds),
  `opgg_normalize_mayhem_keeps_four_distinct_builds`.

## Integration notes

- Berührt genau eine reine Funktion (`distinct_item_builds`) plus Test-/Preview-Oberflächen; keine
  Änderung an LCU-Pfaden, Storage-Keys, i18n-Keys, Commands oder Fenster-Layout.
- Kein Merge-Konflikt-Risiko mit den offenen Match-V5-/Riot-API-Tasks: die teilen keine Funktion mit
  diesem Diff. Wer parallel an `recommendations.rs` arbeitet, kollidiert nur im Testmodul.
- Kein Release-Build nötig — die Änderung wirkt in Backend-Logik und Live-Suite, nicht in der
  Bundle-Struktur; der Standalone-Hash bleibt `c2357b5f5cc6e758`.

## Non-goals

- `#live-variants-list` (schmale Live-Karte) bleibt bei `slice(0, 3)`.
- Die Prismatic-Liste läuft weiterhin an `distinct_item_builds` vorbei (op.gg liefert dort
  Einzel-Items ohne Reihenfolge-Permutationen).
- Keine neuen Provider, keine LCU-Schreibpfade, keine neuen Abhängigkeiten.

## Completion-Audit (2026-09-01, nach `729cbf8`)

Drei unabhängige Reviewer (Rust, TypeScript/Preview, Spec/Prozess) nach `.agents/COORDINATION.md`.
Verdikt: **accept-with-followups**, keine Fehlimplementierung. Bestätigt wurde unter anderem:
Greedy-Schleife terminiert (Iterationen `<= min(limit, candidates)`), die Überlappung
`shared / min(len)` verwirft Teil- UND Obermengen (symmetrisch), Merge-Block und Endsortierung sind
unverändert, `max_items`/`shared_step` haben null Restreferenzen, beide Tag-Tabellen sind für alle
17 geteilten IDs byte-identisch.

Zwei Testlücken wurden gemeldet und in `610e4d3` geschlossen:

1. **Der Überlappungs-Riegel war ungetestet.** Alle Fixtures lassen immer einen disjunkten Kandidaten
   übrig, deshalb hätte `overlap >= 1.0` → `> 1.0` grün bleiben können. Neu:
   `distinct_item_builds_never_repeats_the_same_item_picture` (synthetisch: Permutation + Teilmenge +
   Obermenge + ein disjunkter Build, `limit` 4 → genau 2 Builds).
   *Mutationsprobe:* mit `> 1.0` liefert die Auswahl 4 Builds `[190, 80, 70, 10]` — Teil- und
   Obermenge füllen das Limit, der Test wird rot. Riegel wieder `>=`, Test grün.
2. **Die Browser-Zusicherung konnte Permutationen nicht erkennen.** `buildProfileKeys` vergibt jedes
   Profil höchstens einmal, also hätten auch vier Permutationen EINES Itembilds vier verschiedene
   Namen bekommen. Neu: `expectDistinctVariantItemSets` vergleicht je Karte die aus
   `img.rec-item-icon` gelesenen Item-IDs **sortiert** und fordert vier paarweise verschiedene Mengen
   (ARAM, Mayhem, Arena).
   *Mutationsprobe:* ARAM-Core auf vier Permutationen desselben Sets gesetzt und die Namenskette
   angeglichen → `new Set(sets).size` fällt auf `1`, Test rot. Mock zurückgesetzt, Test grün.

Zusätzlich: klarstellende Kommentare, dass `773074/3074/223074`, `773153/223153`, `773065/3065`,
`6333/226333` und `3073/223073` bewusste Modus-Varianten desselben Items sind (eigene IDs, eigenes
Gold, eigene Tags) — ein „Aufräumen" dieser Zeilen zerlegt die Label-Ketten.

Dabei fiel der Kommentar in `ui/tests/shared.test.mjs` zunächst in
`boundaries.spec.js` („shipped ui/ never references the preview runtime"), weil er den
Preview-Pfad wörtlich nannte. Umformuliert, Suite wieder 55/55 — die Grenze hat genau das getan,
wofür sie da ist.

Offen gelassen (nicht blockierend, kein Fix auf Verdacht):

- `shared` zählt doppelte IDs innerhalb eines Builds mehrfach; `overlap` könnte damit über 1.0
  steigen. Heute harmlos, weil `>= 1.0` denselben Zweig nimmt; erst relevant, falls Builds je
  wiederholte Items enthalten dürfen.
- Einige Label-Ketten entstehen aus Gleichstand (ARAM Build 1: `ad` 3 vs `tank` 3) und werden durch
  die Deklarationsreihenfolge in `buildProfileKeys` gebrochen. Korrekt, aber Tag-Änderungen sind
  deshalb nicht automatisch risikofrei.
- `live_opgg_aram_and_arena_core_is_distinct` ist noch nie gegen den echten Endpunkt gelaufen
  (`#[ignore]`, per Konvention). Bei Provider-Änderungen explizit ausführen.

## Reviewer-Checkliste

1. `distinct_item_builds`: Merge-Block und Endsortierung wirklich unverändert? Nur der Auswahlblock
   ersetzt, `max_items` restlos entfernt?
2. Überlappung `>= 1.0` verwirft Teil- UND Obermengen — mit `min_len` als Nenner geprüft?
3. Fixture-Zahlen sind an **genau** die eingecheckten, gekürzten Fixtures gebunden: wer sie neu aus
   dem Live-Endpunkt zieht, muss die Erwartungen in `recommendations.rs` mitziehen.
4. `tools/preview/mock-bootstrap.js` und `ui/tests/shared.test.mjs` tragen dieselben Tags — beide
   Stellen bei jeder Tag-Änderung gemeinsam anfassen, sonst driften Live-Suite und Node-Test.
5. Live-Contract `live_opgg_aram_and_arena_core_is_distinct` ist `#[ignore]`; bei Provider-Änderungen
   explizit ausführen (`cargo test -- --ignored`).
