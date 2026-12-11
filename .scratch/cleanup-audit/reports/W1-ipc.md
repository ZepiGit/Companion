# W1-ipc report

Scope applied: the orchestrator decision in the ticket ("this crate is the wire
contract; only dead code, test-only gating and visibility are allowed here;
`SetJungleTrackerConfigArgs` stays") was treated as binding. Every item was
searched repo-wide (all six crates in `src` and `tests`, plus `tests/`,
`tools/`, `scripts/`) before any change.

## Done

- BE-ipc-luna:F1 — `crates/companion-ipc/src/protocol/session.rs`: deleted the
  unused `WindowStream::from_receiver` constructor (doc comment + body,
  11 lines removed). Proof of deadness: repo-wide grep found zero callers;
  `WindowStream` itself is still constructed internally (`windows()`,
  session.rs) and used via `next()`, and `EventStream::from_receiver`
  (session.rs:694, used by `companion-overlay/src/backend_pipe.rs:192`) is
  untouched.
- DUP-cross-crate-sol-p4-solnach:F3 (part) — same deletion of
  `WindowStream::from_receiver`.
- DUP-cross-crate-sol-p4:F1 (part) — same deletion of
  `WindowStream::from_receiver`.
- DUP-cross-crate-muse-p4:F5 (part) — same deletion of
  `WindowStream::from_receiver` (the overlay-used `from_receiver` is the
  `EventStream` one, kept).
- DC-ipc-tooling-terra:F1 (part) — same deletion of
  `WindowStream::from_receiver`.
- ARCH-seam-muse-p3:F2 (part) — same deletion of `WindowStream::from_receiver`.
- BE-ipc-muse:F3 (part) — same deletion of `WindowStream::from_receiver`;
  `EventStream::poll_ordered` narrowed from `pub` to `pub(crate)`
  (session.rs:712, 1 line changed). Proof: only caller is the internal
  `next_ordered` (session.rs:707); no external or test caller exists.
- ARCH-seam-muse-p3:F2 (part) — `poll_ordered` narrowed as above (internal
  use only).
- DC-ipc-tooling-muse:F1 (part) — `poll_ordered` narrowed as above.
- BE-ipc-luna:F3 — `crates/companion-ipc/src/payloads/catalog.rs`: narrowed
  `ALLOW_FALLBACK` (line 40) and `FALLBACK_VERSION` (line 55) from `pub` to
  `pub(crate)` (2 lines changed). Proof: only used inside catalog.rs
  (lines 74, 79); no other crate or test references either constant.
- BE-ipc-muse:F4 (part) — same two catalog constants narrowed; see Skipped
  for `pipe_name` / `security_sddl` / `create_with_user_acl`.

Totals: session.rs −11 lines, 1 visibility line changed; catalog.rs
2 visibility lines changed, 0 added.

## Deleted tests

none

## Skipped

- DUP-cross-crate-sol-p4-solnach:F2 — skipped: macro merge of
  CommandName/EventName name mechanics is a DUPLICATE-class refactor, which
  the orchestrator decision excludes for this wire-contract crate; Rule 4
  also forbids touching IPC command/event names. The explicit
  `ALL`/`as_str`/`FromStr`/serde tables stay (pinned by
  `crates/companion-ipc/tests/names.rs`).
- ARCH-seam-muse-p2:F5 — skipped: same reason (macro would replace the
  hand-written tables); excluded by the orchestrator decision for this crate.
- DUP-cross-crate-muse-p4:F4 — skipped: byte-identical trait impls merged via
  macro is a DUPLICATE-class refactor, excluded by the orchestrator decision.
- DUP-overlay-ipc-muse:F3 — skipped: same reason as above.
- DUP-cross-crate-sol-p4-solnach:F3 (rest) — `SetJungleTrackerConfigArgs`
  kept: the orchestrator decision states it stays. The backend migration it
  would need is listed under "Needs another area".
- DUP-cross-crate-sol-p4:F1 (rest) — `SetJungleTrackerConfigArgs` kept
  (explicit decision); `MatchHistoryPayload` (payloads/history.rs:33) and
  `RankHistoryPayload` (payloads/profile.rs:178) kept: they are typed
  vocabulary of the seam crate, and the lead note for this group limits
  payload types in the seam crate to additive changes. Both aliases have
  zero in-repo callers but are public wire-contract names re-exported from
  lib.rs; removing them is not dead-code cleanup under the orchestrator
  decision.
- BE-ipc-luna:F2 — deletion of `SetJungleTrackerConfigArgs` skipped per the
  explicit decision ("stays"); the lead-preferred direction (switch the
  backend to the ipc type) is outside owned paths, see below.
- DUP-cross-crate-muse-p4:F5 (rest) — `SetJungleTrackerConfigArgs` and the
  two payload aliases kept, same reasons as above.
- BE-ipc-muse:F1 — deletion of `SetJungleTrackerConfigArgs` skipped per the
  explicit decision (lead note: removal needs approval).
- DC-ipc-tooling-muse:F1 (rest) — `SetJungleTrackerConfigArgs` and the two
  payload aliases kept, same reasons as above; `EventStream::from_receiver`
  is live (`companion-overlay/src/backend_pipe.rs:192`) and was not touched.
- DUP-cross-crate-sol-p4-solnach:F1 — skipped: merging the six duplicated
  wire types needs edits in companion-backend (outside owned paths), and
  the copies differ (`OverlayControl` in backend `state.rs:33` has
  `Default { enabled: true, revision: 0 }`, the ipc `OverlayControlPayload`
  has no `Default`; backend `StorageChange` storage.rs:235 is private and
  Serialize-only vs the public ipc `AppStorageChangedPayload`), so they are
  not behavior-identical copies that can be merged from this crate alone.
- DUP-cross-crate-muse-p4:F2 — skipped: same cross-crate situation for the
  loading enums; backend versions (`state.rs:101/114/123`) derive only
  `Serialize` plus `Default` (`#[default] Idle`/`Hidden`), ipc versions
  derive `Serialize + Deserialize` with no `Default`. Not identical; merge
  belongs to the backend ticket, see below.
- BE-ipc-muse:F4 (rest) — `pipe::pipe_name`, `pipe::security_sddl` and
  `pipe::create_with_user_acl` stay `pub`: verified live external uses —
  `create_with_user_acl` and `security_sddl` are used in production by
  `companion-backend/src/native_overlay_bridge.rs` (lines 7, 293, 455,
  585, 588); `pipe_name` is used by the integration test
  `crates/companion-ipc/tests/pipe_windows.rs:225` (see test-support
  section).
- ARCH-seam-sol-p3:F2 — skipped: replacing the hand-written
  `NextEvent`/`NextWindow` futures (session.rs:998-1042) with `poll_fn` is
  a DUPLICATE/simplification refactor, excluded for this crate by the
  orchestrator decision. Both adapters are live (`serve_inner`).
- ARCH-seam-sol-p3:F4 — skipped: merging `Queued` (session.rs:87) and
  `Ordered` (session.rs:679) changes the public API of the seam crate
  (`Ordered` is matched by `companion-overlay/src/cli.rs:1001` and by ipc
  integration tests; `Queued` is re-exported in protocol/mod.rs:17) and is
  excluded by the orchestrator decision.
- DUP-overlay-ipc-muse:F4 — skipped: deduplicating the
  EventStream/WindowStream terminal and `from_receiver` logic is a
  DUPLICATE-class refactor, excluded here. Only the dead
  `WindowStream::from_receiver` was removed; `EventStream::from_receiver`
  is live in the overlay.
- DUP-cross-crate-muse-p4:F3 — skipped: `NextEvent`/`NextWindow` ->
  `poll_fn` and the duplicated stream-terminal logic are DUPLICATE-class
  refactors excluded by the orchestrator decision (terminal logic is
  otherwise live in both streams).
- DC-ipc-tooling-terra:F1 (rest, `ServerSession::serve`) — gating to
  `#[cfg(test)]` skipped: `serve` is used by integration tests in two
  crates (see test-support section), so cfg(test) gating would break them.

## Needs another area

- DUP-cross-crate-sol-p4-solnach:F1 and DUP-cross-crate-muse-p4:F2 —
  companion-backend owns the duplicate definitions. Exact edits there:
  - `crates/companion-backend/src/state.rs:33` `OverlayControl` (with its
    `Default { enabled: true, revision: 0 }` at lines 39-46),
    `:101` `LoadingLifecycle`, `:114` `LoadingPresentation`,
    `:123` `LoadingReason`: delete the definitions and re-export the ipc
    types (`companion_ipc::OverlayControlPayload`,
    `companion_ipc::LoadingLifecycle`, `LoadingPresentation`,
    `LoadingReason`) under the existing names; the ipc types must gain the
    backend's `Default` semantics first (ipc `OverlayControlPayload` has
    no `Default`; loading enums need `#[default] Idle`/`Hidden`).
  - `crates/companion-backend/src/jungle_route.rs:44` `JungleRouteSide`:
    replace with `companion_ipc::JungleRouteSide`; its inherent `key()`
    method (line 51) cannot stay as an inherent impl in the backend crate
    (orphan rule), so it must become a free function in jungle_route.rs or
    move into the ipc type.
  - `crates/companion-backend/src/storage.rs:235` `StorageChange`
    (private, Serialize-only): build `companion_ipc::AppStorageChangedPayload`
    in `set_and_publish`/`remove_and_publish` instead and delete the local
    struct.
