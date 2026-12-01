# 16 — Core: Overlay-Modelle A (Item-Diff, Wards, Inhibitoren, Relikte, Timer)
Status: resolved
Blocked by: 12, 15
Phase: P1
Type: task

## Ziel
Fünf Overlay-Modelle liegen als pure Funktionen in `companion_core::overlay` und stimmen mit dem JS überein.

## Lies zuerst
- `ui/item-diff.js` (`compute` ab :121), `ui/ward-counter.js` (`update` ab :108), `ui/inhibitor-timers.js` (`model` :40, `placement` :89), `ui/aram-heal-timers.js` (`model` :79, `drawables` :146), `ui/minimap-timers.js` (`timerRowsData` :16)
- Tests: `item-diff.test.mjs` (38), `ward-counter.test.mjs` (45), `inhibitor-timers.test.mjs` (21), `aram-heal-timers.test.mjs` (12), `minimap-timers.test.mjs` (12)
- `contract.md` Abschnitt 2 (Payloads `live`, `relic-timers`)

## Ändere/Erzeuge
- `crates/companion-core/src/overlay/{mod,item_diff,wards,inhibitors,relics,timers}.rs`
- `tests/overlay_a.rs`, `tests/golden/overlay_{item_diff,wards,inhibitors,relics,timers}.json`, `tools/oracle/cases/overlay_*.mjs`, `CHANGELOG.md`

## Schritte
1. Je Modul: Eingabetypen als serde-Structs für genau die Felder des `live`-Payloads, die das JS liest; unbekannte Felder werden ignoriert.
2. `WardCounter.update` trägt Zustand über Ticks: bilde ihn als `fn update(state: WardState, tick: &LiveTick) -> WardState` ab; Golden-Fälle sind Folgen von Ticks.
3. Zeit kommt als Parameter (`game_time`, `now_ms`) in die Funktionen.
4. Die pure Seite jedes Testfalls wird Golden-Fall. Testfälle, die nur DOM prüfen, trägst du in die Tabelle mit dem Vermerk „Rendern → Ticket 30/31/32/33" ein.

## Orakel
Die fünf Golden-Dateien. Mutationsprobe je Modul.

## Gates
`scripts/gates.sh rust && scripts/gates.sh js`

## Fertig, wenn
- Zuordnungstabelle für alle 128 Fälle im Answer (Golden-`id` oder Verweis auf das Render-Ticket).
- Commit `feat(core): port item diff, ward, inhibitor, relic and timer models`.

## Grenzen
Keine Werte, die die Live-Client-API nicht liefert (DECISIONS D-04, D-66).

## Answer
Die Arbeit des Tickets ist vollständig: Orakel, Port, Tests, Mutationsproben; Gates `rust` und `js` grün.
Der Commit steht aus (der Worker hatte keine Schreibrechte für Git, siehe Schlussbericht); alle Dateien liegen
uncommitted im Worktree `rewrite/t16`.

Orakel zuerst (Regel 2): fünf Falldateien `tools/oracle/cases/overlay_{item_diff,wards,inhibitors,relics,timers}.mjs`
→ `node tools/oracle/run.mjs` → fünf Golden-Dateien (item_diff 61, wards 72, inhibitors 102, relics 127,
timers 107 = **469 Fälle**) → `tests/overlay_a.rs` (rot: `unresolved import companion_core::overlay`) → dann
`src/overlay/{mod,item_diff,wards,inhibitors,relics,timers}.rs` → grün (7 Tests).

### Sandbox-Wahl (window)
Alle fünf Skripte weisen `window.X` beim Laden zu; die `loadUi`-Sandbox hat kein `window`. Wie in Ticket 15
und 18: je Falldatei eine eigene Sandbox `{ window, console, Date: FixedDate }` mit dem echten Skript
(`scripts: []`), ein Dispatcher am geteilten `FixedDate` (`Date.__itemDiffOracle`, `__wardOracle`,
`__inhibitorOracle`, `__healOracle`, `__timersOracle`). Zusätzlich:
- `ward-counter`: `update` trägt Zustand, daher ist ein Fall eine **Folge von Ticks** (Start `undefined`);
  das Ergebnis ist der Zustand nach jedem Tick (Null-Prototyp-Dictionary als JSON-Objekt, `__proto__` bleibt Schlüssel).
