# D-bridge — native overlay bridge behind `COMPANION_NATIVE_BRIDGE=1`

## Analysis

What `start` spawns (`crates/companion-backend/src/native_overlay_bridge.rs`;
line numbers are post-change):

- `pub fn start` (:389) spawns exactly one async task on the app runtime
  (`app.runtime().spawn`, :390). No separate OS thread is created.
- The task resolves the current user SID, then creates one named-pipe server
  named `\\.\pipe\LoLCompanion.NativeOverlay.{sid}` (:396) via
  `create_server` (:291): outbound-only (`access_outbound(true)`, :295),
  remote clients rejected (:296), first instance only (:297), one instance
  (:298), user-bound ACL from `companion_ipc::pipe`, output buffer capped at
  `MAX_FRAME_BYTES = 65536` (:23, :299).
- If the SID lookup or `create_server` fails, the task returns silently
  (:392-400); no error reaches the user either way.
- The loop then blocks in `pipe.connect().await` (:403). Once a client
  connects it ticks every `TICK = 250 ms` (:24, :409-412) and writes one
  snapshot frame per tick with a `WRITE_TIMEOUT = 750 ms` (:25, :449).
  Not starting it therefore removes one idle async task, one pipe instance
  and all of that polling — nothing else in the app waits on it.

What else touches the bridge when the server never started — each verified
harmless without a running server, so **no extra guard inside
`native_overlay_bridge.rs` was added**:

- **State is always present and independent of the server thread.**
  `NativeOverlayBridge` is a plain field of the backend parts
  (`inproc.rs:68`, exposed via `backend.rs:56`) holding only an epoch string
  and a `Mutex<MinimapState>` (:131-135). `MinimapState` (:127-130) is two
  `Option`s: the current evidence binding and at most one frame. There is
  no "started" flag and no channel/queue anywhere; the pipe task is only a
  reader of `frame()` (:193). The state is constructed unconditionally in
  `Default` (:135-145), so it exists identically with and without `start`.
- **`record_live` from `host.rs`** (`host.rs:355-377` →
  `native_overlay_bridge.rs:237`): parses the binding out of the live reply
  and calls `record_current`/`record` (:150, :163). It only takes two short
  mutexes (`overlay_control`, then `minimap`), replaces the single
  `Option<EvidenceBinding>` (dropping the frame when the evidence changes),
  and respects the 1200 ms evidence TTL (`EVIDENCE_TTL_MS`, :32). No I/O, no
  `.await` under a lock, no allocation growth: worst case one binding plus
  its session-key string (≤128 chars, enforced in `fresh`, :75 region).
  It returns `Option<EvidenceBinding>`; `None` is already a normal outcome
  (stale/missing evidence) and the caller serializes it into the `live`
  event as `evidenceBinding` (`live_client.rs:274-280`, published at :281)
  or drops it via `.ok()` (`host.rs:371`). No error is surfaced. This path
  must keep running even with the server off — the egui overlay consumes
  the same binding from the `live` event — so it was left untouched.
- **`publish_native_overlay_minimap` from `inproc.rs`** (`inproc.rs:591-600`
  → bridge :266): checks the sender label, resolves the active game rect,
  calls `frame()` (which clears stale state, :193-211) and `publish()`
  (:177). Success stores the one `Option<MinimapFrame>` (markers already
  capped at 32 by `MinimapFrame::valid`, :106-118 region); failure returns
  the pre-existing static German error strings (`evidence_missing` :185 /
  `evidence_obsolete` :188, mapped at the call site). Crucially, publish
  success never depended on a connected client: with the old code the
  server task sat in `connect().await` whenever no DX renderer was attached
  and publishes behaved exactly as they do now. Identical outcomes with and
  without the server — no new error can appear, nothing blocks (brief
  mutexes only), and an unread frame is bounded to the single `Option` and
  cleared by the next evidence change, `frame()` expiry check at publish
  time (:273), or `invalidate`.
- **`invalidate`** (:147-149): resets the mutex contents to default. Called
  from `host.rs:348-352` on live-poll failure/game end
  (`live_client.rs:153`, `live_client.rs:322`) and on overlay master-off
  (`shell_commands.rs:121`). Pure in-memory reset; a no-op in effect when
  the state is already empty, the common case with no server.
- **`lock_recover`** (`lock_ext.rs:16-20`) is used for every lock, so even a
  poisoned mutex recovers instead of panicking — pre-existing behaviour,
  unchanged.

Conclusion: every bridge entry point is safe and bounded with no server
running. The only thing `start` adds is the pipe thread itself. Gating
`start` alone is therefore sufficient; no guard was added inside the bridge.

