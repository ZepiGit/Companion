# SB-1 — Detect League's Tab scoreboard and publish its geometry

## Why
Michel wants the item value difference ("Item-Diff") to sit INSIDE League's own Tab scoreboard (values next to
each player row, team totals attached to the scoreboard), not as a separate overlay panel. The overlay can only
draw on top of the game, so it needs the scoreboard's exact pixel geometry, which depends on resolution and
League's HUD scale. This ticket delivers that geometry. Rendering is a separate ticket (SB-2) that consumes the
event defined here.

## Repo rules
Repo `C:\Users\miche\Desktop\Companion - Kopie`. Read `CLAUDE.md` first (crate map; read-only boundary: only
pixels of the game window via Windows.Graphics.Capture — accepted, see D-55 — plus local APIs; no memory reads, no
input). English comments explaining why; `Result<_, String>` errors; no `unwrap()` outside deliberate `expect`.
New event: name in `crates/companion-ipc/src/events.rs` (additive), handler/emit in backend, row in the events
table of `README.md` (`crates/companion-ipc/tests/names.rs` checks README against the enum — keep it green).
`png` is already in the workspace lockfile; adding it as a dev-dependency of `companion-core` is allowed.
Run ONLY these scoped checks when you are done (toolchain selector mandatory in this Git-Bash shell):
`cargo +stable-x86_64-pc-windows-gnu test -p companion-core --test scoreboard` and
`cargo +stable-x86_64-pc-windows-gnu check -p companion-backend -p companion-ipc --all-targets` and
`cargo +stable-x86_64-pc-windows-gnu test -p companion-ipc --test names`.
No formatter runs, no other gates, no app launch (a League game is running on this PC), no commits.

## Measured truth (fixture `crates/companion-core/tests/fixtures/scoreboard/scoreboard-2560x1440-hud055.png`,
2560x1440, League HUD `GlobalScale=0.55`, borderless; no Companion overlay in the image)
- Panel gold border: top line y 314-317 spanning the panel; left border x 508-509, right border x 2047-2048.
- Header row (tower/dragon/kill counts, "13 vs 16" at centre) between the top border and a gold separator line at
  y 406-409 (the separator has a small chevron at the centre).
- Five player-row pairs: boundaries at y ≈ 413, 515, 615, 716, 817, 918 (±3); each row ≈ 101 px tall.
  Left half = one team (blue), right half = the other team (red); row i left and row i right are lane opponents.
- Centre seam (vertical divider between the halves): x 1277-1279.
- Bottom border ends ≈ y 921-930. Below it is game world.
- Second fixture `no-scoreboard-2560x1440.png`: same game, scoreboard closed → detection must return `None`.
Look at both images yourself before designing the detector.

## Target / Change
1. NEW `crates/companion-core/src/scoreboard.rs` (register in `lib.rs`), pure, no I/O:
   ```rust
   pub struct RectPx { pub x: i32, pub y: i32, pub width: u32, pub height: u32 }   // reuse an existing equivalent type if companion-core has one
   pub struct RowBand { pub y: i32, pub height: u32 }
   pub struct ScoreboardGeometry {
       pub client_width: u32, pub client_height: u32,
       pub panel: RectPx,            // outer gold border
       pub header_separator_y: i32,  // gold line under the header row
       pub seam_x: i32,              // centre divider
       pub rows: [RowBand; 5],
   }
   pub fn detect(bgra: &[u8], width: u32, height: u32, stride: usize) -> Option<ScoreboardGeometry>
   ```
   Must work for other resolutions/HUD scales, so derive everything from image features, never from the numbers
   above: e.g. find the long gold horizontal border run centred on the image's horizontal centre, the two vertical
   gold borders below it, the header separator (first long bright line below the top border inside the panel), the
   bottom of the panel, the seam near the panel centre; rows = 5 equal bands between separator and bottom
   (validate: band height sane relative to panel width). Return `None` unless every feature is found consistently
   (no guessing — DECISIONS D-04). Keep it O(width*height) with early exits; it runs once per Tab press at most.
   Derive the JSON form with serde (camelCase): `{ "clientWidth", "clientHeight", "panel":{x,y,width,height},
   "headerSeparatorY", "seamX", "rows":[{y,height}×5] }`.
2. NEW `crates/companion-core/tests/scoreboard.rs`: decode both fixture PNGs (dev-dep `png`), convert RGBA→BGRA, assert
   the detected geometry matches the measured truth within ±3 px, and `None` for the closed-scoreboard image;
   add a test that a 1920x1080 downscale of the scoreboard fixture (nearest/area resample in the test) still detects
   proportionally scaled geometry (±4 px) — proves it is not hard-coded.
3. Backend probe, NEW `crates/companion-backend/src/scoreboard_probe.rs` (Windows capture parts `#[cfg(windows)]`):
   - Trigger: the item-diff hold key goes down (`hold_keys` key edges already exist; the item diff's hold key comes
     from the overlay hold prefs `overlayHold_v1`, entry for `itemdiff`, default `Tab` — read how `hold_keys.rs` /
     `set_monitored_keys` get their key list and make sure that key is monitored while in game) while in game,
     overlays allowed (master switch) and `itemdiff_v1` on.
   - On trigger: if a geometry is cached for the current League client size, emit it again immediately (the overlay
     may have restarted). Otherwise wait ~150 ms (scoreboard open animation), take ONE frame of the League game
     window through the existing capture code in `augment_capture.rs` (`CaptureDevice` / `Capture::start_with`;
     whole client area, one frame, then drop the session), run `companion_core::scoreboard::detect`, cache by client
     size and emit on success. At most one attempt per key press; on failure log once (German wording like the
     neighbouring `Jungle-Aufnahme…` lines, e.g. `Scoreboard-Erkennung fehlgeschlagen grund=…`) and try again on the
     next press. Never on a hot path, never per tick, no thread kept alive between presses. Clear the cache when the
     game ends (same place jungle state is reset on game end).
   - Wire it where the other in-game services start (follow how `jungle_tracker` is spawned).
4. Event: add `EventName::ScoreboardGeometry` with wire name `scoreboard-geometry` (payload = the JSON above plus
   `"gameClientRectPx":{x,y,width,height}` in screen pixels, same convention as the jungle tracker's
   `geometry.gameClientRectPx`), README events table row, emit through the normal event bus so the overlay pipe
   forwards it (check that the overlay process subscribes to all events or add it to whatever list decides what the
   pipe forwards).

## Acceptance
- `detect` passes the three fixture tests; the backend/ipc crates check clean; `names` test green.
- No capture runs unless the hold key is pressed in game with item diff on; one frame per press at most.
- Final answer: changed files (one line each), the exact event payload with an example, where the trigger lives,
  and the test output lines.