- `inhibitor-timers` und `aram-heal-timers`: `render` rechnet die Platzierung (Ort, Breite, Schrift, Schatten).
  Die Sandbox bekommt dafür einen Stub `el` und einen Stub-Host; die Projektion parst die Style-Strings zu
  Zahlen (kein Double-Printing-Vergleich). Geometrien sind JSON-Literale, zur Importzeit mit dem echten
  `minimap-geometry.js` berechnet. Diese Rechnung ist als `inhibitors::spans` / `relics::layout` portiert
  (der Renderer macht nur noch Elemente daraus).
- `minimap-timers`: nur die reinen Funktionen `timerRowsData`, `targets`, `clockText`.

### Zuordnungstabelle: 119 reale Testfälle (das Ticket nennt 128)
Das Ticket zählt 128 mit `grep "test("`; 9 Treffer sind Regex-`.test(` innerhalb von Tests, keine Testfälle
(item-diff 4, ward-counter 1, inhibitor 1, aram-heal 3). Reale Testfälle: 34 + 44 + 20 + 9 + 12 = 119.
„Rendern" = Rendern → Ticket 30/31/32/33.

**item-diff.test.mjs (34)**

| # | Testfall | Golden-`id` / Verweis |
|---|---|---|
| 1 | Export: genau compute und render | JS-Skriptoberfläche; Rust: `pub fn compute`, kein Top-Level-Effekt |
| 2 | 5v5 ORDER/CHAOS | `5v5-order-own`, `5v5-chaos-own` |
| 3 | Gleichstand | `tie-delta-zero-leader-equal` |
| 4 | Wert = gold x count | `value-gold-times-count-noisy-fields`, `value-foreign-price-fields-never-substitute` |
| 5 | Roh-DD/NaN/negativ unbekannt | `price-shape-unknown-9001/9002/9003` |
| 6 | Sonder-IDs 2419/2421/2424/2423 | `flat-*-null`, `flat-*-empty`, `flat-*-overridden` (15 Fälle) |
| 7 | Unbekannte ID | `unknown-id-incomplete-team` |
| 8 | items:null vs [] | `items-null-unknown-no-catalog`, `items-empty-known-no-catalog`, `five-empty-inventories-complete-zero`, `catalog-null-with-real-item`, `one-null-inventory-makes-team-incomplete`, `items-not-an-array` |
| 9 | Ungültiger/doppelter Slot, Pflichtfelder | `malformed-*` (12 Fälle) |
| 10 | count 0 / ID 0 | `count-zero-and-id-zero-skip`, `id-zero-without-other-fields` |
| 11 | Slots folgen slot-Feld, Quellen unverändert | `slots-follow-slot-field`; Unveränderlichkeit: `&`-Parameter |
| 12 | Kein Spiel / Team / Hälfte | `no-live`, `not-in-game`, `not-in-game-with-roster`, `team-missing`, `team-foreign-code`, `only-own-half`, `only-enemy-half`, `empty-players`, `players-missing`, `players-not-an-array` |
| 13 | Team < 5 | `four-own-players-incomplete` |
| 14 | > 5 Spieler | `six-own-players-fail-closed`, `six-own-players-as-chaos-fail-closed` |
| 15 | Fremder Teamcode | `stray-team-is-no-enemy`, `stray-team-ignored-in-sums` |
| 16 | Laden ohne Listener/Timer/Fetch | Rendern (Rust: kein I/O, forbid(unsafe)) |
| 17 | DOM-Reihenfolge, 14 Slotrahmen | Rendern; Zeilenpaare: `5v5-order-own` |
| 18 | Itemicons nur über itemIconUrl | Rendern |
| 19 | Itemname-Fallback String(id) | Rendern |
| 20 | Portrait über championKey↔slug | Rendern (Modell: `metadata-coercion`) |
| 21 | Fehlende LolData/Champs | Rendern |
| 22 | Unbekannt: Strich, Rahmen | Rendern; Modell: `items-null-unknown-no-catalog` |
| 23 | Unvollständige Teamsumme | Rendern; Modell: `unknown-id-incomplete-team` |
| 24 | Weniger als fünf: leere Partnerzelle | Rendern; Modell: `four-own-players-incomplete` |
| 25 | Pfeil links/rechts/keiner | Rendern; Richtung: `5v5-order-own`, `5v5-chaos-own`, `tie-delta-zero-leader-equal` |
| 26 | CSS-Entwurfsmaße | Rendern |
| 27 | Gleiche Summen, DOM aktualisiert | Rendern; Modell: `5v5-*` |
| 28 | I18N-Wechsel | Rendern |
| 29 | Ohne I18N-Global Englisch | Rendern |
| 30 | Lexikalisches I18N | Rendern |
| 31 | render(host, null) | Rendern; Modell `null`: `no-live` |
| 32 | render idempotent | Rendern |
| 33 | Namen bleiben Text | Rendern |
| 34 | Renderer schreibt nur Kinder/hidden | Rendern |