- BE-ipc-luna:F2 (and the SetJungleTrackerConfigArgs parts of
  DUP-cross-crate-sol-p4-solnach:F3, DUP-cross-crate-sol-p4:F1,
  DUP-cross-crate-muse-p4:F5, BE-ipc-muse:F1) —
  `crates/companion-backend/src/command_args.rs:195` defines
  `JungleConfigArgs { config: jungle_tracker::Config }` (used at
  command_args.rs:379), while the ipc type
  `SetJungleTrackerConfigArgs { config: serde_json::Value }` is untyped.
  Exact edit if the migration is wanted: replace the `args!(JungleConfigArgs
  ...)` definition and `Call::SetJungleTrackerConfig(JungleConfigArgs)` with
  `companion_ipc::SetJungleTrackerConfigArgs`, and deserialize the `Value`
  into `jungle_tracker::Config` at the dispatch site
  (`crates/companion-backend/src/inproc.rs:389`). The app side needs no
  change: `crates/companion-app/src/desktop/host.rs:894` only allowlists the
  command name and forwards the args `Value`. Not done here: outside owned
  paths, the shapes differ (typed `Config` vs `Value`), and the ticket
  decision keeps the ipc type as-is.

## Needs test-support feature

- DC-ipc-tooling-terra:F1 — `ServerSession::serve`
  (crates/companion-ipc/src/protocol/session.rs:857) is used only by tests,
  but by integration tests in other crates: `crates/companion-ipc/tests/protocol.rs`
  (lines 545, 591, 657, 1205, 1251), `crates/companion-ipc/tests/pipe_windows.rs:96`,
  and `crates/companion-overlay/tests/bridge_frame.rs:191`. Product code
  uses `serve_with_windows` only. `#[cfg(test)]` gating would break those
  integration tests; narrowing it needs a test-support feature on
  companion-ipc that exposes `serve` without cfg(test).
