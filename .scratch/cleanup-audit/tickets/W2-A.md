# Ticket W2-A: one home for the JavaScript-semantics helpers in companion-core

## Owned paths
- `crates/companion-core/src/**` (not `crates/companion-core/tests/**`, not `Cargo.toml`)

## Context
LoL Companion is a Windows-only Rust desktop app (Dioxus main window, egui overlay process). Repo root is the current working
directory. Crates: `companion-core` (pure logic), `companion-backend` (LCU, live client, providers, SQLite), `companion-app`
(Dioxus app, OWN cargo workspace, depends on core, ipc, backend, overlay, win), `companion-overlay` (egui overlay, depends on core, ipc),
`companion-ipc` (wire contract), `companion-win` (Win32 layer, depends on backend, ipc). The same app crate also builds for wasm
(`#[cfg(target_arch = "wasm32")]`) for the preview/Playwright suite. `#[cfg(windows)]` code is live product code.

You implement findings of a read-only cleanup audit that the audit lead verified against the code at commit `5d12682`.
Three commits landed since, so line numbers may have shifted and locations are often truncated ("…"): locate every item by its
symbol names. The items below are grouped by file. The same issue is often reported by several auditors; treat those as one item.


## Background
`companion-core` was ported from JavaScript view-models. Small helpers that reproduce JS semantics were copied into many modules:
JS truthiness of a JSON value (`truthy`, `js_truthy`, variants taking `&Value` or `Option<&Value>`), `Number(value)` coercion
(`number`, `js_number`), `String(value)` (`js_string`), and the ECMAScript whitespace set with `trim` (`is_js_space`,
`is_js_whitespace`, `js_trim`). Find all of them with
`rg -n "fn (js_)?truthy|fn js_number|fn number\(|fn js_string|fn is_js_space|fn is_js_whitespace|fn js_trim" crates/companion-core/src`.
The audit confirmed the duplication and warned that some copies differ in edge cases (NaN handling in truthiness, string parsing,
bool/array handling and the fallback in number coercion, the number fallback in `js_string`). Golden tests under
`crates/companion-core/tests` replay recorded JS results, so a merged helper that changes any edge case will be caught there,
but you cannot run them: be exact.

## Change
1. Create `crates/companion-core/src/js_value.rs` (declare it in `lib.rs` as a private or `pub(crate)` module, following how
   `lib.rs` declares its other internal modules) as the single home for these helpers. An existing central copy
   (`rec_model/js.rs`, `builds_model::truthy`, `overlay::timeline::js_truthy`, `context::is_js_whitespace`,
   `profile_overview::js_trim`) may simply move there.
2. For each helper family, read EVERY copy and group the copies by exact behavior. Two copies belong to one group only if they
   return the same result for every input: `null`, `true`/`false`, `0`, `-0.0`, `NaN` (cannot occur in `serde_json::Value`, but
   can in `f64` parameters), integers beyond 2^53, `""`, `" "`, `"0"`, `"abc"`, `" 12 "`, `"0x10"`, `"1e3"`, `"Infinity"`, `[]`,
   `[1]`, `{}`, missing value (`None`). Signature adapters are fine: an `Option<&Value>` variant may call the `&Value` one if
   `None` maps to exactly what the old copy returned.
3. Replace every copy of a group by the one function in `js_value.rs` (keep call sites otherwise unchanged; `pub` items that other
   crates or tests use keep their old path as a re-export, e.g. `pub use crate::js_value::js_trim;` where a `pub fn js_trim` existed:
   check `crates/companion-app`, `crates/companion-overlay`, `crates/companion-backend` and all `tests/` directories for users).
4. A copy whose behavior differs from the others stays where it is. Add a one-line English comment above it naming the difference
   (for example "unlike js_value::truthy, treats a numeric string as …"), so the next reader does not merge it blindly.
5. Do NOT touch any `js_round`/`Math.round` variant, `js_number_string`, or helpers that format numbers
   (`fn js_number(value: f64) -> String/Value`): they are a different family.
6. Add unit tests in `js_value.rs`: one table test per function over the inputs listed in step 2 with the expected results
   written out (derive the expectations from the function body and from JS semantics; where the port deliberately deviates from
   JS, the function body wins and the test comment says so).

## Rules
Only the owned paths. No behavior change for any caller. No new dependencies. English comments that explain why; no ticket ids in
code. No builds, tests, linters, formatters or writing git commands; do your own searches; do not spawn other agents. After every
replacement search again for the old function name to make sure no caller and no stale import is left.

## Report
Write `.scratch/cleanup-audit/reports/W2-A.md` and repeat a short summary as your final answer: per helper family the groups you
found (which copies, where), which were merged, which stayed and why (the exact input on which they differ), lines removed/added,
and the tests the orchestrator should run.
