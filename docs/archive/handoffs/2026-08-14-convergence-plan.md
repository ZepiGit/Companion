# LoLCompanion - gated multi-agent convergence plan

Prepared: 2026-08-02 05:56 UTC  
Purpose: converge the independently committed work into one demonstrably stable, improved LoLCompanion version. This is an operational plan only. It authorizes neither an early merge nor a release.

## Non-negotiable rules

1. **No branch is merged merely because it has a commit.** A task becomes merge-candidate only after its implementation and task-specific handoff are committed, its claimed tests are reproducible, and its known limitations are explicit.
2. **Research is an input, not a forced implementation commitment.** The three Last30Days user-feedback reports are retained and merged as documentation when their authors finish. They are deliberately excluded from Claude content rework and do not block the code convergence gate.
3. **One integrator and one integration branch.** Resolve conflicts in a fresh integration worktree/branch based on current `main`, not in an agent's feature worktree. No parallel cherry-picking into `main`.
4. **ClaudeAPI is the evidence gate, not an automatic merger.** It audits implementation/design/integration handoffs, selects genuinely applicable review skills, records PASS/FLAG/BLOCK decisions, and creates scoped follow-up tasks. A separate active integrator performs the approved merges.
5. **The release boundary is a new packaged Tauri process.** A reload or static page result is insufficient for final acceptance. Validate a fresh desktop process, the embedded WebView, and the relevant Riot/LCU state boundaries where available.

## Evidence-based current inventory

### Implementation branches already carrying a feature plus handoff

| Area | Branch / commits | Current convergence state | Main collision risk |
|---|---|---|---|
| Compare page + live lane detection | `agent/claude-b`: `f5dd012`, `d8bd368` | Candidate after ClaudeAPI audit | `ui/index.html`, `ui/style.css`, `ui/tests/` |
| Tier-list controls + ARAM Mayhem champion augments | `agent/kimi`: `9b613c5`, `5efe497` | Candidate after source/test audit | UI core files, `recommendations.rs`, `main.rs` |
| UI polish / live match / search styles | `agent/codex-luna`: `23b2dee`, `775af54` | Candidate after handoff test check | `ui/main.js`, `ui/index.html`, `ui/style.css`, shared tests |
| Settings IA, item hotkeys, 9:16 window constraints | `agent/codex-b`: `695846c`, `93b0d0f`, `3a57398` | Candidate after final feature completion confirmation | UI core files and Tauri/Rust settings/window files |
| Local recent accounts | `agent/codex-terra-multi`: `40bd273`, `a2051a9` | Candidate after integration test | `ui/main.js`, `ui/style.css`, profile/LCU Rust files |
| Settings / overlay preview assets | `antigravity`: `7665715`, `a10b95c` | Candidate after asset and CSP review | `ui/previews/`, references from UI |
| Customize edit-mode repair | `agent/claude-worker`: `ca37180` | Held for ClaudeAPI retrospective review | `ui/main.js`, `ui/style.css` |

### Work that must finish before a version-wide convergence decision

| Work | Owner | Required proof before it enters integration |
|---|---|---|
| Champion Trends | Codex Sol | Complete feature + handoff, resilient OP.GG fallback/error state, cache behavior, dark-theme chart/manual checks, JS + GNU Rust checks; ClaudeAPI data/UX audit |
| Last-24-hours storage/LCU/live-client review | unassigned | Reproduce or rule out the SQLite startup race and live polling regressions in a fresh process; no fabricated zero/missing values |
| Game watcher/loadscreen review | unassigned | Exercise phase transitions and timing behavior, not only unit imports/CI compile fixes |
| Compare/rank-history legacy regression review | unassigned | Confirm TDZ, dropdown population and Chart lifecycle do not regress after the new Compare merge |
| Full baseline test run | unassigned verifier | Run exact CI-equivalent JS/Rust checks on the prospective integration branch and preserve failing-output summary without secrets |

### Documentation-only deliverables

