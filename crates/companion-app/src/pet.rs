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

/// The write a frame owes. `None` when every transform is the one already there.
pub fn frame_writes(previous: &Frame, next: &Frame) -> Option<&'static str> {
    if previous == next {
        None
    } else if previous.sprite != next.sprite {
        Some("sprite")
    } else if previous.touch != next.touch {
        Some("touch")
    } else {
        Some("grass")
    }
}

/// One rectangle the page reported. `pet` marks the pet's own full-window
/// layers: they are never content, and the coverage rule below drops only
/// those. A card that starts at the origin is content and stays in the grid.
#[derive(Clone, Copy)]
pub struct Obstacle {
    pub rect: Rect,
    pub pet: bool,
}

/// Reads the mounted content rectangles into the grid. A match returns before
/// any read. The pet's own window-filling layer is not content: a rectangle
/// that starts at the origin and covers the page is dropped only when it
/// carries the flag, otherwise the grid would have no walkable cell.
pub fn measure_into(in_game: bool, read: &Cell<u32>, rects: &[Obstacle]) -> pet::Grid {
    if !pet::may_measure(in_game) {
        return pet::Grid::build(0.0, 0.0, &[]);
    }
    read.set(read.get() + 1);
    let content: Vec<Rect> = rects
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
    let width = content
        .iter()
        .map(|rect| rect.x + rect.w)
        .fold(240.0, f64::max);
    let height = content
        .iter()
        .map(|rect| rect.y + rect.h)
        .fold(120.0, f64::max);
    pet::Grid::build(width, height, &content)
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
/// step loop of `ui/pet.js:745` is ~120 ms per cell at its walking speed.
const WALK_MS: u64 = 120;

/// What one page tick reports: whether the document is hidden and whether an
/// input or an action holds the pet (`ui/pet.js:702-703`). The stay clock and
/// the walk read the same report, so both pause on the same states.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageTick {
    pub hidden: bool,
    pub busy: bool,
}

impl PageTick {
    pub fn read(raw: &str) -> Self {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
            // A message the shell cannot read is no report: neither clock
            // moves, so a lost answer never walks the pet away.
            return Self {
                hidden: true,
                busy: false,
            };
        };
        Self {
            hidden: value
                .get("hidden")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
            busy: value
                .get("busy")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
        }
    }

    /// Whether the pet may move: on a visible page with no input and no
    /// running action.
    pub fn free(&self) -> bool {
        !self.hidden && !self.busy
    }
}

