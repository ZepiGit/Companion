## Findings

### MINOR — W2-B: generated locale data no longer matches its generator
**Evidence:** `crates/companion-core/src/overlay/app_locale/data.rs:6–8`; `tools/locale/export-cldr-locale-data.mjs:249,346–363`.

The checked-in generated file now places `CLDR_COMMIT` behind `test-support`, but the generator still emits the unconditional declaration.

**Scenario:** With unchanged CLDR inputs, the documented generator `--check` compares the generated text byte-for-byte and reports divergence. Regenerating instead removes the gate, restoring the unused constant in feature-less builds.

**Concrete fix:** Update the generator to emit the same comment and cfg attribute as `data.rs`, preserving reproducibility.

### MINOR — W2-A: table tests omit important boundaries the ticket explicitly requires
**Evidence:** `crates/companion-core/src/js_value.rs:252–315,319–355`.

The written expectations agree with the function bodies, but the tables omit:
- U+FEFF- and U+0085-surrounded numeric strings in **both** number-coercion functions—the exact boundary distinguishing their trimming behavior;
- fractional and exponent-scale numeric values in string coercion;
- negative zero in `number_simple_opt`, including a sign assertion.

**Scenario:** Changing `number_simple_opt` from Rust `trim()` to `js_trim()` would silently change `"\u{FEFF}12\u{FEFF}"` from NaN to `12`, and `"\u{85}12\u{85}"` from `12` to NaN, without failing these tables. The separate `js_trim` tests do not establish which trim the simple coercion uses.

**Concrete fix:** Add explicit rows for those two strings to both numeric tables, preserving their opposite expected results; add fractional/exponent-scale string-coercion rows and a negative-zero sign assertion for the simple numeric variant. This is a coverage/spec-completeness finding, **not an observed coercion regression**.

## Checked and fine

### Change 1 — behavioral consolidation: PASS; requested table coverage: PARTIAL