| Deliverable | Treatment |
|---|---|
| Last30Days lane A - community/Reddit (Kimi) | Merge as attributed research after author handoff; no Claude content rework |
| Last30Days lane B - product feedback (Antigravity, `0449eab`) | Merge as attributed research after basic file/commit sanity check; no Claude content rework |
| Last30Days lane C - GitHub/forums (`ac5b3d4`) | Merge as attributed research after basic file/commit sanity check; no Claude content rework |
| README/CHANGELOG refresh | Perform only after the final feature set is known; it must describe the integrated version, not branch-local claims |

## Preparation work that can happen now

### 1. Freeze and inventory, without blocking active work

- Record each candidate branch's base commit, feature commits, handoff commit, changed-file list, and test claims in an integration ledger.
- Require each still-active worker to finish on its own branch, run `git diff --check`, and leave no uncommitted product changes in its worktree.
- Do not delete branches, reset worktrees, or fold temporary research files into product commits.
- Mark task-board rows `done` only after the branch and its handoff exist; mark `merge-candidate` only after the ClaudeAPI evidence gate passes.

### 2. Build the conflict map before any cherry-pick

Create an exact file-overlap matrix for all merge candidates. High-risk shared files must have a single designated integration owner for conflict resolution:

| Shared surface | Candidate contributors | Required resolution rule |
|---|---|---|
| `ui/main.js`, `ui/index.html`, `ui/style.css` | Compare, Luna polish, Kimi tier/Mayhem, Sol settings/Trends, multi-account, edit-mode repair | Integrate one feature at a time; run JS syntax/tests after every resolved conflict; preserve all acceptance criteria, never resolve by choosing an entire side wholesale |
| `ui/tests/feature-regressions.test.mjs` and other UI tests | Nearly all UI branches | Keep every non-duplicative regression test; rename helpers if needed; verify the test tests real post-merge behavior |
| `src-tauri/src/main.rs` | Kimi Mayhem, Sol settings/Trends | Reconcile every Tauri command/module registration; compile Rust immediately after each conflict resolution |
| `src-tauri/src/recommendations.rs` | Kimi Mayhem, Trends | Preserve data-source boundaries, cache TTL/error behavior and no-secret policy; add focused Rust tests for both flows |
| `ui/previews/` and CSP/image loading | Antigravity assets, UI consumers | Verify local asset paths and production CSP; do not introduce external image hosts unless explicitly required |

### 3. Prepare a clean integration environment

When the finish gate is reached, the designated integrator creates:

```text
integration/2026-08-companion-convergence
  base: current origin/main after fetch and divergence check
  worktree: separate from all feature-agent worktrees
```

Before the first cherry-pick, capture:

- `git status --short --branch` (must be clean);
- `git fetch --prune` plus `git log --left-right --cherry-pick origin/main...HEAD`;
- baseline `npm ci`, `npm test`, `cargo check`, `cargo clippy -- -D warnings`, `cargo test`;
- current Tauri config and CSP snapshot; and
- a list of user-visible routes/views to smoke-test.

An initial red baseline is a blocker to broad feature integration: create a bounded repair task first so new regressions are attributable.

## Proposed convergence sequence

The exact ordering is finalized only after the overlap matrix and audits. The intended low-risk-to-high-conflict sequence is:

1. Documentation/research-only commits and preview assets, after file-path/licence review.
2. The reviewed customize edit-mode repair (`ca37180`) so later UI merges start from the corrected behavior.
3. Compare rebuild (`f5dd012`) and its handoff, followed by its focused tests.
4. Tier-list/Mayhem and UI-polish branches, resolving their shared markup/style/test changes one at a time.
5. Settings/hotkeys/window constraints and multi-account profile changes, with Rust compile/test after each merge.
6. Champion Trends last among feature slices because it touches core UI, command registration, shared chart styles and third-party data behavior.
7. README/CHANGELOG update generated from the actual integrated behavior, not planned work.
8. One dedicated integration-fix commit only if a cross-branch defect is found; it must reference the affected candidates and have its own handoff.

Every numbered slice stops for a focused test gate. If a gate fails, stop integrating further slices, open a scoped fix task, and retain the reproducible failure evidence.

## Completion gates

### A. Per-agent completion gate

- Feature/research/design output is committed to the correct branch.
- Task-specific handoff contains scope, changed files, exact verification, limitations, conflict map, and reviewer checklist.
- `git diff --check` is clean.
- Claimed tests are either rerunnable or candidly marked skipped with the reason.
- No credentials, personal account data, raw logs, or generated Graphify cache are committed.