- BE-ipc-muse:F4 — `companion_ipc::pipe::pipe_name` is used by the
  integration test `crates/companion-ipc/tests/pipe_windows.rs:225`; it
  cannot be narrowed to `pub(crate)` without a test-support feature.

## Checks for the orchestrator

- `cargo test -p companion-ipc` — most likely to show a problem: the
  `protocol` integration tests (window stream via `windows()` must still
  work after deleting `WindowStream::from_receiver`), `pipe_windows`
  (pipe_name unchanged), `catalog_status` (catalog consts), and `names`
  (untouched, sanity check).
- `cargo clippy -p companion-ipc --all-targets -- -D warnings` — watch for
  unused-import/dead-code fallout from the deletion (the `watch` import is
  still used by `EventStream::from_receiver`) and for the `pub(crate)`
  `poll_ordered` still being used internally.
- `cargo test -p companion-overlay` — `backend_pipe.rs` uses
  `EventStream::from_receiver` and `Ordered` from this crate; both are
  unchanged, but this is the main cross-crate consumer.
- `scripts/gates.sh rust` as the final gate (both workspaces).
- LSP diagnostics were requested on the two edited files but rust-analyzer
  failed to start in this environment ("all language servers failed");
  verification was by repo-wide grep instead: `WindowStream::from_receiver`
  now has zero occurrences, `poll_ordered` occurs only at its definition
  and its single internal caller, and the two catalog constants occur only
  inside catalog.rs.
