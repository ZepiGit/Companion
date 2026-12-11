# E-docs — living documentation after the four decided code changes

Verification basis (each statement checked against current code before writing):

- Bridge gate: `crates/companion-backend/src/startup.rs:89-91`
  (`native_bridge_enabled`: `value == Some("1")`), launch arm :133-144 reads
  `COMPANION_NATIVE_BRIDGE` exactly like `COMPANION_OVERLAY`; module doc
  `crates/companion-backend/src/native_overlay_bridge.rs:3-9` (pipe server
  opt-in, state works either way).
- Trends: `crates/companion-backend/src/recommendations/trends.rs:238-251`
  (`None` → `Err("context-mismatch: missing champion ID")`, `Some(_)<=0` →
  invalid-ID error, both before any fetch); no `parse_opgg_trends` /
  `opgg_champion_trends` remains in the file.
- Boots: `crates/companion-backend/src/mobalytics_direct.rs:70`
  (`pub(crate) const BOOTS_IDS`, the single shared 20-id list) and
  `crates/companion-backend/src/recommendations/blitz.rs:5,197-210`
  (Blitz imports it and excludes `BLITZ_UNPROVEN_BOOTS_IDS` =
  2422, 3013, 3168, 3170, 3171, 3173, 3174, 3176).
- Rounding: single `pub fn js_round` at
  `crates/companion-core/src/js_value.rs:175` (`companion_core::js_value::js_round`).

## Item 1 — native-renderer bridge is opt-in — DONE

`README.md`:

- `COMPANION_OVERLAY` paragraph (was lines 60-62): old
  "Allein die Umgebungsvariable `COMPANION_OVERLAY=off` unterdrückt den
  Overlay-Prozess (für Tests und Support); der Start protokolliert das."
  → kept, plus new sibling sentences: the native DirectX pipe server
  (`LoLCompanion.NativeOverlay`) starts only with `COMPANION_NATIVE_BRIDGE=1`
  (exactly `1`), because `native-overlay/` is frozen and no shipped path
  starts it; the start logs one line then; without the variable only
  recording and `publish_native_overlay_minimap` keep running, no server
  listens on the pipe.
- Command table row `publish_native_overlay_minimap(frame)` (was :399):
  appended "Die Frames erreichen den DX11-Renderer nur, wenn der Pipe-Server
  mit `COMPANION_NATIVE_BRIDGE=1` gestartet wurde". Command name and evidence
  contract unchanged.
- "Nativ abweichend (bewusst)" section: appended "Der Backend-Pipe-Server ist
  ebenfalls standardmäßig aus und wird nur mit `COMPANION_NATIVE_BRIDGE=1`
  gestartet." after "… wird hier nicht nachgezogen."
- Minimap section: old "Die lokale Pipe liefert echte Karten und Timer
  ausschließlich an die PID des aktuellen League-Spielfensters" → new
  "Wenn der Pipe-Server mit `COMPANION_NATIVE_BRIDGE=1` läuft, liefert die
  lokale Pipe echte Karten und Timer ausschließlich an die PID …".

`native-overlay/README.md`, section "Datenkanal": inserted after the
Backendserver/ACL sentence: "Er wird nur erstellt, wenn die App mit
`COMPANION_NATIVE_BRIDGE=1` (exakt `1`) gestartet wurde; ohne diese Variable
läuft kein Server auf dieser Pipe." plus the clarifying clause that the
harness fixture pipes (`.Harness.<PID>`, `--fixture`) are created by the
harness itself and do not need the variable.

Checked, no change needed: `docs/DECISIONS.md` (D-65/D-70 area) and
`docs/adr/0001-rust-rewrite-dioxus-egui.md:35` already record
`native-overlay/` as frozen (D-70); they are decision records, not living
runbooks, and do not claim the bridge runs on every start — left untouched
as history. The pipe at README's old line 64 is the egui overlay-process
pipe (always on), a different channel — untouched.

## Item 2 — champion trends need a champion id — DONE

Searched `trends`, `championId`, `fetch_champion_trends`, `parse_opgg`,
page-scrape/HTML-fallback wording across the owned docs (55 files). No owned
doc described an HTML fallback for trends. The only place that could read as
id-optional was the README command row, which named no argument at all:

- `README.md` row `fetch_champion_trends`: old "Modusgeprüfte Champion-Trends:
  Rift/ARAM OP.GG, Arena Lolalytics-Tagesreihe; Mayhem ausdrücklich nicht
  verfügbar" → appended "`championId` ist Pflicht: ohne sie (oder mit
  ungültiger ID) antwortet das Backend mit einem Fehler, bevor ein
  Provider-Abruf startet; einen HTML-Seiten-Fallback gibt es nicht".

The feature bullet "Champion Trends" (belegte Reihen mit Quellenkontext)
makes no optional-id claim — unchanged. `docs/mapping/trends.md` rows
describe frontend/golden behaviour, no provider fallback — unchanged
(line anchors there handled under item 5).

## Item 3 — boots — NO CHANGE NEEDED (verified absent)

Searched all 55 owned Markdown files for `BOOTS_IDS` / boots detection /
id lists. No owned doc describes the Blitz boots detection or any boots id
list; all `boot*` hits outside code are false positives ("boot chains",
"mock-bootstrap.js"). The only substantive mention, `docs/DECISIONS.md:466`
("Starter-/Boots-Daten opfern" in the donor-section decision D-61 area),
describes build sections generically and stays true — it names no provider
list. The shared-list/exclusion fact therefore had nothing to correct in
the living docs; it is recorded in code (`mobalytics_direct.rs:60-70` doc,
`blitz.rs:197-210`).