### B. ClaudeAPI connection audit gate

For each implementation/design/integration candidate, ClaudeAPI must:

1. Inspect the exact commit range and compare it to the handoff.
2. Choose relevant installed skills, such as code review, UI/accessibility review, regression testing, or documentation verification. It records which were used and the result; it does not use unrelated skills ceremonially.
3. Verify the test claims where practical, identify unverified/manual-only boundaries, and classify the candidate `PASS`, `FLAG`, or `BLOCK`.
4. Turn every material `FLAG`/`BLOCK` into a specifically owned task-board row before integration proceeds.
5. Commit a review handoff. This is not required for the three standalone user-feedback research reports unless the user later requests it.

### C. Integrated technical gate

Run the CI-equivalent commands on the final integration branch:

```powershell
npm ci
npm test
Push-Location src-tauri
cargo check
cargo clippy -- -D warnings
cargo test
Pop-Location
git diff --check
```

On this Windows host, use the installed GNU Rust toolchain when the MSVC linker is unavailable, and report that environment distinction rather than misrepresenting it as a product failure.

Then run focused test additions for the risky integrations:

- UI state: Compare auto-selection, all-champion search, Tier/Mayhem icon controls, live-match hidden state, account remember/forget, hotkey reassignment, fixed 9:16 resize bounds, and Trends loading/error/empty state.
- Rust/Tauri boundary: command registration, migrations/storage initialization, LCU/live-client unavailable state, Mayhem/Trends upstream-provider failures, and no network data fabricated as `0`.
- Visual/a11y: keyboard focus order, visible focus state, labels/tooltips for icon-only controls, contrast, no clipped summoner-spell text, narrow portrait-size layout, overlay preview assets and dark-theme search bars.

### D. Fresh-process acceptance gate

Build the prospective release and test a newly launched desktop process, not a reload:

- Main window opens at the intended portrait orientation and honors its resize policy.
- Existing local data survives; multi-account recent list works without switching the Riot account.
- No live match means no empty `LIVE MATCH` placeholders.
- In an available League/LCU session, verify graceful behavior for no client, lobby/champ select, and live game. Do not claim a live-game test when no client is available.
- Confirm all image and data endpoints required by the merged build conform to the production CSP.
- Repeat basic smoke tests against the packaged/WebView build, not just the dev page.

### E. Release and post-merge gate

- Integrator opens/updates the merge request or merges only after all above gates are green and there is no unresolved `BLOCK`.
- Confirm the remote CI run for the exact `main` SHA passes.
- Create the release build only from that verified SHA.
- Preserve a short release handoff: included commit list, validation evidence, known non-goals, rollback target, and any deferred tasks.

## High-value work still worth adding for a near-perfect result

1. **Fresh-process SQLite/LCU stability verification** - highest risk because prior evidence shows a startup ordering race can appear only outside a reload.
2. **End-to-end visual QA at the real portrait resolution** - verify the new fixed aspect-ratio experience in the packaged WebView, including text clipping and all icon-only controls.
3. **Provider resilience contract** - all OP.GG/Blitz/unofficial-source features should display a clear stale/unavailable state, never crash the app or invent stats.
4. **Regression triage of the last 24 hours** - finish the explicitly open storage/live-client, loadscreen/game-watcher, and Compare/rank-history reviews before calling the version stable.
5. **One release candidate session** - an integration branch is not enough; run one clean build/install/start/smoke cycle on the intended machine and retain only reproducible observations.
6. **Documentation consolidation at the end** - update README/CHANGELOG and a concise user-facing feature list only after the release candidate passes, using the research reports as future-roadmap input rather than promises.

## Definition of a common successful close

The agents may be declared jointly complete only when every active implementation task is either:

- integrated and verified on the same candidate SHA; or
- explicitly deferred with a reason, owner, and no false claim in documentation.

At that point, the result is one clean integration/release branch, a passing remote CI run, a fresh-process desktop acceptance record, ClaudeAPI's committed connection audit, merged agent handoffs, a current README/CHANGELOG, and an explicit rollback point. Until then, the task board remains the source of truth and no work is silently treated as finished.