Style reference for the env read: `COMPANION_OVERLAY` is read in
`crates/companion-app/src/desktop/host.rs:630` as
`std::env::var("COMPANION_OVERLAY").ok().as_deref()` and handed to the pure
`overlay_process_wanted(env: Option<&str>)` in
`crates/companion-app/src/desktop/overlay_child.rs:6`. The new code follows
exactly that shape, except the comparison is exact (`== Some("1")`) per the
ticket, not trimmed/case-insensitive.

## Done

`crates/companion-backend/src/startup.rs` (≈ +26 / −0 lines):

- New pure helper `native_bridge_enabled(value: Option<&str>) -> bool`
  (:89-91): `value == Some("1")`. Doc comment states why: the bridge serves
  only the frozen `native-overlay/` renderer that nothing shipped starts,
  so it is opt-in; the bridge state itself stays usable either way.
- `Task::NativeOverlayBridge` arm in `launch` (:133-144) now reads
  `std::env::var("COMPANION_NATIVE_BRIDGE").ok().as_deref()` (same shape as
  the `COMPANION_OVERLAY` read in the app crate) and calls
  `crate::native_overlay_bridge::start(handle.clone())` only when the pure
  helper returns true. On enable it logs one line with the neighbouring
  `tracing::info!` style and German wording:
  `Native-Overlay-Bridge per COMPANION_NATIVE_BRIDGE gestartet`.
  When disabled it logs nothing. The two statements stay behind
  `#[cfg(windows)]` (the task is only in `plan()` on Windows, :66); the env
  check itself is compiled on every platform so the helper is never dead
  code off Windows.
- Call-site comment (:134-137) updated: opt-in only, why (frozen renderer,
  no shipped consumer), how to enable (`COMPANION_NATIVE_BRIDGE=1`), and
  that only the server thread is skipped.
- `plan()` is unchanged — `Task::NativeOverlayBridge` is still listed on
  Windows (:66), so the contract test pinning the plan needs no change.
  The gate lives in `launch`, next to the other platform tasks.

`crates/companion-backend/src/native_overlay_bridge.rs` (≈ +7 / −0 lines,
module doc only):

- Module doc (:3-9) now states the pipe server is opt-in via
  `COMPANION_NATIVE_BRIDGE=1` because the renderer under `native-overlay/`
  is frozen and nothing shipped starts it, and that `record_live`,
  `publish_native_overlay_minimap` and `invalidate` stay harmless while no
  server listens. Code, IPC command `publish_native_overlay_minimap`, pipe
  format and `native-overlay/` are unchanged.

Nothing else was touched. No guard was added inside the bridge (see
Analysis — none is needed). No symbol was renamed or removed, so no caller
or import became obsolete.

## Deleted tests

None. No test was deleted or weakened: the change removes no behaviour
that any existing test pins (the bridge state API, the pipe server and the
startup `plan()` are all unchanged), and the existing bridge unit tests
construct `NativeOverlayBridge::default()` and call record/publish/frame
directly, so they are unaffected by whether `startup` spawns the server.

## New or changed tests

New, in `crates/companion-backend/src/startup.rs` `tests` module:

- `native_bridge_starts_only_on_exactly_one` (:394-402): covers `None`
  (unset), `Some("")`, `Some("0")`, `Some("1")`, `Some("true")` and
  `Some(" 1 ")` — only the exact `"1"` enables the bridge.

Checked and deliberately unchanged:

- All existing tests in `native_overlay_bridge.rs` (frame caps, evidence
  TTL/off-on invalidation, marker validation, DACL/epoch, pipe exclusivity
  via `create_server` directly, write timeouts) — they never depend on
  `startup`.
- `crates/companion-backend/tests/contract.rs:549-573`
  (`startup_launches_the_neutral_tasks_first_and_the_windows_ones_last`)
  pins `plan()` only, which is unchanged.
- `contract.rs:599` (`started_backend` helper) calls `startup::start` on a
  runtime nobody drives; the bridge is an async spawn, so it never ran
  there before either, and with the env unset it is not even spawned now.
  No test sets `COMPANION_NATIVE_BRIDGE` (searched all crates `src`+`tests`,
  `tests/preview`, `tools` — the variable appears only in the two owned
  files), so no test outcome changes.

## Needs the orchestrator

Docs sentences that should mention the new switch (searched `README.md`,
`docs/`, `native-overlay/README.md`, `native-overlay/build.ps1`,
`.github/workflows/` for `native-overlay`,
`publish_native_overlay_minimap`, `COMPANION_OVERLAY` and the pipe name;
none of these files were edited):