## Item 4 — rounding — NO CHANGE NEEDED (verified absent)

Searched all owned docs for `js_round`: no matches (the four `js_value` hits
in APP_TESTS/mapping are the test name `reference_tables_keep_the_raw_js_values`).
No doc names per-module `js_round` copies, so there was nothing to repoint
at `companion_core::js_value::js_round`.

## Item 5 — mapping line anchors (#54 / A-docs-01) — DONE

`docs/mapping/*.md` (38/38 files changed), same cleaning as
`docs/APP_TESTS.md`, anchors removed from test references only:

- file-attached `:NNN::` (699) and bare `:NNN::` (45): `:NNN::` → `::`
  (e.g. `overlay_a.rs:122::relics_reproduce_the_js_golden` →
  `overlay_a.rs::relics_reproduce_the_js_golden`; bare `:634::snapshot_…` →
  `::snapshot_…`, matching APP_TESTS).
- file-attached `:NNN` without `::` (212: backtick-ended 116, space+name 96):
  dropped, keeping APP_TESTS' space form (`panel_wards.rs:1365 the_counter…`
  → `panel_wards.rs the_counter…`).
- bare `:NNN <test_name>` second references (75): anchor dropped, name kept
  (e.g. `` `:1912 the_master_switch_…` `` → `` `the_master_switch_…` ``,
  matching APP_TESTS' "Panel `the_master_switch_…`").
- one file range `state.rs:477-484` → `state.rs` (the Cross sed recipe would
  have produced the mangled `state.rs-484`).

Kept, per the APP_TESTS precedent (10 bare mentions remain there too):
12 prose line mentions that are not test references (`:441`, `:419`,
"zitiert :243/:291/:307/:326", `:555`, `:576`, `:163`, ":247 und :291
prüfen", "im Label-Fall `:247`").

One dead reference surfaced by re-enabling name checking and was removed:
`docs/mapping/draft-intel.md` intro claimed
`crates/companion-core/tests/draft.rs::every_ported_js_test_has_a_golden_case`
"pinnt, dass jeder Fall mindestens einen Golden-Fall hat". That test exists
nowhere in `crates/` (draft.rs has only `draft_reproduces_the_js_golden` and
`advice_results_are_keys_not_sentences`); the APP_TESTS version of the same
intro already lacks the clause. Removed the clause to match APP_TESTS.

`node scripts/mapping-check.mjs`: before 1824 references / 0 problems
(names unchecked behind `:NNN`); after 1823 references / **0 problems**,
exit code 0.

## Item 6 — T4.1 link (A-docs-02) — DONE (marked historical)

Target `docs/research/overlays/2026-10-16/tickets/T4.1.md` still exists but
is a 2026-10-16 planning ticket referencing the deleted JS UI/test matrix;
the README sentence claimed in present tense that it maps feature cases to
existing tests. Changed README: old "Die [T4.1-Integrationsmatrix](…)
ordnet Featurefälle den vorhandenen Tests zu;" → new "Die historische
[T4.1-Integrationsmatrix](…) (Planungsticket von 2026-10-16; die dort
referenzierte JS-Testmatrix existiert nicht mehr) ordnete Featurefälle den
damals vorhandenen Tests zu;". Link kept for the audit trail, tense and
status corrected. The following historical sentences in the same section
("Keine Snapshotregeneration durch T4.1", "T4.1 führt weder … aus") are
statements about that historical order and were left as-is.

## Item 7 — the two cross/docs.md rows — DONE

Both rows are items 5 (#54, A-docs-01: mapping anchors stripped, checker
0 problems) and 6 (#99, A-docs-02: T4.1 link marked historical) above.

## Files changed

- `README.md` — 4 bridge spots (COMPANION_OVERLAY paragraph, command row,
  "Nativ abweichend", pipe sentence), trends row, T4.1 sentence.
- `native-overlay/README.md` — Datenkanal paragraph (+2 sentences).
- `docs/mapping/*.md` — 38 files, 1032 anchor removals (699 file `::` +
  45 bare `::` + 212 file `:NNN` + 75 bare test names + 1 range), plus the
  one dead-reference clause in `draft-intel.md`.

## Final check

- `node scripts/mapping-check.mjs` → `1823 Code-Referenzen, 0 Probleme.`,
  EXIT:0. (The only command run for this ticket, per its rules. No builds,
  no git writes, no other agents.)

## Open risks / notes for the orchestrator

- `CHANGELOG.md` is outside this ticket's owned paths; per repo rules it
  still needs entries for the bridge gate, the trends error and the Blitz
  boots set when the gates run.
- Items 3 and 4 closed as "verified absent" — if a future doc addition
  describes boots detection or `js_round`, it should point at the shared
  `BOOTS_IDS` (+ Blitz exclusion) and `companion_core::js_value::js_round`.
- The 12 retained bare `:NNN` prose mentions in mapping are stale-capable
  by nature; they follow the precedent APP_TESTS kept, but a stricter
  follow-up could drop them too.
- Exact-match env semantics (`" 1 "`, `"true"` do not enable the bridge)
  are inherited from the code ticket and documented as "exakt `1`".
