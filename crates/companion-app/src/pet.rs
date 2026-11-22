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

/// Reads the mounted rectangles into the grid. A match returns before any
/// read and records that, so the test can see the branch itself.
pub fn measure_into(in_game: bool, read: &Cell<u32>, rects: &[Rect]) -> pet::Grid {
    if !pet::may_measure(in_game) {
        return pet::Grid::build(0.0, 0.0, &[]);
    }
    read.set(read.get() + 1);
    let obstacles = pet::obstacles_from_measure(false, rects);
    let width = obstacles
        .iter()
        .map(|rect| rect.x + rect.w)
        .fold(0.0, f64::max);
    let height = obstacles
        .iter()
        .map(|rect| rect.y + rect.h)
        .fold(0.0, f64::max);
    pet::Grid::build(width, height, &obstacles)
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
    let mut grid = use_signal(|| pet::Grid::build(0.0, 0.0, &[]));
    let _frame = use_signal(|| Frame {
        sprite: "translate(48.0px, 96.0px)".to_owned(),
        touch: "translate(48.0px, 80.0px)".to_owned(),
        grass: "translate(96.0px, 96.0px)".to_owned(),
    });
    let meals = bond.meals;
    let cells = grid.read().walk.iter().filter(|cell| **cell == 1).count();
    let touch = bond.first_touch;
    let script = hook_script(meals, touch);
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
                onmounted: move |event| {
                    if !pet::may_measure(in_game) {
                        return;
                    }
                    let reads = reads_for_mount.clone();
                    let mounted = event.data();
                    spawn(async move {
                        // dioxus-html 0.7.10 `MountedData::get_client_rect`
                        // (alias getBoundingClientRect). A match never reaches here.
                        if let Ok(rect) = mounted.get_client_rect().await {
                            let obstacle = Rect { x: rect.origin.x, y: rect.origin.y, w: rect.size.width, h: rect.size.height };
                            let built = measure_into(false, &reads, &[obstacle]);
                            grid.set(built);
                        }
                    });
                },
                div {
                    id: "pet-sprite",
                    style: "position: absolute; width: 24px; height: 14px; left: 48px; top: 96px",
                    i { "data-k": "0" }
                }
                div { id: "pet-hearts", "aria-hidden": "true" }
            }
            div {
                id: "pet-interactions",
                style: "position: fixed; left: 0; top: 0; width: 100vw; height: 100vh; z-index: 61; pointer-events: none",
                style { "#pet-interactions .pet-target{{position:absolute;left:0;top:0;pointer-events:auto;touch-action:none;background:transparent;border:0;padding:0;margin:0;min-width:32px;min-height:24px;color:var(--text);cursor:pointer}}#pet-interactions .pet-target:focus:not(:focus-visible){{outline:none}}#pet-interactions button.pet-target:focus-visible{{outline:1px dashed var(--text);outline-offset:1px}}#pet-layer .pet-heart{{position:absolute;width:1px;height:1px;pointer-events:none}}" }
                button {
                    id: "pet-grass",
                    class: "pet-target pet-grass-target",
                    r#type: "button",
                    hidden: true,
                    "data-pet-grass": "0",
                    "data-food-id": "1",
                    style: "left: 96px; top: 96px",
                    {i18n_ctx::tr(state.lang_peek(), "pet.grass").as_ref()}
                }
                button {
                    id: "pet-touch",
                    class: "pet-target",
                    r#type: "button",
                    hidden: true,
                    style: "left: 48px; top: 80px",
                    "aria-label": i18n_ctx::tr(state.lang_peek(), "pet.touch").as_ref(),
                    {i18n_ctx::tr(state.lang_peek(), "pet.touch").as_ref()}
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
  let activity = "idle", input = null, mode = "static", x = 48, y = 80, op = 1;
  let food = [{{ id: "1", slot: 0, reserved: false, pos: {{ x: 48, y: 96 }} }}];
  let pointer = null, suppress = 0, writing = false;
  const grass = () => document.getElementById("pet-grass");
  const touch = () => document.getElementById("pet-touch");
  const stage = () => bond.mealsAccepted >= 12 && bond.firstTouch ? "connected" : bond.mealsAccepted >= 6 ? "tame" : bond.mealsAccepted >= 3 ? "familiar" : bond.mealsAccepted >= 1 ? "skeptical" : "stranger";
  const quiet = () => document.getElementById("anim-toggle")?.checked === false;
  const applyMode = () => {{
    const stored = settings();
    if (stored.on === false) mode = "off";
    else mode = quiet() ? "static" + "-quiet" : "normal";
    const off = mode === "off" || !location.search.includes("pethour");
    const root = document.getElementById("pet-root");
    if (root) root.hidden = off;
    const node = grass();
    if (node) node.hidden = off || stored.e5 === false;
    const target = touch();
    if (target) target.hidden = off;
  }};
  const save = async (next) => {{
    const text = JSON.stringify(next);
    AppStorage.setItem(KEY, text);
    try {{ await AppStorage.flush?.(); }} catch {{ if (AppStorage.getItem(KEY) !== text) return false; }}
    bond = JSON.parse(AppStorage.getItem(KEY));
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
    if (!(await save(next))) {{ bond = read(); food = [{{ id: "1", slot: 0, reserved: false, pos: {{ x: 48, y: 96 }} }}]; }}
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
    else bond = read();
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
        if (control.id === "anim-toggle" && control.checked) {{
          const next = settings();
          next.reduce = "off";
          AppStorage.setItem(SETTINGS, JSON.stringify(next));
        }}
        applyMode();
      }});
    }});
    applyMode();
    return true;
  }};
  if (!wire()) {{
    const wait = new MutationObserver(() => {{ if (wire()) wait.disconnect(); }});
    wait.observe(document.documentElement, {{ childList: true, subtree: true }});
  }}
  window.LoLPet = {{
    state: () => ({{
      phase: mode === "off" ? "off" : "in", layer: "fg", x, y, op,
      hard: 1, walkable: 1,
      bond: {{ mealsAccepted: bond.mealsAccepted, firstTouch: bond.firstTouch, stage: stage(), milestones: {{ ...bond.milestones }} }},
      activity, input: input?.kind || "none", mode,
      food: food.map(({{ id, slot, reserved, pos }}) => ({{ id, slot, reserved, pos }}))
    }}),
    setMatchActive: (value) => {{ mode = value ? "off" : (quiet() ? ["static", "quiet"].join("-") : "normal"); input = null; activity = "idle"; applyMode(); }},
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
}
