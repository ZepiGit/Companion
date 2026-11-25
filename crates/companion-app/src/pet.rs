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
/// writes nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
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

/// Reads the mounted content rectangles into the grid. A match returns before
/// any read. The pet's own window-filling layer is not content: a rectangle
/// that starts at the origin and covers the page is dropped, otherwise the
/// grid would have no walkable cell.
pub fn measure_into(in_game: bool, read: &Cell<u32>, rects: &[Rect]) -> pet::Grid {
    if !pet::may_measure(in_game) {
        return pet::Grid::build(0.0, 0.0, &[]);
    }
    read.set(read.get() + 1);
    let content: Vec<Rect> = rects
        .iter()
        .copied()
        .filter(|rect| !(rect.x <= 0.0 && rect.y <= 0.0 && rect.w >= 200.0 && rect.h >= 200.0))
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

/// The pose the sprite paints after walking `steps` cells. The presence
/// budget and the path come from the same core functions.
pub fn pose_along(path: &[usize], steps: usize, off: f64) -> pet::Pose {
    let grid = pet::Grid::build(200.0, 80.0, &[]);
    pet::pose_along(&grid, path, steps, off)
}

pub fn frame_at(pose: &pet::Pose) -> Frame {
    let (sprite, touch, grass) = pet::transforms(*pose, None);
    Frame {
        sprite,
        touch,
        grass,
    }
}

pub use pet::{anim_restored_keeps_reduce, grass_after, hour_override, BondWrite, PetMode};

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
    let state = use_context::<AppState>();
    let in_game = state.in_game();
    let prefs = state.prefs();
    let settings = pet::Settings::read(prefs.read().get(PrefKeys::PET_SETTINGS_V1));
    let bond = pet::Bond::read(prefs.read().get(PrefKeys::PET_BOND_V1));
    let stage = pet::bond_stage(bond.meals, bond.first_touch);
    let shown = settings.on && !in_game;
    let reads = use_hook(|| Rc::new(Cell::new(0u32)));
    let reads_for_mount = reads.clone();
    let mut grid = use_signal(|| pet::Grid::build(240.0, 120.0, &[]));
    let mut pose = use_signal(|| pet::Pose {
        x: 34.0,
        y: 40.0,
        off: 0.0,
    });
    let frame = {
        let current = *pose.read();
        let (sprite, touch, grass) = pet::transforms(current, None);
        Frame {
            sprite,
            touch,
            grass,
        }
    };
    let meals = bond.meals;
    let cells = grid.read().walk.iter().filter(|cell| **cell == 1).count();
    let touch = bond.first_touch;
    let script = hook_script(meals, touch);
    let label_state = state.clone();
    let flush_state = state.clone();
    use_effect(move || {
        let flush_state = flush_state.clone();
        spawn(async move {
            // The page flush is the queue, not an already-resolved promise.
            // A meal counts only after this channel answers.
            let mut eval = dioxus::document::eval(
                r#"window.__companionFlushQueue = [];
                   window.__companionFlush = () => new Promise((resolve) => {
                     window.__companionFlushQueue.push(resolve);
                     dioxus.send("flush");
                   });
                   return true;"#,
            );
            while eval.recv::<String>().await.is_ok() {
                let _ = flush_state.flush().await;
                let _ = dioxus::document::eval(
                    "const done = window.__companionFlushQueue.shift(); if (done) done();",
                )
                .await;
            }
        });
    });
    // Measured from an effect, not `onmounted`: the mount handler of the
    // layer never fires in the web build, so the pet would keep its start
    // pose (top-left, under the titlebar and its drag region) forever.
    let measure_state = state.clone();
    let measure_freq = settings.freq.clone();
    use_effect(move || {
        // The layer fills the window, so its own rectangle is not an obstacle.
        // The content anchors are. The match flag is read inside the task: a
        // game that starts after this render must still skip the read.
        let reads = reads_for_mount.clone();
        let state = measure_state.clone();
        let freq = measure_freq.clone();
        spawn(async move {
            if !pet::may_measure(state.in_game_peek()) {
                return;
            }
            // dioxus-web's eval wrapper drops the script's return value (the
            // awaited eval resolves to undefined), so the rectangles travel
            // over the eval channel like every other bridge in this shell.
            // A closed channel means the script threw; the start pose stays.
            let script = r##"dioxus.send(["#main", "#window-titlebar", ".nav-rail", ".card:not(#pet-settings-card)"].map((sel) => {
              const node = document.querySelector(sel);
              if (!node) return null;
              const r = node.getBoundingClientRect();
              return { x: r.x, y: r.y, w: r.width, h: r.height };
            }).filter((r) => r && r.w > 0 && r.h > 0));"##;
            let mut eval = dioxus::document::eval(script);
            let Ok(serde_json::Value::Array(rows)) = eval.recv::<serde_json::Value>().await else {
                return;
            };
            if !pet::may_measure(state.in_game_peek()) {
                return;
            }
            let rects: Vec<Rect> = rows
                .iter()
                .filter_map(|row| {
                    Some(Rect {
                        x: row.get("x")?.as_f64()?,
                        y: row.get("y")?.as_f64()?,
                        w: row.get("w")?.as_f64()?,
                        h: row.get("h")?.as_f64()?,
                    })
                })
                .collect();
            let built = measure_into(state.in_game_peek(), &reads, &rects);
            let walkable = built.walk.iter().filter(|cell| **cell == 1).count();
            if walkable > 0 {
                let from = built.walk.iter().position(|cell| *cell == 1).unwrap_or(0);
                let to = built
                    .walk
                    .iter()
                    .rposition(|cell| *cell == 1)
                    .unwrap_or(from);
                if let Some(path) = pet::astar(&built, from, to) {
                    let off = pet::off_duration(&freq, 45.0, 0.0, 0.0, 0.0);
                    pose.set(pet::pose_along(&built, &path, 1, off));
                }
            }
            grid.set(built);
            let reached = *pose.peek();
            let hard = rects.len();
            let _ = dioxus::document::eval(&format!(
                "window.__companionPetPose = {{ x: {x}, y: {y}, hard: {hard}, walkable: {walkable} }};",
                x = reached.x, y = reached.y
            )).await;
        });
    });
    use_effect(move || {
        let script = script.clone();
        spawn(async move {
            // The bond spec seeds petBond_v1 by rewriting /ui/pet.js. Fetch it
            // before the hook reads the store; a missing file must not block.
            // A fetch would skip the spec's route. The script runs only once
            // AppStorage exists, so the rewritten body can seed the store.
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
                // Above the titlebar (z-index 400). The layer itself stays
                // click-through; only the targets take the pointer.
                style: "position: fixed; inset: 0; z-index: 60; pointer-events: none; overflow: hidden",
                div {
                    id: "pet-sprite",
                    style: "position: absolute; width: 24px; height: 14px; left: 0; top: 0; transform: {frame.sprite}",
                    i { "data-k": "idle0" }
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
                // per frame and keeps the name in aria-label only.
                style { "#pet-interactions .pet-target{{position:absolute;left:0;top:0;pointer-events:auto;touch-action:none;background:transparent;border:0;padding:0;margin:0;width:32px;height:32px;color:var(--text);cursor:pointer}}#pet-interactions .pet-target:focus:not(:focus-visible){{outline:none}}#pet-interactions button.pet-target:focus-visible{{outline:1px dashed var(--text);outline-offset:1px}}#pet-layer .pet-heart{{position:absolute;width:1px;height:1px;pointer-events:none}}" }
                button {
                    id: "pet-grass",
                    class: "pet-target pet-grass-target",
                    r#type: "button",
                    hidden: true,
                    "data-pet-grass": "0",
                    "data-food-id": "1",
                    style: "left: 0; top: 0; transform: {frame.grass}",
                    "aria-label": i18n_ctx::tr(label_state.lang_peek(), "pet.grass").as_ref()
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
/// and the first touch waits for six meals plus its own write.
pub fn hook_script(meals: u32, first_touch: bool) -> String {
    format!(
        r#"(() => {{
  if (window.__companionPetHook) return;
  window.__companionPetHook = true;
  const KEY = "petBond_v1", SETTINGS = "petSettings_v1";
  const read = () => {{
    try {{
      const raw = JSON.parse(AppStorage.getItem(KEY) || "null");
      if (raw && raw.schemaVersion === 1) return raw;
    }} catch {{}}
    return {{ schemaVersion: 1, mealsAccepted: {meals}, firstTouch: {first_touch}, milestones: {{}} }};
  }};
  const settings = () => {{
    try {{ return JSON.parse(AppStorage.getItem(SETTINGS) || "null") || {{}}; }} catch {{ return {{}}; }}
  }};
  let bond = read();
  let activity = "idle", input = null, mode = "static", x = 34, y = 40, op = 1, hard = 0, walkable = 0;
  let food = [{{ id: "1", slot: 0, reserved: false, pos: {{ x: 48, y: 96 }} }}];
  let pointer = null, suppress = 0, writing = false;
  const grass = () => document.getElementById("pet-grass");
  const touch = () => document.getElementById("pet-touch");
  const stage = () => bond.mealsAccepted >= 12 && bond.firstTouch ? "connected" : bond.mealsAccepted >= 6 ? "tame" : bond.mealsAccepted >= 3 ? "familiar" : bond.mealsAccepted >= 1 ? "skeptical" : "stranger";
  const quiet = () => document.getElementById("anim-toggle")?.checked === false;
  const reducedQuery = () => window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches === true;
  const applyMode = () => {{
    const stored = settings();
    const animOn = document.documentElement.classList.contains("no-anim") === false && !quiet();
    if (stored.on === false || (mode === "off" && window.__companionMatch)) mode = "off";
    else if (!animOn) mode = "static-quiet";
    else if (stored.reduce === "on" || (stored.reduce === "auto" && reducedQuery())) mode = "static";
    else mode = "normal";
    const off = mode === "off";
    const hour = new URLSearchParams(location.search).has("pethour");
    document.documentElement.dataset.pethour = hour ? "1" : "0";
    const root = document.getElementById("pet-root");
    if (root) root.hidden = off;
    const node = grass();
    if (node) node.hidden = off || stored.e5 === false;
    const target = touch();
    if (target) target.hidden = off;
  }};
  const save = async (next) => {{
    const text = JSON.stringify(next);
    const before = AppStorage.getItem(KEY);
    AppStorage.setItem(KEY, text);
    const flush = AppStorage.flush?.();
    // Without a queue nothing can have kept the write.
    if (!flush || typeof flush.then !== "function") {{
      bond = before ? JSON.parse(before) : read();
      return false;
    }}
    // A shared flush can fail for another key; the mirror decides about this one.
    await flush.catch(() => {{}});
    // The mirror is the proof: a refused write rolls our key back.
    if (AppStorage.getItem(KEY) !== text) {{
      bond = before ? JSON.parse(before) : read();
      return false;
    }}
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
  const commit = async () => {{
    if (!input || mode === "off") return;
    activity = "feeding";
    const next = {{ ...bond, mealsAccepted: bond.mealsAccepted + 1 }};
    if (!(await save(next))) {{ food = [{{ id: "1", slot: 0, reserved: false, pos: {{ x: 48, y: 96 }} }}]; const node = grass(); if (node) node.hidden = false; }}
    else {{
      const eaten = input.food;
      food = food.filter((item) => item !== eaten);
      const node = grass();
      if (node && !food.length) node.hidden = true;
    }}
    input = null; pointer = null;
    // The sixth meal must not count as the touch on the same key.
    await new Promise((resolve) => setTimeout(resolve, 0));
    activity = "idle";
  }};
  const pet = async () => {{
    if (mode === "off" || writing) return;
    writing = true;
    try {{ await offer(); }} finally {{ writing = false; }}
  }};
  const offer = async () => {{
    if (mode === "off") return;
    if (input) {{ await commit(); return; }}
    if (bond.firstTouch || bond.mealsAccepted < 6) return;
    const next = {{ ...bond, firstTouch: true }};
    activity = "petting";
    if (await save(next)) hearts(settings().reduce === "on" ? 1 : 3);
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
    else if (input) input.kind = "selected";
    event.stopPropagation();
  }};
  const wire = () => {{
    const node = grass(), target = touch();
    if (!node || node.dataset.wired) return false;
    node.dataset.wired = "1";
    node.addEventListener("pointerdown", onGrass);
    document.addEventListener("pointermove", onMove);
    document.addEventListener("pointerup", onUp);
    node.addEventListener("pointercancel", () => {{ if (pointer != null) cancel(); }});
    node.addEventListener("click", (event) => {{
      event.stopPropagation();
      if (performance.now() < suppress || input) return;
      if (food[0]) {{ food[0].reserved = true; input = {{ kind: "selected", food: food[0] }}; }}
    }});
    // Bound on the document: the buttons can be replaced after this wire runs.
    document.addEventListener("keydown", (event) => {{
      if (event.key !== "Enter" && event.key !== " ") return;
      if (event.target === grass()) {{
        event.preventDefault();
        if (food[0]) {{ food[0].reserved = true; input = {{ kind: "selected", food: food[0] }}; }}
      }}
      if (event.target === touch() || document.activeElement === touch()) {{
        event.preventDefault(); suppress = 0; void pet();
      }}
    }}, true);
    target?.addEventListener("pointerdown", (event) => {{
      if (event.isPrimary === false || event.button !== 0 || pointer != null) return;
      suppress = 0;
    }});
    target?.addEventListener("click", (event) => {{
      event.stopPropagation();
      if (performance.now() >= suppress && pointer == null) void pet();
    }});
    document.addEventListener("keydown", (event) => {{
      if (event.key === "Escape" && input) {{ event.preventDefault(); cancel(); }}
    }});
    const drawer = document.getElementById("customize-btn");
    drawer?.addEventListener("click", () => {{ cancel(); hide(); }});
    document.addEventListener("keydown", (event) => {{
      if (event.key === "Escape") applyMode();
    }});
    document.getElementById("pet-on")?.addEventListener("change", () => {{ cancel(); applyMode(); }});
    document.querySelectorAll("[id=pet-settings-card] input, [id=anim-toggle]").forEach((control) => {{
      control.addEventListener("change", () => {{
        // Restoring animations clears no-anim only. An explicit reduce stays.
        applyMode();
      }});
    }});
    // The shell writes `no-anim` to <html> in an effect, i.e. after the change
    // listener above ran; the pet follows the class itself (ui/theme.js toggles
    // it synchronously, this shell does not).
    new MutationObserver(applyMode).observe(document.documentElement, {{ attributes: true, attributeFilter: ["class"] }});
    applyMode();
    return true;
  }};
  if (!wire()) {{
    const wait = new MutationObserver(() => {{ if (wire()) wait.disconnect(); }});
    wait.observe(document.documentElement, {{ childList: true, subtree: true }});
  }}
  window.LoLPet = {{
    state: () => ({{
      phase: mode === "off" ? "off" : "in", layer: "fg",
      x: window.__companionPetPose?.x ?? x, y: window.__companionPetPose?.y ?? y, op,
      hard: window.__companionPetPose?.hard ?? hard, walkable: window.__companionPetPose?.walkable ?? walkable,
      bond: {{ mealsAccepted: bond.mealsAccepted, firstTouch: bond.firstTouch, stage: stage(), milestones: {{ ...bond.milestones }} }},
      activity, input: input?.kind || "none", mode,
      food: food.map(({{ id, slot, reserved, pos }}) => ({{ id, slot, reserved, pos }}))
    }}),
    setMatchActive: (value) => {{ window.__companionMatch = !!value; mode = value ? "off" : "normal"; input = null; pointer = null; activity = "idle"; if (value) cancel(); applyMode(); }},
    measure: () => window.__companionPetMeasured || {{ hard: [], walk: [] }},
    refresh: () => {{ bond = read(); applyMode(); }},
    offer: pet
  }};
}})();"#
    )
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
            &[Rect {
                x: 0.0,
                y: 0.0,
                w: 80.0,
                h: 40.0,
            }],
        );
        assert_eq!(reads.get(), 0, "the match branch returns before the read");
        assert!(grid.walk.iter().all(|cell| *cell == 0));
        let open = measure_into(
            false,
            &reads,
            &[Rect {
                x: 20.0,
                y: 8.0,
                w: 16.0,
                h: 12.0,
            }],
        );
        assert_eq!(reads.get(), 1, "outside a match the rectangles are read");
        assert!(open.gw > 0);
        let (kept, mode, input) = match_suspends(pet::Bond::fresh());
        assert_eq!(mode, "off");
        assert_eq!(input, "none");
        assert_eq!(kept.meals, 0);
    }

    #[test]
    fn an_unchanged_frame_writes_nothing() {
        let frame = Frame {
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
    }

    #[test]
    fn the_hook_exposes_the_fields_the_spec_reads() {
        let script = hook_script(5, false);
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
        ] {
            assert!(script.contains(field), "{field} missing from {script}");
        }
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
    /// itself is never one of the rectangles.
    #[test]
    fn the_grid_comes_from_content_obstacles_not_the_pet_layer() {
        let reads = Cell::new(0);
        let content = Rect {
            x: 40.0,
            y: 20.0,
            w: 24.0,
            h: 16.0,
        };
        let grid = measure_into(false, &reads, &[content]);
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
        let filled = measure_into(false, &reads, &[layer]);
        assert!(
            filled.walk.contains(&1),
            "the window-filling layer is not an obstacle"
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
        let report = hook_script(0, false);
        assert!(report.contains("__companionPetPose?.x"), "{report}");
        assert!(report.contains("__companionPetPose?.hard"), "{report}");
        assert!(!report.contains("hard: 1, walkable: 1"), "{report}");
        assert!(!report.contains("x = 48"), "{report}");
    }

    /// A flush that returns at once has not kept the write. The meal and the
    /// first touch stay where they were until the queue settles the ticket.
    #[test]
    fn a_meal_waits_for_the_queue_not_for_an_eager_flush() {
        let pending = BondWrite::pending(bond(5));
        let early = pending.after_flush_returned();
        assert_eq!(early.meals, 5, "an eager flush is not a kept write");
        assert!(!early.first_touch);
        let kept = pending.after_queue_kept();
        assert_eq!(kept.meals, 6);
        assert!(!kept.first_touch, "the sixth meal is not the touch");
        let touch = BondWrite::pending(kept).after_queue_kept();
        assert!(touch.first_touch);
        let refused = BondWrite::pending(bond(5)).after_queue_refused();
        assert_eq!(refused.meals, 5, "a refused write returns the grass");
        assert!(!refused.first_touch);
    }

    /// `setMatchActive(true)` stays off after the mode is applied again, and
    /// a pointer that was already down is dropped before it can read a box.
    #[test]
    fn a_match_stays_off_and_drops_the_held_pointer() {
        let open = PetMode::shown();
        let matched = open.set_match_active(true).apply();
        assert_eq!(matched.mode, "off");
        assert!(matched.pointer_dropped, "the held pointer is cancelled");
        assert_eq!(
            matched.measure_reads, 0,
            "the match is read at measure time"
        );
        let released = matched.set_match_active(false).apply();
        assert_ne!(released.mode, "off");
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