/// The page timer both shell clocks read: one message per interval with the
/// document's visibility and the machine's busy verdict. It registers its
/// teardown in `window.__companionPetShell`, the list the component's `use_drop`
/// drains, so a remount starts one timer and never a second beside it.
fn page_timer(ms: u64) -> String {
    format!(
        r#"return await new Promise((resolve) => {{
             const timer = setInterval(() => {{
               dioxus.send(JSON.stringify({{
                 hidden: document.hidden,
                 busy: window.__companionPetBusy?.() === true,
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
/// grid, path, step, presence and painted frame it produces.
struct MeasureCtx {
    state: AppState,
    reads: Rc<Cell<u32>>,
    freq: String,
    pose: Signal<pet::Pose>,
    grid: Signal<pet::Grid>,
    path: Signal<Vec<usize>>,
    step: Signal<usize>,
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
        // channel means the answer could not be read: retry within the cap,
        // then keep the grid the last pass built.
        let mut eval = dioxus::document::eval(MEASURE_SCRIPT);
        let Ok(serde_json::Value::Array(rows)) = eval.recv::<serde_json::Value>().await else {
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
        let rects: Vec<Obstacle> = rows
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
        let built = measure_into(state.in_game_peek(), &reads, &rects);
        let walkable = built.walk.iter().filter(|cell| **cell == 1).count();
        // The text runs of the page split the field into pockets; only the
        // biggest one can be crossed, so the path comes from its ends.
        if let Some((from, to)) = pet::largest_region(&built) {
            // The absence the next exit would take, from the budget the
            // presence clock has actually built.
            let now = *presence.peek();
            let off = pet::off_duration(&freq, now.in_target, now.vis, 0.0, now.off);
            // The pass hands the walk its cells: the tick of 120 ms steps
            // along them without measuring again, and a new pass (a resize, a
            // return from hidden) starts the walk over.
            let (cells, reached) = walk_for(&built, from, to, off);
            step.set(1);
            path.set(cells);
            // The frame decides the write: an away pet paints nothing and
            // a repeated frame is no write either.
            let previous = painted.peek().clone();
            if let Some(next) = presence_frame(&now, Some(&previous), &reached) {
                pose.set(reached);
                painted.set(next);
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
const push = (rect, pet) => {
  if (rect && rect.width > 0 && rect.height > 0) {
    rows.push({ x: rect.x, y: rect.y, w: rect.width, h: rect.height, pet: Boolean(pet) });
  }
};
const node = (element) => push(element.getBoundingClientRect(), false);
const own = ["pet-layer", "pet-interactions"].map((id) => document.getElementById(id));
own.forEach((layer) => {
  if (layer) push(layer.getBoundingClientRect(), true);
});
const skip = (element) =>
  element.id === "pet-root" ||
  element.id === "pet-layer" ||
  element.id === "pet-interactions" ||
  element.id === "app-loading-screen";
const controls = "button, a[href], input, select, textarea, [role=button], [role=tab]";
const range = document.createRange();
const walk = (element) => {
  if (!element || skip(element) || element.hidden) return;
  const style = getComputedStyle(element);
  if (style.display === "none" || style.visibility === "hidden") return;
  if (element.id === "window-titlebar" || element.classList.contains("nav-rail")) {
    node(element);
    return;
  }
  if (element.classList.contains("card") && element.id !== "pet-settings-card") {
    node(element);
    return;
  }
  if (element.matches(controls)) {
    node(element);
    return;
  }
  for (const child of element.childNodes) {
    if (child.nodeType === 3) {
      if (!/\S/.test(child.nodeValue)) continue;
      range.selectNodeContents(child);
      for (const rect of range.getClientRects()) push(rect, false);
    } else if (child.nodeType === 1) {
      walk(child);
    }
  }
};
for (const child of document.body.children) walk(child);
dioxus.send(rows.slice(0, 1200));
} catch (error) {
// dioxus-web appends its `dioxus.close()` after the body, so a throw skipped it
// and `eval.recv` never resolved: `measuring` stayed set and the pet never
// measured again. An empty answer ends the pass and leaves the capped retry in
// charge.
dioxus.send([]);
}"##;

/// The pose the sprite paints after walking `steps` cells. The presence
/// budget and the path come from the same core functions.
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

/// The frame of one pose under the idle drawing. The walk passes the key of
/// its stride through [`frame_keyed`].
pub fn frame_at(pose: &pet::Pose) -> Frame {
    frame_keyed(pose, "idle0")
}

/// The frame of one pose under `key`. The shadow is the pixel art of that key,
/// so a changed key is a changed drawing and the DOM writes `data-k` and
/// `box-shadow` once per pose instead of once per step.
pub fn frame_keyed(pose: &pet::Pose, key: &'static str) -> Frame {
    let (sprite, touch, grass) = pet::transforms(*pose, None);
    Frame {
        key,
        pixels: pet::frame(key),
        sprite,
        touch,
        grass,
    }
}

/// The frame the presence owes. A pet that is away paints nothing, and a
/// frame that repeats the last one is no write either (`frame_writes`).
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

/// Hands the presence to the page: the hook hides the pet's click targets
/// while it is away, and `window.LoLPet.state()` reports the phase.
async fn push_presence(shows: bool) {
    let _ = dioxus::document::eval(&format!(
        "window.__companionPetPresence = \"{}\"; window.__companionPetPresenceChanged?.();",
        if shows { "in" } else { "off" }
    ))
    .await;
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

pub use pet::{anim_restored_keeps_reduce, grass_after, hour_override, PetMode};

pub fn settings_store(settings: &pet::Settings) -> String {
    format!(
        r#"{{"on":{},"freq":"{}","bubbles":{},"e1":{},"e4":{},"e5":{},"e6":{},"horizon":{},"reduce":"{}"}}"#,
        settings.on,
        settings.freq,
        settings.bubbles,
        settings.e1,
        settings.e4,
        settings.e5,
        settings.e6,
        settings.horizon,
        settings.reduce
    )
}

pub fn presentation(settings: &pet::Settings, anim_on: bool, reduced_motion: bool) -> pet::Drawing {
    pet::drawing(settings, anim_on, reduced_motion)
}

pub fn meals_after_two_offers(last_meal: f64) -> pet::Tufts {
    pet::second_offer(10.0, last_meal, 0, 1)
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
    let prefs = state.prefs();
    let settings_text = prefs
        .read()
        .get(PrefKeys::PET_SETTINGS_V1)
        .map(str::to_owned);
    let bond_text = prefs.read().get(PrefKeys::PET_BOND_V1).map(str::to_owned);
    let settings = pet::Settings::read(settings_text.as_deref());
    let bond = pet::Bond::read(bond_text.as_deref());
    let stage = pet::bond_stage(bond.meals, bond.first_touch);
    let shown = settings.on && !in_game;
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
    const IN_TARGET: f64 = 45.0;
    let presence = use_signal(|| pet::Presence::entering(IN_TARGET));
    // The frame the sprite and the targets show. A repeated frame is no write,
    // and an away pet writes none at all.
    let painted = use_signal(|| frame_at(&pose.peek()));
    let frame = painted.read().clone();
    // The cells the last pass walked and the step the tick stands on. The
    // page's loop walks its plan the same way, one action at a time
    // (`ui/pet.js:745`); here the measured pocket is the route.
    let path = use_signal(Vec::<usize>::new);
    let step = use_signal(|| 0usize);
    let pet_shows = presence.read().shows();
    let meals = bond.meals;
    let cells = grid.read().walk.iter().filter(|cell| **cell == 1).count();
    let label_state = state.clone();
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
        use_hook(move || {
            let bridge_state = bridge_state.clone();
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
    // A resize and a return from a hidden window ask for a fresh measurement,
    // like the `resize`/`visibilitychange` handlers of ui/pet.js:891,923,945.
    let measure_tick = use_signal(|| 0u32);
    use_hook(move || {
        let mut tick = measure_tick;
        spawn(async move {
            // Stays open: every request bumps the counter the measure effect
            // follows. A closed channel keeps the grid the last pass built.
            let mut eval = dioxus::document::eval(
                r#"const onResize = () => dioxus.send("resize");
                   const onVisible = () => { if (!document.hidden) dioxus.send("visible"); };
                   window.addEventListener("resize", onResize);
                   document.addEventListener("visibilitychange", onVisible);
                   window.__companionPetShell = window.__companionPetShell || [];
                   window.__companionPetShell.push(() => {
                     window.removeEventListener("resize", onResize);
                     document.removeEventListener("visibilitychange", onVisible);
                   });
                   return true;"#,
            );
            while eval.recv::<String>().await.is_ok() {
                tick.set(tick() + 1);
            }
        });
    });
    // Measured from an effect, not `onmounted`: the mount handler of the
    // layer never fires in the web build, so the pet would keep its start
    // pose (top-left, under the titlebar and its drag region) forever.
    // `in_game()` is read here, not peeked, so the end of a match re-runs the
    // measurement. The stored switches arrive one key at a time while the
    // store boots, so they go through a memo: only a real change of the
    // switch starts another pass, not every key the store writes.
    let switch_state = state.clone();
    let pet_on = use_memo(move || {
        let stored = switch_state
            .prefs()
            .read()
            .get(PrefKeys::PET_SETTINGS_V1)
            .map(str::to_owned);
        pet::Settings::read(stored.as_deref()).on
    });
    // The frequency decides how long an absence has to be, and the store
    // writes it one key at a time while it boots, so it goes through a memo.
    let freq_state = state.clone();
    let pet_freq = use_memo(move || {
        let stored = freq_state
            .prefs()
            .read()
            .get(PrefKeys::PET_SETTINGS_V1)
            .map(str::to_owned);
        pet::Settings::read(stored.as_deref()).freq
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
        let mut tick = measure_tick;
        spawn(async move {
            // `#pet-root` carries `hidden` on this very rule: a layer nobody
            // sees has no grid to fill, so a pass would only cost layout.
            if !shown {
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
            let mut eval = dioxus::document::eval(&page_timer(1000));
            let mut in_match = false;
            while let Ok(raw) = eval.recv::<String>().await {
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
    // (`ui/pet.js:617-631` plans them, :745 steps them). A match, an away pet,
    // a hidden document and an open input leave it standing. The timer is in
    // the shell's cleanup list, so a remount starts one walk beside the
    // machine and the drop removes it.
    let walk_state = state.clone();
    use_hook(move || {
        let mut pose = pose;
        let mut painted = painted;
        let path = path;
        let mut step = step;
        let grid = grid;
        let presence = presence;
        let walk_state = walk_state.clone();
        spawn(async move {
            let mut eval = dioxus::document::eval(&page_timer(WALK_MS));
            while let Ok(raw) = eval.recv::<String>().await {
                if !PageTick::read(&raw).free()
                    || walk_state.in_game_peek()
                    || !presence.peek().shows()
                    || !*pet_on.peek()
                {
                    continue;
                }
                // The cells of the last pass, read in place: a tick copies no
                // route, only one cell's pose.
                let path_now = path.peek();
                if path_now.len() < 2 {
                    continue;
                }
                let next = *step.peek() + 1;
                let mut reached = *pose.peek();
                let key = if next < path_now.len() {
                    step.set(next);
                    reached = pet::pose_along(&grid.peek(), path_now.as_slice(), next, reached.off);
                    STRIDES[next % STRIDES.len()]
                } else {
                    // The path is walked: the pet stands on its last cell and
                    // the sprite settles on the idle frame once.
                    if painted.peek().key == IDLE {
                        continue;
                    }
                    IDLE
                };
                let next_frame = frame_keyed(&reached, key);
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
                // The bond spec seeds petBond_v1 by rewriting /ui/pet.js. Fetch
                // it before the hook reads the store; a missing file must not
                // block. A fetch would skip the spec's route. The script runs
                // only once AppStorage exists, so the rewritten body can seed
                // the store.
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
        let prefs_state = state.clone();
        use_effect(move || {
            let prefs = prefs_state.prefs();
            let settings = prefs
                .read()
                .get(PrefKeys::PET_SETTINGS_V1)
                .map(str::to_owned);
            let bond = prefs.read().get(PrefKeys::PET_BOND_V1).map(str::to_owned);
            let _ = dioxus::document::eval(&format!(
                "window.__companionPetPrefs = {{ settings: {settings}, bond: {bond} }};\
                 window.__companionPetSync?.(window.__companionPetPrefs.bond);",
                settings = serde_json::to_string(&settings).unwrap_or_else(|_| "null".to_owned()),
                bond = serde_json::to_string(&bond).unwrap_or_else(|_| "null".to_owned()),
            ));
        });
        let store_state = state.clone();
        let script = hook_script_native(meals, bond.first_touch, bond.writable);
        use_hook(move || {
            let store_state = store_state.clone();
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
                    answer_store(&store_state, store_message(&value)).await;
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
            "data-walkable": "{cells}",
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
                    hidden: !pet_shows,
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
                div { id: "pet-bubble", hidden: !settings.bubbles, "aria-hidden": "true" }
                div { id: "pet-niche", hidden: !settings.e4, "aria-hidden": "true" }
                div { id: "pet-fly", hidden: !settings.e6, "aria-hidden": "true" }
                // No id: `#pet-horizon` is the settings switch, and the canvas is
                // only ever reached through the object that owns it (ui/pet.js:123).
                canvas { hidden: !settings.horizon, "aria-hidden": "true" }
                div { id: "pet-sky", hidden: !settings.e1, "aria-hidden": "true" }
            }
            div {
                id: "pet-interactions",
                style: "position: fixed; left: 0; top: 0; width: 100vw; height: 100vh; z-index: 61; pointer-events: none",
                // Fixed squares: the text label lived in the button and made the
                // target content-sized (109 x 16 px, overlapping the pet target
                // and failing axe target-size). ui/pet.js sets the same 32 px box
                // per frame and keeps the name in aria-label only; a coarse
                // pointer gets the 44 px box of ui/pet.js:306.
                style { "#pet-interactions .pet-target{{position:absolute;left:0;top:0;pointer-events:auto;touch-action:none;background:transparent;border:0;padding:0;margin:0;width:32px;height:32px;color:var(--text);cursor:pointer}}#pet-interactions .pet-target:focus:not(:focus-visible){{outline:none}}#pet-interactions button.pet-target:focus-visible{{outline:1px dashed var(--text);outline-offset:1px}}#pet-layer .pet-heart{{position:absolute;width:1px;height:1px;pointer-events:none}}@media (pointer: coarse){{#pet-interactions .pet-target{{width:44px;height:44px}}}}" }
                button {
                    id: "pet-grass",
                    class: "pet-target pet-grass-target",
                    r#type: "button",
                    hidden: true,
                    "data-pet-grass": "0",
                    "data-food-id": "1",
                    style: "left: 0; top: 0; transform: {frame.grass}",
                    "aria-label": i18n_ctx::tr(label_state.lang_peek(), "pet.grass").as_ref(),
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
                    "aria-label": i18n_ctx::tr(label_state.lang_peek(), "pet.touch").as_ref()
                }
            }
        }
    }
}

/// What Enter on the scuttler does. The sixth meal does not touch; the next
/// Enter does, and only after its own write stayed.
pub fn offer_enter(bond: pet::Bond, stored: bool) -> (pet::Bond, &'static str) {
    if !bond.first_touch && bond.meals >= 6 {
        let next = bond.accept_touch(stored);
        return (next, if stored { "petting" } else { "idle" });
    }
    let next = bond.accept_meal(stored);
    (next, "feeding")
}

/// A match drops the open feeding. The meals stay where the last write left them.
pub fn match_suspends(bond: pet::Bond) -> (pet::Bond, &'static str, &'static str) {
    (bond, "off", "none")
}

/// The fields `pet-bond.spec.js` and `preview.spec.js` read off `window.LoLPet`.
/// Enter runs the same machine: a meal counts only after `petBond_v1` kept it,
/// and the first touch waits for six meals plus its own write. `writable` is
/// the verdict the shell read from the store (`Bond::read`): a record of a
/// newer app is never rebuilt, so neither read nor save nor offer may write.
pub fn hook_script(meals: u32, first_touch: bool, writable: bool) -> String {
    machine_script(meals, first_touch, writable, WEB_STORE)
}

/// The same machine for the desk build, whose page has no `AppStorage`. The
/// record is read from the store snapshot the shell pushes into
/// `window.__companionPetPrefs`; a write travels over the eval channel to
/// `store_set` and is answered with the keys `flush` rolled back.
pub fn hook_script_native(meals: u32, first_touch: bool, writable: bool) -> String {
    machine_script(meals, first_touch, writable, NATIVE_STORE)
}

/// The web store: `AppStorage` is the read the Live Suite drives; the write
/// travels on `WEB_BRIDGE`, the one channel that also serves
/// `AppStorage.flush()`. `AppStorage.setItem` writes over another channel, so a
/// flush could reach `store_set` before the write did and report `[]` for a
/// write the queue rolled back later, which counted a meal. An optimistic
/// mirror is no proof that a write stayed.
const WEB_STORE: &str = r#"const store = {
  get: (key) => { try { return window.AppStorage ? window.AppStorage.getItem(key) : null; } catch { return null; } },
  persist: async (key, text) => {
    // Without the bridge nothing can keep the write.
    if (typeof window.__companionPetSet !== "function") return false;
    // A failure of another key does not revoke this one.
    const failed = await window.__companionPetSet(key, text);
    return Array.isArray(failed) && !failed.includes(key);
  }
};"#;

/// The web bridge: one channel for the machine's writes and the page's flush.
/// A write issued before a flush is handled before it, so the flush waits for
/// the queue instead of answering a list it has not seen yet. The answers name
/// the keys the queue rolled back (`__companionPetStoreAnswer`,
/// `__companionFlushQueue`), never the page's optimistic mirror.
#[cfg(target_arch = "wasm32")]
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
// hook has not written a bond of its own.
window.__companionPetSync = (text) => {
  if (wrote) return;
  memory.bond = text;
  bond = read();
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

fn machine_script(meals: u32, first_touch: bool, writable: bool, store: &str) -> String {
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
  {store}
  const read = () => {{
    let raw = null;
    try {{ raw = store.get(KEY); }} catch {{ raw = null; }}
    if (raw == null) return {{ ...seed }};
    try {{
      const value = JSON.parse(raw);
      const milestones = value && value.milestones;
      const valid = value && value.schemaVersion === 1
        && Number.isSafeInteger(value.mealsAccepted) && value.mealsAccepted >= 0
        && typeof value.firstTouch === "boolean"
        && milestones !== null && typeof milestones === "object" && !Array.isArray(milestones)
        && Object.values(milestones).every((flag) => typeof flag === "boolean");
      if (!valid) throw new Error("foreign bond");
      bondWritable = true;
      // `lastMealAt` is additive and belongs to the record: without it a
      // reload lifts the meal cooldown (ui/pet.js:299 restores it the same
      // way).
      const parsed = {{ schemaVersion: 1, mealsAccepted: value.mealsAccepted, firstTouch: value.firstTouch, milestones: {{ ...milestones }} }};
      if (Number.isFinite(value.lastMealAt)) parsed.lastMealAt = value.lastMealAt;
      return parsed;
    }} catch {{
      bondWritable = false;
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
  const announce = (key) => {{ message = key; }};
  const grass = () => document.getElementById("pet-grass");
  const touch = () => document.getElementById("pet-touch");
  const stage = () => bond.mealsAccepted >= 12 && bond.firstTouch ? "connected" : bond.mealsAccepted >= 6 ? "tame" : bond.mealsAccepted >= 3 ? "familiar" : bond.mealsAccepted >= 1 ? "skeptical" : "stranger";
  // The presence clock of the shell (`Presence` in companion-core): while the
  // pet is away nobody can touch it, the grass stays reachable.
  const present = () => (window.__companionPetPresence ?? "in") !== "off";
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
    const hour = new URLSearchParams(location.search).has("pethour");
    document.documentElement.dataset.pethour = hour ? "1" : "0";
    const root = document.getElementById("pet-root");
    if (root) root.hidden = off;
    const node = grass();
    // An eaten tuft comes back only through the regrowth tick, never through a
    // mode change.
    if (node) node.hidden = off || stored.e5 === false || !food.length;
    const target = touch();
    if (target) target.hidden = off || !present();
  }};
  const save = async (next) => {{
    // A foreign record is never rewritten, not even after a refused offer.
    if (!bondWritable) return false;
    const text = JSON.stringify(next);
    if (!(await store.persist(KEY, text))) return false;
    bond = JSON.parse(text);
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
  const cancel = () => {{
    input = null; pointer = null; activity = "idle";
    food.forEach((item) => {{ item.reserved = false; }});
    document.getElementById("pet-hearts")?.replaceChildren();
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
  const invite = () => {{
    // Grass offered while the pet is away invites it back instead of feeding
    // it (ui/pet.js:719). The arrival loop is not part of this port, so the
    // notice and the milestone land at the offer; the tuft stays where it is.
    if (present()) return;
    announce("pet.invite");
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
    if (!input || mode === "off") return;
    if (!bondWritable) {{ cancel(); return; }}
    // An away pet cannot eat: the offer invites it back instead.
    if (!present()) {{ invite(); cancel(); return; }}
    // A second meal inside the cooldown keeps the tuft and says the pet is
    // full (ui/pet.js:459).
    if (active - lastMeal < FEED_COOLDOWN) {{ announce("pet.full"); cancel(); return; }}
    activity = "feeding";
    const eaten = input.food;
    // The meal stamps its own time and records the milestone, like
    // ui/pet.js:467.
    const next = {{ ...bond, mealsAccepted: bond.mealsAccepted + 1, lastMealAt: Date.now(), milestones: {{ ...bond.milestones, firstMeal: true }} }};
    if (await save(next)) {{
      food = food.filter((item) => item !== eaten);
      lastMeal = active;
      // ui/pet.js:473: the sixth meal is the invitation.
      announce(next.mealsAccepted === 6 ? "pet.invite" : "pet.accepted");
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
    if (mode === "off" || !present() || writing) return;
    writing = true;
    try {{ await offer(); }} finally {{ writing = false; }}
  }};
  const offer = async () => {{
    if (mode === "off" || !present()) return;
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
    // (ui/pet.js:509).
    const next = {{ ...bond, firstTouch: true, milestones: {{ ...bond.milestones, firstTouch: true }} }};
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
    input = {{ kind: "pressed", food: item, x: event.clientX, y: event.clientY, ox: event.clientX, oy: event.clientY, touch: event.pointerType === "touch" }};
    pointer = event.pointerId;
    try {{ event.currentTarget.setPointerCapture?.(event.pointerId); }} catch {{ cancel(); }}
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
    const dragging = input.kind === "dragging";
    const box = touch()?.getBoundingClientRect();
    const hit = box && event.clientX >= box.left && event.clientX <= box.right && event.clientY >= box.top && event.clientY <= box.bottom;
    pointer = null; suppress = performance.now() + 350;
    if (event.currentTarget.hasPointerCapture?.(event.pointerId)) event.currentTarget.releasePointerCapture(event.pointerId);
    const moved = Math.hypot((input?.x || 0) - (input?.ox || 0), (input?.y || 0) - (input?.oy || 0)) > 5;
    if (dragging && moved && hit && Math.hypot((input?.x || 0) - (input?.ox || 0), (input?.y || 0) - (input?.oy || 0)) > 40) await commit();
    else if (dragging && moved && input?.touch) cancel();
    else if (input) {{ input.kind = "selected"; invite(); }}
    event.stopPropagation();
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
  }};
  window.__companionPetDestroy = destroy;
  if (!wire()) {{
    const wait = new MutationObserver(() => {{ if (wire()) wait.disconnect(); }});
    observe(wait, {{ childList: true, subtree: true }});
  }}
  // The shell's presence clock pushes the phase; the pet reads it in
  // `present()` and hides its target when it is away.
  window.__companionPetPresenceChanged = applyMode;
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
      phase: mode === "off" || !present() ? "off" : "in", layer: "fg",
      x: window.__companionPetPose?.x ?? x, y: window.__companionPetPose?.y ?? y,
      op: mode === "off" || !present() ? 0 : op,
      hard: window.__companionPetPose?.hard ?? hard, walkable: window.__companionPetPose?.walkable ?? walkable,
      passes: window.__companionPetPasses ?? 0,
      intervals, listeners,
      bond: {{ mealsAccepted: bond.mealsAccepted, firstTouch: bond.firstTouch, stage: stage(), milestones: {{ ...bond.milestones }} }},
      activity, input: input?.kind || "none", mode,
      writable: bondWritable, notice: bondWritable ? (message || null) : "pet.invalidBond",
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
    /// No id means no writer to answer (a foreign message on the channel).
    Silent,
}

/// What one bridge message asks for. The id is read first: a malformed write
/// still has a writer that needs its failed answer.
pub fn store_message(value: &serde_json::Value) -> StoreMessage {
    if value.as_str() == Some("flush") {
        return StoreMessage::Flush;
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
        StoreMessage::Flush | StoreMessage::Silent => return,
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

    #[test]
    fn a_match_does_not_measure_and_hides_the_pet() {
        let reads = Cell::new(0);
        let grid = measure_into(
            true,
            &reads,
            &[Obstacle {
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 80.0,
                    h: 40.0,
                },
                pet: false,
            }],
        );
        assert_eq!(reads.get(), 0, "the match branch returns before the read");
        assert!(grid.walk.iter().all(|cell| *cell == 0));
        let open = measure_into(
            false,
            &reads,
            &[Obstacle {
                rect: Rect {
                    x: 20.0,
                    y: 8.0,
                    w: 16.0,
                    h: 12.0,
                },
                pet: false,
            }],
        );
        assert_eq!(reads.get(), 1, "outside a match the rectangles are read");
        assert!(open.gw > 0);
        let (kept, mode, input) = match_suspends(pet::Bond::fresh());
        assert_eq!(mode, "off");
        assert_eq!(input, "none");
        assert_eq!(kept.meals, 0);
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

    #[test]
    fn an_unchanged_frame_writes_nothing() {
        let frame = Frame {
            key: IDLE,
            pixels: "1px 1px 0 0 #0b0b0b".into(),
            sprite: "translate(1.0px, 2.0px)".into(),
            touch: "translate(1.0px, 2.0px)".into(),
            grass: "translate(8.0px, 4.0px)".into(),
        };
        assert_eq!(frame_writes(&frame, &frame), None);
        let moved = Frame {
            sprite: "translate(3.0px, 2.0px)".into(),
            ..frame.clone()
        };
        assert_eq!(frame_writes(&frame, &moved), Some("sprite"));
        // A stride at the same place is still a new frame: the drawing
        // changed, so `data-k` and its shadow are owed. The shell compares the
        // whole frame, not only the three transforms `frame_writes` names.
        let stride = Frame {
            key: "walk1",
            pixels: "2px 1px 0 0 #0b0b0b".into(),
            ..frame.clone()
        };
        assert_ne!(stride, frame);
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
            "intervals",
            "listeners",
            "window.__companionPetBusy",
            "foodTarget",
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
                busy: true
            }
        );
        assert!(!busy.free(), "an open input or action holds the pet");
        assert!(PageTick::read(r#"{"hidden":true}"#).hidden);
        assert!(
            !PageTick::read("nonsense").free(),
            "a message the shell cannot read moves nothing"
        );
        assert!(PageTick::read(r#"{"hidden":false,"busy":false}"#).free());
        // Both shell clocks report the same two fields.
        for ms in [WALK_MS, 1000] {
            let timer = page_timer(ms);
            assert!(
                timer.contains("window.__companionPetBusy?.() === true"),
                "{timer}"
            );
            assert!(timer.contains("document.hidden"), "{timer}");
            assert!(
                timer.contains("window.__companionPetShell.push(() => clearInterval(timer))"),
                "the teardown is in the shell's cleanup list: {timer}"
            );
            assert!(timer.contains(&format!("}}, {ms});")), "{timer}");
        }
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
    /// pet never measured again. The body is guarded and answers an empty list
    /// on a throw, which ends the pass.
    #[test]
    fn a_throwing_measure_pass_answers_instead_of_hanging() {
        let guard = MEASURE_SCRIPT.find("try {").expect("the body is guarded");
        let rows = MEASURE_SCRIPT
            .find("dioxus.send(rows.slice(0, 1200));")
            .expect("the real answer");
        let catch = MEASURE_SCRIPT
            .find("} catch (error) {")
            .expect("the catch of the guarded body");
        let empty = MEASURE_SCRIPT
            .find("dioxus.send([]);")
            .expect("the empty answer");
        assert!(guard < rows && rows < catch && catch < empty);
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
            "milestones: { ...bond.milestones, firstMeal: true }",
            "milestones: { ...bond.milestones, firstTouch: true }",
            "milestones: { ...bond.milestones, invitation: true }",
            "food = [eaten, ...food.filter((item) => item !== eaten)]",
        ] {
            assert!(script.contains(needle), "{needle} missing from {script}");
        }
        // The notice is the one `state()` reports, with the read-only verdict
        // overriding it.
        assert!(
            script.contains("notice: bondWritable ? (message || null) : \"pet.invalidBond\""),
            "{script}"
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

    fn bond(meals: u32) -> pet::Bond {
        pet::Bond::read(Some(&format!(
            r#"{{"schemaVersion":1,"mealsAccepted":{meals},"firstTouch":false,"milestones":{{}}}}"#
        )))
    }

    #[test]
    fn five_meals_and_a_kept_write_reach_six_without_a_touch() {
        let (fed, activity) = offer_enter(bond(5), true);
        assert_eq!(fed.meals, 6);
        assert!(!fed.first_touch);
        assert_eq!(activity, "feeding");
        assert!(fed.store().contains("\"mealsAccepted\":6"));
        assert!(fed.store().contains("\"firstTouch\":false"));
        let (lost, _) = offer_enter(bond(5), false);
        assert_eq!(lost.meals, 5, "a failed write returns the food");
    }

    #[test]
    fn the_enter_after_six_meals_is_the_first_touch() {
        let (touched, activity) = offer_enter(bond(6), true);
        assert!(touched.first_touch);
        assert_eq!(activity, "petting");
        assert!(touched.store().contains("\"firstTouch\":true"));
        let (kept, idle) = offer_enter(bond(6), false);
        assert!(!kept.first_touch, "the touch waits for its own write");
        assert_eq!(idle, "idle");
    }

    #[test]
    fn a_match_drops_the_feeding_and_keeps_the_meals() {
        let (bond, mode, input) = match_suspends(bond(3));
        assert_eq!(mode, "off");
        assert_eq!(input, "none");
        assert_eq!(bond.meals, 3);
    }

    /// The host measures content, not its own full-window layer. A covering
    /// obstacle leaves a blocked cell and a free cell beside it; the layer
    /// itself is dropped by its flag, while a card of the same size stays.
    #[test]
    fn the_grid_comes_from_content_obstacles_not_the_pet_layer() {
        let reads = Cell::new(0);
        let content = Rect {
            x: 40.0,
            y: 20.0,
            w: 24.0,
            h: 16.0,
        };
        let grid = measure_into(
            false,
            &reads,
            &[Obstacle {
                rect: content,
                pet: false,
            }],
        );
        assert!(
            grid.walk.contains(&1),
            "a content obstacle leaves a walkable cell"
        );
        let covering = cell_of(
            &grid,
            content.x + content.w / 2.0,
            content.y + content.h / 2.0,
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
            &[Obstacle {
                rect: layer,
                pet: true,
            }],
        );
        assert!(
            filled.walk.contains(&1),
            "the window-filling layer is not an obstacle"
        );
        let card = measure_into(
            false,
            &reads,
            &[Obstacle {
                rect: layer,
                pet: false,
            }],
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
        assert_eq!(frame_writes(&frame, &frame), None);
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

    /// `setMatchActive(true)` stays off after the mode is applied again, and
    /// a pointer that was already down is dropped before it can read a box.
    #[test]
    fn a_match_stays_off_and_drops_the_held_pointer() {
        let open = PetMode::shown();
        let matched = open.set_match_active(true).apply();
        assert_eq!(matched.mode, "off");
        assert!(matched.pointer_dropped, "the held pointer is cancelled");
        let released = matched.set_match_active(false).apply();
        assert_ne!(released.mode, "off");
        // "No measurement during a match" lives on the read counter (see
        // `a_match_does_not_measure_and_hides_the_pet`): an open page reads
        // once, a match adds nothing. A value that can differ, unlike a field
        // that no branch ever set.
        let reads = Cell::new(0);
        let obstacle = [Obstacle {
            rect: Rect {
                x: 20.0,
                y: 8.0,
                w: 16.0,
                h: 12.0,
            },
            pet: false,
        }];
        measure_into(false, &reads, &obstacle);
        let open_reads = reads.get();
        assert_eq!(open_reads, 1, "an open page reads the rectangles");
        measure_into(true, &reads, &obstacle);
        assert_eq!(reads.get(), open_reads, "a match adds no read");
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
}
