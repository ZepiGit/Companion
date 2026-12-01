# 18 — Core: Profil-, Trends- und Zustands-Helfer
Status: resolved
Blocked by: 10
Phase: P1
Type: task

## Ziel
Formatierer, Profil-Aggregationen, Trends-Kontext und die Revisionslogik des Overlay-Schalters liegen als pure Funktionen in `companion-core`.

## Lies zuerst
- `ui/profile-view.js:330-345` (`fmtCompact`), `:1655-1680` (`statsWinrate`), `:1790-1830` (`championSummaryFromMatches`), `:2210-2240` (`seedRankHistoryFromRanked`), `:2285-2320` (`matchBadges`)
- `ui/main.js:870-900` (`profileRecap`), `ui/trends.js:90-125`, `ui/overlay-control.js` (ganz), `ui/dom.js` (Zeit- und Prozent-Formatierer)
- Tests: `lp-history.test.mjs` (13), `trends.test.mjs` (11), `overlay-control.test.mjs` (9), `profile-data.test.mjs` (13), `customize.test.mjs` (2)

## Ändere/Erzeuge
- `crates/companion-core/src/{profile,trends,format,overlay_control,layout}.rs`
- `tests/profile.rs`, `tests/golden/{profile,trends,format,overlay_control,layout}.json`, `tools/oracle/cases/*.mjs`, `CHANGELOG.md`

## Schritte
1. `overlay_control`: Zustand `{enabled, revision}`; ein Update mit älterer Revision wird verworfen. Fälle aus `overlay-control.test.mjs`.
2. `layout`: die pure Seite des Dashboard-Customize (Reihenfolge aus `liveLayout_v1`, versteckte Widgets aus `liveHidden_v1`; Quelle `ui/main.js` um :3570-3600) mit den Fällen aus `customize.test.mjs`.
3. `format`: alle Zahl-, Zeit- und Prozent-Formatierer, die mehrere Fenster nutzen.
4. `profile-data.test.mjs` prüft DOM: portiere die Datenableitung dahinter und verweise für das Rendern auf Ticket 57–59.

## Orakel
Die fünf Golden-Dateien. Mutationsprobe je Modul.

## Gates
`scripts/gates.sh rust && scripts/gates.sh js`

## Fertig, wenn
- Zuordnungstabelle für alle 48 Fälle im Answer.
- Commit `feat(core): port profile, trends, format and overlay-control helpers`.

## Grenzen
Kein DOM, keine Uhr: `now` ist Parameter.

## Answer
Fünf pure Module in `companion-core` (`format`, `profile`, `trends`, `overlay_control`, `layout`), `#![forbid(unsafe_code)]`
unverändert, kein I/O, keine Uhr, kein Netz: `time_ago` und `seed_rank_history_from_ranked` nehmen `now` als Parameter
(Grep nach `std::{fs,net,time,env,process,io}`, `SystemTime`, `Instant`, `unsafe`, `println!` in den fünf Dateien: leer).
Keine neue Dependency (`serde`/`serde_json` standen schon). `ui/*.js` unverändert (`git diff --stat -- ui` leer).

### Orakel
- `node tools/oracle/run.mjs` schreibt die fünf Golden-Dateien aus dem laufenden JS (30 + 171 + 17 + 14 + 11 = 243 Fälle).
  Zweiter Lauf byte-identisch (`cmp` gegen die erste Ausgabe), `node tools/oracle/run.mjs --check` Exit 0. Die Dateien sind
  vor dem Commit untracked; `git diff --exit-code crates/companion-core/tests/golden` ist damit erst nach dem Commit aussagekräftig
  und wurde dort gefahren.
- `tests/profile.rs`: 18 Tests, alle grün (5 Golden-Replays plus 13 Rust-native Tests für die DOM-gebundenen Ableitungen).

### Lücken des abgebrochenen Laufs, hier geschlossen
- `tests/profile.rs` kompilierte nicht (Closure `apply_from_storage` mit drei Parametern, vier Argumenten an den Aufrufstellen).
  Die Layout-Replays lasen `liveHidden_v1` nicht aus dem Storage wie `applyLayoutOrder` (`LolData.readJSON(HIDDEN_KEY, [])`),
  sondern führten eine eigene Hidden-Liste; Fall `stored-partial-order-with-hidden` war rot. Das Modell liest die Liste jetzt bei
  jedem Apply aus dem Storage, `removeCard`/`addBack` schreiben `HIDDEN_KEY` zuerst wie die JS-Handler.
