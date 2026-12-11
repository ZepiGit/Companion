# E-js report

Verdicts: `.scratch/cleanup-audit/r2/verdicts/E-js.tsv` (57 lines: 51 CROSS rows from
`cross/js.md`, 5 BUG rows, 1 explicit mapping-check item).

Counts: DONE 37 · SKIP 20. Of the 51 CROSS rows: DONE 36 · SKIP 15. No test was deleted,
skipped, retitled or weakened; no assertion was removed (two were preserved through
options, see below). No BUG row was implemented (ticket rule 3). No snapshot, golden,
`next-parity.json` or spec title was touched.

## Done

- `tests/preview/live-suite.fixture.js` — new shared helpers, copied verbatim from the
  identical locals: `stored` (page mirror), `emit`, `bootedApp`, `setMode` (trends form),
  `overrideCommands`, `openProfilePage({waitMatchRow})`, `profilePage(page,scale,{waitMatchRow})`,
  `openOverlaySettings`, `VIEWPORTS`, `WCAG_TAGS`, `axeScan({settle,selector})`,
  `overflowGate(selectors,{document})`, `petSettingsSeed`, `petState/petGrass/petTouch/petDrag`,
  `openPet` (seed modes bond/body/none × wait surfaces grass0/pixel/grassFirst/none).
  `expectStableScreenshot` gained `{hidePet, extraCss}` options (defaults preserve the
  previous CSS for existing callers).
- Specs migrated by mechanical replacement (same calls, order and waits; local copies
  deleted): `next/data|settings|shell|builds` (bootedApp; builds keeps its itemCount poll
  as a follow-up line at both boot sites), `next/live|draft` (emit/stored),
  `next/overlay` (stored/bootedApp; `backendStored` kept local), `next/trends` +
  `next/champs-detail` (setMode, bootedApp), `next/champs-left` (bootedApp only),
  `next/collection` (overrideCommands/openProfile/axe/overflow/VIEWPORTS),
  `next/history` (overrideCommands, profile wrappers with `waitMatchRow:true`, overflowGate,
  axeScan), `next/profile` (openProfile alias, skin-meta wrapper via overrideCommands,
  overflowGate, axeScan settle), `profile-v2-contract` (openProfile, both overflow loops —
  second with `document:false` — axeScan), `profile-repair` (profilePage alias),
  `champ-detail` (axeScan selector, VIEWPORTS), `preview` (fixture screenshot plus the
  `.trk` rule via `extraCss`), `fullscreen-card` + `settings-previews` (openOverlaySettings,
  VIEWPORTS; `GRID_CHILDREN` kept in settings-previews, still used elsewhere).
- Pet specs migrated to fixture `openPet`/pet helpers: `pet-bond` (incl. used
  `saveSnapshot` return), `next/pet-notice` (`bond` option), `next/pet-life`
  (`wait:"pixel"`, seeds via `petSettingsSeed({reduce:"off"})` / `drawing.stored` /
  `{reduce:"auto"}` — identical seed strings), `next/pet-bond-store`
  (`wait:"grassFirst"` + body, inline drag replaced by `petDrag(page,true)`),
  `next/pet-measure` (`wait:"none"` at all call sites, no seed route added).
- `tests/preview/node-helpers.js` (new) — `repo`/`read` for the Node contract specs;
  `boundaries.spec.js` and `runtime-contract.spec.js` import them from there. (First
  attempt put them in the fixture; `npm test` proved Playwright's `--list` loader rejects
  `import.meta` in the fixture graph, so they live outside it.)
- `tests/preview/interaction-manifest.js` — wards/inhibitors/jungle-route/relic reasons now
  name the real operating specs (`settings-previews.spec.js` toggles loop, verified in code;
  relic also `next/overlay.spec.js`). Coverage unchanged (`automated` is accurate there).
- `scripts/next-build.mjs` — honors `NEXT_DIST_DIR` (producer wired; the vite and
  build-standalone readers now agree, default `dist-next` unchanged).
