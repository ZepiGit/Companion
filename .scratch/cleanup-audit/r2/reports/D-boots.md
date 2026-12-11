# D-boots — one shared boots id list for Blitz and Mobalytics

## Analysis

### (a) How each provider uses its list today

**Mobalytics** (`crates/companion-backend/src/mobalytics_direct.rs`):
- The list is `BOOTS_IDS` at (now) line 70, 20 ids: 1001, 2422, 3005, 3006, 3008,
  3009, 3010, 3013, 3020, 3047, 3111, 3117, 3158, 3168, 3170, 3171, 3173, 3174,
  3175, 3176. Its doc comment (lines 60-64) says the ids come from Data Dragon
  item.json 16.17.1 with tag "Boots", excluding the Arena namespace.
- Use site in `normalize_build` (lines 311-328 after this change; the
  `contains` check is at line 321): boots are harvested from **all** buckets
  (Starter, Early, Core, FullBuild, Situational, in that order, deduplicated,
  order of appearance) because Mobalytics has no boots bucket of its own.
- Starter rule (lines 326-327): if any harvested boot is not `1001 | 2422`, the
  starter boots 1001/2422 are dropped from the boots output. Boots ids are then
  excluded from `late`, but a boots id inside Core stays in `core` (pinned by
  the existing `build_preserves_recipe_and_full_skill_sequence` test, which
  expects core `[3118, 3020, 4645]` and boots `[3020]`).
- Making the const `pub(crate)` changes none of this; values and order are
  byte-identical to before, so Mobalytics behaviour cannot change.

**Blitz** (`crates/companion-backend/src/recommendations/blitz.rs`):
- Its own 9-id list was at old line 198: 1001, 3006, 3009, 3010, 3020, 3047,
  3111, 3117, 3158.
- Use site in `blitz_normalize` (boots block, now lines ~435-475; the check was
  old line 433): Blitz has no boots field, so boots are detected inside the
  item paths (`itemIds`, CSV string or array) of `coreItems` and
  `situationalItems` rows only — **not** `startingItems`. For each matched id a
  `boots_by_id` bucket keeps the row with the most games (the row's win/pick
  rates are reused as an approximation, old comment lines 423-426). The bucket
  is then sorted by games descending (id ascending as tiebreaker) and
  **truncated to the top 2**.
- `core` (rate rows over `coreItems`) and `late` (situational paths) are built
  independently of the boots list and do not change.
- Effect of growing Blitz's set: item paths containing a newly recognised id
  now produce a boots entry for it, competing for the top-2 slots by the
  row's games (so a new entry can displace an old one, e.g. 3006, when its row
  has more games). Nothing else in the Blitz output changes.

The third inline list (Arena, `crates/companion-backend/src/lolalytics_direct.rs`
lines 621-635, ids 223006/223008/223009/223020/223047/223111/223158) is a
different namespace and was not touched, per the ticket.

### (b) Per-id proof from Data Dragon data in this repo

Method: structured scan of **every** `.json` file in the repo (767 files,
excluding `target/`, `node_modules/`, `.git/`, `dist-next/`, `.scratch/`) for
objects keyed by numeric id (or with an `id` field) whose `tags` array contains
`"Boots"`, plus a text scan for `"Boots"` in `.rs`/`.js`/`.html`. The only
Data Dragon item catalogs in the repo are the 76-item preview excerpts
(captured 2026-09-23 from ddragon 16.18.1 item.json):

- `crates/companion-core/tests/fixtures/items-preview-16.18.1.json`
  (76 items under `dataDragon.data`, line 10ff.)
- `crates/companion-core/tests/fixtures/item-db-preview-16.18.1.json` (same 76, normalised)
- `crates/companion-ipc/tests/fixtures/item_db_status_backend.json` (same 76)

Exhaustive result: across all repo JSON, the only wanted ids whose **own**
entry carries the `"Boots"` tag are 1001, 3006 and 3020. The other catalogues
(`items-16.18.1.json`, 13 items; `golden/items.json`, synthetic cases whose
"Boots" hits are edits forcing tag `["Boots"]` onto item 1053 at
`golden/items.json:3135`ff. — not evidence for any wanted id) contain none of
the other 17 ids at all. Because the excerpt is partial, a second, still
Data-Dragon-internal form of evidence exists inside the same excerpt: the
`into` recipe list of an item that itself carries the "Boots" tag. An item
that a Boots-tagged item builds into is a boots upgrade by construction of the
Data Dragon recipe graph. This report distinguishes the two forms explicitly:

