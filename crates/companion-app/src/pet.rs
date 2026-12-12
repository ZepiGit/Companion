//! The scuttler. It measures mounted obstacles into the occupancy grid, moves
//! the sprite and the click targets by `transform`, and writes a value only
//! when it changed. A running match hides it and never reads a rectangle.

use std::cell::Cell;
use std::rc::Rc;

use dioxus::prelude::*;

use companion_core::pet::{self, Rect};
use companion_core::prefs::keys as PrefKeys;

use crate::i18n_ctx;
use crate::state::AppState;

/// What one frame paints. Compared with the previous frame so a quiet clock
/// writes nothing: the pose key and its `box-shadow` travel with the three
/// transforms, because a walk frame changes the drawing as well as the place.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The pose key the pixel body is drawn from (`ui/pet.js:112`).
    pub key: &'static str,
    /// The `box-shadow` list of `key`, built only when the pose changes.
    pub pixels: String,
    pub sprite: String,
    pub touch: String,
    pub grass: String,
}

/// One rectangle the page reported. `pet` marks the pet's own full-window
/// layers: they are never content, and the coverage rule below drops only
/// those. A card that starts at the origin is content and stays in the grid.
#[derive(Clone, Copy)]
pub struct Obstacle {
    pub rect: Rect,
    pub pet: bool,
}

/// What one measure pass reports: the client box of `#pet-layer`, which is
/// the window the sprite can stand in, and the rectangles on it. The page
/// clips every rectangle to that window and to the scroll boxes it sits in,
/// so content scrolled out of `main` is no obstacle and never widens the grid.
pub struct Measured {
    pub width: f64,
    pub height: f64,
    pub obstacles: Vec<Obstacle>,
}

impl Measured {
    /// Reads the answer of [`MEASURE_SCRIPT`]. A layer without a box (a
    /// minimized window, a pass that threw) is no page to stand on: `None`
    /// hands the pass to the capped retry instead of building an empty grid.
    /// A row the page could not describe is skipped, not the whole pass.
    pub fn read(answer: &serde_json::Value) -> Option<Self> {
        let width = answer.get("width")?.as_f64()?;
        let height = answer.get("height")?.as_f64()?;
        if !(width > 0.0 && height > 0.0) {
            return None;
        }
        let obstacles = answer
            .get("rows")?
            .as_array()?
            .iter()
            .filter_map(|row| {
                Some(Obstacle {
                    rect: Rect {
                        x: row.get("x")?.as_f64()?,
                        y: row.get("y")?.as_f64()?,
                        w: row.get("w")?.as_f64()?,
                        h: row.get("h")?.as_f64()?,
                    },
                    pet: row
                        .get("pet")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(false),
                })
            })
            .collect();
        Some(Self {
            width,
            height,
            obstacles,
        })
    }
}

/// Reads the mounted content rectangles into the grid. A match returns before
/// any read. The grid is the measured window, never the extent of the
/// content: a long page used to stretch it to every text run below the fold,
/// so the walk aimed off screen and every pass allocated for the whole page.
/// The pet's own window-filling layer is not content: a rectangle that starts
/// at the origin and covers the page is dropped only when it carries the
/// flag, otherwise the grid would have no walkable cell.
pub fn measure_into(in_game: bool, read: &Cell<u32>, page: &Measured) -> pet::Grid {
    if !pet::may_measure(in_game) {
        return pet::Grid::build(0.0, 0.0, &[]);
    }
    read.set(read.get() + 1);
    let content: Vec<Rect> = page
        .obstacles
        .iter()
        .filter(|obstacle| {
            !(obstacle.pet
                && obstacle.rect.x <= 0.0
                && obstacle.rect.y <= 0.0
                && obstacle.rect.w >= 200.0
                && obstacle.rect.h >= 200.0)
        })
        .map(|obstacle| obstacle.rect)
        .collect();
    pet::Grid::build(page.width, page.height, &content)
}

/// Whether the pet is on screen: a stored `petSettings_v1` with `on`, and no
/// match. The grid is unused while the pet is off, so a pass would read the
/// page for nothing; `#pet-root` mirrors this rule as its `hidden`.
pub fn rendered(state: &AppState) -> bool {
    if state.in_game_peek() {
        return false;
    }
    let stored = state
        .prefs()
        .read()
        .get(PrefKeys::PET_SETTINGS_V1)
        .map(str::to_owned);
    pet::Settings::read(stored.as_deref()).on
}

/// Waits for the page's `load`, and answers at once when it already fired.
/// The first pass must not hold the mount beacon or the load event back, so
/// it asks here instead of reading layout during boot.
async fn after_load() -> bool {
    dioxus::document::eval(
        r#"return await new Promise((resolve) => {
             if (document.readyState === "complete") { resolve(true); return; }
             window.addEventListener("load", () => resolve(true), { once: true });
           });"#,
    )
    .await
    .is_ok()
}

/// The stride keys of `ui/pet.js:745`: the walk cycle steps through four.
const STRIDES: [&str; 4] = ["walk0", "walk1", "walk2", "walk3"];
/// The frame the sprite rests on when nothing moves it.
const IDLE: &str = "idle0";
/// One walk cell per tick: 4 px at the page's 28-90 px/s is 45-140 ms, and the
/// step loop of `ui/pet.js:745` is ~120 ms per cell at its walking speed. The
/// idle loop counts the same tick, so its steps are 0.12 s wide.
const WALK_MS: u64 = 120;
/// The seconds one tick stands for.
const TICK_S: f64 = WALK_MS as f64 / 1000.0;
/// How far a newly covering control may send the pet: `nearestWalkable(s.x,
/// s.y, 40)` of `ui/pet.js:614`.
const ESCAPE_PX: f64 = 40.0;
/// The stay of ui/pet.js:35 (`s.inTarget` drawn from 35-60 s; the port keeps
/// the mean), the visible seconds an exit waits for.
const IN_TARGET: f64 = 45.0;

/// What one page tick reports: whether the document is hidden, whether an
/// input or an action holds the pet (`ui/pet.js:702-703`), and the page's own
/// draw. The stay clock and the walk read the same report, so both pause on
/// the same states; the idle loop takes the draw, so the gesture choice is the
/// page's `Math.random()` and a spec can pin it. The two drawing inputs are the
/// ones `applyMode` of the machine reads: the `<html>` class and appearance
/// switch on one side, the reduced-motion query on the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageTick {
    pub hidden: bool,
    pub busy: bool,
    pub random: f64,
    /// No `no-anim` on `<html>` and the appearance switch not off.
    pub anim: bool,
    /// `prefers-reduced-motion: reduce`.
    pub reduced: bool,
    /// A preview the page machine asked for on this tick, if any: the walk
    /// tick reads and clears `window.__companionPetPreview` (the machine
    /// script's own channel for its after-meal and greeting asks) and the
    /// host stashes it in Rust beside a settings request, so neither is
    /// spent by a walking tick that cannot play it.
    pub preview: Option<PreviewRequest>,
}

/// One settings preview request as the walk tick carries it: the gesture or
/// the pose a milestone unlocked. The name on the page is the milestone id;
/// the earned check happens against the bond here, never on the page's word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewRequest {
    Gesture(pet::Gesture),
    Pose(&'static str),
}

impl PreviewRequest {
    /// The request a milestone's preview stands for: the settings card
    /// builds it from the earned milestone it lists, so the click carries
    /// the gesture or pose in Rust and never writes to the page.
    pub(crate) fn from_preview(preview: pet::MilestonePreview) -> Self {
        match preview {
            pet::MilestonePreview::Gesture(gesture) => Self::Gesture(gesture),
            pet::MilestonePreview::Pose(pose) => Self::Pose(pose),
        }
    }

    fn preview(self) -> pet::MilestonePreview {
        match self {
            Self::Gesture(gesture) => pet::MilestonePreview::Gesture(gesture),
            Self::Pose(pose) => pet::MilestonePreview::Pose(pose),
        }
    }
}

/// Whether the bond has earned the milestone a preview request names. The
/// preview of a milestone is unique in the table, so the request itself
/// identifies which milestone it asks for.
fn preview_earned(progress: &pet::BondProgress, request: PreviewRequest) -> bool {
    pet::MILESTONES.iter().any(|milestone| {
        milestone.preview == Some(request.preview()) && progress.is_earned(milestone.id)
    })
}

/// What one walk tick does with the pending preview in Rust: play it in the
/// stand, show its static frame under a drawing that never moves, keep it
/// waiting, or discard it. A preview earns nothing either way — no verdict
/// here touches the bond.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewAction {
    /// Nothing pending, or a walking tick that leaves the request waiting.
    None,
    /// A standing tick under a live drawing plays the gesture or pose.
    Play(PreviewRequest),
    /// A static or quiet drawing shows the milestone's one static frame.
    Static(PreviewRequest),
    /// A prohibited context (a match, a hidden page, the pet switched off)
    /// or an unearned request at a consuming tick spends the request.
    Discard,
}

/// One walk tick over the pending preview: `(still pending, action)`. The
/// request is stashed in Rust (`AppState::pet_preview`) by the settings card
/// or by the host from a page-carried ask, and survives every tick that
/// cannot play it — a walk above all — until a standing tick consumes it
/// or a prohibited context discards it on purpose. `earned` is re-checked
/// at the consuming tick, never at stash time.
pub fn preview_step(
    pending: Option<PreviewRequest>,
    earned: bool,
    prohibited: bool,
    walking: bool,
    live_drawing: bool,
) -> (Option<PreviewRequest>, PreviewAction) {
    let Some(request) = pending else {
        return (None, PreviewAction::None);
    };
    if prohibited {
        return (None, PreviewAction::Discard);
    }
    if walking && live_drawing {
        return (pending, PreviewAction::None);
    }
    if !earned {
        return (None, PreviewAction::Discard);
    }
    if live_drawing {
        (None, PreviewAction::Play(request))
    } else {
        (None, PreviewAction::Static(request))
    }
}

/// The one existing frame a preview shows when no motion may play: a pose
/// preview's own pose, or a gesture's first pose under the facing its
/// leading turns set (`play` burns those turns the same way). The frame
/// comes from the milestone's table art only — nothing new is drawn.
pub fn preview_static_frame(request: PreviewRequest) -> (&'static str, pet::Face) {
    // Through `sprite_key` at time zero: the pose names (`happy`, `clean`)
    // are actions, the art keys (`happy1`, `clean1`) are what paints.
    let key = |pose: &'static str| pet::sprite_key(pose, 0.0);
    match request {
        PreviewRequest::Pose(pose) => (key(pose), pet::Face::Left),
        PreviewRequest::Gesture(gesture) => {
            let mut face = pet::Face::Left;
            for step in gesture.steps() {
                match step {
                    pet::GestureStep::Face(next) => face = *next,
                    pet::GestureStep::Pose { pose, .. } => return (key(pose), face),
                }
            }
            (key("idle"), face)
        }
    }
}

impl PageTick {
    /// The report of a message the shell cannot read: neither clock moves, and
    /// a drawing nobody reported is no `static` claim.
    fn unreadable() -> Self {
        Self {
            hidden: true,
            busy: false,
            random: 0.5,
            anim: true,
            reduced: false,
            preview: None,
        }
    }

    pub fn read(raw: &str) -> Self {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
            // A message the shell cannot read is no report: neither clock
            // moves, so a lost answer never walks the pet away.
            return Self::unreadable();
        };
        let flag = |name: &str, default: bool| {
            value
                .get(name)
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(default)
        };
        Self {
            hidden: flag("hidden", false),
            busy: flag("busy", false),
            random: value
                .get("random")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.5),
            // The page's own `applyMode` default: an unreported switch draws
            // animations, exactly like a missing `#anim-toggle`.
            anim: flag("anim", true),
            reduced: flag("reduced", false),
            // The settings preview names a milestone; an id the table does
            // not know, or one that unlocks no preview, plays nothing.
            preview: value
                .get("preview")
                .and_then(serde_json::Value::as_str)
                .and_then(pet::milestone_by_id)
                .and_then(|milestone| milestone.preview)
                .map(PreviewRequest::from_preview),
        }
    }

    /// Whether the pet may move: on a visible page with no input and no
    /// running action.
    pub fn free(&self) -> bool {
        !self.hidden && !self.busy
    }
}

/// Whether the walk advances a frame: the live drawing of `applyMode`, the
/// `mode()` of `ui/pet.js:294`. A static or a quiet page keeps feeding and
/// touching; only its sprite stands still (`tick` of `ui/pet.js:698-701`
/// leaves the frame loop unless the mode is `normal`).
pub fn walks(settings: &pet::Settings, page: PageTick) -> bool {
    pet::drawing(settings, page.anim, page.reduced).mode == "normal"
}

/// The page timer both shell clocks read: one message per interval with the
/// document's visibility, the machine's busy verdict, the two drawing inputs
/// of `applyMode` and one draw of `Math.random()`, the source `planNext` takes
/// its gesture weights from. It registers its teardown in
/// `window.__companionPetShell`, the list the component's `use_drop` drains, so
/// a remount starts one timer and never a second beside it. While the pet is
/// switched off (`window.__companionPetOn`, pushed by the host) a tick reports
/// nothing: neither clock has anything to do then, and each report costs a
/// serialisation, a message and a parse in the shell.
fn page_timer(ms: u64, with_preview: bool) -> String {
    // Only the walk tick carries a settings preview: it reads and clears the
    // request in the same tick, so the presence clock beside it can neither
    // spend the request nor repeat it.
    let preview_read = if with_preview {
        "const preview = window.__companionPetPreview || null;\n               window.__companionPetPreview = null;"
    } else {
        "const preview = null;"
    };
    format!(
        r#"return await new Promise((resolve) => {{
             const timer = setInterval(() => {{
               if (window.__companionPetOn === false) return;
               {preview_read}
               dioxus.send(JSON.stringify({{
                 hidden: document.hidden,
                 busy: window.__companionPetBusy?.() === true,
                 random: Math.random(),
                 anim: document.documentElement.classList.contains("no-anim") === false
                   && document.getElementById("anim-toggle")?.checked !== false,
                 reduced: window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches === true,
                 preview: preview,
               }}));
             }}, {ms});
             window.__companionPetShell = window.__companionPetShell || [];
             window.__companionPetShell.push(() => clearInterval(timer));
             resolve(true);
           }});"#
    )
}

/// Waits `ms` on the page clock. `false` means the bridge is gone: the retry
/// chain ends there instead of spinning on a page that cannot answer.
async fn pause(ms: u64) -> bool {
    dioxus::document::eval(&format!(
        "return await new Promise((resolve) => setTimeout(() => resolve(true), {ms}));"
    ))
    .await
    .is_ok()
}

/// The signals one measure pass reads and writes: what it needs, and the pose,
/// grid, path, step, idle loop, coverage, presence and painted frame it
/// produces.
struct MeasureCtx {
    state: AppState,
    reads: Rc<Cell<u32>>,
    freq: String,
    pose: Signal<pet::Pose>,
    grid: Signal<pet::Grid>,
    path: Signal<Vec<usize>>,
    step: Signal<usize>,
    stretch_end: Signal<usize>,
    idle: Signal<pet::IdlePose>,
    route_start: Signal<bool>,
    covered: Signal<bool>,
    /// Whether a pass ever posed the pet. The very first pass has no place to
    /// lose, so the coverage rule waits for one.
    placed: Rc<Cell<bool>>,
    /// Set while the pass was asked for by a scroll of `main`; the pass reads
    /// and clears it ([`place_for`]).
    scroll: Rc<Cell<bool>>,
    presence: Signal<pet::Presence>,
    painted: Signal<Frame>,
}

/// One measurement request: waits for the page's `load`, reads the page once
/// and retries a bounded number of times. Three retries with growing gaps are
/// enough for a page that is still settling; the cap exists because one
/// unreadable answer used to re-arm itself over `resize` with no bound, which
/// made a single bad pass a 4 Hz loop the page never came out of.
async fn measure_passes(ctx: MeasureCtx) {
    let MeasureCtx {
        state,
        reads,
        freq,
        mut pose,
        mut grid,
        mut path,
        mut step,
        mut stretch_end,
        mut idle,
        mut route_start,
        mut covered,
        placed,
        scroll,
        presence,
        mut painted,
    } = ctx;
    const RETRY_MS: [u64; 3] = [250, 1000, 4000];
    // `#pet-root` carries `hidden` on this very rule: a layer nobody sees has
    // no grid to fill, so a pass would only cost layout.
    if !rendered(&state) {
        return;
    }
    // Boot comes first: the pass reads every text run of the page, so the
    // mount beacon and the page's own `load` must have fired.
    if !after_load().await {
        return;
    }
    let mut retry = 0;
    loop {
        if !rendered(&state) {
            return;
        }
        // dioxus-web's eval wrapper drops the script's return value (the
        // awaited eval resolves to undefined), so the rectangles travel over
        // the eval channel like every other bridge in this shell. A closed
        // channel or a page without a box means the answer could not be
        // used: retry within the cap, then keep the grid the last pass built.
        let mut eval = dioxus::document::eval(MEASURE_SCRIPT);
        let measured = match eval.recv::<serde_json::Value>().await {
            Ok(answer) => Measured::read(&answer),
            Err(_) => None,
        };
        let Some(measured) = measured else {
            let Some(&wait) = RETRY_MS.get(retry) else {
                return;
            };
            retry += 1;
            if !pause(wait).await {
                return;
            }
            continue;
        };
        // The pet may have gone off while the pass ran; its grid is unused
        // then and the pose must not move.
        if !rendered(&state) {
            return;
        }
        let rects = &measured.obstacles;
        let built = measure_into(state.in_game_peek(), &reads, &measured);
        let walkable = built.walk.iter().filter(|cell| **cell == 1).count();
        // A control that newly covers the standing pose breaks the gesture and
        // sends the pet to the closest free cell within reach; without one it
        // goes off with `phase off` and `op 0` (`ui/pet.js:614,858`). Only a
        // pet that is on the page has a place to lose: an away pet keeps its
        // pose for the return, and the first pass has none yet.
        let standing = *pose.peek();
        let from_scroll = scroll.replace(false);
        let (keep, start) = if placed.get() && presence.peek().shows() {
            match place_for(
                &built,
                standing,
                from_scroll,
                pet::cover(&built, &standing, ESCAPE_PX),
            ) {
                Place::Keep => (true, None),
                Place::Start(start) => (false, start),
                Place::Off => {
                    path.set(Vec::new());
                    step.set(0);
                    // The place is gone for good: the pet is sent off, and the
                    // next pass poses it from the route again instead of
                    // trapping it on a cell that no longer exists.
                    placed.set(false);
                    if !*covered.peek() {
                        covered.set(true);
                        push_covered(true).await;
                    }
                    grid.set(built);
                    let _ = dioxus::document::eval(&format!(
                        "window.__companionPetPose = {{ x: {x}, y: {y}, hard: {hard}, walkable: {walkable} }};",
                        x = standing.x,
                        y = standing.y,
                        hard = rects.iter().filter(|obstacle| !obstacle.pet).count(),
                    ))
                    .await;
                    return;
                }
            }
        } else {
            (false, None)
        };
        // The text runs of the page split the field into pockets; only the
        // biggest one can be crossed, so the path comes from its ends.
        if let Some((from, to)) = pet::largest_region(&built) {
            // A scroll asked for this pass and its pet lost its cell to the
            // move: the pose stays where it is and no route starts from
            // another cell, which would teleport the sprite on the next
            // tick. The pet stands until a pass finds its own cell walkable
            // again.
            if keep {
                step.set(0);
                path.set(Vec::new());
            } else {
                // The absence the next exit would take, from the budget the
                // presence clock has actually built.
                let now = *presence.peek();
                let off = pet::off_duration(&freq, now.in_target, now.vis, 0.0, now.off);
                // The pass hands the walk its cells: the tick of 120 ms steps
                // along them without measuring again, and a new pass (a resize, a
                // return from hidden) starts the walk over. A pet with its place
                // walks from where it stands; only an escape and the first pass
                // start at another cell.
                let (cells, reached) = walk_for(&built, start.unwrap_or(from), to, off);
                step.set(1);
                path.set(cells);
                // A new route draws its first stretch on the next tick.
                stretch_end.set(0);
                // A new route restarts the idle loop in its hold, so the gesture
                // of the old place never resumes over the new one, and the walk
                // stands that hold out before its first stretch.
                idle.set(pet::IdlePose::new(None));
                route_start.set(true);
                placed.set(true);
                // The frame decides the write: an away pet paints nothing and
                // a repeated frame is no write either. A covered pet needs the
                // write even when the pose repeats: the trap hid the sprite, and
                // only an installed frame may lift that cover.
                let lifting = *covered.peek();
                let previous = painted.peek().clone();
                let install =
                    presence_frame(&now, if lifting { None } else { Some(&previous) }, &reached);
                let installed = install.is_some();
                if let Some(next) = install {
                    pose.set(reached);
                    painted.set(next);
                    // The count a page can wait on: `passes` bumps when a pass
                    // starts, so only this one proves that a pose reached the
                    // page (`LoLPet.state().posed`).
                    let _ = dioxus::document::eval(
                        "window.__companionPetPosed = (window.__companionPetPosed || 0) + 1;",
                    )
                    .await;
                }
                // A cover that trapped the old place is lifted only now: the pass
                // installed a pose on a free cell, so the sprite has something to
                // show. Lifting it on the pocket alone exposed the stale pose of
                // the trap — a pass during an absence paints nothing yet still
                // finds a pocket, and the clock's return then showed the old,
                // covered frame until the next pass.
                if installed && *covered.peek() {
                    covered.set(false);
                    push_covered(false).await;
                }
            }
        } else {
            step.set(0);
            path.set(Vec::new());
        }
        grid.set(built);
        let reached = *pose.peek();
        let hard = rects.iter().filter(|obstacle| !obstacle.pet).count();
        let pose_script = format!(
            "window.__companionPetPose = {{ x: {x}, y: {y}, hard: {hard}, walkable: {walkable} }};",
            x = reached.x,
            y = reached.y
        );
        let _ = dioxus::document::eval(&pose_script).await;
        return;
    }
}