**ward-counter.test.mjs (44)**

| # | Testfall | Golden-`id` / Verweis |
|---|---|---|
| 1 | Export update+render | JS-Skriptoberfläche; Rust: `pub fn update` |
| 2 | Keine Uhr/Timer/Netz/Storage | Rust: kein I/O, keine Uhr (Signatur) |
| 3 | update(undefined, live) Startzustand | `start-with-null-live`, `start-with-undefined-live`, `start-baselines-first-count` |
| 4 | Ungültige Snapshots, inGame:false | `invalid-tick-keeps-state-*` (11), `in-game-false-is-not-a-reset` |
| 5 | Erstbestand 2 = Baseline | `first-count-2-is-baseline-only` |
| 6 | Nettorückgänge | `net-decreases-and-purchases` |
| 7 | Derselbe Tick wiederholt | `same-tick-repeated-counts-once` |
| 8 | Mehrere 2055-Stacks | `stacks-sum-others-ignored` |
| 9 | items:null überschreibt nicht | `items-null-keeps-baseline-then-counts-the-gap` |
| 10 | items:null bei Erstbeobachtung | `items-null-on-first-observation` |
| 11 | Nullinventar schließt nicht aus/ein | `null-inventory-neither-excludes-nor-reactivates` |
| 12 | Verletzter Inventarvertrag | `contract-violation-as-null-*` (12), `support-item-in-discarded-inventory-does-not-exclude` |
| 13 | Genau acht Support-IDs | `support-id-*-excludes` (8), `neighbour-id-*-does-not-exclude` (7) |
| 14 | Supportausschluss sticky | `support-exclusion-is-sticky-and-deltas-continue` |
| 15 | Support später | `support-bought-later` |
| 16 | Neuer sessionKey | `new-session-discards-everything` |
| 17 | Teamwechsel | `team-change-in-same-session-ignored`, `team-change-with-new-session-allowed` |
| 18 | CHAOS als eigenes Team | `chaos-own-team-ignores-others` |
| 19 | Eingangsreihenfolge = order | `input-order-defines-order-counters-follow-keys` |
| 20 | Gleiche Championnamen | `same-champion-different-keys-independent` |
| 21 | Fehlender Spieler bleibt intern | `missing-player-kept-internally-and-resumes` |
| 22 | Leeres Roster | `valid-empty-roster-clears-order-only` |
| 23 | Doppelter/fehlender Key atomar | `broken-roster-voids-tick-*` (5), `enemy-duplicates-and-missing-keys-do-not-matter` |
| 24 | Kaputtes Roster beim Spielwechsel | `broken-roster-on-new-session-gives-empty-session-state` |
| 25 | Key `__proto__` | `proto-key-is-an-ordinary-key` |
| 26 | Metadaten folgen Roster | `metadata-follows-roster`, `metadata-non-string-champion-keeps-name-empty-key-is-null` |
| 27 | Eingaben unmutiert, zweiter update | `update-twice-same-input-is-value-equal`; Unmutiertheit: Besitz-Übergabe |
| 28-44 | render: leerer Host, Titel/Hinweis/Zeilen, used 0, Icon+Badge, fehlende Item-URL, Support/unbekannt/Vorrang, Portrait, fehlender Katalog, HTML-Namen, I18N (3x), Sprachwechsel, Katalogrefresh, State unverändert, Pipeline | Rendern; Modell der Pipeline: `support-exclusion-survives-selling-pipeline` |