- Echter Fehler in `format::js_fixed`: Rusts `{:.N}` rundet exakte Binär-Gleichstände auf gerade, `toFixed` rundet auf. Betrifft
  Recap-Verhältnisse wie 2.125 → JS `"2.13"`, Rust `"2.12"`. Außerdem `-0` (JS `"0.0"`), `NaN`, `Infinity`. Test zuerst rot
  (`0.25 → "0.2"` statt `"0.3"`), dann behoben (Gleichstand in der exakten Entwicklung erkennen, um ein ulp anheben).
  Erwartungswerte aus node aufgezeichnet.

### Mutationsproben (je Modul: Golden-Test rot, Code zurückgestellt, danach alles grün)
| Modul | Mutation | roter Fall |
|---|---|---|
| format | `(seconds % 60.0)` → `% 61.0` | `format_reproduces_the_js_golden` |
| layout | `user_hidden \|\| …` → `user_hidden && …` | `customize-cycle` |
| overlay_control | `revision <= current.revision` → `<` | `accept-revision-order` |
| profile | `(60.0..=10800.0)` → `..=10801.0` | `minutes-10801` |
| trends | `percentile >= 0.67` → `>= 0.99` | `rank-tone-bad` |

### Zuordnung der 48 Fälle
Golden-Ids stehen in `tests/golden/<modul>.json`; „Rust-Test" ist ein Test in `tests/profile.rs`. „DOM" = reine Render-/Verdrahtungsprüfung,
bleibt bei den Render-Tickets 57–59 (die Datenseite steht darunter, wo es eine gibt).

lp-history.test.mjs (13), Golden `profile`:
1. leere Historie + solo → `seed-empty-plus-solo`
2. null/fehlende Historie → `seed-null-history`
3. identischer letzter Snapshot → `seed-identical-last`
4. LP-Änderung → `seed-lp-change`
5. Tier-/Divisionswechsel → `seed-tier-change`
6. flex unberührt → `seed-flex-untouched`
7. beide Queues → `seed-both-queues`
8. ranked fehlt → `seed-ranked-null`
9. ranked ohne tier → `seed-ranked-no-tier`
10. null/kein Objekt → `seed-broken-entries`
11. LP 1:1 → `seed-zero-lp`
12. fehlende LP → `seed-missing-lp`
13. Eingang nicht mutiert → per Typ erzwungen (`Option<&LpHistory>`), kein Laufzeitfall

trends.test.mjs (11), Golden `trends`:
1. AUTO wartet, gleicher Kontext ohne Refetch → `auto-waits-for-role`, `adc-loads-once`, `same-context-no-refetch`, `unknown-position-waits`
2. nicht unterstützter Kontext macht Antwort ungültig → `unknown-champion-empty` (In-flight-Guard: DOM)
3. Provider-Fehler mit Retry → DOM
4. Hash-Deeplink → `tier-change-reloads`, `stored-tier-fallback`, `stored-region-fallback` (Routen-Restore: DOM)
5. Runes-/Counters-Navigation → DOM
6. tägliche Arena-Serie, Lücken, keine erfundenen Ränge → `daily-arena-null-gaps`, `rank-tone-good|neutral|bad`, `rift-series`
7. Low-Pickrate-Achse → `low-pickrate-axis`
8. Modus nicht verfügbar → `aram-own-mode`, `mayhem-own-mode` (Fehlertext: DOM)
9. falsche Champion-Antwort → DOM (Guard im Render-Pfad)
10. Region-Wechsel → `region-change-reloads`
11. Scroll-Shortcuts → DOM