/// The page script that reports the obstacles of the content area. Like
/// `ui/pet.js:194-216` it walks every card, control and text run, not the
/// first `.card` a selector happens to find; the pet's own layers travel with
/// the flag the grid uses to drop them. Every pass bumps
/// `window.__companionPetPasses`, the count `window.LoLPet.state()` reports,
/// so a page can see whether a failed pass asked for another one. A channel
/// that closes without an answer ends the pass, and the caller retries a
/// bounded number of times.
pub const MEASURE_SCRIPT: &str = r##"window.__companionPetPasses = (window.__companionPetPasses || 0) + 1;
try {
const rows = [];
// The grid is the window the layer covers (`position: fixed; inset: 0`), in
// the layer's own pixels: the sprite moves by `transform` inside it. Under the
// autoscale zoom the client rectangles come back zoomed and the layer's client
// box does not, so every rectangle is scaled by `k` into the layer's pixels
// (`measure()` of ui/pet.js:183).
const layer = document.getElementById("pet-layer");
const width = layer ? layer.clientWidth : 0;
const height = layer ? layer.clientHeight : 0;
const k = (width > 0 && layer.getBoundingClientRect().width / width) || 1;
const view = { x: 0, y: 0, w: width, h: height };
const none = { x: 0, y: 0, w: 0, h: 0 };
const cv = (rect) => ({ x: rect.left / k, y: rect.top / k, w: rect.width / k, h: rect.height / k });
// The part of `a` inside `b`; nothing when they do not overlap.
const inter = (a, b) => {
  const x0 = Math.max(a.x, b.x), y0 = Math.max(a.y, b.y);
  const x1 = Math.min(a.x + a.w, b.x + b.w), y1 = Math.min(a.y + a.h, b.y + b.h);
  return x1 > x0 && y1 > y0 ? { x: x0, y: y0, w: x1 - x0, h: y1 - y0 } : null;
};
const push = (rect, pet) => {
  if (rect) rows.push({ x: rect.x, y: rect.y, w: rect.w, h: rect.h, pet: Boolean(pet) });
};
const own = ["pet-layer", "pet-interactions"].map((id) => document.getElementById(id));
own.forEach((node) => {
  if (node) push(inter(cv(node.getBoundingClientRect()), view), true);
});
// The scroll bar of `main` is no floor: a pet standing on it would cover the
// bar with its touch target (ui/pet.js:189).
const main = document.getElementById("main");
if (main && main.scrollHeight > main.clientHeight + 1) {
  const box = cv(main.getBoundingClientRect());
  push(inter({ x: box.x + box.w - 12, y: box.y, w: 12, h: box.h }, view), false);
}
const skip = (element) =>
  element.id === "pet-root" ||
  element.id === "pet-layer" ||
  element.id === "pet-interactions" ||
  element.id === "app-loading-screen";
const controls = "button, a[href], input, select, textarea, [role=button], [role=tab]";
const range = document.createRange();
// `clip` is the part of the window the element can paint into: the window
// itself, cut down by every scroll box around it. Content scrolled out of
// `main` is not on the window, so it is no obstacle either.
const walk = (element, clip) => {
  if (!element || skip(element) || element.hidden) return;
  const style = getComputedStyle(element);
  if (style.display === "none" || style.visibility === "hidden") return;
  // A fixed element sits on the window, not in the box it is written in.
  const area = style.position === "fixed" ? view : clip;
  const box = () => inter(cv(element.getBoundingClientRect()), area);
  if (element.id === "window-titlebar" || element.classList.contains("nav-rail")) {
    push(box(), false);
    return;
  }
  if (element.classList.contains("card") && element.id !== "pet-settings-card") {
    push(box(), false);
    return;
  }
  if (element.matches(controls)) {
    push(box(), false);
    return;
  }
  const inner = style.overflowX === "visible" && style.overflowY === "visible" ? area : box() || none;
  for (const child of element.childNodes) {
    if (child.nodeType === 3) {
      if (!/\S/.test(child.nodeValue)) continue;
      range.selectNodeContents(child);
      for (const rect of range.getClientRects()) push(inter(cv(rect), inner), false);
    } else if (child.nodeType === 1) {
      walk(child, inner);
    }
  }
};
if (width > 0 && height > 0) for (const child of document.body.children) walk(child, view);
dioxus.send({ width, height, rows: rows.slice(0, 1200) });
} catch (error) {
// dioxus-web appends its `dioxus.close()` after the body, so a throw skipped it
// and `eval.recv` never resolved: `measuring` stayed set and the pet never
// measured again. A throw answers a window without a box, which the shell
// cannot stand the pet on: the pass ends and the capped retry is in charge.
dioxus.send({ width: 0, height: 0, rows: [] });
}"##;

/// The page events that ask for a fresh measurement, like the `resize`,
/// `scroll` and `visibilitychange` handlers of ui/pet.js:891,896,936: a
/// resize, a return from a hidden window and a scroll of `main`. The grid
/// holds the window as it was measured, so a scroll moves every obstacle
/// under the pet; the request waits until the scroll has rested for 120 ms
/// (`schedule("Scroll")`), since one pass reads every text run of the page.
/// The listeners leave with the shell's cleanup list.
const MEASURE_REQUESTS: &str = r#"const onResize = () => dioxus.send("resize");
const onVisible = () => { if (!document.hidden) dioxus.send("visible"); };
let scrollTimer = 0;
const onScroll = () => {
  clearTimeout(scrollTimer);
  scrollTimer = setTimeout(() => dioxus.send("scroll"), 120);
};
const main = document.getElementById("main");
window.addEventListener("resize", onResize);
document.addEventListener("visibilitychange", onVisible);
main?.addEventListener("scroll", onScroll, { passive: true });
window.__companionPetShell = window.__companionPetShell || [];
window.__companionPetShell.push(() => {
  window.removeEventListener("resize", onResize);
  document.removeEventListener("visibilitychange", onVisible);
  main?.removeEventListener("scroll", onScroll);
  clearTimeout(scrollTimer);
});
return true;"#;

/// The pose the sprite paints after walking `steps` cells. The presence
/// budget and the path come from the same core functions.
#[cfg(test)]
pub fn pose_along(path: &[usize], steps: usize, off: f64) -> pet::Pose {
    let grid = pet::Grid::build(200.0, 80.0, &[]);
    pet::pose_along(&grid, path, steps, off)
}

/// Where the pet stands after a measure pass and the cells its walk follows.
/// The walk between the ends of the biggest pocket can burn the 120 000-step
/// cap on a tall page; the literal start would then stay, and it is a cell the
/// titlebar blocks. The pocket's own anchor is walkable, so it is the answer
/// then. One A* run serves the pose and the 120 ms tick that steps along it.
pub fn walk_for(grid: &pet::Grid, from: usize, to: usize, off: f64) -> (Vec<usize>, pet::Pose) {
    let cells = pet::astar(grid, from, to).unwrap_or_else(|| vec![from]);
    let pose = pet::pose_along(grid, &cells, 1, off);
    (cells, pose)
}

/// What a measure pass decides over the pet's place: [`Place::Keep`] leaves
/// pose and route alone, [`Place::Start`] replans the route from that cell
/// (`None`: the pocket's anchor), and [`Place::Off`] sends the pet off.
enum Place {
    Keep,
    Start(Option<usize>),
    Off,
}

/// The verdict of one pass. A pet that still stands on a walkable cell keeps
/// it: the route replans from where it stands, so a re-measure on a resize or
/// a return moves the route, never the pet (`planNext` of ui/pet.js continues
/// from the standing cell). Starting from the pocket's anchor here teleported
/// it across the page on every pass. A cover acts as before — escape to the
/// nearest free cell, or off when there is none — except on a pass a scroll
/// of `main` asked for: the scroll moved the page under the fixed layer, and
/// no control covered the pet, so relocating or hiding it would punish the
/// page for moving. Such a pass only refreshes the grid; the pet stands
/// until a pass finds its own cell walkable again.
fn place_for(grid: &pet::Grid, standing: pet::Pose, from_scroll: bool, cover: pet::Cover) -> Place {
    match cover {
        pet::Cover::Free => Place::Start(pet::cell_of(grid, standing.x, standing.y)),
        pet::Cover::Escape(_) if from_scroll => Place::Keep,
        pet::Cover::Escape(cell) => Place::Start(Some(cell)),
        pet::Cover::Trapped if from_scroll => Place::Keep,
        pet::Cover::Trapped => Place::Off,
    }
}

/// Where one stretch of the route ends. `next` is the cell the tick after
/// `step` walks to; the tick whose step equals the end is the last one that
/// walks, so a stretch of [`pet::STRETCH_CELLS`] cells ends one cell before
/// that many steps (`ui/pet.js:632` stands after every roam).
pub fn stretch_bound(next: usize, len: usize, random: f64) -> usize {
    len.min(next + pet::stretch_cells(random).saturating_sub(1))
}

/// The frame of one pose under the idle drawing. The walk passes the key of
/// its stride through [`frame_keyed`].
pub fn frame_at(pose: &pet::Pose) -> Frame {
    frame_keyed(pose, IDLE)
}

/// The frame of one pose under `key`, drawn left. The shadow is the pixel art
/// of that key, so a changed key is a changed drawing and the DOM writes
/// `data-k` and `box-shadow` once per pose instead of once per step.
pub fn frame_keyed(pose: &pet::Pose, key: &'static str) -> Frame {
    frame_posed(pose, key, pet::Face::Left)
}

/// The same frame with a facing. `paint` of `ui/pet.js:750` mirrors the sprite
/// for a right-facing pose; the two click targets keep their own transform.
pub fn frame_posed(pose: &pet::Pose, key: &'static str, face: pet::Face) -> Frame {
    let (mut sprite, touch, grass) = pet::transforms(*pose);
    if face == pet::Face::Right {
        sprite.push_str(" scaleX(-1)");
    }
    Frame {
        key,
        pixels: pet::frame(key),
        sprite,
        touch,
        grass,
    }
}

/// The frame the presence owes. A pet that is away paints nothing, and a
/// frame that repeats the last one is no write either: the shell compares the
/// whole `Frame`, so a stride at the same place still paints its legs.
pub fn presence_frame(
    presence: &pet::Presence,
    previous: Option<&Frame>,
    pose: &pet::Pose,
) -> Option<Frame> {
    if !presence.shows() {
        return None;
    }
    let next = frame_at(pose);
    match previous {
        Some(last) if last == &next => None,
        _ => Some(next),
    }
}

/// Hands the coverage to the page: a covered pet reports `phase off` and
/// `op 0`, and its touch target leaves while the grass stays reachable.
async fn push_covered(covered: bool) {
    let _ = dioxus::document::eval(&format!(
        "window.__companionPetCovered = {covered}; window.__companionPetCoverageChanged?.();",
        covered = covered
    ))
    .await;
}

/// Hands the presence to the page: the hook hides the pet's click targets
/// while it is away, and `window.LoLPet.state()` reports the phase.
async fn push_presence(shows: bool) {
    let _ = dioxus::document::eval(&format!(
        "window.__companionPetPresence = \"{}\"; window.__companionPetPresenceChanged?.();",
        if shows { "in" } else { "off" }
    ))
    .await;
}

/// The entry an offered tuft asks for (`ui/pet.js:719`): a pet that is away is
/// invited back instead of fed, and the arrival belongs to the presence clock,
/// not to the page. The clock enters and the next pass poses the sprite on the
/// page; a tuft the offer already selected stays selected, so the same offer
/// becomes the meal once the pet stands there.
async fn answer_invite(mut presence: Signal<pet::Presence>, mut tick: Signal<u32>) {
    if presence.peek().shows() {
        return;
    }
    // The offer ends the absence instead of starting the cycle over: the
    // visible and away seconds keep their share, like the clock's own return
    // (`Presence::advance`), so inviting the pet costs it no budget.
    let resumed = *presence.peek();
    presence.set(resumed.resuming(IN_TARGET));
    push_presence(true).await;
    tick.set(tick() + 1);
}

/// The page's query string, as `location.search`. The desk build opens the
/// shell without a query, so the URL opt-out is the web build's parameter.
#[cfg(target_arch = "wasm32")]
fn query() -> String {
    web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default()
}

#[cfg(not(target_arch = "wasm32"))]
fn query() -> String {
    String::new()
}

#[cfg(test)]
pub use pet::{anim_restored_keeps_reduce, grass_after, hour_override};

#[cfg(test)]
pub fn settings_store(settings: &pet::Settings) -> String {
    // The one writer of the stored form lives with the settings card that
    // toggles the pet; this test seam only forwards to it.
    crate::settings::appearance::settings_json(settings)
}

#[cfg(test)]
pub fn presentation(settings: &pet::Settings, anim_on: bool, reduced_motion: bool) -> pet::Drawing {
    pet::drawing(settings, anim_on, reduced_motion)
}

#[cfg(test)]
pub fn meals_after_two_offers(last_meal: f64) -> pet::Tufts {
    pet::second_offer(10.0, last_meal, 0, 1)
}

#[cfg(test)]
thread_local! {
    /// How often the mounted host rendered, and its presence clock: the tests
    /// that pin what may wake the host drive the clock as the page timer does.
    static HOST_PROBE: std::cell::RefCell<(u32, Option<Signal<pet::Presence>>)> =
        const { std::cell::RefCell::new((0, None)) };
}

