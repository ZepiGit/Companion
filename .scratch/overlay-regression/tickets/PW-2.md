# PW-2 — Fix the four Skills/Wards observations from PW-1

Implementer: GPT 6.1 Sol (high). Reviewer afterwards: Claude Opus 5.5 (high).
Background: `.scratch/overlay-regression/reports/PW-1.md` (read it fully: data chain, file:line
pointers). Michel asked to fix all four observations. None is a rewrite regression; they are
product defects that also existed in the old JS overlay.

## Repo
`C:\Users\miche\Desktop\Companion - Kopie` (LoL Companion, Rust; Windows 11, Git Bash). Read
`CLAUDE.md` first (seam rules, read-only towards the game, i18n en/de/es/ko, English comments that
explain why, no `unwrap()` outside deliberate init, stable persistence keys).
Git Bash: `cargo +stable-x86_64-pc-windows-gnu …` for check/clippy/test, `cargo fmt` with default.

## Fixes

### 1. Next skill must not depend on how many points were "spent" (Karma, Jayce, Elise, Nidalee, …)
Today the model takes `order[sum(abilityLevel))]` (`crates/companion-core/src/overlay/skills.rs`,
see PW-1 for lines). Champions whose R already has rank 1 at level 1 (and whose R ranks up on its
own) make the sum run ahead of the order, so "Next" is one or more steps too far.
Design (mechanics-agnostic, do not hard-code champion lists or level tables): walk the stored
order and keep a running count per key; the next skill is the first entry whose running count
exceeds the live `abilityLevel` of that key. When every entry is satisfied → "maxed" as today.
Consequences to keep and test:
- Normal champion following the order: same result as today at every level 1..18.
- Free/auto R ranks (R=1 at level 1, R jumps without being in the order): "Next" stays on the
  correct Q/W/E entry.
- A player who deviated from the order: "Next" names the earliest still-missing entry of the
  order (document this in the comment; it is intended).
- Keep the existing "maxed"/hidden semantics and every other field of the view model unchanged.

### 2. Ward portrait for champions whose Live Client spelling differs (Fiddlesticks)
The ward panel only matches an exact slug; Live Client can report `FiddleSticks` while Data Dragon
uses `Fiddlesticks`. Match the champion-table lookup case-insensitively (ASCII), in the one place
the lookup happens; check whether the Skills lookup uses the same helper and fix it there too if so.
Test with `FiddleSticks` → `Fiddlesticks`.

### 3. Ward panel must not show where control wards cannot be bought (ARAM, Mayhem, Arena …)
Show the ward panel only on Summoner's Rift. Use the existing game context (the `live` payload
already carries `mapId`/`gameMode`/`queueId`; `companion_core::context::mode_with_map` /
`normalize` decides RIFT — reuse it, do not add a second rule; the queue-less Practice Tool on
map 11 counts as Rift there already). Unknown context → hidden. Tests: ranked Rift shown, ARAM
(map 12) hidden, Practice Tool map 11 shown, unknown hidden.

### 4. Skills stays hidden after a failed champion-table load
The overlay loads the champion table only on a `locale` event (`crates/companion-overlay/src/cli.rs`
/ `catalog.rs`, see PW-1). If `get_static_meta` fails, nothing retries until the next locale event
or restart. Add a bounded retry: while the table is missing and a game is live, retry with
backoff (e.g. 5 s, 15 s, 60 s, then every 60 s; never more than one request in flight; stop when
loaded; reset on a new locale). Log each failure once per attempt with `tracing::warn!`. Test the
retry policy as a pure function/state machine (no sleeping tests).

## Constraints
- Files: `crates/companion-core/src/overlay/{skills.rs,wards.rs}` (+ their tests),
  `crates/companion-overlay/src/{cli.rs,catalog.rs,store.rs}` and panel files only as needed,
  `crates/companion-overlay/tests/panel_skills.rs`, `panel_wards.rs`. Anything else: explain why in
  the final answer.
- No new dependencies, no new persistence keys, no i18n changes unless a new visible text is truly
  needed (then all four languages).
- Snapshot PNGs: only regenerate the ones whose change you intend (`UPDATE_SNAPSHOTS=1`, Windows,
  `--test-threads=1`), then two stable reruns without it. Look at changed PNGs.
- Do NOT commit, do NOT touch `CHANGELOG.md`; no app or League launch; no full `npm run verify`.
- Build politely: `-j 6`, scoped tests of touched crates/tests only.
- No subagents except `m4` as read-only scout.

## Acceptance
- Every fix has a test that fails before it (state which and how you proved red → green).
- `cargo fmt --all -- --check`, clippy `-D warnings` for `companion-core` and `companion-overlay`,
  `cargo test -p companion-core` (skills/wards tests), `-p companion-overlay --test panel_skills
  --test panel_wards -- --test-threads=1` green.
- Report `.scratch/overlay-regression/reports/PW-2.md`: per fix what changed (path:line), tests,
  result lines. Final answer ≤20 lines.