- **PASS — Truthiness:** Every removed body agrees on the actual JSON-value domain: null/false/zero/negative-zero/empty-string are false; nonzero large integers, `" "`, `"0"`, arrays and objects are true; missing optional members are false. Adding the NaN guard changes nothing because `serde_json::Number` cannot contain NaN. Evidence: `js_value.rs:42–57`, compared with the removed bodies in `f332b81^`.
- **PASS — Full number coercion:** `draft` retains its original string parser and array-to-string conversion through `js_value::number`; `"abc"`/`"inf"`/objects yield NaN, empty strings and arrays yield zero, `"0x10"` yields 16, `"1e3"` yields 1000, and `[5]` yields 5. Missing-value handling remains at its callers. Evidence: `js_value.rs:64–108`; `draft.rs` call-site hunks in `f332b81`.
- **PASS — Simple number coercion:** Mayhem, matchups and trends-view callers all use `number_simple_opt`, matching their old Rust-`trim`/Rust-parse bodies—not full `number`. Arrays remain NaN; `"0x10"` remains NaN; `"inf"` and `"Infinity"` remain infinite; missing remains NaN. Evidence: `live_board/mayhem.rs:175,193`; `rec_model/matchups.rs:50,124–129`; `trends/view.rs:57,198`; `js_value.rs:119–135`.
- **PASS — Deliberately different local coercions remain local:** Items retains its restricted numeric character set, banner retains NaN for booleans/empty strings, session retains recursive singleton-array coercion, and trends labels retain `"undefined"` for arrays/objects. Evidence: `items.rs:32–55`; `draft_board/banner.rs:85–93`; `draft_board/session.rs:276–295`; `trends/view.rs:30–39`.
- **PASS — String coercion:** Draft, settings and session-template behavior is preserved, including recursive array joins, empty null array members, object labels, `"undefined"` for missing optional values, and the existing numeric formatter’s negative-zero/exponent limitations. Settings’ removed numeric fallback is unreachable with the repository’s current serde_json features. Evidence: `js_value.rs:138–163`; `settings_model.rs:240–242`; `draft_board/session.rs:297–305`; `format.rs:114–123`.
- **PASS — Whitespace equivalence:** The merged explicit set is exactly Unicode `White_Space` minus U+0085 plus U+FEFF, including the complete U+2000–U+200A range and all requested control/space characters. This matches both the removed explicit lists and the old `char::is_whitespace` predicate adjustment. Evidence: `js_value.rs:18–35`; [Unicode 17 PropList, White_Space](https://www.unicode.org/Public/17.0.0/ucd/PropList.txt).
- **PASS — Existing paths/signatures:** Public `profile_overview::js_trim` and `settings_model::js_string` remain wrappers; crate-visible truthiness/whitespace paths remain equivalent re-exports. Evidence: `profile_overview/mod.rs:50`; `settings_model.rs:240`; `builds_model.rs:637`; `overlay/timeline.rs:412`; `context.rs:26`; `live_board/panel.rs:175`; `rec_model/js.rs:11`.
- **PASS — Scope:** No formatter/rounding bodies, golden files, wire contracts, storage keys or migrations changed in this commit.

### Change 2 — feature isolation and product dependencies: PASS, except generator consistency above

- **PASS — Normal release isolation:** Feature activation is confined to dev-dependencies and the opt-in overlay feature forwarding. Neither feature is default-enabled. Evidence: `companion-core/Cargo.toml:13–21`; `companion-overlay/Cargo.toml:71–77`; `companion-app/Cargo.toml:96–100`.
- **PASS — App resolver:** The app is a **non-virtual**, edition-2021 workspace root with no explicit resolver override; it therefore defaults to resolver 2 independently of the repository workspace’s explicit resolver 2. Dev-dependency features do not leak into an ordinary app `cargo build --release`. Evidence: `companion-app/Cargo.toml:1–4,108`; root `Cargo.toml:1–2`.
- **PASS — Build scripts:** The shipped release command does not enable test-support; the web build does not pass feature-enabling flags. Root `--all-features` invocations are checking/testing commands, not the release packaging path. Evidence: `scripts/live-build.mjs:21`; `scripts/next-build.mjs:16`; `scripts/gates.sh:17,25`.
- **PASS — Wasm preview:** `backend_web.rs` bridges commands/events through JavaScript, rather than importing either gated script harness. App references to the gated pet helpers, jungle proposal accessor and trends accessors are test-gated. Evidence: `backend_web.rs:23–186`; `pet.rs:760–786`; `state.rs:717–718,1224–1233`; `champs/trends/mod.rs:29–32`.
- **PASS — Gated-item consumers:** Source searches and surrounding-code inspection found no product caller of the gated build/controller/layout/minimap projections, oracle dispatchers and private helpers, registry projections, convenience setters or other listed test accessors. Internal dependencies are gated together; production equivalents remain available.
- **PASS — Overlay store scope:** Only `jungler_record` and `jungler_take_draws` are gated in `store.rs`; their bodies and signatures are unchanged, and the overlay feature forwards to the core recording methods. Evidence: `companion-overlay/src/store.rs:920–933`; `companion-core/src/overlay/jungler_page.rs:1519–1533`.
- **PASS — Shipped overlay subcommands:** No gated-item dependency was found in the preview runner or selftest. `LiveWrite::command`, which the shipped CLI actually uses, remains ungated. Evidence: `companion-overlay/src/preview.rs:27–36`; `companion-overlay/src/cli.rs:539,548`; `companion-core/src/overlay_cards/loadscreen.rs:40`.
- **PASS — Diff preservation:** Rust-source changes add gates/comments and split imports only; no function body, signature or visibility changes, deletions, test edits or golden changes. Root lockfile changes merely record the two new self dev-dependency edges.

## Not verified

- No builds, tests, formatters, generator execution or runtime smoke checks were run, as instructed. The reported passing checks were accepted.
- Release artifact contents were assessed from manifests and build paths, not by inspecting a rebuilt executable.
- Rust-analyzer was unavailable because its configured toolchain binary could not be resolved; reference auditing used source searches and inspection.
- The existing graph report predates the Rust rewrite, so it was not treated as evidence for current callers.

VERDICT: CHANGES_REQUIRED