/// `#pet-root`, the sprite and the two click targets.
#[component]
pub fn PetHost() -> Element {
    // `?pet=off` is the URL opt-out of ui/pet.js:5: no layer, no measure pass,
    // no clock and no hook. The parameter cannot change for a document, so the
    // early return keeps this component's hook order stable.
    if pet::pet_off(&query()) {
        return rsx! {};
    }
    let state = use_context::<AppState>();
    let in_game = state.in_game();
    // The pet's two records and the language, each behind a memo: a store
    // write wakes every reader of the whole store, and the host paints from
    // these alone. The raw texts are compared first, so a write of another
    // key costs two string compares instead of two JSON parses and a render.
    let text_state = state.clone();
    let settings_text = use_memo(move || {
        text_state
            .prefs()
            .read()
            .get(PrefKeys::PET_SETTINGS_V1)
            .map(str::to_owned)
    });
    let text_state = state.clone();
    let bond_text = use_memo(move || {
        text_state
            .prefs()
            .read()
            .get(PrefKeys::PET_BOND_V1)
            .map(str::to_owned)
    });
    // What the settings draw (`applyMode` of the machine, `pet::drawing`) and
    // what the bond counts. The stored switches arrive one key at a time
    // while the store boots, so only a real change of a record parses it.
    let pet_settings = use_memo(move || pet::Settings::read(settings_text.read().as_deref()));
    let pet_bond = use_memo(move || pet::Bond::read(bond_text.read().as_deref()));
    let lang_state = state.clone();
    let ui_lang = use_memo(move || lang_state.lang());
    let (on, bubbles, e1, e4, e6, horizon) = {
        let settings = pet_settings.read();
        (
            settings.on,
            settings.bubbles,
            settings.e1,
            settings.e4,
            settings.e6,
            settings.horizon,
        )
    };
    let (meals, stage) = {
        let bond = pet_bond.read();
        (bond.meals, pet::bond_stage(bond.meals, bond.first_touch))
    };
    let lang = ui_lang();
    let shown = on && !in_game;
    let reads = use_hook(|| Rc::new(Cell::new(0u32)));
    let reads_for_mount = reads.clone();
    let grid = use_signal(|| pet::Grid::build(240.0, 120.0, &[]));
    let pose = use_signal(|| pet::Pose {
        x: 34.0,
        y: 40.0,
        off: 0.0,
    });
    // The presence cycle of ui/pet.js: a stay of `IN_TARGET` visible seconds
    // (pet.js draws it from 35-60 s; the port keeps the mean), then the
    // absence `off_duration` reads from the budget.
    let presence = use_signal(|| pet::Presence::entering(IN_TARGET));
    #[cfg(test)]
    HOST_PROBE.with(|probe| {
        let mut probe = probe.borrow_mut();
        probe.0 += 1;
        probe.1 = Some(presence);
    });
    // The frame the sprite and the targets show. A repeated frame is no write,
    // and an away pet writes none at all.
    let painted = use_signal(|| frame_at(&pose.peek()));
    let frame = painted.read().clone();
    // The cells the last pass walked and the step the tick stands on. The
    // page's loop walks its plan the same way, one action at a time
    // (`ui/pet.js:745`); here the measured pocket is the route.
    let path = use_signal(Vec::<usize>::new);
    let step = use_signal(|| 0usize);
    // The cell the current stretch of the route ends on; 0 asks the tick for a
    // new one, so a stand always ends in a walk while the route has cells left.
    let stretch_end = use_signal(|| 0usize);
    // The idle loop of `ui/pet.js:745`: the walk owns the frames while it has
    // cells left, then the hold and the short gestures take over.
    let idle = use_signal(|| pet::IdlePose::new(None));
    // Whether the route still opens: a new route stands out its idle hold
    // before the first stretch (`ui/pet.js:672` poses `idle` after the entry),
    // so no stretch runs from the very first tick of a page.
    let route_start = use_signal(|| true);
    // A control that newly covers the pose sends the pet off (`ui/pet.js:614`);
    // a covered pet reports `phase off` and `op 0` and paints nothing.
    let covered = use_signal(|| false);
    let placed = use_hook(|| Rc::new(Cell::new(false)));
    // Whether the pass the next tick starts was asked for by a scroll of
    // `main`: such a pass never relocates the pet (see [`place_for`]).
    let scroll_requested = use_hook(|| Rc::new(Cell::new(false)));
    // The notice the machine names (`pet.memoryOnly`, `pet.invalidBond`, …).
    // The text lives in the shell's i18n table, so the page sends the key and
    // Rust draws the line.
    let notice = use_signal(|| Option::<&'static str>::None);
    // Whether the sprite and its touch target paint. The presence clock
    // writes its budget every visible second, and a render that read the
    // clock itself repainted the host once a second for nothing; the memo
    // wakes it only when the pet changes sides or a cover comes or goes.
    let pet_shows = use_memo(move || presence.read().shows() && !covered());
    // `data-walkable`, counted once per pass instead of once per render: the
    // walk repaints the host on every step.
    let walkable_cells =
        use_memo(move || grid.read().walk.iter().filter(|cell| **cell == 1).count());
    let walkable = walkable_cells();
    // The measurement requests travel on their own counter (see the effect
    // below): the entry of an invited pet asks for a pass as well, so the
    // sprite is posed on the page before it shows.
    let measure_tick = use_signal(|| 0u32);
    // The page's write and its flush travel on one channel. A meal counts
    // only after this channel answers with the keys the queue rolled back, so
    // a failed write of another surface does not revoke the pet's own write
    // and an optimistic mirror is no proof. Two channels raced: `setItem`
    // wrote over `__companionWrite` while `flush` asked here, so a flush could
    // be answered before the write had reached `store_set` and a rolled-back
    // meal counted.
    #[cfg(target_arch = "wasm32")]
    {
        let bridge_state = state.clone();
        let bridge_notice = notice;
        use_hook(move || {
            let bridge_state = bridge_state.clone();
            let mut bridge_notice = bridge_notice;
            spawn(async move {
                let mut eval = dioxus::document::eval(WEB_BRIDGE);
                // The cursor makes the report per caller: the flush answers
                // for the writes issued since the previous one, so a rollback
                // of another surface stays with that surface.
                let mut cursor = bridge_state.write_seq();
                while let Ok(value) = eval.recv::<serde_json::Value>().await {
                    match store_message(&value) {
                        StoreMessage::Flush => {
                            // Every write issued before this flush travels on
                            // this channel too, so it is pushed by now and the
                            // wait covers it.
                            let target = bridge_state.write_seq();
                            let failed = bridge_state.flush_errors_since(cursor).await;
                            cursor = target;
                            let _ = dioxus::document::eval(&format!(
                                "const done = window.__companionFlushQueue.shift(); if (done) done({failed});",
                                failed = serde_json::json!(failed)
                            ))
                            .await;
                        }
                        StoreMessage::Notice { key } => bridge_notice.set(Some(key)),
                        StoreMessage::Invite => {
                            answer_invite(presence, measure_tick).await;
                        }
                        message => answer_store(&bridge_state, message).await,
                    }
                }
            });
        });
    }
    // A match reaches the page machine through `setMatchActive`, the call
    // `ui/main.js:5816` makes on every live snapshot. Without it a settings
    // switch during a game re-runs the machine's `applyMode()` with an unknown
    // match and unhides `#pet-root` above the game, a drag started before the
    // game keeps its pointer and counts a meal, and the grass keeps growing.
    // The machine may mount after this bridge, so it reads the same flag
    // itself (`applyMode`); this effect only hands over every change.
    let match_state = state.clone();
    use_effect(move || {
        let in_game = match_state.in_game();
        spawn(async move {
            let _ = dioxus::document::eval(&format!(
                "window.__companionMatch = {flag}; window.LoLPet?.setMatchActive({flag});",
                flag = in_game
            ))
            .await;
        });
    });
    // A resize, a return from a hidden window and a rested scroll of `main`
    // ask for a fresh measurement (`MEASURE_REQUESTS`).
    let scroll_for_requests = scroll_requested.clone();
    use_hook(move || {
        let mut tick = measure_tick;
        let scroll_requested = scroll_for_requests;
        spawn(async move {
            // Stays open: every request bumps the counter the measure effect
            // follows. A closed channel keeps the grid the last pass built.
            let mut eval = dioxus::document::eval(MEASURE_REQUESTS);
            while let Ok(kind) = eval.recv::<String>().await {
                if kind == "scroll" {
                    scroll_requested.set(true);
                }
                tick.set(tick() + 1);
            }
        });
    });
    // Measured from an effect, not `onmounted`: the mount handler of the
    // layer never fires in the web build, so the pet would keep its start
    // pose (top-left, under the titlebar and its drag region) forever.
    // `in_game()` is read here, not peeked, so the end of a match re-runs the
    // measurement. The switch goes through its own memo: only a real change
    // of it starts another pass, not every change of the settings record.
    let pet_on = use_memo(move || pet_settings.read().on);
    // The frequency decides how long an absence has to be.
    let pet_freq = use_memo(move || pet_settings.read().freq.clone());
    // The page timers report only while the pet is switched on (see
    // `page_timer`): an off pet has no clock and no walk, so the page sends
    // nothing and the shell is not woken nine times a second for frames
    // nobody paints. A static or a quiet drawing still reports: it keeps
    // feeding and touching, only its sprite never advances a frame, because
    // `tick` of `ui/pet.js:698-701` leaves the frame loop unless the mode is
    // `normal`.
    let preview_state = state.clone();
    use_effect(move || {
        let on = *pet_on.read();
        if !on {
            // Switching the pet off discards a waiting preview on purpose:
            // the page timer sends nothing while it is off, so no tick
            // remains to spend it.
            let mut pending = preview_state.pet_preview;
            pending.set(None);
        }
        spawn(async move {
            let _ = dioxus::document::eval(&format!("window.__companionPetOn = {on};")).await;
        });
    });
    // One pass at a time: a resize drag fires dozens of events, and a pass on
    // a tall page reads every text run of it. A request that lands while a
    // pass runs is answered by one more pass at the end of it.
    let measuring = use_hook(|| Rc::new(Cell::new(false)));
    let measure_state = state.clone();
    use_effect(move || {
        let in_match = measure_state.in_game();
        let shown = *pet_on.read() && !in_match;
        let _tick = measure_tick();
        let reads = reads_for_mount.clone();
        let state = measure_state.clone();
        // The frequency decides the absence, so it is read at pass time.
        let freq = pet_freq.peek().clone();
        let measuring = measuring.clone();
        let pass_placed = placed.clone();
        let scroll_for_pass = scroll_requested.clone();
        let mut tick = measure_tick;
        spawn(async move {
            // `#pet-root` carries `hidden` on this very rule: a layer nobody
            // sees has no grid to fill, so a pass would only cost layout.
            if !shown {
                // A pet off the page holds no place: the first pass after it
                // returns poses it from the route instead of trapping it on a
                // place the page may have covered in the meantime (the
                // settings tab, a running match). Without this the switch off
                // and on again found the old place covered and stayed off.
                pass_placed.set(false);
                return;
            }
            if measuring.get() {
                return;
            }
            measuring.set(true);
            let seen = tick();
            measure_passes(MeasureCtx {
                state,
                reads,
                freq,
                pose,
                grid,
                path,
                step,
                stretch_end,
                idle,
                route_start,
                covered,
                placed: pass_placed,
                scroll: scroll_for_pass.clone(),
                presence,
                painted,
            })
            .await;
            measuring.set(false);
            // A request that arrived during the pass is not lost: one more
            // pass through the same path, and only one, however many events
            // came in.
            if tick() != seen {
                tick.set(tick() + 1);
            }
        });
    });
    // The presence clock: one visible second per tick. A hidden document and
    // a match are no presence time, so the clock pauses there instead of
    // spending the stay behind the user's back (ui/pet.js:702 leaves the
    // frame loop then, and :876 sends a pet in a match off). An open input or
    // a running action spends no stay either, only budget (:703).
    let clock_state = state.clone();
    use_hook(move || {
        let mut clock = presence;
        let clock_state = clock_state.clone();
        let mut tick = measure_tick;
        spawn(async move {
            let mut eval = dioxus::document::eval(&page_timer(1000, false));
            let mut in_match = false;
            while let Ok(raw) = eval.recv::<String>().await {
                // A switched-off pet has no presence: its clock stands, like
                // the frame loop of ui/pet.js that stops in `mode() ===
                // "off"`, and picks up where it stood once the pet is back.
                // The page timer sends nothing then; this drops a report that
                // was already on its way.
                if !*pet_on.peek() {
                    continue;
                }
                let page = PageTick::read(&raw);
                if clock_state.in_game_peek() {
                    // A match sends the pet off; its stay starts over when the
                    // match ends (ui/pet.js:876, the resume plans the entry).
                    if !in_match {
                        in_match = true;
                        clock.set(pet::Presence::entering(IN_TARGET));
                        push_presence(false).await;
                    }
                    continue;
                }
                if in_match {
                    // The match ended. The page machine mirrors the flag, but
                    // the phase it was sent off with is over: without this
                    // push it kept `off` for the whole next stay, so the touch
                    // target stayed hidden, `state()` reported a sprite that
                    // paints nothing, and a feed invited the pet instead of
                    // counting the meal (ui/pet.js:876 resumes at once).
                    in_match = false;
                    let now = *clock.peek();
                    push_presence(now.shows()).await;
                    if now.shows() {
                        tick.set(tick() + 1);
                    }
                }
                if page.hidden {
                    continue;
                }
                let mut now = *clock.peek();
                let changed = now.advance(pet_freq.peek().as_str(), 1.0, true, !page.busy);
                // The budget is part of the state even on a quiet second: the
                // measure pass reads it for the absence it would take.
                clock.set(now);
                if !changed {
                    continue;
                }
                push_presence(now.shows()).await;
                if now.shows() {
                    // Back on the page: measure again before the sprite shows.
                    tick.set(tick() + 1);
                }
            }
        });
    });
    // The walk: one cell every 120 ms, the cadence of the page's moves
    // (`ui/pet.js:617-631` plans them, :745 steps them). A stretch of the
    // route is one roam (60-420 px, `roam_cells`); between two stretches the
    // pet stands, and the idle loop paints its hold and one short gesture.
    // A match, an away pet, a covered one, a hidden document and an open input
    // leave both standing. The timer is in the shell's cleanup list, so a
    // remount starts one walk beside the machine and the drop removes it.
    let walk_state = state.clone();
    use_hook(move || {
        let mut pose = pose;
        let mut painted = painted;
        let path = path;
        let mut step = step;
        let grid = grid;
        let mut idle = idle;
        let mut stretch_end = stretch_end;
        let mut route_start = route_start;
        let presence = presence;
        let covered = covered;
        let pet_bond = pet_bond;
        let walk_state = walk_state.clone();
        let mut pending = walk_state.pet_preview;
        spawn(async move {
            let mut eval = dioxus::document::eval(&page_timer(WALK_MS, true));
            while let Ok(raw) = eval.recv::<String>().await {
                let page = PageTick::read(&raw);
                // A preview the page machine asked for (its after-meal and
                // greeting asks ride this tick) is stashed in Rust beside a
                // settings request instead of being spent by this tick: a
                // walking tick cannot play it, and the request must survive
                // until a stand does. A settings request already waiting
                // stands first.
                if page.preview.is_some() && pending.peek().is_none() {
                    pending.set(page.preview);
                }
                // A prohibited context discards the pending request on
                // purpose: a running match, a hidden page or the pet
                // switched off. Every other gate below only waits.
                if walk_state.in_game_peek() || !*pet_on.peek() || page.hidden {
                    let (still, _) = preview_step(*pending.peek(), false, true, false, true);
                    pending.set(still);
                    continue;
                }
                if !page.free() || !presence.peek().shows() || *covered.peek() {
                    continue;
                }
                // A static or a quiet drawing stands still: the machine keeps
                // feeding and touching beside it. A frame nobody advances
                // keeps its key and its place — except a pending preview,
                // which shows the milestone's one static frame and stays
                // there until a live drawing paints over it.
                if !walks(&pet_settings.peek(), page) {
                    let request = *pending.peek();
                    let earned = request.is_some_and(|request| {
                        preview_earned(&pet_bond.peek().progress(), request)
                    });
                    let (still, action) = preview_step(request, earned, false, false, false);
                    pending.set(still);
                    if let PreviewAction::Static(request) = action {
                        let (key, face) = preview_static_frame(request);
                        let standing = *pose.peek();
                        let frame = frame_posed(&standing, key, face);
                        if frame != *painted.peek() {
                            painted.set(frame);
                        }
                    }
                    continue;
                }
                // The cells of the last pass, read in place: a tick copies no
                // route, only one cell's pose.
                let path_now = path.peek();
                let mut reached = *pose.peek();
                let next = *step.peek() + 1;
                let mut end = *stretch_end.peek();
                // A route opens with the idle hold: the pet stands it out and
                // draws its first stretch only afterwards, so the hold and a
                // stretch always share the page (`ui/pet.js:672`).
                let opening = *route_start.peek() && idle.peek().holding();
                if end == 0 && path_now.len() >= 2 && !opening {
                    // The first stretch of a new route draws its own distance.
                    end = stretch_bound(next, path_now.len(), page.random);
                    stretch_end.set(end);
                    if *route_start.peek() {
                        // The opening hold is spent: the stand after this
                        // stretch starts in a fresh hold, like every later one.
                        route_start.set(false);
                        let spent = idle.peek().restart();
                        idle.set(spent);
                    }
                }
                let walking =
                    path_now.len() >= 2 && next < path_now.len() && next <= end && !opening;
                let next_frame = if walking {
                    step.set(next);
                    reached = pet::pose_along(&grid.peek(), path_now.as_slice(), next, reached.off);
                    frame_keyed(&reached, STRIDES[next % STRIDES.len()])
                } else {
                    // The stretch is walked: the pet stands, and the idle loop
                    // paints the hold and one short gesture. The opening hold
                    // paints the idle drawing only; the gesture belongs to the
                    // stands after a stretch.
                    let mut loop_now = *idle.peek();
                    let was = loop_now.gesture();
                    // A pending preview plays only here, in a stand: the
                    // gates above already kept a match, an away or covered
                    // pet, a hidden page, an open input and a static or
                    // quiet drawing out, and the bond must still have earned
                    // the milestone it names. The tick that consumes it
                    // clears the stash; a walking tick above left it waiting.
                    // It earns nothing itself.
                    let pending_request = *pending.peek();
                    let earned = pending_request.is_some_and(|request| {
                        preview_earned(&pet_bond.peek().progress(), request)
                    });
                    let (still, action) = preview_step(pending_request, earned, false, false, true);
                    pending.set(still);
                    let drawn = if let PreviewAction::Play(request) = action {
                        loop_now.play_preview(request.preview());
                        loop_now.advance(TICK_S, page.random)
                    } else if *route_start.peek() && loop_now.holding() {
                        loop_now.hold(TICK_S)
                    } else {
                        loop_now.advance(TICK_S, page.random)
                    };
                    idle.set(loop_now);
                    if was.is_some() && loop_now.gesture().is_none() {
                        // The gesture is over: the next stretch of the route
                        // starts, and the loop waits in its hold again.
                        idle.set(loop_now.restart());
                        stretch_end.set(0);
                    }
                    frame_posed(&reached, drawn.key, drawn.face)
                };
                if next_frame != *painted.peek() {
                    pose.set(reached);
                    painted.set(next_frame);
                }
            }
        });
    });
    // The page machine of this mount. Toggling the switch off releases it at
    // once, so `window.__companionPetHook` never names a dead machine; the
    // counters in `state()` prove one interval and one listener set afterwards.
    #[cfg(target_arch = "wasm32")]
    {
        let mount_state = state.clone();
        use_effect(move || {
            let on = *pet_on.read();
            // The seed is the store's current bond, read without subscribing:
            // a meal write must not remount the machine.
            let stored = mount_state
                .prefs()
                .peek()
                .get(PrefKeys::PET_BOND_V1)
                .map(str::to_owned);
            let bond = pet::Bond::read(stored.as_deref());
            let script = hook_script(bond.meals, bond.first_touch, bond.writable);
            spawn(async move {
                let _ = dioxus::document::eval("window.__companionPetDestroy?.();").await;
                if !on {
                    return;
                }
                // The bond spec seeds petBond_v1 by rewriting the preview
                // server's /ui/pet.js route (vite.next.config.mjs answers it
                // with an empty script; the old page's file is gone with
                // Ticket 63). Fetch it before the hook reads the store; a
                // missing route must not block. A static import would skip the
                // spec's rewrite. The script runs only once AppStorage exists,
                // so the rewritten body can seed the store.
                let _ = dioxus::document::eval(
                    r#"return await new Promise((resolve) => {
                         const node = document.createElement("script");
                         node.src = "/ui/pet.js";
                         node.onload = node.onerror = () => resolve(true);
                         document.head.appendChild(node);
                       });"#,
                )
                .await;
                let _ = dioxus::document::eval(&script).await;
            });
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // The desk build has no page `AppStorage`. The hook reads the store
        // snapshot through `peek` and writes through `store_set`/`flush`: the
        // same seam `use_storage_hook` uses for the settings page. A snapshot
        // that arrives after the hook started is pushed in; a bond the hook
        // wrote itself is never overwritten by that push.
        let verdict_state = state.clone();
        use_effect(move || {
            // The two records the machine reads, not the whole store: a write
            // of another key changes nothing the machine sees, so it pushes
            // nothing.
            let settings =
                serde_json::to_string(&*settings_text.read()).unwrap_or_else(|_| "null".to_owned());
            let bond =
                serde_json::to_string(&*bond_text.read()).unwrap_or_else(|_| "null".to_owned());
            // Reading the verdict subscribes the push to it: a downgrade after
            // a rolled-back write re-pushes without a storage change.
            let storage = verdict_state.storage_verdict.read().label();
            let _ = dioxus::document::eval(&format!(
                "window.__companionPetPrefs = {{ settings: {settings}, bond: {bond} }};\
                 window.__companionPetStorage = \"{storage}\";\
                 window.__companionPetSync?.(window.__companionPetPrefs.bond);"
            ));
        });
        let store_state = state.clone();
        let store_notice = notice;
        use_hook(move || {
            // One machine per mount, built from the bond the store holds now;
            // a later bond reaches it through `__companionPetSync`. Built in
            // the render, the ~24 KB script was formatted on every repaint and
            // thrown away by every one but the first.
            let script = {
                let bond = pet_bond.peek();
                hook_script_native(bond.meals, bond.first_touch, bond.writable)
            };
            let store_state = store_state.clone();
            let mut store_notice = store_notice;
            spawn(async move {
                let mut eval = dioxus::document::eval(&script);
                // A message the receiver cannot use must not end it: every
                // later write would then wait for an answer nobody sends. A
                // message with an id is answered fail-closed (the bond key was
                // rolled back), one without cannot be addressed at all. Only a
                // closed channel ends the loop - it answers `undefined`, which
                // serde reads as `null`, and an error is the channel's
                // `Finished`: re-polling a closed channel would spin the main
                // thread with no answer ever coming.
                loop {
                    let value = match eval.recv::<serde_json::Value>().await {
                        Ok(value) if !value.is_null() => value,
                        Ok(_) => break,
                        Err(_) => break,
                    };
                    match store_message(&value) {
                        StoreMessage::Notice { key } => store_notice.set(Some(key)),
                        StoreMessage::Invite => {
                            answer_invite(presence, measure_tick).await;
                        }
                        message => answer_store(&store_state, message).await,
                    }
                }
            });
        });
    }
    // Both builds release what they installed when the component drops: the
    // page machine with its interval and listeners, and the shell's own
    // bridges. A remount starts from nothing instead of a second timer.
    let document = use_hook(dioxus::document::document);
    use_drop(move || {
        let _ = document.eval(
            "window.__companionPetDestroy?.();\
             window.__companionPetShell?.splice(0).forEach((off) => off());"
                .to_owned(),
        );
    });
    rsx! {
        div {
            id: "pet-root",
            hidden: !shown,
            onkeydown: move |event| {
                // The shell root stops the key, so the document listener in
                // the hook never sees Enter. This one runs first.
                if event.key() != Key::Enter && event.key() != Key::Character(" ".to_owned()) {
                    return;
                }
                let _ = dioxus::document::eval(
                    r#"const target = document.activeElement;
                       const touch = document.getElementById("pet-touch");
                       if (target !== touch || !window.LoLPet) return;
                       window.LoLPet.offer();"#,
                );
            },
            "data-stage": "{stage}",
            "data-meals": "{meals}",
            "data-measured": "{reads.get()}",
            "data-walkable": "{walkable}",
            div {
                id: "pet-layer",
                "aria-hidden": "true",
                // Below the titlebar (`#window-titlebar` holds z-index 400,
                // `ui/style.css:72`); the pose has to clear it, which is what
                // the grid's hard rectangles do. The layer itself stays
                // click-through; only the targets take the pointer.
                style: "position: fixed; inset: 0; z-index: 60; pointer-events: none; overflow: hidden",
                div {
                    id: "pet-sprite",
                    // Away means painted by nobody: the sprite and its targets
                    // leave, the grass stays reachable.
                    hidden: !pet_shows(),
                    style: "position: absolute; width: 24px; height: 14px; left: 0; top: 0; transform: {frame.sprite}",
                    // The body is one `box-shadow` of 1 px squares, the frame
                    // `ui/pet.js:120` builds. Without it the layer is an empty
                    // box: the pet exists in the state and paints nothing. The
                    // key and its art move with the walk, so a stride is
                    // painted, not only a new place.
                    i {
                        "data-k": "{frame.key}",
                        style: "position: absolute; left: 0; top: 0; width: 1px; height: 1px; display: block; box-shadow: {frame.pixels}"
                    }
                }
                div { id: "pet-hearts", "aria-hidden": "true" }
                div { id: "pet-bubble", hidden: !bubbles, "aria-hidden": "true" }
                div { id: "pet-niche", hidden: !e4, "aria-hidden": "true" }
                div { id: "pet-fly", hidden: !e6, "aria-hidden": "true" }
                // No id: `#pet-horizon` is the settings switch, and the canvas is
                // only ever reached through the object that owns it (ui/pet.js:123).
                canvas { hidden: !horizon, "aria-hidden": "true" }
                div { id: "pet-sky", hidden: !e1, "aria-hidden": "true" }
            }
            div {
                id: "pet-interactions",
                style: "position: fixed; left: 0; top: 0; width: 100vw; height: 100vh; z-index: 61; pointer-events: none",
                // Fixed squares: the text label lived in the button and made the
                // target content-sized (109 x 16 px, overlapping the pet target
                // and failing axe target-size). ui/pet.js sets the same 32 px box
                // per frame and keeps the name in aria-label only; a coarse
                // pointer gets the 44 px box of ui/pet.js:306. The generic
                // button transition would ease every step of the invisible
                // targets over 150 ms: the target trails the sprite, and each
                // step keeps the compositor drawing frames.
                style { "#pet-interactions .pet-target{{position:absolute;left:0;top:0;pointer-events:auto;touch-action:none;background:transparent;border:0;padding:0;margin:0;width:32px;height:32px;color:var(--text);cursor:pointer;transition:none}}#pet-interactions .pet-target:focus:not(:focus-visible){{outline:none}}#pet-interactions button.pet-target:focus-visible{{outline:1px dashed var(--text);outline-offset:1px}}#pet-layer .pet-heart{{position:absolute;width:1px;height:1px;pointer-events:none}}@media (pointer: coarse){{#pet-interactions .pet-target{{width:44px;height:44px}}}}" }
                button {
                    id: "pet-grass",
                    class: "pet-target pet-grass-target",
                    r#type: "button",
                    hidden: true,
                    "data-pet-grass": "0",
                    "data-food-id": "1",
                    style: "left: 0; top: 0; transform: {frame.grass}",
                    "aria-label": i18n_ctx::tr(lang, "pet.grass").as_ref(),
                    // The tuft itself: the same 1 px shadow trick as the body,
                    // with the hand-made plant list of `ui/pet.js:127`.
                    i {
                        "aria-hidden": "true",
                        style: "position: absolute; left: 0; top: 0; width: 1px; height: 1px; display: block; box-shadow: {pet::PLANT_SPRITE}"
                    }
                }
                button {
                    id: "pet-touch",
                    class: "pet-target",
                    r#type: "button",
                    hidden: true,
                    style: "left: 0; top: 0; transform: {frame.touch}",
                    "aria-label": i18n_ctx::tr(lang, "pet.touch").as_ref()
                }
            }
            // The machine names the key, the shell draws the translation (as
            // ui/pet.js did in its settings card, pet.js:980). Deviation: the
            // line is a fixed status band over the page, so it is visible when
            // the settings card is not; it uses the surface tokens instead of
            // raw colours.
            p {
                id: "pet-notice",
                role: "status",
                hidden: notice.read().is_none_or(str::is_empty),
                style: "position: fixed; left: 16px; bottom: 16px; z-index: 62; margin: 0; max-width: 24rem; padding: 4px 8px; border-radius: 6px; border: 1px solid var(--line); background: var(--card); color: var(--text); font-size: 12px; line-height: 1.35; pointer-events: none",
                {i18n_ctx::tr(lang, notice.read().unwrap_or_default()).to_string()}
            }
        }
    }
}

/// The fields `pet-bond.spec.js` and `preview.spec.js` read off `window.LoLPet`.
/// Enter runs the same machine: a meal counts only after `petBond_v1` kept it,
/// and the first touch waits for six meals plus its own write. `writable` is
/// the verdict the shell read from the store (`Bond::read`): a record of a
/// newer app is never rebuilt, so neither read nor save nor offer may write.
pub fn hook_script(meals: u32, first_touch: bool, writable: bool) -> String {
    machine_script(meals, first_touch, writable, WEB_STORE, WEB_DEGRADED)
}

/// The same machine for the desk build, whose page has no `AppStorage`. The
/// record is read from the store snapshot the shell pushes into
/// `window.__companionPetPrefs`; a write travels over the eval channel to
/// `store_set` and is answered with the keys `flush` rolled back. The shell
/// carries the storage verdict (`state.rs` sets it at boot and on the first
/// rolled-back write) into `window.__companionPetStorage`, so this machine
/// claims the memory store only when the shell says so.
pub fn hook_script_native(meals: u32, first_touch: bool, writable: bool) -> String {
    machine_script(meals, first_touch, writable, NATIVE_STORE, NATIVE_DEGRADED)
}

/// The web build's degraded probe: `AppStorage.isDegraded` of ui/storage.js:30.
/// A memory store keeps this session's bond and writes nothing durable, so the
/// machine reports `memory` and says so in `#pet-notice`.
const WEB_DEGRADED: &str = r#"const degraded = () => { try { return window.AppStorage?.isDegraded === true; } catch { return false; } };"#;

/// The desk build's answer to the same question: there is no page
/// `AppStorage`, so the probe reads the verdict the shell pushes into
/// `window.__companionPetStorage` (`state.rs` `StorageVerdict`). A missing
/// push answers `false`, like the machine before the shell has spoken. The
/// web path keeps `WEB_DEGRADED`.
const NATIVE_DEGRADED: &str =
    r#"const degraded = () => window.__companionPetStorage === "memory";"#;

/// The web store: `AppStorage` is the read the Live Suite drives; the write
/// travels on `WEB_BRIDGE`, the one channel that also serves
/// `AppStorage.flush()`. `AppStorage.setItem` writes over another channel, so a
/// flush could reach `store_set` before the write did and report `[]` for a
/// write the queue rolled back later, which counted a meal. An optimistic
/// mirror is no proof that a write stayed.
const WEB_STORE: &str = r#"const store = {
  get: (key) => { try { return window.AppStorage ? window.AppStorage.getItem(key) : null; } catch { return null; } },
  persist: async (key, text) => {
    // The memory store of ui/storage.js keeps the value for this session and
    // writes nothing durable: it never reaches the shell's queue.
    if (degraded()) { try { window.AppStorage.setItem(key, text); return true; } catch { return false; } }
    // Without the bridge nothing can keep the write.
    if (typeof window.__companionPetSet !== "function") return false;
    // A failure of another key does not revoke this one.
    const failed = await window.__companionPetSet(key, text);
    return Array.isArray(failed) && !failed.includes(key);
  }
};"#;