overlay-control.test.mjs (9), Golden `overlay_control`:
1. unbekannt, fehlerhafte/ältere Revisionen → `accept-revision-order`, `accept-non-integer-revision`, `accept-negative-revision`, `accept-safe-integer-limit`, `accept-missing-fields`
2. Listener vor Hydration → `event-beats-snapshot` (Rust-Test `overlay_control_snapshot_never_rolls_back`)
3. Persistenzfehler → `failed-save-keeps-state`
4. später Setter → `late-save-cannot-override`
5. ungültige Hydration → `invalid-snapshot-fails-closed` (Rust-Test `overlay_control_rejects_malformed_state`)
6. fehlgeschlagene Hydration → `failed-hydration-after-event`
7. Dispose bei Registrierung → `dispose-during-registration`
8. neuer Event vs. alter Fehler → `newer-event-prevents-stale-error`
9. Fehler nach Dispose → `save-failure-after-dispose`, `dispose-keeps-latest-state`

profile-data.test.mjs (13):
1. Fehler-Diagnosen je Fläche/Sprache (Schleife) → DOM
2. unbekannte Stats, echte 0 → Rust-Test `profile_scalars_measure_zero_and_reject_unknown`; Golden `number-*`, `minutes-*`, `kda-*`, `aggkda-*`, `winrate-*`
3. Perf-Chart bricht bei null → Rust-Test `perf_window_splits_lines_at_missing_values`
4. letzte fünfzig Spiele → derselbe Test (51 Zeilen)
5. Arena-Duos → Rust-Test `arena_side_groups_follow_subteams`
6. Runen nur Rift/ARAM → Datenseite `runes_applicable` im `context`-Modul (Ticket 10), Anzeige: DOM
7. fehlende Runen-Historie → DOM
8. Champion-Pool → Rust-Test `pool_matches_filter_queues_and_modes`; Golden `summary-*`
9. aufgeklappter Spieler → DOM
10. Selbst-Identität → `self-by-displayed-puuid`, `self-puuid-absent-ambiguous`, `self-no-account-ambiguous`, `self-no-account-unique-champion`
11. Teammate-Schwelle vor Limit → Rust-Test `teammates_filter_sort_and_dedupe`
12. 51 bis 100 gemeinsame Spiele → derselbe Test
13. Aggregat-KDA nur vollständige Tripel, Awards → Rust-Tests `recap_aggregates_only_complete_observations`, `badges_stay_within_two_and_respect_the_mode`; Golden `badges-*`, `aggkda-*`

customize.test.mjs (2), Golden `layout` (11 Fälle: 6 `sanitize-*`, `customize-cycle`, `stored-order-applies-on-boot`, `damaged-order-falls-back`, `stored-partial-order-with-hidden`, `apply-explicit-order`):
1. Customize-Zyklus → `customize-cycle` (plus die vier Storage-/Apply-Fälle)
2. Handler idempotent, keine tote `populateLayout` → DOM

Ergänzend ohne JS-Gegenstück: `format` (30 Fälle: `pct`, `fmtTime`, `timeAgo` mit festem `now`), `fmtCompact` in fünf Sprachen
(92 Fälle `compact-*`), `statsWinrate`/`winrateClass`, Rust-Test `js_fixed_rounds_exact_ties_like_to_fixed`.

### Gates
- `scripts/gates.sh rust` Exit 0 (fmt, clippy `-D warnings`, Tests der drei neutralen Crates)
- `scripts/gates.sh js` Exit 0 (`npm test` 709/709, `oracle:check` alle sieben Golden-Dateien ok)
- `scripts/gates.sh win` Exit 0 (nicht im Ticket gefordert, zusätzlich gefahren)

### CHANGELOG-Zeile
- **Profil-, Trends- und Zustands-Helfer in companion-core (Ticket 18):** Die puren Helfer aus `ui/dom.js`, `ui/profile-view.js`, `ui/main.js` (Profil-Recap, Customize-Layout), `ui/trends.js` und `ui/overlay-control.js` liegen als Rust-Module `format`, `profile`, `trends`, `layout` und `overlay_control` im Core-Crate (kein I/O, keine Uhr; `now` ist Parameter), damit die Dioxus-Oberfläche dieselbe Datenableitung ohne DOM nutzt und der Overlay-Schalter Revisionen exakt wie das JS verwirft. Gates: `scripts/gates.sh rust` und `js` grün (`win` zusätzlich), 243 Golden-Fälle aus dem laufenden JS, Mutationsprobe je Modul rot, `ui/*.js` unverändert.

### Offen bis Push
nichts (keine Windows-Laufzeitpunkte).