| id | in Blitz 9? | verdict | evidence |
|---|---|---|---|
| 1001 | yes | **proven (own tag)** | `items-preview-16.18.1.json:11-12` `"1001": {"name": "Boots"`, tags `["Boots"]` at lines 47-49; same in `item-db-preview-16.18.1.json:2-3,20` and `item_db_status_backend.json:4,21` |
| 2422 | no | **not provable** | no entry in any repo catalog; only occurrences are the Mobalytics list itself (`mobalytics_direct.rs:70`) and its starter rule (line 326). No "Boots" tag, no recipe evidence |
| 3005 | no | **proven (recipe)** | listed in `into` of Boots-tagged 1001, `items-preview-16.18.1.json:36` (the `into` list at lines 35-46). Own entry absent from the 76-item excerpt, so its own tag is not verifiable here |
| 3006 | yes | **proven (own tag)** | `items-preview-16.18.1.json:921` entry, tags `["AttackSpeed","Boots"]` lines 953-956; `item-db-preview…json:886`, `item_db_status_backend.json:887` |
| 3008 | no | **proven (recipe)** | `into` of 1001, `items-preview…json:38`. Own entry absent from excerpt |
| 3009 | yes | **proven (recipe)** | `into` of 1001, `items-preview…json:40`. Own entry absent from excerpt (already in Blitz's 9, kept regardless) |
| 3010 | yes | **proven (recipe)** | `into` of 1001, `items-preview…json:41`. Own entry absent (Blitz 9, kept) |
| 3013 | no | **not provable** | no entry and no recipe mention anywhere in repo JSON; occurs only in the Mobalytics list |
| 3020 | yes | **proven (own tag)** | `items-preview…json:958` entry, tags `["Boots","MagicPenetration"]` lines 989-992; `item-db-preview…json:926` |
| 3047 | yes | **proven (recipe)** | `into` of 1001, `items-preview…json:37` (Blitz 9, kept) |
| 3111 | yes | **proven (recipe)** | `into` of 1001, `items-preview…json:43` (Blitz 9, kept) |
| 3117 | yes | **proven (recipe)** | `into` of 1001, `items-preview…json:44` (Blitz 9, kept) |
| 3158 | yes | **proven (recipe)** | `into` of 1001, `items-preview…json:45` (Blitz 9, kept) |
| 3168 | no | **not provable** | no occurrence in any repo catalog/recipe JSON; only the Mobalytics list |
| 3170 | no | **not provable** | as 3168 |
| 3171 | no | **not provable** | as 3168. The only other occurrence is a synthetic unit-test row (`crates/companion-core/src/builds_model/catalog.rs:285`, name "Enchanted", `from: [3006]`, `tags: []`) — invented test data, not Data Dragon evidence, and its tags are explicitly empty |
| 3173 | no | **not provable** | as 3168 |
| 3174 | no | **not provable** | as 3168 |
| 3175 | no | **proven (recipe)** | `into` of Boots-tagged 3020: `items-preview…json:985-987` (`"into": ["3175"]`, tags at 989-992). Tier-3 boot built out of 3020. Own entry absent from excerpt |
| 3176 | no | **not provable** | as 3168 |

Notes on the method boundary: 3006's own `into` list (`items-preview…json:950-952`)
names 3172, which is **not** in the shared Mobalytics list; it is therefore not
part of this change (the shared list is kept exactly as today's Mobalytics
list). `tools/preview` mock data contains item ids in builds but no item
catalog with tags, so it proves nothing here.

**Proven extra ids beyond Blitz's nine: 3005, 3008, 3175.**
**Final Blitz set (12): {1001, 3005, 3006, 3008, 3009, 3010, 3020, 3047, 3111,
3117, 3158, 3175}** — i.e. the shared 20 minus the explicit exclusion
{2422, 3013, 3168, 3170, 3171, 3173, 3174, 3176}.

## Done

- `crates/companion-backend/src/mobalytics_direct.rs`: `BOOTS_IDS` is now
  `pub(crate) const BOOTS_IDS` (line 70) with the identical 20 ids in the
  identical order. Doc comment extended: this is the single shared list, Blitz
  imports it and filters unproven ids, new boots are added here only.
  Mobalytics code paths untouched.
- `crates/companion-backend/src/recommendations/blitz.rs`:
  - imports the shared list via `use crate::mobalytics_direct::BOOTS_IDS;` (line 5);
  - the provider-local 9-id `BOOTS_IDS` const is deleted;
  - new `BLITZ_UNPROVEN_BOOTS_IDS` const (line 201) lists the 8 shared ids with
    no Boots-tag/recipe proof in this repo, with a comment stating the rule
    (remove an id only with such proof);
  - new predicate `blitz_is_boots(id)` (lines 208-210) = shared list minus the
    exclusion, documented with the resulting set rationale;
  - the boots-bucket check in `blitz_normalize` (line 445) now calls
    `blitz_is_boots(id)`; bucket/sort/top-2 logic unchanged.
- No other files changed. The Lolalytics Arena list, IPC names/shapes, storage
  keys, migrations, CLI flags, goldens and manifests are untouched.

## Deleted tests

None. No test tested only the deleted Blitz-local const (the existing
`fixture_blitz_normalize` tests behaviour through `blitz_normalize` and still
applies).

## New or changed tests

Both in `crates/companion-backend/src/recommendations/blitz.rs` (unit tests,
reuse `BLITZ_FIXTURE` + `blitz_normalize`, no network):

- `blitz_recognizes_newly_proven_boots_ids` (line 526): for each of 3005, 3008,
  3175 (3175 is the tier-3 boot built out of the Boots-tagged 3020), the
  fixture's core item path is rewritten to `"3153,<id>,3031"` and the test
  asserts the boots bucket contains exactly that id. This test fails against
  Blitz's former 9-id list.
- `blitz_rejects_unknown_and_unproven_boots_ids` (line 540): for each of 9999
  (unknown anywhere) and the 8 excluded shared ids (2422, 3013, 3168, 3170,
  3171, 3173, 3174, 3176), the same path rewrite must yield an empty boots
  bucket. This test fails if Blitz ever adopts the shared list unfiltered.

No existing test was changed or weakened. `fixture_blitz_normalize` still
passes by construction (3006 remains recognised; its core path is unchanged).

## Needs the orchestrator

- **Decision point on the proof standard (please confirm).** Only 1001, 3006
  and 3020 carry their own `"Boots"` tag anywhere in this repo, because every
  catalog in the repo is the same partial 76-item excerpt. The newly adopted
  ids 3005, 3008 and 3175 are proven by the `into` recipe lists of
  Boots-tagged items inside that same Data Dragon excerpt, not by their own
  (absent) entries. This reading is what makes the ticket's step 4 ("a newly
  recognised boots id, e.g. a tier-3 boot") satisfiable at all.
  If you instead require own-tag proof only, the correct outcome would be:
  Blitz set stays at its former 9, the exclusion grows by 3005/3008/3175, and
  `blitz_recognizes_newly_proven_boots_ids` must be dropped/reworked (there
  would be no newly recognised id to test). Everything else in this change is
  unaffected by that choice.
- Run the gates (not run here, per ticket rules): targeted unit tests for
  `companion-backend` (`blitz_recognizes_newly_proven_boots_ids`,
  `blitz_rejects_unknown_and_unproven_boots_ids`, `fixture_blitz_normalize`,
  and the `mobalytics_direct` tests), then the repo's Rust gates
  (`cargo fmt --check`, clippy `-D warnings`, workspace tests). Watch in
  particular for import-order/style complaints around the new
  `use crate::mobalytics_direct::BOOTS_IDS;` in `blitz.rs`, which I could not
  format-check.
- No CHANGELOG/README/IPC update was made (owned paths only); if the repo's
  conventions require a changelog line for this behaviour change (Blitz boots
  bucket may now contain 3005/3008/3175), the orchestrator should add it
  outside this ticket's files.

## Risks

- **Proof-standard risk** (see above): if the orchestrator judges recipe-chain
  evidence insufficient, Blitz would treat 3005/3008/3175 as boots without
  own-tag verification. Mitigation in place: the classification is documented
  per id in this report and in the `BLITZ_UNPROVEN_BOOTS_IDS` comment, and the
  exclusion is one explicit list to extend.
- **Top-2 displacement**: newly recognised ids enter the same games-ranked
  top-2 boots bucket, so on live Blitz data a 3175 (or 3005/3008) entry can
  displace a former entry. That is the intended behaviour change of the
  ticket, but snapshot/preview expectations that pin Blitz boots output could
  shift if a fixture contains those ids in core/situational paths. I found no
  such fixture expectation (searched `3175`/`3005`/`3008` across crates/tools:
  only the preview catalog and unrelated tier data), but the parent's full
  test run is the arbiter.
- **Future shared-list additions leak into Blitz by default**: adding an id to
  `mobalytics_direct::BOOTS_IDS` automatically recognises it in Blitz unless
  it is also added to `BLITZ_UNPROVEN_BOOTS_IDS`. This follows the ticket's
  "filters through an explicit exclusion" option; the comment at the exclusion
  const states the rule. The alternative (derived explicit sub-list) would be
  leak-proof but would silently miss new proven boots.
- **Stale excerpt**: the proof rests on the 16.18.1 preview excerpt. If a
  fuller Data Dragon catalog is ever vendored, the 8 excluded ids should be
  re-checked against their own tags (several are very likely real boots) and
  removed from the exclusion.