/// The web bridge: one channel for the machine's writes, its notice and the
/// page's flush. A write issued before a flush is handled before it, so the
/// flush waits for the queue instead of answering a list it has not seen yet.
/// The answers name the keys the queue rolled back
/// (`__companionPetStoreAnswer`, `__companionFlushQueue`), never the page's
/// optimistic mirror. Compiled for the host too, so its notice sender stays
/// testable off the browser; only the wasm build evaluates it.
#[cfg(any(test, target_arch = "wasm32"))]
const WEB_BRIDGE: &str = r#"window.__companionFlushQueue = [];
window.__companionPetAnswers = new Map();
window.__companionPetSeq = 0;
window.__companionFlush = () => new Promise((resolve) => {
  window.__companionFlushQueue.push(resolve);
  dioxus.send("flush");
});
window.__companionPetSet = (key, value) => new Promise((resolve) => {
  const id = ++window.__companionPetSeq;
  window.__companionPetAnswers.set(id, resolve);
  dioxus.send({ op: "set", key, value, id });
});
// The machine of the web build runs in its own eval, whose channel nobody
// reads: its notice key and its request for the entry travel over this one,
// like its writes.
window.__companionPetNotice = (key) => dioxus.send({ op: "notice", key });
window.__companionPetInvite = () => dioxus.send({ op: "invite" });
window.__companionPetStoreAnswer = (id, failed) => {
  const done = window.__companionPetAnswers.get(id);
  if (done) { window.__companionPetAnswers.delete(id); done(failed); }
};
return true;"#;

/// The desk store: the shell owns the values and the queue. `store_set` writes
/// the mirror and queues the backend write, `flush` answers with the keys it
/// rolled back, and `peek` is the initial read.
const NATIVE_STORE: &str = r#"const memory = { bond: null };
let seq = 0, wrote = false;
const answers = new Map();
window.__companionPetStoreAnswer = (id, failed) => {
  const done = answers.get(id);
  if (done) { answers.delete(id); done(failed); }
};
// A snapshot that arrives after the hook started: adopted only while the
// hook has not written a bond of its own. The pushed storage verdict
// (`window.__companionPetStorage`) applies whatever the hook wrote: a
// foreign record or a refused write keeps its stronger verdict, otherwise
// the shell's claim stands.
window.__companionPetSync = (text) => {
  if (!wrote) { memory.bond = text; bond = read(); }
  const pushed = window.__companionPetStorage;
  if (storageStatus !== "invalid" && storageStatus !== "error") {
    storageStatus = pushed === "memory" ? "memory" : (degraded() ? "memory" : "ready");
  }
  applyMode();
};
const store = {
  get: (key) => key === SETTINGS
    ? ((window.__companionPetPrefs || {}).settings ?? null)
    : memory.bond,
  persist: async (key, text) => {
    const failed = await new Promise((resolve) => {
      const id = ++seq;
      answers.set(id, resolve);
      dioxus.send({ op: "set", key, value: text, id });
    });
    if (!Array.isArray(failed) || failed.includes(key)) return false;
    memory.bond = text;
    wrote = true;
    return true;
  }
};"#;

fn machine_script(
    meals: u32,
    first_touch: bool,
    writable: bool,
    store: &str,
    degraded: &str,
) -> String {
    // The milestone table and the meal bound come from core, interpolated
    // once: the page machine derives its flags and the shell reads the same
    // thresholds for the stage, so neither side keeps a second list.
    let rules = pet::milestone_rules_js();
    let u32_max = u32::MAX;
    let meals_of = |id: &str| pet::milestone_by_id(id).expect("the milestone table").meals;
    let stage_skeptical = meals_of("firstMeal");
    let stage_familiar = meals_of("familiarMeals");
    let stage_tame = meals_of("tameMeals");
    let stage_connected = meals_of("connectedBond");
    format!(
        r##"(() => {{
  if (window.__companionPetHook) return;
  window.__companionPetHook = true;
  const KEY = "petBond_v1", SETTINGS = "petSettings_v1";
  // Everything this mount installs: one teardown per interval, listener and
  // observer. `state()` reports the totals, so a remount can be counted.
  let intervals = 0, listeners = 0;
  const offs = [];
  const on = (target, type, handler, options) => {{
    target.addEventListener(type, handler, options);
    listeners += 1;
    offs.push(() => target.removeEventListener(type, handler, options));
  }};
  const every = (fn, ms) => {{
    const id = setInterval(fn, ms);
    intervals += 1;
    offs.push(() => clearInterval(id));
    return id;
  }};
  const observe = (observer, options) => {{
    observer.observe(document.documentElement, options);
    offs.push(() => observer.disconnect());
  }};
  const seed = {{ schemaVersion: 1, mealsAccepted: {meals}, firstTouch: {first_touch}, milestones: {{}} }};
  // A record of a newer app is read-only: it stays as stored, and nothing in
  // this hook writes over it.
  let bondWritable = {writable};
  // The build's own degraded verdict (see `WEB_DEGRADED`/`NATIVE_DEGRADED`):
  // the web page can carry a memory store, the desk page cannot.
  {degraded}
  let storageStatus = degraded() ? "memory" : "ready";
  {store}
  const read = () => {{
    let raw = null;
    try {{ raw = store.get(KEY); }} catch {{ raw = null; }}
    if (raw == null) return {{ ...seed }};
    try {{
      const value = JSON.parse(raw);
      const milestones = value && value.milestones;
      const valid = value && value.schemaVersion === 1
        && Number.isSafeInteger(value.mealsAccepted) && value.mealsAccepted >= 0 && value.mealsAccepted <= {u32_max}
        && typeof value.firstTouch === "boolean"
        && milestones !== null && typeof milestones === "object" && !Array.isArray(milestones)
        && Object.values(milestones).every((flag) => typeof flag === "boolean");
      if (!valid) throw new Error("foreign bond");
      bondWritable = true;
      storageStatus = degraded() ? "memory" : "ready";
      // `lastMealAt` is additive and belongs to the record: without it a
      // reload lifts the meal cooldown (ui/pet.js:299 restores it the same
      // way).
      const parsed = {{ schemaVersion: 1, mealsAccepted: value.mealsAccepted, firstTouch: value.firstTouch, milestones: {{ ...milestones }} }};
      if (Number.isFinite(value.lastMealAt)) parsed.lastMealAt = value.lastMealAt;
      return parsed;
    }} catch {{
      bondWritable = false;
      storageStatus = "invalid";
      return {{ ...seed }};
    }}
  }};
  const settings = () => {{
    try {{ return JSON.parse(store.get(SETTINGS) || "null") || {{}}; }} catch {{ return {{}}; }}
  }};
  let bond = read();
  let activity = "idle", input = null, mode = "static", x = 34, y = 40, op = 1, hard = 0, walkable = 0;
  let food = [{{ id: "1", slot: 0, reserved: false }}], nextFood = 2;
  let pointer = null, suppress = 0, writing = false, wired = false;
  let spawn = 0, spawnAt = 60;
  // The visible seconds of ui/pet.js `R.active` and the two stamps its
  // cooldowns compare against (ui/pet.js:37, :297). The one-second tick is the
  // clock, so a hidden window and a match pause it like the frame loop.
  const FEED_COOLDOWN = 30, TOUCH_COOLDOWN = 2;
  let active = 0, lastMeal = -Infinity, lastTouch = -Infinity;
  // The notice the bond text of ui/pet.js shows (`R.message`): `pet.full`,
  // `pet.shy`, `pet.invite` and the two confirmations.
  let message = "";
  if (Number.isFinite(bond.lastMealAt)) lastMeal = -Math.max(0, (Date.now() - bond.lastMealAt) / 1000);
  const announce = (key) => {{ message = key; showNotice(currentNotice()); }};
  const grass = () => document.getElementById("pet-grass");
  const touch = () => document.getElementById("pet-touch");
  // The milestone rules of core (`pet::milestone_rules_js`): id, meal
  // threshold, touch condition and announcement key, in progression order.
  // A write derives its flags through them in the same record, so an old
  // record gains the milestones its counts already proved at its next meal
  // or touch and never through a write of its own; unknown flags ride
  // along untouched.
  const MILESTONE_RULES = {rules};
  const MAX_MEALS = {u32_max};
  const deriveMilestones = (candidate) => {{
    const milestones = {{ ...candidate.milestones }};
    for (const rule of MILESTONE_RULES) {{
      if (candidate.mealsAccepted >= rule.meals && (!rule.touch || candidate.firstTouch)) milestones[rule.id] = true;
    }}
    return milestones;
  }};
  // The highest prerequisite milestone the candidate newly proves, counted
  // from the counts alone: a record that already proved a milestone
  // announces it never again, however late its flags are written. The two
  // confirmations keep their own lines (`pet.accepted`, `pet.petted`).
  const highestFresh = (before, after) => {{
    let found = null;
    for (const rule of MILESTONE_RULES) {{
      if (rule.id === "firstMeal" || rule.id === "firstTouch") continue;
      const was = before.mealsAccepted >= rule.meals && (!rule.touch || before.firstTouch);
      const is = after.mealsAccepted >= rule.meals && (!rule.touch || after.firstTouch);
      if (is && !was) found = rule;
    }}
    return found;
  }};
  const stage = () => bond.mealsAccepted >= {stage_connected} && bond.firstTouch ? "connected" : bond.mealsAccepted >= {stage_tame} ? "tame" : bond.mealsAccepted >= {stage_familiar} ? "familiar" : bond.mealsAccepted >= {stage_skeptical} ? "skeptical" : "stranger";
  // The presence clock of the shell (`Presence` in companion-core): while the
  // pet is away nobody can touch it, the grass stays reachable.
  const present = () => (window.__companionPetPresence ?? "in") !== "off";
  // A control that newly covers the pose sends the pet off (ui/pet.js:614):
  // the shell's measure pass reports it, and the pet paints nothing then.
  const covered = () => window.__companionPetCovered === true;
  // `available()` of ui/pet.js:304: on the page, in its stay, not covered.
  const shown = () => present() && !covered();
  // Whether the last `applyMode` pass still saw the pet shown: the
  // transition into an appearance is the connected bond's greeting cue.
  let wasShown = false;
  const cancel = () => {{
    // A held pointer is released with the input: the capture belongs to the
    // target, and a drop behind a cover must not reach the machine.
    const capture = input?.capture, held = pointer;
    input = null; pointer = null; activity = "idle";
    food.forEach((item) => {{ item.reserved = false; }});
    try {{
      if (capture && held != null && capture.hasPointerCapture?.(held)) capture.releasePointerCapture(held);
    }} catch {{ /* a target that left the page holds nothing */ }}
    document.getElementById("pet-hearts")?.replaceChildren();
  }};
  const quiet = () => document.getElementById("anim-toggle")?.checked === false;
  const reducedQuery = () => window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches === true;
  const applyMode = () => {{
    const stored = settings();
    const animOn = document.documentElement.classList.contains("no-anim") === false && !quiet();
    // `?pet=off` is the URL opt-out of ui/pet.js:5. The web build renders no
    // layer for it; the desk build has no URL of its own and reads it here.
    const urlOff = new URLSearchParams(location.search).get("pet") === "off";
    // `mode()` of ui/pet.js:294 puts a running match above every switch:
    // off wins over quiet, static and normal alike.
    if (stored.on === false || urlOff || window.__companionMatch) mode = "off";
    else if (!animOn) mode = "static-quiet";
    else if (stored.reduce === "on" || (stored.reduce === "auto" && reducedQuery())) mode = "static";
    else mode = "normal";
    const off = mode === "off";
    // A covered or an off pet cannot be fed: the input of the page ends with
    // the cover (`ui/pet.js:614` sends the pet off, `cancelInteraction` ends
    // the input with it). A selected tuft is returned and a held pointer is
    // released, so nothing behind the cover can still bite.
    if (off || covered()) cancel();
    const hour = new URLSearchParams(location.search).has("pethour");
    document.documentElement.dataset.pethour = hour ? "1" : "0";
    const root = document.getElementById("pet-root");
    if (root) root.hidden = off;
    const node = grass();
    // An eaten tuft comes back only through the regrowth tick, never through a
    // mode change.
    if (node) node.hidden = off || stored.e5 === false || !food.length;
    const target = touch();
    // A covered or an absent pet cannot be touched; the grass stays reachable.
    if (target) target.hidden = off || !shown();
    showNotice(currentNotice());
    // The greeting of the connected bond: on the transition into a visible
    // appearance the preview channel asks for GREET once. The shell plays
    // it through the same walk-tick gates as a settings preview (a match,
    // a hidden page, a quiet or reduced drawing and the off switch keep
    // it from playing), and earns nothing itself.
    const nowShown = shown();
    if (nowShown && !wasShown) {{
      const connected = MILESTONE_RULES.find((rule) => rule.id === "connectedBond");
      if (!window.__companionPetPreview && connected && bond.firstTouch && bond.mealsAccepted >= connected.meals) window.__companionPetPreview = "connectedBond";
    }}
    wasShown = nowShown;
  }};
  // The line `#pet-notice` shows (`ui/pet.js:332`): the storage verdict wins
  // over the machine's own message.
  const currentNotice = () => storageStatus === "invalid" ? "pet.invalidBond"
    : storageStatus === "error" ? "pet.storageError"
    : storageStatus === "memory" ? "pet.memoryOnly"
    : (message || "");
  // The shell draws the translation, so the page only names the key; an empty
  // key clears the line. One message per change, never one per frame. The web
  // build's machine has no channel of its own, so the notice travels over the
  // bridge that also owns the writes; the desk machine is its own channel.
  let noticeKey = "";
  const showNotice = (key) => {{
    const next = key || "";
    if (next === noticeKey) return;
    noticeKey = next;
    try {{
      if (typeof window.__companionPetNotice === "function") {{ window.__companionPetNotice(next); return; }}
      dioxus.send({{ op: "notice", key: next }});
    }} catch {{ /* a released channel paints no line */ }}
  }};
  const save = async (next) => {{
    // A foreign record is never rewritten, not even after a refused offer.
    if (!bondWritable) return false;
    const text = JSON.stringify(next);
    if (!(await store.persist(KEY, text))) {{ storageStatus = "error"; showNotice(currentNotice()); return false; }}
    bond = JSON.parse(text);
    storageStatus = degraded() ? "memory" : "ready";
    showNotice(currentNotice());
    return true;
  }};
  const hearts = (count) => {{
    const host = document.getElementById("pet-hearts");
    if (!host) return;
    host.replaceChildren();
    for (let i = 0; i < count; i++) {{
      const node = document.createElement("i");
      node.className = "pet-heart";
      host.appendChild(node);
    }}
  }};
  const hide = () => {{
    const node = grass(), target = touch();
    if (node) node.hidden = true;
    if (target) target.hidden = true;
  }};
  const markGrass = () => {{
    // One target stands for the first tuft there is; the id follows it so a
    // refused drop and a regrown tuft are told apart.
    const node = grass();
    if (!node) return;
    const first = food[0];
    if (!first) {{ node.hidden = true; return; }}
    node.hidden = false;
    node.dataset.petGrass = String(first.slot);
    node.dataset.foodId = first.id;
  }};
  const regrow = () => {{
    // Growing needs visible time: a hidden window, a match and the off switch
    // pause it. Two tufts are the cap and the wait is 45-75 s, like
    // ui/pet.js:520-523. The same visible second advances the cooldown clock.
    if (mode === "off" || document.hidden) return;
    active += 1;
    if (settings().e5 === false || food.length >= 2) return;
    spawn += 1;
    if (spawn < spawnAt) return;
    const slot = [0, 1].find((value) => !food.some((item) => item.slot === value)) ?? 0;
    food.push({{ id: String(nextFood++), slot, reserved: false }});
    spawn = 0;
    spawnAt = 45 + Math.random() * 30;
    markGrass();
  }};
  // The page cannot enter itself: `planEnter` of ui/pet.js:671 is the shell's
  // presence clock, so an offer to an away pet asks that clock for the entry.
  // The tuft and a held pointer stay with the input, so the meal follows as
  // soon as the pet is on the page. The web machine's own channel is unread,
  // so the request travels over the bridge like its notice.
  const requestEntry = () => {{
    try {{
      if (typeof window.__companionPetInvite === "function") {{ window.__companionPetInvite(); return; }}
      dioxus.send({{ op: "invite" }});
    }} catch {{ /* a released channel enters nothing */ }}
  }};
  const invite = () => {{
    // Grass offered while the pet is away invites it back instead of feeding
    // it (ui/pet.js:719): the notice and the milestone land at the offer, the
    // entry at the shell's presence clock. The selected tuft waits for it, so
    // the offer that invited the pet is also the meal it eats.
    if (present()) return;
    announce("pet.invite");
    requestEntry();
    if (!bondWritable || bond.milestones.invitation) return;
    void save({{ ...bond, milestones: {{ ...bond.milestones, invitation: true }} }});
  }};
  const selectTuft = () => {{
    const item = food[0];
    if (!item) return;
    item.reserved = true;
    input = {{ kind: "selected", food: item }};
    invite();
  }};
  const commit = async () => {{
    // One drop, one write: the acknowledgement is pending while a duplicate
    // `pointerup`, a lost capture and a `click` behind the drop can still
    // arrive, and `activity` is the page's own `R.action` guard — none of
    // them may issue a second `petBond_v1`.
    if (!input || mode === "off" || activity === "feeding") return;
    if (!bondWritable) {{ cancel(); return; }}
    // An away pet cannot eat: the offer invites it back instead.
    if (!present()) {{ invite(); cancel(); return; }}
    // A second meal inside the cooldown keeps the tuft and says the pet is
    // full (ui/pet.js:459).
    if (active - lastMeal < FEED_COOLDOWN) {{ announce("pet.full"); cancel(); return; }}
    activity = "feeding";
    const eaten = input.food;
    // The meal stamps its own time and records the milestone, like
    // ui/pet.js:467. The count saturates at the bound both validators
    // accept, so a record at `u32::MAX` stays writable and counts no meal
    // past it; the derived flags ride this one write.
    const candidate = {{ ...bond, mealsAccepted: Math.min(bond.mealsAccepted + 1, MAX_MEALS), lastMealAt: Date.now() }};
    candidate.milestones = deriveMilestones(candidate);
    const next = candidate;
    const fresh = highestFresh(bond, next);
    if (await save(next)) {{
      food = food.filter((item) => item !== eaten);
      lastMeal = active;
      // ui/pet.js:473: the sixth meal is the invitation, a meal in the memory
      // store says that it stays in this session. Both outrank a milestone
      // line; otherwise the highest newly earned milestone speaks, and a
      // plain meal keeps its confirmation.
      announce(next.mealsAccepted === 6 ? "pet.invite" : degraded() ? "pet.memoryOnly" : fresh ? fresh.key : "pet.accepted");
      // The after-meal effects of the milestone table ride the settings
      // preview's channel (`window.__companionPetPreview`): the walk tick
      // reads and clears it, and the shell plays it only in a stand under
      // the preview gates, with the bond re-checked there. GROOM at the
      // shared-meals threshold stands instead of the curious pose; a
      // pending settings preview is never overwritten.
      const sharedRule = MILESTONE_RULES.find((rule) => rule.id === "sharedMeals25");
      const familiarRule = MILESTONE_RULES.find((rule) => rule.id === "familiarMeals");
      if (!window.__companionPetPreview && sharedRule && next.firstTouch && next.mealsAccepted >= sharedRule.meals) window.__companionPetPreview = "sharedMeals25";
      else if (!window.__companionPetPreview && familiarRule && next.mealsAccepted >= familiarRule.meals) window.__companionPetPreview = "familiarMeals";
    }} else {{
      // ui/pet.js:474-476 returns only the tuft that was bitten: a regrown
      // second tuft must survive a refused write and the returned one keeps
      // its id.
      eaten.reserved = false;
      eaten.cancelled = false;
      food = [eaten, ...food.filter((item) => item !== eaten)];
    }}
    input = null; pointer = null;
    markGrass();
    // The sixth meal must not count as the touch on the same key.
    await new Promise((resolve) => setTimeout(resolve, 0));
    activity = "idle";
  }};
  const pet = async () => {{
    if (mode === "off" || !shown() || writing) return;
    writing = true;
    try {{ await offer(); }} finally {{ writing = false; }}
  }};
  const offer = async () => {{
    if (mode === "off" || !shown()) return;
    if (!bondWritable) {{ cancel(); return; }}
    if (input) {{ await commit(); return; }}
    // The touch cooldown of ui/pet.js:501 runs before the shy branch.
    if (active - lastTouch < TOUCH_COOLDOWN) return;
    lastTouch = active;
    // Before the sixth meal the pet is shy instead of petted
    // (ui/pet.js:504).
    if (bond.mealsAccepted < 6) {{ announce("pet.shy"); return; }}
    if (bond.firstTouch) return;
    // The first touch records its milestone in the same write
    // (ui/pet.js:509), with every milestone the touch proves now derived
    // beside it. Its own line below outranks theirs.
    const candidate = {{ ...bond, firstTouch: true }};
    candidate.milestones = deriveMilestones(candidate);
    const next = candidate;
    activity = "petting";
    if (await save(next)) {{
      announce("pet.petted");
      hearts(settings().reduce === "on" ? 1 : 3);
    }}
    activity = "idle"; input = null;
  }};
  const onGrass = (event) => {{
    if (event.button !== 0 || event.isPrimary === false || pointer || mode === "off") return;
    const item = food[0];
    if (!item) return;
    suppress = 0;
    item.reserved = true;
    // The capture host travels with the input: after a layout rebuild the
    // release still has to reach the element that holds the pointer, and a
    // document-level `pointerup` has no capture of its own (ui/pet.js:583).
    input = {{ kind: "pressed", food: item, x: event.clientX, y: event.clientY, ox: event.clientX, oy: event.clientY, touch: event.pointerType === "touch", capture: event.currentTarget }};
    pointer = event.pointerId;
    try {{ event.currentTarget.setPointerCapture?.(event.pointerId); }} catch {{ cancel(); }}
    // An away pet is invited by the tuft the pointer picks up: the entry is
    // asked for here, not at the drop, so the held pointer finds the pet on
    // the page and the drop counts the meal (`ui/pet.js:719`).
    invite();
    event.stopPropagation();
  }};
  const onMove = (event) => {{
    if (!input || pointer !== event.pointerId) return;
    if (event.buttons === 0) {{ cancel(); return; }}
    input.x = event.clientX; input.y = event.clientY;
    if (Math.hypot(input.x - input.ox, input.y - input.oy) > 5) input.kind = "dragging";
    event.stopPropagation();
  }};
  const onUp = async (event) => {{
    if (mode === "off") {{ cancel(); return; }}
    if (!input || pointer !== event.pointerId) return;
    const held = input, capture = held.capture;
    const dragging = held.kind === "dragging";
    const box = touch()?.getBoundingClientRect();
    const hit = box && event.clientX >= box.left && event.clientX <= box.right && event.clientY >= box.top && event.clientY <= box.bottom;
    const moved = Math.hypot(event.clientX - held.ox, event.clientY - held.oy) > 5;
    held.x = event.clientX; held.y = event.clientY;
    // The pointer is spent here, before any await: a second `pointerup`, a
    // `lostpointercapture` of the release below or a `click` behind it can no
    // longer reach this drop (ui/pet.js:565-598).
    pointer = null;
    suppress = performance.now() + 350;
    try {{
      // Finish before releasing: after the commit, the capture is no cancel.
      if (dragging && moved && hit) await commit();
      else if (dragging && moved && held.touch) cancel();
      else if (input) {{ input.kind = "selected"; invite(); }}
    }} finally {{
      if (capture?.hasPointerCapture?.(event.pointerId)) capture.releasePointerCapture(event.pointerId);
      event.stopPropagation();
    }}
  }};
  const wire = () => {{
    const node = grass(), target = touch();
    // One wiring per machine: the flag lives here, not on the DOM, so a
    // remount is not blocked by the marker of a released machine.
    if (!node || wired) return false;
    wired = true;
    on(node, "pointerdown", onGrass);
    on(document, "pointermove", onMove);
    on(document, "pointerup", onUp);
    on(node, "pointercancel", () => {{ if (pointer != null) cancel(); }});
    // A lost capture counts only while its pointer is still held: the drop
    // above cleared it before the release, so the same event is no cancel.
    on(node, "lostpointercapture", (event) => {{ if (pointer === event.pointerId) cancel(); }});
    on(node, "click", (event) => {{
      event.stopPropagation();
      if (performance.now() < suppress || input) return;
      selectTuft();
    }});
    // Bound on the document: the buttons can be replaced after this wire runs.
    on(document, "keydown", (event) => {{
      if (event.key !== "Enter" && event.key !== " ") return;
      if (event.target === grass()) {{
        event.preventDefault();
        event.stopPropagation();
        selectTuft();
      }}
      if (event.target === touch() || document.activeElement === touch()) {{
        // Captured here, so the shell's own Enter handler never runs a second
        // offer that would overwrite the notice this one set.
        event.preventDefault();
        event.stopPropagation();
        suppress = 0; void pet();
      }}
    }}, true);
    if (target) {{
      on(target, "pointerdown", (event) => {{
        if (event.isPrimary === false || event.button !== 0 || pointer != null) return;
        suppress = 0;
      }});
      on(target, "click", (event) => {{
        event.stopPropagation();
        if (performance.now() >= suppress && pointer == null) void pet();
      }});
    }}
    // The pet's targets float on the fixed layer above the app. A wheel over
    // one of them must scroll what the wheel would have hit without the pet —
    // the nearest scrollable ancestor under the point — or the page under the
    // cursor goes dead. The chain stops at an edge whose `overscroll-behavior`
    // forbids chaining, so a contained list never bleeds into `main`.
    const interactions = document.getElementById("pet-interactions");
    if (interactions) {{
      on(interactions, "wheel", (event) => {{
        if (event.deltaY === 0 || event.defaultPrevented) return;
        const dy = event.deltaMode === 1 ? event.deltaY * 16 : event.deltaY;
        const under = document
          .elementsFromPoint(event.clientX, event.clientY)
          .find((node) => !node.closest("#pet-interactions, #pet-layer, #pet-sky"));
        for (
          let scroller = under;
          scroller && scroller !== document.documentElement;
          scroller = scroller.parentElement
        ) {{
          if (scroller.scrollHeight - scroller.clientHeight > 1) {{
            const before = scroller.scrollTop;
            scroller.scrollTop = before + dy;
            if (scroller.scrollTop !== before) {{
              event.preventDefault();
              return;
            }}
            const behavior = getComputedStyle(scroller).overscrollBehaviorY;
            if (behavior === "contain" || behavior === "none") return;
          }}
        }}
      }}, {{ passive: false }});
    }}
    on(document, "keydown", (event) => {{
      if (event.key === "Escape" && input) {{ event.preventDefault(); cancel(); }}
    }});
    const drawer = document.getElementById("customize-btn");
    if (drawer) on(drawer, "click", () => {{ cancel(); hide(); }});
    on(document, "keydown", (event) => {{
      if (event.key === "Escape") applyMode();
    }});
    // The settings card mounts with its tab, which can come long after this
    // wire; `change` bubbles, so one document listener covers every switch and
    // every radio of the card instead of listeners on controls that are not
    // there yet.
    on(document, "change", (event) => {{
      const control = event.target;
      if (!control || !control.closest || !control.closest("#pet-settings-card, #anim-toggle")) return;
      if (control.id === "pet-on") cancel();
      // Restoring animations clears no-anim only. An explicit reduce stays.
      applyMode();
    }});
    // The shell writes `no-anim` to <html> in an effect, i.e. after the change
    // listener above ran; the pet follows the class itself (ui/theme.js toggles
    // it synchronously, this shell does not).
    observe(new MutationObserver(applyMode), {{ attributes: true, attributeFilter: ["class"] }});
    // One one-second tick stands for the frame loop of ui/pet.js: the grass
    // window is 45-75 s, so a second of resolution is enough and costs no
    // frame budget during a match (the tick returns while the pet is off).
    every(regrow, 1000);
    applyMode();
    return true;
  }};
  // Releases everything this mount installed. The shell calls it when the
  // component drops and before a remount, so the guard above never names a
  // machine that no longer listens.
  const destroy = () => {{
    offs.splice(0).forEach((off) => off());
    intervals = 0; listeners = 0;
    window.__companionPetHook = false;
    window.LoLPet = undefined;
    window.__companionPetBusy = undefined;
    if (window.__companionPetDestroy === destroy) window.__companionPetDestroy = undefined;
    if (window.__companionPetPresenceChanged === applyMode) window.__companionPetPresenceChanged = undefined;
    if (window.__companionPetCoverageChanged === applyMode) window.__companionPetCoverageChanged = undefined;
  }};
  window.__companionPetDestroy = destroy;
  if (!wire()) {{
    const wait = new MutationObserver(() => {{ if (wire()) wait.disconnect(); }});
    observe(wait, {{ childList: true, subtree: true }});
  }}
  // The shell's presence clock pushes the phase; the pet reads it in
  // `present()` and hides its target when it is away. A coverage change runs
  // the same pass, so a newly covering control takes the target with it.
  window.__companionPetPresenceChanged = applyMode;
  window.__companionPetCoverageChanged = applyMode;
  // An open input or a running action holds the pet: the shell's stay clock
  // and the walk pause there (`ui/pet.js:703`), and so does the page's own
  // frame loop.
  window.__companionPetBusy = () => Boolean(input || activity !== "idle");
  // The tuft has one target. Its origin is the only position there is, so the
  // state reports that instead of a page coordinate nothing paints.
  const foodTarget = (id) => {{
    const node = grass();
    if (!node || node.hidden || node.dataset.foodId !== id) return null;
    const box = node.getBoundingClientRect();
    return box.width > 0 ? {{ x: Math.round(box.x), y: Math.round(box.y) }} : null;
  }};
  window.LoLPet = {{
    state: () => ({{
      phase: mode === "off" || !shown() ? "off" : "in", layer: "fg",
      x: window.__companionPetPose?.x ?? x, y: window.__companionPetPose?.y ?? y,
      op: mode === "off" || !shown() ? 0 : op,
      hard: window.__companionPetPose?.hard ?? hard, walkable: window.__companionPetPose?.walkable ?? walkable,
      passes: window.__companionPetPasses ?? 0,
      // A pass bumps `passes` when it starts; only a pass that installed a
      // pose bumps `posed`, so a page can wait for a placement instead of a
      // request.
      posed: window.__companionPetPosed ?? 0,
      intervals, listeners,
      bond: {{ mealsAccepted: bond.mealsAccepted, firstTouch: bond.firstTouch, stage: stage(), milestones: {{ ...bond.milestones }} }},
      activity, input: input?.kind || "none", mode,
      // `storage` is the store's verdict (ui/pet.js:21): a broken record is
      // read-only and a refused write is an error; a memory-only store is the
      // web path's verdict (`WEB_DEGRADED`), the desk build reports the
      // queue's.
      storage: storageStatus, writable: bondWritable,
      notice: currentNotice() || null,
      food: food.map(({{ id, slot, reserved }}) => ({{ id, slot, reserved, pos: foodTarget(id) }}))
    }}),
    // ui/pet.js:1019: the flag is the whole state of a match; the mode follows
    // from `applyMode()`, so a released match returns to the stored mode.
    setMatchActive: (value) => {{ window.__companionMatch = !!value; input = null; pointer = null; activity = "idle"; if (window.__companionMatch) cancel(); applyMode(); }},
    measure: () => window.__companionPetMeasured || {{ hard: [], walk: [] }},
    refresh: () => {{ bond = read(); applyMode(); }},
    // The one-second tick itself, so a spec can grow the second tuft without
    // waiting out the 45-75 s window.
    regrow,
    offer: pet
  }};
}})();"##
    )
}