- `README.md:60-62` — the `COMPANION_OVERLAY=off` paragraph ("Allein die
  Umgebungsvariable `COMPANION_OVERLAY=off` unterdrückt den Overlay-Prozess
  (für Tests und Support); der Start protokolliert das."). Add the sibling
  sentence: the native DX11 pipe server starts only with
  `COMPANION_NATIVE_BRIDGE=1` (frozen renderer, nothing shipped consumes
  it); the start logs that one line.
- `README.md:399` — command table row `publish_native_overlay_minimap(frame)`.
  The command and its evidence contract are unchanged, but the row should
  note that the frames only reach the DX11 renderer while
  `COMPANION_NATIVE_BRIDGE=1` runs the pipe server.
- `README.md:525-529` — "der native Renderer ist kein ausgelieferter Pfad".
  Add that the backend pipe server is likewise off by default and enabled
  with `COMPANION_NATIVE_BRIDGE=1`.
- `README.md:617-622` — "Die lokale Pipe liefert echte Karten und Timer
  ausschließlich an die PID des aktuellen League-Spielfensters". Qualify:
  that pipe exists only when `COMPANION_NATIVE_BRIDGE=1` is set.
- `native-overlay/README.md`, section "Datenkanal" (pipe
  `\\.\pipe\LoLCompanion.NativeOverlay.<CurrentUserSID>`, near the end of
  the file): mention the backend creates that server only with
  `COMPANION_NATIVE_BRIDGE=1`. The harness fixture pipes
  (`.Harness.<PID>`, `--fixture`) are created by the harness itself and are
  unaffected — worth one clarifying clause so nobody expects the fixture
  path to need the variable.
- `native-overlay/build.ps1` — searched: it only builds the renderer and
  its tests; no `COMPANION_*` or bridge-start mention. **No change needed**
  (optionally a comment, but not required for correctness).
- `.github/workflows/verify.yml` — searched: no `native-overlay` /
  `publish_native_overlay_minimap` / `COMPANION_NATIVE_BRIDGE` mention
  (the word "native" there is the desktop CDP smoke job). **Nothing to
  update** requested; noting it ran during this ticket is enough.
- `docs/DECISIONS.md` (D-70 area, `docs/adr/0001-rust-rewrite-dioxus-egui.md:35`
  "native-overlay/ bleibt eingefroren") already records the renderer as
  frozen; the orchestrator may add one line that the backend pipe server is
  now opt-in (`COMPANION_NATIVE_BRIDGE=1`) so future tickets do not assume
  an always-on bridge. Historical research files under `docs/research/`
  describe the old Tauri-era start path and should stay as history.
- `CHANGELOG.md` — per repo rules every change gets an entry (what/why,
  gates); that file is outside this ticket's owned paths, so the
  orchestrator should add it when running the gates.

Checks for the orchestrator to run (nothing was compiled here):

- `scripts/gates.sh rust` (fmt --check, clippy -D warnings, tests of both
  workspaces) — in particular that the hand-formatted `launch` arm passes
  `cargo fmt --all -- --check` and that the non-Windows build sees no
  dead-code warning for `native_bridge_enabled`.
- The new unit test `native_bridge_starts_only_on_exactly_one` plus the
  unchanged bridge and contract tests listed above.
- Optional smoke check: start the app once without the variable (no
  `LoLCompanion.NativeOverlay.*` pipe, no log line) and once with
  `COMPANION_NATIVE_BRIDGE=1` (pipe present, one info line).
- `npm run verify` only if the orchestrator's doc edits touch previewed
  surfaces; the code change itself is backend-internal.

## Risks

- **External/manual harness expectation:** anyone (doc instructions,
  personal test setup) who previously connected a DX11 client expecting
  the pipe to exist after a normal app start must now set
  `COMPANION_NATIVE_BRIDGE=1` before launching. That is the decided
  behaviour change; the docs items above cover the in-repo places.
- **Env read once at startup:** the variable is evaluated when
  `Task::NativeOverlayBridge` launches. Setting it afterwards (or in a
  child shell) has no effect until the next app start — same lifetime as
  `COMPANION_OVERLAY`.
- **Exact-match semantics:** `" 1 "`, `"true"`, `"01"` do not enable the
  bridge. Deliberate per ticket (only exactly `1`); the unit test pins it.
  Support implication: a padded value fails silently (no log line when
  off), which is the specified "log nothing when it stays off".
- **No runtime behaviour change for the shipped overlay:** the egui
  overlay's `publish_native_overlay_minimap` invokes and the `live` event's
  `evidenceBinding` keep flowing exactly as before, because recording and
  publishing never depended on the pipe server. The only loss is the
  always-idle DX11 pipe thread, which no shipped consumer reads.
- **Formatting/clippy unverified by design:** the two changed files were
  re-read after editing and the new symbols were searched across the whole
  repo, but no compiler ran. Residual risk is limited to a possible
  rustfmt reflow of the `launch` arm and the usual first-compile surprises;
  the gates above close both.