**inhibitor-timers.test.mjs (20)**

| # | Testfall | Golden-`id` / Verweis |
|---|---|---|
| 1 | Surface | JS-Skriptoberfläche; Rust: `model(live, now_game_time)` |
| 2 | Sechs Kills | `model-six-kills-map11` |
| 3 | Neuester Event gewinnt | `latest-wins-a-then-b`, `latest-wins-b-then-a`, `higher-id-earlier-time-does-not-override` |
| 4 | Respawn beendet | `respawn-after-kill-ends`, `respawn-before-kill-in-array-ends`, `later-kill-restarts`, `other-lane-and-team-respawn-do-not-interfere` |
| 5 | Gleichstand: Respawn | `equal-time-respawn-wins-kill-first/-respawn-first`, `identical-duplicate-kills` |
| 6 | Label-Grenzen | `label-boundary-kill-540-now-*` (10) |
| 7 | Map12 nur mid | `map12-only-mid` |
| 8 | Map-Gate | `map-gate-*` (10), `map-gate-ok` |
| 9 | Ungültige Eingaben | `in-game-*`, `events-*`, `live-*`, `clock-*`, `junk-event-*` (20), `broken-event-does-not-stop-neighbours`, `respawn-for-unknown-target-ends-nothing`, `future-respawn-is-ignored`, `kill-at-time-zero`; NaN/Infinity: Rust-Test `non_finite_clocks_fail_closed` |
| 10 | Rein, wiederholbar | `pure-history-mixed`, `pure-history-earlier-clock-is-empty`, `empty-history` |
| 11 | Map11 Standardgeometrie | `render-map11-standard` |
| 12 | Skalierter Rect q=1.5 | `render-map11-scaled-q1-5` |
| 13 | DPI 2, Flip | `render-map11-dpi2-css`, `render-map11-left-flip`, `render-map11-negative-origin` |
| 14 | Textstil, 8 Schatten | `render-map11-q2-shadow` (Zahlen); Farbe/Font/Pointer: Rendern |
| 15 | Map12 gemessene Punkte | `render-map12-measured` |
| 16 | User-Punkte gewinnen | `render-map12-user-dpi1/-dpi2`, `render-map12-without-point-draws-nothing`, `render-map11-user-point-overrides-table`, `render-anchor-out-of-range-*` |
| 17 | Formelgeometrie, DPI einmal | `render-map11-formula-dpi1/-dpi2` |
| 18 | Fehlende Daten leeren | `render-clears-*` (8), `render-changed-geometry-never-reuses-old-rect`; Idempotenz/Geschwister/null-Host: Rendern |
| 19 | Korrupte Zeilen, Duplikate | `render-corrupt-rows-dropped`, `render-only-corrupt-rows-hides`; textContent: Rendern (`render-label-is-plain-text`) |
| 20 | Modell speist Renderer | `render-end-to-end-chaos-bot` + `model-*`-Fälle |

**aram-heal-timers.test.mjs (9)**