/// One message of the store bridge: the desk machine's writes, the web
/// machine's writes (`window.__companionPetSet`, from the web bridge) and the
/// page's `AppStorage.flush()`.
#[derive(Clone, Debug, PartialEq)]
pub enum StoreMessage {
    /// A queued write: the answer names the keys `flush` rolled back.
    Write {
        key: String,
        text: String,
        id: serde_json::Value,
    },
    /// A message that names its writer but no usable write. It is answered
    /// fail-closed instead of being skipped: a skipped answer leaves the
    /// page's promise pending, so every later write of that machine waits
    /// forever.
    Refuse { id: serde_json::Value },
    /// The page's flush: answer with the keys the queue rolled back since the
    /// previous one. It travels on the same channel as the writes, so a flush
    /// that follows a write is handled after it; over two channels it could
    /// answer `[]` before the write had even reached `store_set`.
    Flush,
    /// The key of the line `#pet-notice` shows. The machine names it
    /// (`ui/pet.js:332`), the shell draws its translation; an empty key clears
    /// the line.
    Notice { key: &'static str },
    /// The machine offered the cuisine to an away pet and asks the presence
    /// clock for the entry (`ui/pet.js:719`). The tuft stays selected in the
    /// page, so the offer turns into the meal once the sprite is back.
    Invite,
    /// No id means no writer to answer (a foreign message on the channel).
    Silent,
}

/// The notice keys the machine may name. A key outside this list is no notice:
/// the channel is a page's message, and the shell only draws its own lines.
pub const NOTICE_KEYS: [&str; 13] = [
    "pet.memoryOnly",
    "pet.invalidBond",
    "pet.storageError",
    "pet.full",
    "pet.invite",
    "pet.shy",
    "pet.accepted",
    "pet.petted",
    "pet.progress.familiar",
    "pet.progress.tame",
    "pet.progress.connected",
    "pet.progress.shared25",
    "pet.progress.shared50",
];

/// What one bridge message asks for. The id is read first: a malformed write
/// still has a writer that needs its failed answer.
pub fn store_message(value: &serde_json::Value) -> StoreMessage {
    if value.as_str() == Some("flush") {
        return StoreMessage::Flush;
    }
    if value.get("op").and_then(serde_json::Value::as_str) == Some("invite") {
        return StoreMessage::Invite;
    }
    if value.get("op").and_then(serde_json::Value::as_str) == Some("notice") {
        let key = value
            .get("key")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        // An empty key clears the line; anything else must be one of the
        // shell's own lines.
        if key.is_empty() {
            return StoreMessage::Notice { key: "" };
        }
        return match NOTICE_KEYS.iter().find(|known| **known == key) {
            Some(known) => StoreMessage::Notice { key: known },
            None => StoreMessage::Silent,
        };
    }
    let id = value
        .get("id")
        .filter(|id| !serde_json::Value::is_null(id))
        .cloned();
    let write = matches!(
        value.get("op").and_then(serde_json::Value::as_str),
        Some("set")
    )
    .then(|| value.get("key").and_then(serde_json::Value::as_str))
    .flatten()
    .zip(value.get("value").and_then(serde_json::Value::as_str));
    match (write, id) {
        (Some((key, text)), Some(id)) => StoreMessage::Write {
            key: key.to_owned(),
            text: text.to_owned(),
            id,
        },
        (_, Some(id)) => StoreMessage::Refuse { id },
        (_, None) => StoreMessage::Silent,
    }
}

/// Answers one write of the page machine: the optimistic mirror and the queue,
/// then the keys this write rolled back. A refused message is answered
/// fail-closed with the bond's key, the only key the machine writes.
async fn answer_store(state: &AppState, message: StoreMessage) {
    let (id, failed) = match message {
        StoreMessage::Write { key, text, id } => {
            // The write this answer belongs to starts at this sequence; a
            // rollback of another surface stays with that surface instead of
            // making this one count a meal.
            let seq = state.write_seq();
            state.store_set(&key, &text);
            (id, state.flush_errors_since(seq).await)
        }
        StoreMessage::Refuse { id } => (id, vec![PrefKeys::PET_BOND_V1.to_owned()]),
        StoreMessage::Flush
        | StoreMessage::Notice { .. }
        | StoreMessage::Invite
        | StoreMessage::Silent => return,
    };
    let _ = dioxus::document::eval(&format!(
        "window.__companionPetStoreAnswer?.({id}, {failed});",
        id = serde_json::json!(id),
        failed = serde_json::json!(failed)
    ))
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A measured window of `width` × `height` with these obstacles on it.
    fn window(width: f64, height: f64, obstacles: Vec<Obstacle>) -> Measured {
        Measured {
            width,
            height,
            obstacles,
        }
    }

    fn content(x: f64, y: f64, w: f64, h: f64) -> Obstacle {
        Obstacle {
            rect: Rect { x, y, w, h },
            pet: false,
        }
    }

    #[test]
    fn a_match_does_not_measure_and_hides_the_pet() {
        let reads = Cell::new(0);
        let grid = measure_into(
            true,
            &reads,
            &window(240.0, 120.0, vec![content(0.0, 0.0, 80.0, 40.0)]),
        );
        assert_eq!(reads.get(), 0, "the match branch returns before the read");
        assert!(grid.walk.iter().all(|cell| *cell == 0));
        let open = measure_into(
            false,
            &reads,
            &window(240.0, 120.0, vec![content(20.0, 8.0, 16.0, 12.0)]),
        );
        assert_eq!(reads.get(), 1, "outside a match the rectangles are read");
        assert!(open.gw > 0);
    }

    /// A long page scrolled inside `main`: the text below the fold is no
    /// obstacle and no floor. The grid is the measured window, so the pocket
    /// the walk crosses, and the cell it heads for, stay on the screen
    /// whatever the page holds below it.
    #[test]
    fn the_grid_is_the_window_not_the_length_of_the_page() {
        let reads = Cell::new(0);
        let mut obstacles = vec![content(0.0, 0.0, 1080.0, 44.0)];
        // Text runs down to 20 000 px, the way the page reports them without
        // the clip: the grid must not grow with them.
        for line in 0..400 {
            obstacles.push(content(96.0, 60.0 + line as f64 * 50.0, 800.0, 14.0));
        }
        let grid = measure_into(false, &reads, &window(1080.0, 720.0, obstacles));
        assert_eq!((grid.gw, grid.gh), (270, 180), "the window in 4 px cells");
        let (from, to) = pet::largest_region(&grid).expect("the window has a pocket");
        for cell in [from, to] {
            let (x, y) = pet::anchor(&grid, cell);
            assert!(
                (0.0..=1080.0).contains(&x) && (0.0..=720.0).contains(&y),
                "the walk stays on the window: ({x}, {y})"
            );
        }
        let (cells, reached) = walk_for(&grid, from, to, 0.0);
        assert!(cells.len() > 1, "a window-sized pocket has a route");
        assert!(reached.y <= 720.0, "{}", reached.y);
    }

    /// A re-measure keeps the pet on its place: the pass replans the route
    /// from the cell the pet stands on, so a pass on a scrolled or resized
    /// page installs a pose within a step of the old one. From the pocket's
    /// anchor — the start every pass used before — the same page moved it over
    /// 200 px, and the move broke the feeding gesture an appearance toggle
    /// ran behind it. A pet without a place still starts at the anchor.
    #[test]
    fn a_remeasure_keeps_the_pet_on_its_place() {
        let grid = pet::Grid::build(240.0, 120.0, &[]);
        let (from, to) = pet::largest_region(&grid).expect("an open page has a pocket");
        // Midway across the pocket, where a settled walk leaves the pet.
        let (x, y) = pet::anchor(&grid, (from + to) / 2);
        let standing = pet::Pose { x, y, off: 0.0 };
        let kept = pet::cell_of(&grid, standing.x, standing.y).expect("the pose is on the grid");
        assert_eq!(grid.walk[kept], 1, "the pet stands on a walkable cell");
        assert_ne!(kept, from, "the place is not the pocket's anchor");

        let (cells, reached) = walk_for(&grid, kept, to, 0.0);
        assert!(
            (reached.x - standing.x).abs() < 8.0 && (reached.y - standing.y).abs() < 8.0,
            "the pet stays on its place: ({}, {}) against ({}, {})",
            reached.x,
            reached.y,
            standing.x,
            standing.y
        );
        assert!(
            cells.len() > 1,
            "the route still heads for the pocket's end"
        );

        // The first pass has no place to keep: it poses from the anchor.
        let (_, first) = walk_for(&grid, from, to, 0.0);
        let anchor = pet::anchor(&grid, from);
        assert!(
            (first.x - anchor.0).abs() < 8.0 && (first.y - anchor.1).abs() < 8.0,
            "the first pass poses at the pocket's anchor: ({}, {})",
            first.x,
            first.y
        );
    }

    /// A pass a scroll of `main` asked for never relocates the pet: the
    /// scroll moved the page under the fixed layer, so no control covered it
    /// — the pose stays whatever the cover check found. The same cover from
    /// a resize or a return still escapes or sends the pet off, and a
    /// walkable place is kept by every pass.
    #[test]
    fn a_scroll_pass_keeps_the_pet_its_place() {
        let wall = Rect {
            x: 0.0,
            y: 0.0,
            w: 200.0,
            h: 40.0,
        };
        let grid = pet::Grid::build(200.0, 120.0, &[wall]);
        let under = pet::Pose {
            x: 100.0,
            y: 20.0,
            off: 0.0,
        };
        let cover = pet::cover(&grid, &under, ESCAPE_PX);
        assert!(
            matches!(cover, pet::Cover::Escape(_)),
            "the wall leaves an escape below: {cover:?}"
        );
        assert!(matches!(place_for(&grid, under, true, cover), Place::Keep));
        assert!(matches!(
            place_for(&grid, under, false, cover),
            Place::Start(Some(_))
        ));
        // A walkable place is kept: the route replans from where the pet
        // stands, on a scroll pass like on any other.
        let free = pet::Pose {
            x: 100.0,
            y: 80.0,
            off: 0.0,
        };
        assert_eq!(pet::cover(&grid, &free, ESCAPE_PX), pet::Cover::Free);
        let Place::Start(start) = place_for(&grid, free, true, pet::Cover::Free) else {
            panic!("a walkable place replans from where the pet stands");
        };
        assert_eq!(start, pet::cell_of(&grid, free.x, free.y));
    }

    /// The answer of the measure script: the layer's client box and its rows.
    /// A window without a box (a throw, a minimized window) is no page to
    /// stand on, so the pass goes to the capped retry instead of a grid.
    #[test]
    fn a_measure_answer_without_a_window_is_retried() {
        let answer = serde_json::json!({
            "width": 1080,
            "height": 720,
            "rows": [
                { "x": 0, "y": 0, "w": 1080, "h": 720, "pet": true },
                { "x": 20, "y": 8, "w": 16, "h": 12, "pet": false },
                { "x": "broken" }
            ]
        });
        let measured = Measured::read(&answer).expect("a window with rows");
        assert_eq!((measured.width, measured.height), (1080.0, 720.0));
        assert_eq!(measured.obstacles.len(), 2, "a broken row is skipped");
        assert!(measured.obstacles[0].pet && !measured.obstacles[1].pet);
        for empty in [
            serde_json::json!({ "width": 0, "height": 0, "rows": [] }),
            serde_json::json!({ "width": 1080, "height": 0, "rows": [] }),
            serde_json::json!([]),
            serde_json::Value::Null,
        ] {
            assert!(Measured::read(&empty).is_none(), "{empty}");
        }
    }

    /// A page taller than the step cap: the walk answers `None`, and the pose
    /// comes from the pocket's own anchor instead of the literal start, which
    /// the titlebar covers. The grid is the one of
    /// `crates/companion-core/tests/pet.rs`; without the text runs the walk
    /// still finishes, so the test would pass over a broken branch.
    #[test]
    fn a_capped_walk_poses_on_the_pocket_not_the_start() {
        let mut hard = vec![
            Rect {
                x: 0.0,
                y: 0.0,
                w: 1568.0,
                h: 44.0,
            },
            Rect {
                x: 72.0,
                y: 700.0,
                w: 1200.0,
                h: 14.0,
            },
        ];
        for line in 0..40 {
            hard.push(Rect {
                x: 80.0,
                y: 60.0 + line as f64 * 58.0,
                w: 1200.0,
                h: 14.0,
            });
        }
        let grid = pet::Grid::build(1568.0, 2400.0, &hard);
        let (from, to) = pet::largest_region(&grid).expect("the field is one pocket");
        assert!(
            pet::astar(&grid, from, to).is_none(),
            "the walk burns the step cap"
        );
        let (cells, reached) = walk_for(&grid, from, to, 6.0);
        assert_eq!(cells, vec![from], "no path: the pocket's anchor stands");
        assert_ne!((reached.x, reached.y), (34.0, 40.0), "not the start pose");
        assert!(
            reached.y - 14.0 >= 44.0,
            "the sprite clears the titlebar: {}",
            reached.y
        );
        assert_eq!(reached.off, 6.0, "the budget travels with the pose");
    }

    /// The page machine must put the match above the switches, like `mode()`
    /// of ui/pet.js:294, or a settings change during a game brings the layer
    /// back over the game.
    #[test]
    fn a_switch_in_a_match_cannot_unhide_the_pet() {
        let script = hook_script(0, false, true);
        assert!(
            script.contains("urlOff || window.__companionMatch) mode = \"off\""),
            "{script}"
        );
        assert!(
            !script.contains("(mode === \"off\" && window.__companionMatch)"),
            "the flag cannot depend on the mode it decides: {script}"
        );
        assert!(
            script.contains("window.__companionMatch = !!value"),
            "setMatchActive keeps the flag: {script}"
        );
    }

    /// A repeated frame is no write, and a stride at the same place still
    /// paints: the shell compares the whole frame, so a new key and its shadow
    /// travel even when every transform stays.
    #[test]
    fn an_unchanged_frame_writes_nothing() {
        let pose = pet::Pose {
            x: 40.0,
            y: 60.0,
            off: 0.0,
        };
        let presence = pet::Presence::entering(45.0);
        let painted = presence_frame(&presence, None, &pose).expect("a present pet paints");
        assert_eq!(
            presence_frame(&presence, Some(&painted), &pose),
            None,
            "the same frame is no write"
        );
        // A stride at the same place is still a new frame: the drawing
        // changed, so `data-k` and its shadow are owed.
        let stride = frame_keyed(&pose, "walk1");
        assert_ne!(stride, painted);
        assert_eq!(stride.pixels, pet::frame("walk1"));
        assert_eq!(stride.sprite, painted.sprite, "only the drawing moved");
        assert!(presence_frame(&presence, Some(&painted), &pose).is_none());
    }

    /// A covered pet keeps its cover until a pass installed a frame: the
    /// frame of a pose already on the page is still owed then, because the
    /// trap hid the sprite and a repeated frame would leave it hidden.
    #[test]
    fn a_covered_pass_installs_the_frame_it_owes() {
        let pose = pet::Pose {
            x: 40.0,
            y: 60.0,
            off: 0.0,
        };
        let presence = pet::Presence::entering(45.0);
        let painted = presence_frame(&presence, None, &pose).expect("a present pet paints");
        assert!(
            presence_frame(&presence, Some(&painted), &pose).is_none(),
            "the same frame is no write"
        );
        assert_eq!(
            presence_frame(&presence, None, &pose),
            Some(painted),
            "a covered pet forces the write"
        );
    }

    /// A walk frame carries the stride's key and its own pixel art, so the
    /// sprite is painted per pose and not only moved. The idle frame is the
    /// rest the walk falls back to.
    #[test]
    fn a_walk_frame_paints_its_stride() {
        let pose = pet::Pose {
            x: 40.0,
            y: 60.0,
            off: 6.0,
        };
        let idle = frame_at(&pose);
        assert_eq!(idle.key, IDLE);
        assert_eq!(idle.pixels, pet::frame(IDLE));
        let mut keys = Vec::new();
        for key in STRIDES {
            let stride = frame_keyed(&pose, key);
            assert_eq!(stride.key, key);
            assert_eq!(stride.pixels, pet::frame(key));
            assert_ne!(stride.pixels, idle.pixels, "{key} paints its own legs");
            // The place is the same: only the drawing moved.
            assert_eq!(stride.sprite, idle.sprite);
            keys.push(stride.key);
        }
        assert_eq!(keys, STRIDES.to_vec(), "the cycle keeps its order");
        // A step along the path moves the transforms as well.
        let grid = pet::Grid::build(200.0, 80.0, &[]);
        let cells: Vec<usize> = (0..40).map(|row| (row + 2) * grid.gw + 1 + row).collect();
        let first = pet::pose_along(&grid, &cells, 1, 6.0);
        let later = pet::pose_along(&grid, &cells, 8, 6.0);
        assert_ne!(
            frame_keyed(&first, STRIDES[1]).sprite,
            frame_keyed(&later, STRIDES[0]).sprite,
            "a stepped cell writes a new transform"
        );
    }

    /// The presence decides whether a frame is owed at all: a present pet
    /// paints a changed pose, repeats paint nothing, and an away pet paints
    /// nothing even when the pose moved.
    #[test]
    fn an_away_pet_owes_no_frame() {
        let pose = pet::Pose {
            x: 40.0,
            y: 60.0,
            off: 18.0,
        };
        let mut presence = pet::Presence::entering(1.0);
        let first = presence_frame(&presence, None, &pose).expect("a present pet paints");
        assert_eq!(
            presence_frame(&presence, Some(&first), &pose),
            None,
            "a repeated frame is no write"
        );
        assert!(presence.advance("often", 1.0, true, true));
        assert!(!presence.shows());
        let moved = pet::Pose {
            x: 120.0,
            y: 90.0,
            off: 18.0,
        };
        assert_eq!(
            presence_frame(&presence, Some(&first), &moved),
            None,
            "an away pet writes no frame"
        );
        // One hidden second later it is still away; the absence is spent by
        // visible time only.
        assert!(!presence.advance("often", 1.0, false, true));
        assert!(!presence.shows());
    }

    #[test]
    fn the_hook_exposes_the_fields_the_spec_reads() {
        let script = hook_script(5, false, true);
        for field in [
            "mealsAccepted",
            "firstTouch",
            "stage",
            "activity",
            "input",
            "mode",
            "food",
            "setMatchActive",
            "measure",
            "refresh",
            "petBond_v1",
            "writable",
            "pet.invalidBond",
            "passes",
            "posed",
            "intervals",
            "listeners",
            "window.__companionPetBusy",
            "foodTarget",
            "storage: storageStatus",
            "window.__companionPetCovered",
        ] {
            assert!(script.contains(field), "{field} missing from {script}");
        }
    }

    /// The page reports its own hold: an open input or a running action is the
    /// `busy` of the shell's clocks, and a tuft's `pos` is the target's origin
    /// instead of a page coordinate nothing paints.
    #[test]
    fn the_hook_reports_the_target_of_the_tuft_and_the_hold() {
        let script = hook_script(0, false, true);
        assert!(
            script.contains(
                "window.__companionPetBusy = () => Boolean(input || activity !== \"idle\")"
            ),
            "{script}"
        );
        assert!(
            script.contains("node.dataset.foodId !== id"),
            "the tuft is reported from the target that shows it: {script}"
        );
        assert!(
            script.contains("pos: foodTarget(id)"),
            "the state reports the drawn origin: {script}"
        );
        assert!(
            !script.contains("pos: { x: 48"),
            "a page coordinate with no target behind it is no report: {script}"
        );
    }

    /// One page tick parses its report; a broken message is the quiet default,
    /// so a lost answer never moves the pet.
    #[test]
    fn a_page_tick_reads_its_report() {
        let busy = PageTick::read(r#"{"hidden":false,"busy":true}"#);
        assert_eq!(
            busy,
            PageTick {
                hidden: false,
                busy: true,
                random: 0.5,
                anim: true,
                reduced: false,
                preview: None,
            }
        );
        assert!(!busy.free(), "an open input or action holds the pet");
        assert!(PageTick::read(r#"{"hidden":true}"#).hidden);
        assert!(
            !PageTick::read("nonsense").free(),
            "a message the shell cannot read moves nothing"
        );
        let free = PageTick::read(r#"{"hidden":false,"busy":false,"random":0.9}"#);
        assert!(free.free());
        assert_eq!(free.random, 0.9, "the page's own draw reaches the loop");
        // Both shell clocks report the same five fields, the two drawing
        // inputs included.
        for ms in [WALK_MS, 1000] {
            let timer = page_timer(ms, ms == WALK_MS);
            assert!(
                timer.contains("window.__companionPetBusy?.() === true"),
                "{timer}"
            );
            assert!(timer.contains("document.hidden"), "{timer}");
            assert!(
                timer.contains("random: Math.random()"),
                "the gesture draw is the page's: {timer}"
            );
            assert!(
                timer.contains(
                    "anim: document.documentElement.classList.contains(\"no-anim\") === false"
                ),
                "{timer}"
            );
            assert!(
                timer.contains("document.getElementById(\"anim-toggle\")?.checked !== false"),
                "{timer}"
            );
            assert!(
                timer.contains("reduced: window.matchMedia?.(\"(prefers-reduced-motion: reduce)\")?.matches === true"),
                "{timer}"
            );
            assert!(
                timer.contains("window.__companionPetShell.push(() => clearInterval(timer))"),
                "the teardown is in the shell's cleanup list: {timer}"
            );
            assert!(timer.contains(&format!("}}, {ms});")), "{timer}");
        }
    }

    /// Whether the walk advances a frame: the live drawing of `applyMode`
    /// (`tick` of ui/pet.js:698-701 leaves the loop unless the mode is
    /// `normal`). A static or a quiet page keeps feeding and touching, only
    /// its sprite stands still.
    #[test]
    fn a_static_drawing_holds_the_sprite_still() {
        let stored = pet::Settings::read(None);
        let normal = PageTick::read(
            r#"{"hidden":false,"busy":false,"random":0.5,"anim":true,"reduced":false}"#,
        );
        assert!(walks(&stored, normal));
        // System reduced motion with the stored `auto`.
        let reduced = PageTick::read(r#"{"hidden":false,"anim":true,"reduced":true}"#);
        assert!(!walks(&stored, reduced));
        // An explicit `reduce: "on"` holds even when the system does not.
        let mut explicit = stored.clone();
        explicit.reduce = "on".to_owned();
        assert!(!walks(&explicit, normal));
        // The `no-anim` class, i.e. the appearance switch off.
        let quiet = PageTick::read(r#"{"hidden":false,"anim":false,"reduced":false}"#);
        assert!(!walks(&stored, quiet));
        // An away pet draws nothing either, and a drawing that was never
        // reported is no `static` claim.
        let mut off = stored.clone();
        off.on = false;
        assert!(!walks(&off, normal));
        assert!(
            PageTick::read("nonsense").anim,
            "an unreported switch draws"
        );
    }

    /// The "25 cells" cap is a cap. The tick whose step equals the end walks,
    /// so the end sits one cell before it; `next + 25` used to walk 26.
    #[test]
    fn a_stretch_walks_at_most_the_cap() {
        for random in [0.0, 0.3, 0.5, 1.0] {
            let next = 2;
            let end = stretch_bound(next, 400, random);
            let walked = end - next + 1;
            assert!(
                walked <= pet::STRETCH_CELLS,
                "a stretch walks past the cap: {walked} at {random}"
            );
            assert!(walked >= 1);
        }
        assert_eq!(stretch_bound(2, 400, 1.0) - 2 + 1, pet::STRETCH_CELLS);
        assert_eq!(
            stretch_bound(2, 400, 0.0) - 2 + 1,
            pet::roam_cells(0.0),
            "a short draw walks its own cells"
        );
        assert_eq!(
            stretch_bound(390, 400, 1.0),
            400,
            "the route's own end bounds the stretch"
        );
    }

    /// A gesture is one footprint: its frames change the drawing, never the
    /// sprite or the two click targets.
    #[test]
    fn a_gesture_paints_one_footprint() {
        let pose = pet::Pose {
            x: 64.0,
            y: 96.0,
            off: 6.0,
        };
        let rest = frame_at(&pose);
        for gesture in [
            pet::Gesture::Greet,
            pet::Gesture::InspectSpot,
            pet::Gesture::Groom,
        ] {
            for step in gesture.steps() {
                let name = match step {
                    pet::GestureStep::Face(_) => continue,
                    pet::GestureStep::Pose { pose, .. } => pose,
                };
                let frame = frame_posed(&pose, pet::sprite_key(name, 0.0), pet::Face::Left);
                assert_eq!(frame.sprite, rest.sprite, "{name}");
                assert_eq!(frame.touch, rest.touch, "{name}");
                assert_eq!(frame.grass, rest.grass, "{name}");
                // The settle of a gesture is the idle drawing itself; every
                // other pose paints its own art.
                if *name != "idle" {
                    assert_ne!(frame.pixels, rest.pixels, "{name} draws its own pose");
                }
            }
        }
    }

    /// The entry a cover forces: a selected tuft is returned, a held pointer is
    /// released, and the coverage is handed to the page only after a pass
    /// installed a new pose (`measure_passes`).
    #[test]
    fn a_cover_cancels_the_tuft_and_the_held_pointer() {
        let script = hook_script(0, false, true);
        assert!(
            script.contains("if (off || covered()) cancel();"),
            "a covered or an off pet takes the input with it: {script}"
        );
        let cancel = script
            .split("const cancel = () => {")
            .nth(1)
            .expect("the machine cancels an open input");
        let body = &cancel[..cancel.find("};").expect("cancel ends")];
        assert!(
            body.contains("capture.releasePointerCapture(held)"),
            "the held pointer is released: {body}"
        );
        assert!(
            body.contains("food.forEach((item) => { item.reserved = false; })"),
            "the selected tuft is returned: {body}"
        );
        // The trap pushes the coverage through the machine's own channel, so
        // `applyMode` runs the cancel above.
        assert!(
            script.contains("window.__companionPetCoverageChanged = applyMode;"),
            "{script}"
        );
    }

    /// An offered tuft is the invitation: the machine asks the shell's
    /// presence clock for the entry and keeps the selected tuft, so the same
    /// offer becomes the meal once the sprite is back (`ui/pet.js:719`).
    #[test]
    fn an_offered_tuft_asks_the_presence_clock_for_the_entry() {
        let script = hook_script(0, false, true);
        assert!(script.contains("const requestEntry = () => {"), "{script}");
        assert!(
            script.contains(
                "if (typeof window.__companionPetInvite === \"function\") { window.__companionPetInvite(); return; }"
            ),
            "{script}"
        );
        let invite = script
            .split("const invite = () => {")
            .nth(1)
            .expect("the machine invites");
        let body = &invite[..invite.find("};").expect("invite ends")];
        let request = body.find("requestEntry();").expect("the offer asks");
        assert!(request < body.find("void save(").expect("the milestone lands"));
        assert!(
            !body.contains("cancel()"),
            "the selected tuft waits for the arrival: {body}"
        );
        // The pointer door of the tuft asks for the entry before the drop.
        let down = script
            .split("const onGrass = (event) => {")
            .nth(1)
            .expect("the tuft takes the pointer");
        assert!(
            down[..down.find("const onMove").expect("the drag follows")].contains("invite();"),
            "the pointer-down of the tuft invites the away pet: {script}"
        );
        assert!(
            WEB_BRIDGE
                .contains("window.__companionPetInvite = () => dioxus.send({ op: \"invite\" });"),
            "{WEB_BRIDGE}"
        );
        assert_eq!(
            store_message(&serde_json::json!({ "op": "invite" })),
            StoreMessage::Invite
        );
        // The desk machine's own channel carries the same request.
        assert!(hook_script_native(0, false, true).contains("dioxus.send({ op: \"invite\" })"));
    }

    /// The memory verdict is the shell's to hand down: the web machine probes
    /// `AppStorage.isDegraded`, the desk machine probes the verdict the shell
    /// pushes into `window.__companionPetStorage`. A missing push answers
    /// `false`, a pushed `memory` claims the store, and a foreign record or a
    /// refused write keeps its stronger verdict over the push.
    #[test]
    fn the_desk_machine_claims_the_memory_store_only_from_the_shell() {
        let web = hook_script(0, false, true);
        assert!(
            web.contains("window.AppStorage?.isDegraded === true"),
            "{web}"
        );
        let native = hook_script_native(0, false, true);
        assert!(
            native.contains("const degraded = () => window.__companionPetStorage === \"memory\";"),
            "{native}"
        );
        assert!(!native.contains("isDegraded"), "{native}");
        // The pushed verdict applies through the same sync the bond uses.
        assert!(
            native.contains("const pushed = window.__companionPetStorage;"),
            "{native}"
        );
        assert!(
            native.contains(
                "storageStatus = pushed === \"memory\" ? \"memory\" : (degraded() ? \"memory\" : \"ready\");"
            ),
            "{native}"
        );
        // A foreign record or a refused write outranks the pushed verdict.
        assert!(
            native.contains("if (storageStatus !== \"invalid\" && storageStatus !== \"error\") {"),
            "{native}"
        );
        // The verdict reaches `state().storage` and the page's notice.
        assert!(native.contains("pet.memoryOnly"), "{native}");
    }

    /// One mount owns one interval and one listener set, and the drop releases
    /// both: the re-entry guard clears with them, so a remount starts a machine
    /// instead of returning at the flag of a dead one.
    #[test]
    fn the_hook_releases_what_one_mount_installed() {
        let script = hook_script(0, false, true);
        for needle in [
            "window.__companionPetDestroy = destroy;",
            "addEventListener(type, handler, options)",
            "removeEventListener(type, handler, options)",
            "clearInterval(id)",
            "observer.disconnect()",
            "window.__companionPetHook = false;",
            "window.LoLPet = undefined;",
            "intervals, listeners",
        ] {
            assert!(script.contains(needle), "{needle} missing from {script}");
        }
        assert!(
            !script.contains("node.dataset.wired"),
            "a DOM marker would outlive the released machine: {script}"
        );
    }

    /// The measurement reads every card, control and text run, not the first
    /// `.card` a selector happens to find; the pet's own layers travel with
    /// the flag that drops them from the grid.
    #[test]
    fn the_measure_script_covers_every_card_and_control() {
        assert!(
            !MEASURE_SCRIPT.contains("document.querySelector("),
            "one card is not the field"
        );
        for needle in [
            "childNodes",
            "nodeType === 3",
            "getClientRects",
            "window-titlebar",
            "nav-rail",
            "card",
            "input, select, textarea",
            "\"pet-layer\"",
            "Boolean(pet)",
            "dioxus.send",
        ] {
            assert!(
                MEASURE_SCRIPT.contains(needle),
                "{needle} missing from the measure script"
            );
        }
    }

    /// dioxus-web appends its `dioxus.close()` after the body, so a throw once
    /// skipped it: `eval.recv` never resolved, `measuring` stayed true and the
    /// pet never measured again. The body is guarded and answers a window
    /// without a box on a throw, which ends the pass and leaves the capped
    /// retry in charge.
    #[test]
    fn a_throwing_measure_pass_answers_instead_of_hanging() {
        let guard = MEASURE_SCRIPT.find("try {").expect("the body is guarded");
        let rows = MEASURE_SCRIPT
            .find("dioxus.send({ width, height, rows: rows.slice(0, 1200) });")
            .expect("the real answer");
        let catch = MEASURE_SCRIPT
            .find("} catch (error) {")
            .expect("the catch of the guarded body");
        let empty = MEASURE_SCRIPT
            .find("dioxus.send({ width: 0, height: 0, rows: [] });")
            .expect("the empty answer");
        assert!(guard < rows && rows < catch && catch < empty);
        assert!(
            Measured::read(&serde_json::json!({ "width": 0, "height": 0, "rows": [] })).is_none(),
            "the empty answer is retried, not stood on"
        );
    }

    /// The grid is the window the layer covers, in the layer's pixels, and a
    /// rectangle counts only where it is on that window: cut to the window and
    /// to every scroll box around it, so text scrolled out of `main` is no
    /// obstacle (`measure()` of ui/pet.js:183-209). A scroll of `main` asks
    /// for a pass once it rests, since the obstacles move with it.
    #[test]
    fn the_measure_clips_to_the_window_and_follows_the_scroll() {
        for needle in [
            "const width = layer ? layer.clientWidth : 0;",
            "const height = layer ? layer.clientHeight : 0;",
            "layer.getBoundingClientRect().width / width",
            "const view = { x: 0, y: 0, w: width, h: height };",
            "const area = style.position === \"fixed\" ? view : clip;",
            "style.overflowX === \"visible\" && style.overflowY === \"visible\" ? area : box() || none",
            "push(inter(cv(rect), inner), false)",
            "walk(child, inner)",
            "walk(child, view)",
        ] {
            assert!(
                MEASURE_SCRIPT.contains(needle),
                "{needle} missing from the measure script"
            );
        }
        assert!(
            !MEASURE_SCRIPT.contains("push(element.getBoundingClientRect()"),
            "no rectangle reaches the grid uncut"
        );
        for needle in [
            "main?.addEventListener(\"scroll\", onScroll, { passive: true });",
            "scrollTimer = setTimeout(() => dioxus.send(\"scroll\"), 120);",
            "main?.removeEventListener(\"scroll\", onScroll);",
            "clearTimeout(scrollTimer);",
        ] {
            assert!(
                MEASURE_REQUESTS.contains(needle),
                "{needle} missing from the measure requests"
            );
        }
        assert_eq!(
            MEASURE_REQUESTS
                .matches("clearTimeout(scrollTimer);")
                .count(),
            2,
            "a scroll restarts the wait, and the teardown drops a waiting request"
        );
    }

    /// The hook of `ui/pet.js` keeps the meal cooldown on the stored stamp,
    /// shows the three notices and records the three milestones in the bond.
    #[test]
    fn the_hook_keeps_the_cooldown_the_notices_and_the_milestones() {
        let script = hook_script(0, false, true);
        for needle in [
            "const FEED_COOLDOWN = 30",
            "if (Number.isFinite(bond.lastMealAt)) lastMeal = -Math.max(0, (Date.now() - bond.lastMealAt) / 1000)",
            "if (Number.isFinite(value.lastMealAt)) parsed.lastMealAt = value.lastMealAt;",
            "if (active - lastMeal < FEED_COOLDOWN)",
            "\"pet.full\"",
            "\"pet.shy\"",
            "\"pet.invite\"",
            "candidate.milestones = deriveMilestones(candidate);",
            "mealsAccepted: Math.min(bond.mealsAccepted + 1, MAX_MEALS)",
            "const MAX_MEALS = 4294967295;",
            "milestones: { ...bond.milestones, invitation: true }",
            "food = [eaten, ...food.filter((item) => item !== eaten)]",
        ] {
            assert!(script.contains(needle), "{needle} missing from {script}");
        }
        // The notice is the one `state()` reports: the storage verdict wins,
        // the machine's own message follows.
        assert!(
            script.contains("notice: currentNotice() || null"),
            "{script}"
        );
        assert!(
            script.contains(
                "const currentNotice = () => storageStatus === \"invalid\" ? \"pet.invalidBond\"\n    : storageStatus === \"error\" ? \"pet.storageError\"\n    : storageStatus === \"memory\" ? \"pet.memoryOnly\"\n    : (message || \"\");"
            ),
            "the storage verdict outranks the message: {script}"
        );
    }

    /// A receiver that drops an unreadable message leaves its writer waiting
    /// forever. The id is read before the write: a malformed `set` of the
    /// machine is still answered fail-closed, and only a message without a
    /// writer is silent.
    #[test]
    fn a_malformed_store_message_is_still_answered() {
        use serde_json::json;
        assert_eq!(
            store_message(&json!({ "op": "set", "key": "petBond_v1", "value": "v", "id": 7 })),
            StoreMessage::Write {
                key: "petBond_v1".to_owned(),
                text: "v".to_owned(),
                id: json!(7),
            }
        );
        assert_eq!(
            store_message(&json!({ "op": "set", "id": 8 })),
            StoreMessage::Refuse { id: json!(8) },
            "a write without its key/value still has a writer to answer"
        );
        assert_eq!(
            store_message(&json!({ "op": "flush", "id": 9 })),
            StoreMessage::Refuse { id: json!(9) }
        );
        assert_eq!(
            store_message(&json!({ "key": "petBond_v1", "value": "v" })),
            StoreMessage::Silent,
            "no id, nobody to answer"
        );
        assert_eq!(
            store_message(&json!({ "op": "set", "key": "petBond_v1", "value": "v", "id": null })),
            StoreMessage::Silent,
            "a null id names no writer"
        );
        assert_eq!(
            store_message(&json!("flush")),
            StoreMessage::Flush,
            "the page's flush travels on the same channel as its writes"
        );
        assert_eq!(store_message(&json!(true)), StoreMessage::Silent);
    }

    /// The idle loop paints more than one key, and a right-facing gesture
    /// mirrors the sprite without touching the two targets.
    #[test]
    fn the_idle_loop_paints_the_keys_and_the_facing() {
        let pose = pet::Pose {
            x: 40.0,
            y: 60.0,
            off: 0.0,
        };
        let mut idle = pet::IdlePose::new(None);
        let mut keys = std::collections::BTreeSet::new();
        let mut faces = std::collections::BTreeSet::new();
        let mut shadow = std::collections::BTreeMap::new();
        for _ in 0..80 {
            let drawn = idle.advance(TICK_S, 0.2);
            let frame = frame_posed(&pose, drawn.key, drawn.face);
            assert_eq!(frame.pixels, pet::frame(drawn.key));
            // One key, one drawing: a repeated pose is no write either.
            match shadow.get(drawn.key) {
                Some(pixels) => assert_eq!(pixels, &frame.pixels, "{}", drawn.key),
                None => {
                    shadow.insert(drawn.key, frame.pixels.clone());
                }
            }
            keys.insert(drawn.key);
            faces.insert(drawn.face);
        }
        assert!(keys.contains("idle0") && keys.contains("idle1"), "{keys:?}");
        assert!(
            keys.contains("curious") && (keys.contains("wave0") || keys.contains("wave1")),
            "the first gesture is greet: {keys:?}"
        );
        assert_eq!(faces.len(), 2, "the wave looks left and right");
        let left = frame_posed(&pose, "curious", pet::Face::Left);
        let right = frame_posed(&pose, "curious", pet::Face::Right);
        assert_eq!(left.sprite, pet::transforms(pose).0);
        assert_eq!(right.sprite, format!("{} scaleX(-1)", left.sprite));
        assert_eq!(left.touch, right.touch, "the targets never turn");
        assert_eq!(left.pixels, right.pixels, "the same art, mirrored");
    }

    /// A pass that finds the pose covered hides the pet; an escape cell keeps
    /// it on the page. The decision itself is core's, so this pins the values
    /// the pass hands over.
    #[test]
    fn a_covering_control_sends_the_pet_off() {
        let wall = Rect {
            x: 0.0,
            y: 0.0,
            w: 200.0,
            h: 40.0,
        };
        let grid = pet::Grid::build(200.0, 80.0, &[wall]);
        let free = pet::Pose {
            x: 100.0,
            y: 60.0,
            off: 0.0,
        };
        assert_eq!(pet::cover(&grid, &free, ESCAPE_PX), pet::Cover::Free);
        let under = pet::Pose {
            x: 100.0,
            y: 20.0,
            off: 0.0,
        };
        let pet::Cover::Escape(cell) = pet::cover(&grid, &under, ESCAPE_PX) else {
            panic!("a free cell below the wall is the escape");
        };
        let escaped = pet::pose_along(&grid, &[cell], 0, 0.0);
        assert!(escaped.y > 40.0, "the escape clears the wall");
        // The shell reports the verdict the machine reads: `phase off` and
        // `op 0` come from `shown()`, and the coverage flag is its own channel.
        let script = hook_script(0, false, true);
        assert!(
            script.contains("const covered = () => window.__companionPetCovered === true;"),
            "{script}"
        );
        assert!(
            script.contains("const shown = () => present() && !covered();"),
            "{script}"
        );
        assert!(
            script.contains("phase: mode === \"off\" || !shown() ? \"off\" : \"in\""),
            "{script}"
        );
        assert!(
            script.contains("op: mode === \"off\" || !shown() ? 0 : op"),
            "{script}"
        );
        assert!(
            script.contains("window.__companionPetCoverageChanged = applyMode;"),
            "a coverage change hides the target: {script}"
        );
        assert!(
            script.contains("target.hidden = off || !shown();"),
            "{script}"
        );
    }

    /// The capture host travels with the input, the drop finishes before the
    /// release, and a lost capture counts only while its pointer is held.
    #[test]
    fn the_capture_survives_a_rebuild_and_finishes_before_the_release() {
        let script = hook_script(0, false, true);
        assert!(
            script.contains("touch: event.pointerType === \"touch\", capture: event.currentTarget"),
            "the input remembers where the capture lives: {script}"
        );
        assert!(
            script.contains("const held = input, capture = held.capture;"),
            "{script}"
        );
        let up = script
            .split("const onUp = async (event) => {")
            .nth(1)
            .expect("the machine has a drop");
        let up = &up[..up.find("const wire").expect("wire follows the drop")];
        let commit = up.find("await commit()").expect("the drop commits");
        let release = up
            .find("capture.releasePointerCapture(event.pointerId)")
            .expect("the drop releases");
        let clear = up.find("pointer = null;").expect("the pointer is spent");
        assert!(
            clear < commit,
            "a duplicate cannot reach the finishing drop"
        );
        assert!(commit < release, "the drop finishes before the release");
        assert!(
            up.contains("} finally {"),
            "the release runs even when the commit throws: {up}"
        );
        assert!(
            script.contains(
                "on(node, \"lostpointercapture\", (event) => { if (pointer === event.pointerId) cancel(); });"
            ),
            "a lost capture cancels only the pointer it still holds: {script}"
        );
    }

    /// `AppStorage.isDegraded` reaches the machine: the state reports
    /// `storage: "memory"`, a meal counts in this session and the memory store
    /// never sees the shell's queue.
    #[test]
    fn a_memory_store_keeps_the_session_and_writes_nothing_durable() {
        let script = hook_script(0, false, true);
        assert!(
            script.contains("const degraded = () => { try { return window.AppStorage?.isDegraded === true; } catch { return false; } };"),
            "{script}"
        );
        assert!(
            script.contains("let storageStatus = degraded() ? \"memory\" : \"ready\";"),
            "{script}"
        );
        assert!(
            script.contains("if (degraded()) { try { window.AppStorage.setItem(key, text); return true; } catch { return false; } }"),
            "the memory store keeps the value and reaches no queue: {script}"
        );
        assert!(
            script.contains("announce(next.mealsAccepted === 6 ? \"pet.invite\" : degraded() ? \"pet.memoryOnly\" : fresh ? fresh.key : \"pet.accepted\");"),
            "{script}"
        );
        // The write the memory store keeps is a kept write: the meal counts.
        assert!(script.contains("if (await save(next)) {"));
        // The shell draws the line; the web machine has no channel of its own,
        // so the key travels over the bridge (the desk machine sends itself).
        assert!(
            script.contains("if (typeof window.__companionPetNotice === \"function\") { window.__companionPetNotice(next); return; }"),
            "{script}"
        );
        assert!(
            WEB_BRIDGE.contains(
                "window.__companionPetNotice = (key) => dioxus.send({ op: \"notice\", key });"
            ),
            "{WEB_BRIDGE}"
        );
        assert_eq!(
            store_message(&serde_json::json!({ "op": "notice", "key": "pet.memoryOnly" })),
            StoreMessage::Notice {
                key: "pet.memoryOnly"
            }
        );
        assert_eq!(
            store_message(&serde_json::json!({ "op": "notice", "key": "" })),
            StoreMessage::Notice { key: "" },
            "an empty key clears the line"
        );
        assert_eq!(
            store_message(&serde_json::json!({ "op": "notice", "key": "pet.foreign" })),
            StoreMessage::Silent,
            "only the shell's own lines are drawn"
        );
    }

    /// The bond machine is the page script: one decider for meals, touch,
    /// cooldown and milestones. These three cases keep the orderings the old
    /// Rust machine pinned, read off the script that carries them; the same
    /// orderings run against the real store in `pet-bond.spec.js` and
    /// `next/pet-bond-store.spec.js`.
    #[test]
    fn a_match_cancels_the_open_feeding_and_keeps_the_meals() {
        let script = hook_script(0, false, true);
        let set_match = script
            .find("setMatchActive: (value) => {")
            .expect("the hook exposes the match");
        let body = &script[set_match..];
        assert!(
            body.contains("input = null; pointer = null; activity = \"idle\""),
            "the held pointer is dropped before the cancel: {body}"
        );
        assert!(
            body.contains("if (window.__companionMatch) cancel();"),
            "a match cancels the open input: {body}"
        );
        let cancel = script
            .split("const cancel = () => {")
            .nth(1)
            .expect("the machine cancels an open input");
        let end = cancel.find("};").expect("cancel ends");
        assert!(
            !cancel[..end].contains("bond."),
            "a cancel keeps the relationship: {}",
            &cancel[..end]
        );
    }

    #[test]
    fn a_meal_counts_only_after_the_store_keeps_it() {
        let script = hook_script(0, false, true);
        assert!(
            script.contains("if (await save(next)) {"),
            "the meal follows its kept write"
        );
        assert!(
            script.contains("if (!(await store.persist(KEY, text))) { storageStatus = \"error\""),
            "a refused write turns the storage verdict: {script}"
        );
        // The refused write returns only the bitten tuft and awards nothing.
        let tail = &script[script
            .find("eaten.reserved = false;")
            .expect("the refused write returns the food")..];
        assert!(tail.contains("food = [eaten, ...food.filter((item) => item !== eaten)]"));
        assert!(
            !tail[..tail.find("};").unwrap_or(tail.len())]
                .contains("mealsAccepted: bond.mealsAccepted + 1"),
            "a rollback must not count"
        );
    }

    #[test]
    fn the_first_touch_waits_for_six_meals_and_its_own_write() {
        let script = hook_script(0, false, true);
        let shy = script
            .find("if (bond.mealsAccepted < 6) { announce(\"pet.shy\"); return; }")
            .expect("below six meals the touch is shy");
        let touch = script
            .find("const candidate = { ...bond, firstTouch: true };")
            .expect("the first touch records its milestone");
        assert!(shy < touch, "the shy branch runs before the cutscene");
        assert!(script.contains("if (bond.firstTouch) return;"));
        assert!(script.contains("if (await save(next)) {\n      announce(\"pet.petted\");"));
    }

    /// Both machines read the milestone table from core: the same rules
    /// JSON, the stage thresholds built from the table, and the meal bound
    /// both validators accept. No threshold lives a second time in the page.
    #[test]
    fn both_machines_read_the_milestone_table_from_core() {
        let rules = pet::milestone_rules_js();
        for script in [
            hook_script(0, false, true),
            hook_script_native(0, false, true),
        ] {
            assert!(script.contains(&rules), "the core rules ride the machine");
            assert!(
                script.contains("value.mealsAccepted <= 4294967295"),
                "the page validator stops at the same bound as Bond::read: {script}"
            );
            assert!(script.contains("candidate.milestones = deriveMilestones(candidate);"));
            assert!(script.contains("const fresh = highestFresh(bond, next);"));
            let connected = pet::milestone_by_id("connectedBond")
                .expect("a milestone")
                .meals;
            assert!(
                script.contains(&format!(
                    "bond.mealsAccepted >= {connected} && bond.firstTouch ? \"connected\""
                )),
                "the stage reads the table: {script}"
            );
            // The invitation outranks the milestone line, the memory-only
            // verdict outranks it too, and a refused write announces
            // nothing because the announce sits behind the kept write.
            let announce = script
                .find("announce(next.mealsAccepted === 6 ? \"pet.invite\"")
                .expect("the meal line");
            let fresh_at = announce
                + script[announce..]
                    .find("fresh ? fresh.key")
                    .expect("the milestone line");
            let invite_at = announce + script[announce..].find("\"pet.invite\"").expect("invite");
            let memory_at = announce
                + script[announce..]
                    .find("\"pet.memoryOnly\"")
                    .expect("memory");
            assert!(invite_at < fresh_at && memory_at < fresh_at, "{script}");
            let kept = script
                .find("if (await save(next)) {")
                .expect("the kept write");
            assert!(kept < announce, "a rollback announces nothing");
        }
    }

    /// The progress lines travel the notice channel like the confirmations:
    /// whitelisted by name, anything else silent.
    #[test]
    fn the_progress_notices_travel_the_notice_channel() {
        for key in [
            "pet.progress.familiar",
            "pet.progress.tame",
            "pet.progress.connected",
            "pet.progress.shared25",
            "pet.progress.shared50",
        ] {
            assert!(NOTICE_KEYS.contains(&key), "{key} whitelisted");
            assert_eq!(
                store_message(&serde_json::json!({ "op": "notice", "key": key })),
                StoreMessage::Notice { key },
                "{key}"
            );
        }
        assert_eq!(
            store_message(&serde_json::json!({ "op": "notice", "key": "pet.progress.unknown" })),
            StoreMessage::Silent
        );
    }

    /// A preview the page machine asks for is parsed by milestone id; an id
    /// without a preview, or none at all, plays nothing. The pending
    /// verdicts below are the behaviour the walk loop acts on: a click
    /// during a walk waits for the next stand, reduced motion shows the
    /// static frame, a prohibited context discards, and no verdict touches
    /// the bond's counts.
    #[test]
    fn a_preview_parses_by_milestone_and_waits_out_the_walk() {
        let tame = PageTick::read(r#"{"hidden":false,"preview":"tameMeals"}"#);
        assert_eq!(
            tame.preview,
            Some(PreviewRequest::Gesture(pet::Gesture::InspectSpot))
        );
        let happy = PageTick::read(r#"{"preview":"sharedMeals50"}"#);
        assert_eq!(happy.preview, Some(PreviewRequest::Pose("happy")));
        let curious = PageTick::read(r#"{"preview":"familiarMeals"}"#);
        assert_eq!(curious.preview, Some(PreviewRequest::Pose("curious")));
        assert_eq!(PageTick::read(r#"{"preview":"firstMeal"}"#).preview, None);
        assert_eq!(
            PageTick::read(r#"{"preview":"noSuchMilestone"}"#).preview,
            None
        );
        assert_eq!(PageTick::read(r#"{}"#).preview, None);
        assert_eq!(PageTick::read("nonsense").preview, None);

        // Clicked during a walk: the pending request survives the walking
        // ticks untouched and plays at the next stand.
        let request = PreviewRequest::Gesture(pet::Gesture::InspectSpot);
        let progress = pet::bond_progress(6, false, &std::collections::BTreeMap::new());
        let mut pending = Some(request);
        let mut idle = pet::IdlePose::new(None);
        for _ in 0..3 {
            let (still, action) = preview_step(
                pending,
                preview_earned(&progress, request),
                false,
                true,
                true,
            );
            assert_eq!(action, PreviewAction::None, "a walking tick spends nothing");
            pending = still;
        }
        assert_eq!(pending, Some(request));
        assert_eq!(idle.gesture(), None);
        let (still, action) = preview_step(
            pending,
            preview_earned(&progress, request),
            false,
            false,
            true,
        );
        assert_eq!(still, None, "the stand consumes the request");
        let PreviewAction::Play(played) = action else {
            panic!("a standing tick plays the pending preview: {action:?}");
        };
        idle.play_preview(played.preview());
        let drawn = idle.advance(TICK_S, 0.0);
        assert_eq!(idle.gesture(), Some(pet::Gesture::InspectSpot));
        assert_eq!(drawn.key, "curious", "the gesture's first pose paints");

        // Reduced motion (and a quiet drawing): no gesture plays, the
        // milestone's existing static frame shows instead.
        let (still, action) = preview_step(Some(request), true, false, false, false);
        assert_eq!(still, None);
        assert_eq!(action, PreviewAction::Static(request));
        let (key, face) = preview_static_frame(request);
        assert_eq!((key, face), ("curious", pet::Face::Left));
        let pose = pet::Pose {
            x: 0.0,
            y: 0.0,
            off: 0.0,
        };
        assert_eq!(frame_posed(&pose, key, face).pixels, pet::frame("curious"));
        // A pose preview shows its own pose's art key, never a bare pose name.
        let (key, _) = preview_static_frame(PreviewRequest::Pose("happy"));
        assert_eq!(key, "happy1");
        let (key, _) = preview_static_frame(PreviewRequest::Gesture(pet::Gesture::Groom));
        assert_eq!(key, "clean1");

        // A prohibited context discards on purpose; an unearned request is
        // spent at the consuming tick, never played.
        let (still, action) = preview_step(Some(request), true, true, false, true);
        assert_eq!((still, action), (None, PreviewAction::Discard));
        let (still, action) = preview_step(Some(request), false, false, false, true);
        assert_eq!((still, action), (None, PreviewAction::Discard));

        // The whole sequence earned nothing: the counts the progress reads
        // are exactly the bond it started from.
        assert_eq!(
            pet::bond_progress(6, false, &std::collections::BTreeMap::new()),
            progress
        );
        assert!(preview_earned(&progress, request));
    }

    /// The bond decides whether a preview may play: earned by its counts
    /// or carried by its flag, never by the request alone. A preview earns
    /// nothing itself — the request changes no count the progress reads.
    #[test]
    fn only_an_earned_milestone_plays_its_preview() {
        let inspect = PreviewRequest::Gesture(pet::Gesture::InspectSpot);
        let below = pet::bond_progress(5, false, &std::collections::BTreeMap::new());
        assert!(!preview_earned(&below, inspect));
        let at = pet::bond_progress(6, false, &std::collections::BTreeMap::new());
        assert!(preview_earned(&at, inspect));
        let carried = pet::bond_progress(
            0,
            false,
            &std::collections::BTreeMap::from([("tameMeals".to_owned(), true)]),
        );
        assert!(preview_earned(&carried, inspect), "a carried flag stands");

        let greet = PreviewRequest::Gesture(pet::Gesture::Greet);
        let touchless = pet::bond_progress(50, false, &std::collections::BTreeMap::new());
        assert!(
            !preview_earned(&touchless, greet),
            "greet needs the touch too"
        );
        let touched = pet::bond_progress(12, true, &std::collections::BTreeMap::new());
        assert!(preview_earned(&touched, greet));

        // Six weeks of pause change no progress: it is a pure read of the
        // record, so the same bond derives the same earned previews again.
        let again = pet::bond_progress(6, false, &std::collections::BTreeMap::new());
        assert_eq!(again, at);
        assert!(preview_earned(&again, inspect));
    }

    /// The after-meal effects and the connected greeting ride the preview
    /// channel: the machine script asks by milestone id, the walk tick
    /// carries the id, and the shell re-checks the bond before anything
    /// plays — GROOM at the shared threshold (with the touch), the curious
    /// pose from the familiar threshold, GREET for the connected bond.
    /// Behavioural on the shell side: each asked id parses to its request,
    /// earns its effect only where the counts prove it, and a standing
    /// tick plays exactly that effect.
    #[test]
    fn milestone_asks_parse_and_play_only_where_earned() {
        let asks = [
            ("familiarMeals", PreviewRequest::Pose("curious")),
            (
                "sharedMeals25",
                PreviewRequest::Gesture(pet::Gesture::Groom),
            ),
            (
                "connectedBond",
                PreviewRequest::Gesture(pet::Gesture::Greet),
            ),
        ];
        for (id, request) in asks {
            let tick = PageTick::read(&format!(r#"{{"preview":"{id}"}}"#));
            assert_eq!(tick.preview, Some(request), "{id} parses to its request");
        }

        // The shell re-checks the bond: the asks earn their effects only
        // where the counts prove them.
        let curious = PreviewRequest::Pose("curious");
        assert!(!preview_earned(
            &pet::bond_progress(2, false, &std::collections::BTreeMap::new()),
            curious
        ));
        assert!(preview_earned(
            &pet::bond_progress(3, false, &std::collections::BTreeMap::new()),
            curious
        ));
        let groom = PreviewRequest::Gesture(pet::Gesture::Groom);
        assert!(!preview_earned(
            &pet::bond_progress(25, false, &std::collections::BTreeMap::new()),
            groom
        ));
        assert!(preview_earned(
            &pet::bond_progress(25, true, &std::collections::BTreeMap::new()),
            groom
        ));

        // At the proving bond a standing tick plays the asked effect: the
        // curious pose holds, groom cleans, and the greeting waves — the
        // first pose each gesture paints.
        let stood = |request: PreviewRequest, progress: &pet::BondProgress| {
            let earned = preview_earned(progress, request);
            let (_, action) = preview_step(Some(request), earned, false, false, true);
            let PreviewAction::Play(played) = action else {
                panic!("earned request plays at a stand: {action:?}");
            };
            let mut idle = pet::IdlePose::new(None);
            idle.play_preview(played.preview());
            idle.advance(TICK_S, 0.0).key
        };
        assert_eq!(
            stood(
                curious,
                &pet::bond_progress(3, false, &std::collections::BTreeMap::new())
            ),
            "curious"
        );
        assert_eq!(
            stood(
                groom,
                &pet::bond_progress(25, true, &std::collections::BTreeMap::new())
            ),
            "clean1"
        );
        assert_eq!(
            stood(
                PreviewRequest::Gesture(pet::Gesture::Greet),
                &pet::bond_progress(12, true, &std::collections::BTreeMap::new())
            ),
            "curious"
        );
    }

    /// `setMatchActive(true)` stays off after the mode is applied again: the
    /// page flag is the whole state, and `applyMode` reads it every time.
    #[test]
    fn a_match_stays_off_and_drops_the_held_pointer() {
        let script = hook_script(0, false, true);
        assert!(
            script.contains("window.__companionMatch = !!value"),
            "{script}"
        );
        assert!(
            script.contains(
                "if (stored.on === false || urlOff || window.__companionMatch) mode = \"off\""
            ),
            "the match outranks the switches: {script}"
        );
        assert!(
            script.contains("setMatchActive: (value) => { window.__companionMatch = !!value; input = null; pointer = null; activity = \"idle\";"),
            "{script}"
        );
        // "No measurement during a match" lives on the read counter (see
        // `a_match_does_not_measure_and_hides_the_pet`).
        let reads = Cell::new(0);
        let page = window(240.0, 120.0, vec![content(20.0, 8.0, 16.0, 12.0)]);
        measure_into(false, &reads, &page);
        let open_reads = reads.get();
        assert_eq!(open_reads, 1, "an open page reads the rectangles");
        measure_into(true, &reads, &page);
        assert_eq!(reads.get(), open_reads, "a match adds no read");
    }

    /// The host measures content, not its own full-window layer. A covering
    /// obstacle leaves a blocked cell and a free cell beside it; the layer
    /// itself is dropped by its flag, while a card of the same size stays.
    #[test]
    fn the_grid_comes_from_content_obstacles_not_the_pet_layer() {
        let reads = Cell::new(0);
        let obstacle = content(40.0, 20.0, 24.0, 16.0);
        let grid = measure_into(false, &reads, &window(240.0, 120.0, vec![obstacle]));
        assert!(
            grid.walk.contains(&1),
            "a content obstacle leaves a walkable cell"
        );
        let covering = cell_of(
            &grid,
            obstacle.rect.x + obstacle.rect.w / 2.0,
            obstacle.rect.y + obstacle.rect.h / 2.0,
        );
        assert_eq!(grid.walk[covering], 0, "the obstacle cell is blocked");
        let layer = Rect {
            x: 0.0,
            y: 0.0,
            w: 1080.0,
            h: 720.0,
        };
        let filled = measure_into(
            false,
            &reads,
            &window(
                1080.0,
                720.0,
                vec![Obstacle {
                    rect: layer,
                    pet: true,
                }],
            ),
        );
        assert!(
            filled.walk.contains(&1),
            "the window-filling layer is not an obstacle"
        );
        let card = measure_into(
            false,
            &reads,
            &window(1080.0, 720.0, vec![content(0.0, 0.0, 1080.0, 720.0)]),
        );
        assert!(
            !card.walk.contains(&1),
            "a page-filling card is content and blocks the field"
        );
    }

    fn cell_of(grid: &pet::Grid, x: f64, y: f64) -> usize {
        let cx = (x / 4.0).floor() as usize;
        let cy = ((y - 1.0) / 4.0).floor() as usize;
        cy * grid.gw + cx
    }

    /// A* and the presence budget decide the next pose. The transform is the
    /// cell the path reached, and an unchanged pose writes nothing.
    #[test]
    fn the_sprite_follows_astar_and_skips_an_unchanged_transform() {
        let grid = pet::Grid::build(200.0, 80.0, &[]);
        let from = 8 * grid.gw + 8;
        let to = 9 * grid.gw + 10;
        let path = pet::astar(&grid, from, to).expect("a free page has a path");
        let pose = pose_along(&path, 1, pet::off_duration("rare", 45.0, 40.0, 0.0, 10.0));
        assert!(
            pose.x > 0.0 && pose.y > 0.0,
            "the pose is a cell, not the origin"
        );
        let frame = frame_at(&pose);
        let presence = pet::Presence::entering(45.0);
        assert_eq!(
            presence_frame(&presence, Some(&frame), &pose),
            None,
            "an unchanged pose is no write"
        );
        assert!(presence_frame(&presence, None, &pose).is_some());
        let later = pose_along(&path, 2, pose.off);
        assert_ne!(
            frame_at(&later).sprite,
            frame.sprite,
            "the next cell moves the sprite"
        );
    }

    /// The hook reports the pose the machine reached. The constants the old
    /// hook baked in, and a hard-coded occupancy, are not a report.
    #[test]
    fn the_hook_reports_the_reached_pose_not_the_constants() {
        let report = hook_script(0, false, true);
        assert!(report.contains("__companionPetPose?.x"), "{report}");
        assert!(report.contains("__companionPetPose?.hard"), "{report}");
        assert!(!report.contains("hard: 1, walkable: 1"), "{report}");
        assert!(!report.contains("x = 48"), "{report}");
    }

    /// The hook's verdict on a write is the flush's report, never the page's
    /// optimistic mirror: a missing queue or a rolled-back key returns false
    /// and leaves the bond where it was. The same property against the real
    /// `save()` is driven in `tests/preview/next/pet-bond-store.spec.js`.
    #[test]
    fn the_hook_counts_only_a_write_the_queue_kept() {
        let script = hook_script(5, false, true);
        assert!(script.contains("store.persist(KEY, text)"), "{script}");
        assert!(script.contains("failed.includes(key)"), "{script}");
        assert!(
            script.contains("if (!bondWritable) return false;"),
            "{script}"
        );
        assert!(
            !script.contains("AppStorage.getItem(KEY) !=="),
            "the optimistic mirror is no proof: {script}"
        );
        // The write travels on the channel that also serves the flush. Over
        // `AppStorage.setItem` it went through `__companionWrite`, and a flush
        // on the other channel could answer before the write had reached the
        // queue.
        assert!(
            script.contains("window.__companionPetSet(key, text)"),
            "{script}"
        );
        assert!(
            !script.contains("ui.setItem(key, text)"),
            "the page's own mirror is no channel for the queue answer: {script}"
        );
    }

    /// The frequency radios write `petSettings_v1`. Reduced motion and the
    /// five decorative switches change what is drawn. Turning animations back
    /// on does not clear an explicit reduce.
    #[test]
    fn settings_write_the_store_and_change_the_drawing() {
        let mut settings = pet::Settings::read(None);
        settings.freq = "rare".to_owned();
        let stored = settings_store(&settings);
        assert!(stored.contains("\"freq\":\"rare\""), "{stored}");
        let reduced = presentation(&settings, true, true);
        assert_eq!(reduced.mode, "static");
        let quiet = presentation(&settings, false, false);
        assert_eq!(quiet.mode, "static-quiet");
        let drawn = presentation(
            &pet::Settings {
                bubbles: false,
                e1: false,
                e4: false,
                e6: false,
                horizon: false,
                ..settings.clone()
            },
            true,
            false,
        );
        assert!(!drawn.bubbles && !drawn.e1 && !drawn.e4 && !drawn.e6 && !drawn.horizon);
        let resumed = settings_store(&pet::Settings {
            reduce: "on".to_owned(),
            ..settings
        });
        assert!(
            anim_restored_keeps_reduce(&resumed),
            "restoring animations must not write reduce off"
        );
    }

    /// Grass grows only while the pet is visible, and a second offer inside
    /// the cooldown keeps the first tuft.
    #[test]
    fn grass_regrows_while_visible_and_the_cooldown_keeps_the_tuft() {
        let hidden = grass_after(true, 150.0, 1);
        assert_eq!(hidden, 1, "hidden time grows nothing");
        let grown = grass_after(false, 60.0, 1);
        assert_eq!(grown, 2);
        let cooled = meals_after_two_offers(0.0);
        assert_eq!(
            cooled.meals, 0,
            "the second offer inside 30 s does not count"
        );
        assert_eq!(
            cooled.count, 1,
            "the second offer inside 30 s keeps the tuft"
        );
    }

    /// `pethour` is a parameter, not a substring of another parameter.
    #[test]
    fn pethour_is_a_query_parameter() {
        assert!(hour_override("?preview=dashboard&pethour=12"));
        assert!(!hour_override("?preview=dashboard&notpethour=12"));
        assert!(!hour_override("?preview=dashboard"));
    }

    /// A refused write is the storage verdict, not only a returned tuft: the
    /// refused branch turns `storageStatus` to `error` and re-shows the line
    /// before it returns, `state()` reports that verdict as `storage`, and the
    /// notice priority names `pet.storageError`. The shell draws only the keys
    /// in `NOTICE_KEYS`, so the error line has to travel there.
    #[test]
    fn a_refused_write_reports_the_error_storage() {
        let script = hook_script(0, false, true);
        assert!(
            script.contains("if (!(await store.persist(KEY, text))) { storageStatus = \"error\"; showNotice(currentNotice()); return false; }"),
            "a refused write turns the verdict before it returns: {script}"
        );
        assert!(
            script.contains("storage: storageStatus"),
            "state() reports the verdict the refusal set: {script}"
        );
        assert!(
            script.contains(": storageStatus === \"error\" ? \"pet.storageError\""),
            "the error verdict outranks the machine's own message: {script}"
        );
        assert_eq!(
            store_message(&serde_json::json!({ "op": "notice", "key": "pet.storageError" })),
            StoreMessage::Notice {
                key: "pet.storageError"
            },
            "the shell knows the error line a refused write announces"
        );
        assert_eq!(
            store_message(&serde_json::json!({ "op": "notice", "key": "pet.invalidBond" })),
            StoreMessage::Notice {
                key: "pet.invalidBond"
            }
        );
    }

    /// A record the reader refuses is read-only end to end: the shell seeds the
    /// machine with `writable` false, and `save` returns before it builds or
    /// persists a record, so the broken bytes stay where they are. The reader
    /// itself repairs nothing: the invalid record throws and leaves the seed.
    #[test]
    fn a_broken_record_is_read_only_and_never_rewritten() {
        let broken = pet::Bond::read(Some("{broken"));
        assert!(
            !broken.writable,
            "a record that does not parse is read-only"
        );
        assert_eq!((broken.meals, broken.first_touch), (0, false));
        let script = hook_script(broken.meals, broken.first_touch, broken.writable);
        assert!(
            script.contains("let bondWritable = false;"),
            "the shell's verdict seeds the machine read-only: {script}"
        );
        let save = script
            .split("const save = async (next) => {")
            .nth(1)
            .expect("the machine saves");
        let guard = save
            .find("if (!bondWritable) return false;")
            .expect("the read-only guard");
        let persist = save.find("store.persist(KEY, text)").expect("the write");
        assert!(
            guard < persist,
            "a read-only bond never reaches the store: {save}"
        );
        assert!(
            script.contains("if (!valid) throw new Error(\"foreign bond\");"),
            "the reader refuses the record instead of repairing it: {script}"
        );
        assert!(
            script.contains("bondWritable = false;\n      storageStatus = \"invalid\";"),
            "a refused record answers with the invalid verdict: {script}"
        );
    }

    /// The meal count is a safe integer, not the JSON number: `-1` is a foreign
    /// record and takes the same read-only verdict as a broken one, so neither
    /// the machine nor the shell ever writes over it.
    #[test]
    fn a_negative_meal_count_is_read_only() {
        let raw = r#"{"schemaVersion":1,"mealsAccepted":-1,"firstTouch":false,"milestones":{}}"#;
        let stale = pet::Bond::read(Some(raw));
        assert!(!stale.writable, "-1 is no meal count this app wrote");
        assert_eq!(stale.meals, 0, "the count never reaches the state");
        let script = hook_script(stale.meals, stale.first_touch, stale.writable);
        assert!(
            script.contains(
                "&& Number.isSafeInteger(value.mealsAccepted) && value.mealsAccepted >= 0"
            ),
            "the machine's own reader refuses the negative count: {script}"
        );
        let save = script
            .split("const save = async (next) => {")
            .nth(1)
            .expect("the machine saves");
        assert!(
            save.find("if (!bondWritable) return false;")
                .expect("the guard")
                < save.find("store.persist(KEY, text)").expect("the write"),
            "the read-only seed stops the write before it starts: {save}"
        );
    }

    /// A match start suspends the feeding and touches no record: the flag is
    /// the whole state, the open input is cancelled, and neither the start nor
    /// the `applyMode` it runs issues a write or a milestone. The relationship
    /// therefore survives a game unchanged, which the meals counter alone
    /// shows only after the fact.
    #[test]
    fn a_match_start_never_writes_the_bond() {
        let script = hook_script(4, false, true);
        let start = script
            .find("setMatchActive: (value) => {")
            .expect("the hook exposes the match");
        let body = &script[start..];
        let body = &body[..body
            .find("measure: () =>")
            .expect("measure follows setMatchActive")];
        for forbidden in ["save(", "store.persist", "bond =", "announce(", "lastMeal"] {
            assert!(
                !body.contains(forbidden),
                "a match start must not write: {forbidden} in {body}"
            );
        }
        assert!(
            body.contains("if (window.__companionMatch) cancel();"),
            "the pending food is cancelled, not saved: {body}"
        );
        let apply = script
            .split("const applyMode = () => {")
            .nth(1)
            .expect("the machine applies its mode");
        let apply = &apply[..apply
            .find("// The line `#pet-notice`")
            .expect("the notice line follows applyMode")];
        for forbidden in ["save(", "store.persist", "bond ="] {
            assert!(
                !apply.contains(forbidden),
                "a mode change writes no bond: {forbidden} in {apply}"
            );
        }
    }

    /// One touch reaction per cooldown: the cooldown check runs before the shy
    /// branch and stamps the second it spent, the milestone guard stops every
    /// later offer, and a running offer is not re-entered — so fifteen clicks
    /// produce one reaction and one write instead of a queue.
    #[test]
    fn the_touch_cooldown_lets_one_reaction_through() {
        let script = hook_script(6, false, true);
        assert!(
            script.contains("const FEED_COOLDOWN = 30, TOUCH_COOLDOWN = 2;"),
            "the touch cooldown is its own constant: {script}"
        );
        let offer = script
            .split("const offer = async () => {")
            .nth(1)
            .expect("the machine offers a touch");
        let body = &offer[..offer
            .find("const onGrass")
            .expect("the tuft follows the offer")];
        let cooldown = body
            .find("if (active - lastTouch < TOUCH_COOLDOWN) return;")
            .expect("the cooldown check");
        let stamp = body
            .find("lastTouch = active;")
            .expect("the spent second is stamped");
        let shy = body
            .find("if (bond.mealsAccepted < 6) { announce(\"pet.shy\"); return; }")
            .expect("the shy branch");
        let first = body
            .find("if (bond.firstTouch) return;")
            .expect("the milestone guard");
        let write = body.find("await save(next)").expect("the milestone write");
        assert!(
            cooldown < stamp && stamp < shy && shy < first && first < write,
            "cooldown, stamp, shy, guard, one write: {body}"
        );
        assert_eq!(
            body.matches("await save(").count(),
            1,
            "one reaction issues one write: {body}"
        );
        assert!(
            script.contains("if (mode === \"off\" || !shown() || writing) return;"),
            "a running offer is not re-entered from a click: {script}"
        );
    }

    /// A decorative toggle changes the drawing only: the change handler cancels
    /// nothing but the on switch, `applyMode` hides the grass for `e5` without
    /// rebuilding or clearing it, and the regrowth returns before another tuft
    /// while greens are off. The reserved tuft, the held pointer and the spawn
    /// counter therefore survive a switch, and the tuft keeps its place because
    /// the grass transform is the pose's alone.
    #[test]
    fn a_decorative_toggle_leaves_the_pointer_and_the_grass_alone() {
        let script = hook_script(6, false, true);
        let change = script
            .split("on(document, \"change\", (event) => {")
            .nth(1)
            .expect("the machine follows the switches");
        let change = &change[..change
            .find("// The shell writes")
            .expect("the class observer follows")];
        assert!(
            change.contains("if (control.id === \"pet-on\") cancel();"),
            "only the on switch ends the input: {change}"
        );
        assert_eq!(
            change.matches("cancel()").count(),
            1,
            "a decorative switch cancels nothing: {change}"
        );
        for forbidden in ["input", "pointer", "reserved", "food", "markGrass"] {
            assert!(
                !change.contains(forbidden),
                "a decorative toggle touches {forbidden}: {change}"
            );
        }
        let apply = script
            .split("const applyMode = () => {")
            .nth(1)
            .expect("the machine applies its mode");
        let apply = &apply[..apply
            .find("// The line `#pet-notice`")
            .expect("the notice line follows applyMode")];
        assert!(
            apply.contains("if (node) node.hidden = off || stored.e5 === false || !food.length;"),
            "greens off hides the tuft instead of consuming it: {apply}"
        );
        for forbidden in ["markGrass", "spawn", "reserved"] {
            assert!(
                !apply.contains(forbidden),
                "a mode change leaves {forbidden} alone: {apply}"
            );
        }
        assert!(
            !apply.contains("food =") && !apply.contains("food.push"),
            "no tuft is consumed or rebuilt by a mode change: {apply}"
        );
        let regrow = script
            .split("const regrow = () => {")
            .nth(1)
            .expect("the machine grows grass");
        let regrow = &regrow[..regrow
            .find("// The page cannot enter")
            .expect("the invite follows the regrowth")];
        assert!(
            regrow
                .find("if (settings().e5 === false || food.length >= 2) return;")
                .expect("greens off returns early")
                < regrow.find("food.push(").expect("the new tuft"),
            "greens off returns the same tuft, no second one: {regrow}"
        );
        assert!(
            regrow.contains("food.push({ id: String(nextFood++), slot, reserved: false })"),
            "a new tuft starts unreserved: {regrow}"
        );
        assert!(
            !regrow.contains("reserved = false"),
            "growing never clears the held reservation: {regrow}"
        );
        // The tuft's place is the pose's: a stride or a facing moves the body,
        // never the grass anchor.
        let pose = pet::Pose {
            x: 40.0,
            y: 60.0,
            off: 0.0,
        };
        assert_eq!(
            frame_at(&pose).grass,
            "translate(60.0px, 52.0px)",
            "the tuft anchors 20 px right and 8 px above the feet"
        );
        assert_eq!(frame_keyed(&pose, "walk2").grass, frame_at(&pose).grass);
        assert_eq!(frame_at(&pose).grass, pet::transforms(pose).2);
    }

    /// A hidden document holds the walk and the same loop resumes: the report
    /// carries `document.hidden`, a hidden tick is not free (a lost answer is
    /// read as hidden, so a gone bridge never walks the pet away), and the
    /// timer installs exactly one interval with one teardown — a return from
    /// hidden restarts no loop.
    #[test]
    fn a_hidden_document_holds_the_walk_and_the_same_loop_resumes() {
        let hidden = PageTick::read(r#"{"hidden":true,"busy":false}"#);
        assert!(hidden.hidden);
        assert!(!hidden.free(), "a hidden page holds the walk");
        let back = PageTick::read(r#"{"hidden":false,"busy":false}"#);
        assert!(back.free(), "the same tick walks again after the return");
        assert!(
            !PageTick::read("nonsense").free(),
            "a lost answer freezes instead of walking"
        );
        let timer = page_timer(WALK_MS, true);
        assert!(timer.contains("hidden: document.hidden"), "{timer}");
        assert_eq!(
            timer.matches("setInterval(").count(),
            1,
            "one loop, not one per return: {timer}"
        );
        assert_eq!(
            timer.matches("clearInterval(timer)").count(),
            1,
            "one teardown for the one loop: {timer}"
        );
        assert!(
            !timer.contains("visibilitychange"),
            "the timer never restarts on a visibility change: {timer}"
        );
    }

    /// A switched-off pet has no clock and no walk: both page timers skip
    /// their report while the host says so, before anything is built or sent,
    /// so the shell is not woken nine times a second for frames nobody paints.
    #[test]
    fn an_off_pet_sends_no_page_tick() {
        for ms in [WALK_MS, 1000] {
            let timer = page_timer(ms, ms == WALK_MS);
            let gate = timer
                .find("if (window.__companionPetOn === false) return;")
                .expect("the switch gates the tick");
            let report = timer
                .find("dioxus.send(JSON.stringify(")
                .expect("the report");
            assert!(gate < report, "the gate comes first: {timer}");
        }
    }

    /// The host over a fresh state; the probe counts its renders from here.
    fn host() -> (crate::dom_tests::Page, AppState) {
        HOST_PROBE.with(|probe| *probe.borrow_mut() = (0, None));
        let slot: Rc<std::cell::RefCell<Option<AppState>>> = Rc::default();
        let mut page = crate::dom_tests::Page::new({
            let slot = slot.clone();
            move || {
                let state = use_hook(AppState::new);
                use_context_provider(|| state.clone());
                slot.replace(Some(state.clone()));
                rsx! { PetHost {} }
            }
        });
        // The mount's bridges and timers end at once without a page.
        page.run_effects();
        let state = slot.borrow().clone().expect("the host mounted");
        (page, state)
    }

    fn host_renders() -> u32 {
        HOST_PROBE.with(|probe| probe.borrow().0)
    }

    fn tag<'a>(html: &'a str, id: &str) -> &'a str {
        let at = html
            .find(&format!(r#"id="{id}""#))
            .unwrap_or_else(|| panic!("no #{id}: {html}"));
        let from = html[..at].rfind('<').expect("the tag");
        let to = at + html[at..].find('>').expect("the end of the tag");
        &html[from..to]
    }

    /// The presence clock writes its budget on every visible second. A second
    /// that keeps the pet on its side paints nothing new, so it must not
    /// render the host; the second that ends the stay hides the sprite.
    #[test]
    fn a_quiet_second_of_the_presence_clock_leaves_the_host_alone() {
        let (mut page, _state) = host();
        let mounted = host_renders();
        let mut clock = HOST_PROBE
            .with(|probe| probe.borrow().1)
            .expect("the host reports its clock");
        page.update(|| {
            let mut now = *clock.peek();
            assert!(!now.advance("normal", 1.0, true, true), "a quiet second");
            clock.set(now);
        });
        page.run_effects();
        assert_eq!(host_renders(), mounted, "a quiet second renders nothing");
        assert!(!tag(&page.html(), "pet-sprite").contains("hidden=true"));

        page.update(|| {
            let mut now = *clock.peek();
            assert!(
                now.advance("normal", IN_TARGET, true, true),
                "the stay ends"
            );
            clock.set(now);
        });
        page.run_effects();
        assert!(
            host_renders() > mounted,
            "a change of side renders the host"
        );
        assert!(
            tag(&page.html(), "pet-sprite").contains("hidden=true"),
            "{}",
            page.html()
        );
    }

    /// The host paints from the pet's two records and the language. A write
    /// of any other key wakes every reader of the store, and the host is not
    /// one of them; a change of its own record renders it.
    #[test]
    fn a_store_write_of_another_key_leaves_the_host_alone() {
        let (mut page, state) = host();
        let mounted = host_renders();
        page.update(|| {
            let mut prefs = state.prefs();
            prefs.write().set_item(PrefKeys::MODE_V1, "aram");
        });
        page.run_effects();
        assert_eq!(host_renders(), mounted, "another key renders nothing");

        page.update(|| {
            let mut prefs = state.prefs();
            prefs
                .write()
                .set_item(PrefKeys::PET_SETTINGS_V1, r#"{"on":true,"bubbles":false}"#);
        });
        page.run_effects();
        assert!(host_renders() > mounted, "its own record renders the host");
        assert!(
            tag(&page.html(), "pet-bubble").contains("hidden=true"),
            "{}",
            page.html()
        );
    }
}