- `scripts/dev.mjs` — `VITE_HOST` read removed; both log lines print the vite config
  default host. The env var itself is still inherited by the vite child process.
- `scripts/mapping-check.mjs` — references with a line anchor
  (`crates/…rs:LINE::name` and `crates/…rs:LINE name`) are now resolved by test name;
  the line number is not checked. The space form requires an underscore in the captured
  name so following prose words are not mistaken for test names. Run result: 1823
  references, 0 problems — no dead names were found in `docs/`, so nothing to list there.

Partial merges inside SKIP rows (kept intentionally, verdict stays SKIP):
`setMode` merged for trends/champs-detail only (#2); profile skin-meta wrapper migrated
but the search-answers wrapper kept (#72/#75); preview.spec screenshot migrated but the
trends inline style block kept (#135).

## Skipped

- A-js-01 #5 — verify-grid wiring belongs in `package.json` (not owned); a `scripts/gates.sh`
  step would run before `ds-bundle` exists.
- A-js-02 #2 — context-repair `selectMode` (`!isVisible`, no rift assert) and champs-left
  `setMode` (rift early return, no asserts) are not identical to the trends form; adopting
  it would add assertions and change timing without a Playwright run.
- A-js-02 #11 / #106 / #75 (hold part) — hold/settle semantics differ per file
  (draft `!released` settle-all, trends nth-answer, champs-detail match/patch settle plus
  storage seeding); no single helper preserves them without adapters. Race-critical.
- A-js-02 #18 — would remove/deselect draft-board tests in `champ-detail.spec.js`;
  forbidden by the ticket (no spec deleted, skipped, retitled or weakened).
- A-js-02 #72 — profile search-answers wrapper short-circuits before `invoke`; the fixture
  patch form always awaits the real invoke first, so call recording would change.
- A-js-02 #135 (trends part) — trends screenshots are per-card element shots; its inline
  style block (no pet rules) cannot be replaced by the full-page helper.
- A-js-03 #7 / #10 — stale baselines need a Playwright Linux regeneration run; snapshot
  folders are outside owned paths.
- A-js-03 #27 — `export-cldr-locale-data.mjs --check` downloads pinned CLDR files at
  runtime; wiring it into the syntax-only `gates.sh js` stage would make that gate
  network-dependent. Belongs in the CI windows job (not owned). `gates.sh` unchanged.
- A-js-03 #90 / #115 / #124 — merging the two mock backends is not behavior-preserving
  today (handlers drifted) and needs a shared module embedded by the standalone builder.
- A-js-03 #137 — path constants only partially overlap and are constructed differently
  (URL roots vs repo-joined files); syncing needs a shared module, not a mechanical equality.
- BUG rows A-js-02 #4, #35, #103, #119 and A-js-03 #101 — skipped per ticket rule 3
  (need a browser run). Bug fixes implemented: none. Tests deleted: none.

## Final checks

Run by this ticket (only the permitted commands were used):

- `node --check <each edited file>` (32 files incl. the new `node-helpers.js`) — exit 0.
- `node scripts/mapping-check.mjs` — exit 0 (`1823 Code-Referenzen, 0 Probleme.`).
- `npm test` — first run exit 1 (Playwright `--list` rejected `import.meta` in the fixture;
  fixed by moving `repo`/`read` to `node-helpers.js`); final run exit 0
  (26 pass / 0 fail, incl. manifest registration over every migrated spec, plus mapping-check).
- `bash -n scripts/gates.sh` — exit 0 (file unchanged by this ticket).

Parent should run: `scripts/gates.sh js`, `npm run verify` (full Playwright `app` + standalone
families) — the spec migrations above are only syntax- and list-proven here, not browser-proven.
Highest-risk spots to eyeball in that run: pet `openPet` wait surfaces (grass0/pixel/grassFirst/none),
`bootedApp` composite scenarios (`&pet=off`), `axeScan` settle/selector equivalence, and the
collection overflow result shape change (`sel` vs `selector`, assertions unchanged).