| # | Testfall | Golden-`id` / Verweis |
|---|---|---|
| 1 | Surface | JS-Skriptoberfläche; Rust: `model(snapshot, live)` |
| 2 | Label-/Farbgrenzen | `boundary-pickup-110-clock-*` (13), `boundary-pickup-0-clock-0` |
| 3 | Vier Zeilen, Duplikate | `four-rows-*`, `duplicate-id-*`, `triple-id-stays-dropped`, `foreign-ids-and-junk-rows-ignored`, `state-present/unknown-with-deadline-gives-nothing`, `returning-to-present-ends-at-once` |
| 4 | Ablehnungsmatrix | `snapshot-gate-*` (17), `revision-zero-is-fine`, `snapshot-null/string`, `snapshot-and-live-undefined`, `live-gate-*` (19), `live-null`, `row-gate-*` (18), `tolerance-*` (3), `game-time-zero-pickup-zero`, `pickup-equals-game-time` |
| 5 | Unterbrechungen, keine Uhr | `all-unknown-rows`, `same-snapshot-later-clock`, Gates aus 4; Quelltext-Verbote: Rust ohne Uhr/I/O |
| 6 | Gemessen, DPI 1/2 | `render-measured-dpi1`, `render-measured-dpi2` |
| 7 | User-Profil, Negativ-Origin, Flip | `render-user-dpi1/-dpi2`, `render-user-negative-client-origin`, `render-flip-without-profile-is-null`, `render-flip-user-profile-anchor-not-mirrored` |
| 8 | Stil, Farben, vier Schatten | `render-style-280-gold-and-normal`, `render-boundary-30-is-normal`, `gold-below-30-and-normal-at-30`; CSS-Eigenschaften/Quelltext: Rendern |
| 9 | Render idempotent, löscht | `render-clears-*` (11), `render-invalid-anchor-drops-only-that-id`, `render-corrupt-row-*` (12), `render-non-object-rows-skipped`, `render-duplicate-id-drops-both`, `render-removed-row-drops-only-its-span`, `render-later-clock-label-and-colour`; Reconciliation/Geschwister/textContent: Rendern |

**minimap-timers.test.mjs (12)**

| # | Testfall | Golden-`id` / Verweis |
|---|---|---|
| 1 | API-Oberfläche | `create`/`createView` nicht Teil von Ticket 16 (Rendern/Integration); portiert: `timer_rows_data`, `targets`, `clock_text` |
| 2 | Inhibitoren verlassen die Timeline | `rows-inhibitors-leave-the-timeline`, `rows-inhibitors-leave-the-timeline-rift`; `frame().markers`: Controller → Rendern |
| 3 | Relikte nur Kalibrierziele | `targets-map12-kiwi`, `targets-map12-aram`; `start`/`frame`: Controller → Rendern |
| 4 | mapNumber-Gate | `targets-map12-map-number-*` (4), `targets-map11-map-number-*` (4), `targets-map11-map-id-differs`, `targets-map12-other-mode`, `targets-map14` |
| 5 | Stale/Master/Hold fail closed | Controller (TTL 1200 ms, Uhren) → Rendern |
| 6 | Kalibrierung leakt nicht | Geometrie: `minimap`-Golden `key-flip`, `geo-map11-user-wins` (Ticket 15) |
| 7 | Map11-Formel schaltet nichts frei | Controller → Rendern; Formelquelle: `minimap`-Golden `geo-map11-formula-*` |
| 8 | Zukünftige/ungültige Events | `rows-future-invalid-unknown-events` |
| 9 | SR-Dschungel braucht Kalibrierung | Controller `start` → Rendern; Ziele: `targets-map11-classic` |
| 10 | Elder nur bei vollständiger Historie | `strict-drake-*` (24), `strict-sr-queue-480-rejected`, `strict-sr-queue-unknown-rejected`, `strict-terrain-not-default-rejected`, `rows-timeline-stays-compatible-with-soul-history` |
| 11 | Kalibrierwerkzeug ohne Opt-in | `createView` → Rendern |
| 12 | Manuelle SR-Camps in der View | `createView` → Rendern |

