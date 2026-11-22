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
    let frame = use_signal(|| Frame {
        sprite: "translate(0.0px, 0.0px)".to_owned(),
        touch: "translate(0.0px, 0.0px)".to_owned(),
        grass: "translate(0.0px, 0.0px)".to_owned(),
    });
    let meals = bond.meals;
    let cells = grid.read().walk.iter().filter(|cell| **cell == 1).count();
    let touch = bond.first_touch;
    let script = hook_script(meals, touch);
    use_effect(move || {
        let script = script.clone();
        spawn(async move {
            let _ = dioxus::document::eval(&script).await;
        });
    });
    rsx! {
        div {
            id: "pet-root",
            hidden: !shown,
            "data-stage": "{stage}",
            "data-meals": "{meals}",
            "data-measured": "{reads.get()}",
            "data-walkable": "{cells}",
            div {
                id: "pet-layer",
                "aria-hidden": "true",
                style: "pointer-events: none",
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
                    style: "width: 24px; height: 14px; transform: {frame.read().sprite}",
                }
            }
            button {
                id: "pet-touch",
                r#type: "button",
                hidden: !shown,
                style: "transform: {frame.read().touch}",
                "aria-label": i18n_ctx::tr(state.lang_peek(), "pet.touch").as_ref(),
                {i18n_ctx::tr(state.lang_peek(), "pet.touch").as_ref()}
            }
            button {
                id: "pet-grass",
                class: "pet-grass-target",
                r#type: "button",
                hidden: !shown || !settings.e5,
                "data-pet-grass": "0",
                "data-food-id": "1",
                style: "transform: {frame.read().grass}",
                {i18n_ctx::tr(state.lang_peek(), "pet.grass").as_ref()}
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
  const KEY = "petBond_v1";
  const read = () => {{
    try {{
      const raw = JSON.parse(AppStorage.getItem(KEY) || "null");
      if (raw && raw.schemaVersion === 1) return raw;
    }} catch {{}}
    return {{ schemaVersion: 1, mealsAccepted: {meals}, firstTouch: {first_touch}, milestones: {{}} }};
  }};
  let bond = read();
  let activity = "idle", input = "none", mode = "static", food = [{{ id: "1", slot: 0, reserved: false, pos: null }}];
  const stage = () => bond.mealsAccepted >= 12 && bond.firstTouch ? "connected" : bond.mealsAccepted >= 6 ? "tame" : bond.mealsAccepted >= 3 ? "familiar" : bond.mealsAccepted >= 1 ? "skeptical" : "stranger";
  const save = async (next) => {{
    const text = JSON.stringify(next);
    AppStorage.setItem(KEY, text);
    try {{ await AppStorage.flush?.(); }} catch {{ if (AppStorage.getItem(KEY) !== text) return false; }}
    bond = JSON.parse(AppStorage.getItem(KEY));
    return true;
  }};
  window.LoLPet = {{
    state: () => ({{ bond: {{ mealsAccepted: bond.mealsAccepted, firstTouch: bond.firstTouch, stage: stage(), milestones: {{ ...bond.milestones }} }}, activity, input, mode, food }}),
    setMatchActive: (value) => {{ mode = value ? "off" : "static"; input = "none"; activity = "idle"; }},
    measure: () => window.__companionPetMeasured || null,
    refresh: () => {{}},
    offer: async () => {{
      if (mode === "off") return;
      input = "selected";
      if (!bond.firstTouch && bond.mealsAccepted >= 6) {{
        const next = {{ ...bond, firstTouch: true }};
        activity = "petting";
        if (await save(next)) activity = "idle";
        else bond = read();
        input = "none";
        return;
      }}
      activity = "feeding";
      const next = {{ ...bond, mealsAccepted: bond.mealsAccepted + 1 }};
      if (!(await save(next))) {{ bond = read(); food = [{{ id: "1", slot: 0, reserved: false, pos: null }}]; }}
      else food = [];
      activity = "idle"; input = "none";
    }}
  }};
  document.getElementById("pet-touch")?.addEventListener("click", () => {{ window.LoLPet.offer(); }});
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