### Mutationsproben (Regel 3), je Modul rot, dann zurückgestellt
- item_diff: `Some(650.0)` → `Some(651.0)`: `case flat-2423-null diverges from the golden`.
- wards: Support-ID 3877 → 3878: `case support-id-3877-excludes diverges`.
- inhibitors: `DURATION_S` 300 → 250: `case model-six-kills-map11 diverges`.
- relics: Goldgrenze `seconds < 30.0` → `< 31.0`: `case boundary-pickup-110-clock-172.5 diverges`.
- timers: Soul-Point `>= 4` → `>= 3`: zuerst GRÜN (Lücke: kein Fall mit genau drei Drachen). Fall
  `strict-drake-three-drakes-is-no-soul-point` ergänzt; danach rot (`case strict-drake-three-drakes-is-no-soul-point diverges`).
  Alle Proben zurückgestellt, `overlay_a` 7 passed.

### Abweichungen und Begründungen
1. **Lenientes Eingabemodell:** das JS liest defensiv (`typeof`), also ist jedes Skalarfeld `Option<T>` mit
   `deserialize_with = lenient` (falscher Typ = fehlend); Listen sind `Option<Vec<Option<T>>>`, `items`-Einträge
   bleiben roh, weil ein einziger kaputter Eintrag das ganze Inventar unbekannt macht. Unbekannte Felder werden ignoriert.
2. **Zusätzlich zu den im Ticket genannten Funktionen portiert:** `targets` und `clock_text` (reine Seite der
   minimap-timers-Tests 3/4), `inhibitors::spans`, `relics::{view_from, drawables, layout}` (die Platzierungsrechnung
   von `render`, golden-fixiert). `create`/`createView` (Controller, Uhren, DOM) nicht.
3. **Ward-Zähler als u64:** `previousCount`/`used` sind `u64` mit Sättigung statt JS-Double; unterschiedlich nur
   oberhalb 2^53, nicht erreichbar.
4. **`timer_rows_data` Tod-Zeilen:** `team`/`champion` sind Strings im normalisierten Payload; fehlt eines, druckt
   der Schlüssel wie im JS-Template `undefined` (`null` ist von „fehlt" nicht zu unterscheiden). Nicht-Array-`players`/`events`
   oder `null`-Spieler lassen das JS werfen; der Port überspringt sie.
5. **JSON ohne NaN/Infinity:** die Fälle landen als `null` im Golden; die Nicht-endlich-Matrix läuft als Rust-Test (`non_finite_clocks_fail_closed`).
6. **Toleranz-Falle aus Ticket 18:** keine Dezimalformatierung in diesen Modulen (alle Labels sind ganzzahlig nach einem `ceil`),
   daher kein `js_fixed`; `heal_labels_use_one_ceil` pinnt die Ceil-Grenzen.
7. **Nicht angefasst:** `ui/*.js`, `crates/companion-overlay/`, `crates/companion-ipc/`, `tools/oracle/load-ui.mjs`, `run.mjs`, CHANGELOG.md.
   Geändert außer der Ticketliste: `crates/companion-core/src/lib.rs` (eine Zeile `pub mod overlay;`) und diese Ticketdatei (Status/Answer).

CHANGELOG-Zeile: - **Overlay-Helfer A in companion-core (Ticket 16):** Item-Diff, Kontrollaugen-Zähler, Inhibitor-Timer, ARAM-Heilrelikte und die reinen Timer-Zeilen von `ui/item-diff.js`, `ui/ward-counter.js`, `ui/inhibitor-timers.js`, `ui/aram-heal-timers.js` und `ui/minimap-timers.js` liegen als pure Funktionen in `companion_core::overlay` (Zeit als Parameter, kein I/O), damit das spätere Dioxus-Overlay dieselbe Rechnung nutzt wie das JS; 469 Golden-Fälle aus dem laufenden JS-Orakel (`overlay_item_diff` 61, `overlay_wards` 72, `overlay_inhibitors` 102, `overlay_relics` 127, `overlay_timers` 107) pinnen die Ports, Mutationsprobe je Modul rot; Gates `scripts/gates.sh rust` und `js` grün.

Offen bis Push: keine Windows-Laufzeitpunkte (reine Logik).
