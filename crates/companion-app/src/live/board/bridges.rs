//! The document listeners of the customize mode, as one script in the
//! webview that reports back through the eval channel (the web build and the
//! desktop exe alike):
//!
//! - Escape: inside the open drawer it closes the drawer and gives the focus
//!   back (the drawer's own handler), anywhere else — fields excepted — it
//!   closes the drawer too (the document's handler of ui/tab-router.js). The
//!   default is prevented in the page.
//! - Tab inside the open drawer: the focus wraps from the last control to the
//!   first and back. That decision needs the focused element at the moment
//!   of the key, so it stays in the page like the old handler.
//! - The drag of a card's handle: the pointer goes to Rust with the boxes of
//!   the cards as the browser laid them out; the board decides the order.

use std::collections::BTreeMap;

use companion_core::live_board::Rect;
use serde_json::Value;

use crate::live::draft::bridges::use_bridge;
use crate::state::AppState;

/// The listeners. Pointer capture and the prevented defaults belong to the
/// page; the decisions go to Rust.
const CUSTOMIZE: &str = r##"
const openDrawer = () => {
  const drawer = document.getElementById("customize-drawer");
  return drawer && !drawer.hidden ? drawer : null;
};
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    const drawer = openDrawer();
    if (!drawer) return;
    if (drawer.contains(event.target)) {
      event.preventDefault();
      dioxus.send({ kind: "escape", inside: true });
      return;
    }
    if (event.target instanceof Element && event.target.matches("input, textarea, select")) return;
    event.preventDefault();
    dioxus.send({ kind: "escape", inside: false });
    return;
  }
  if (event.key !== "Tab") return;
  const drawer = openDrawer();
  if (!drawer || !drawer.contains(event.target)) return;
  const focusable = [...drawer.querySelectorAll('button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])')]
    .filter((element) => !element.disabled && !element.hidden);
  if (!focusable.length) return;
  const first = focusable[0];
  const last = focusable[focusable.length - 1];
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault();
    first.focus();
  }
}, { signal });
let drag = null;
const boxes = () => {
  const out = {};
  for (const card of document.querySelectorAll("#live-rec [data-reorder]")) {
    const box = card.getBoundingClientRect();
    out[card.dataset.reorder] = { left: box.left, top: box.top, width: box.width, height: box.height };
  }
  return out;
};
document.addEventListener("pointerdown", (event) => {
  const handle = event.target instanceof Element ? event.target.closest("#live-rec .card-drag-handle") : null;
  if (!handle || drag || !document.body.classList.contains("edit-mode")) return;
  const card = handle.closest("[data-reorder]");
  if (!card) return;
  event.preventDefault();
  drag = { handle, pointerId: event.pointerId };
  try { handle.setPointerCapture(event.pointerId); } catch (_) {}
  dioxus.send({ kind: "down", card: card.dataset.reorder, x: event.clientX, y: event.clientY });
}, { signal });
window.addEventListener("pointermove", (event) => {
  if (!drag) return;
  event.preventDefault();
  dioxus.send({ kind: "move", x: event.clientX, y: event.clientY, rects: boxes() });
}, { signal });
const end = () => {
  if (!drag) return;
  try { drag.handle.releasePointerCapture(drag.pointerId); } catch (_) {}
  drag = null;
  if (!signal.aborted) dioxus.send({ kind: "up" });
};
signal.addEventListener("abort", end, { once: true });
window.addEventListener("pointerup", end, { signal });
window.addEventListener("pointercancel", end, { signal });
"##;

const SLOT: &str = "__companionCustomize";

/// One message of the customize bridge.
#[derive(Debug, Clone, PartialEq)]
enum Message {
    Escape {
        inside: bool,
    },
    Down {
        card: String,
        x: f64,
        y: f64,
    },
    Move {
        x: f64,
        y: f64,
        rects: BTreeMap<String, Rect>,
    },
    Up,
}

/// Reads a message; anything else is no message of this bridge.
fn message(value: &Value) -> Option<Message> {
    let number = |key: &str| value.get(key).and_then(Value::as_f64);
    match value.get("kind")?.as_str()? {
        "escape" => Some(Message::Escape {
            inside: value.get("inside")?.as_bool()?,
        }),
        "down" => Some(Message::Down {
            card: value.get("card")?.as_str()?.to_owned(),
            x: number("x")?,
            y: number("y")?,
        }),
        "move" => {
            let rects = value
                .get("rects")?
                .as_object()?
                .iter()
                .filter_map(|(id, rect)| {
                    let field = |key: &str| rect.get(key).and_then(Value::as_f64);
                    Some((
                        id.clone(),
                        Rect {
                            left: field("left")?,
                            top: field("top")?,
                            width: field("width")?,
                            height: field("height")?,
                        },
                    ))
                })
                .collect();
            Some(Message::Move {
                x: number("x")?,
                y: number("y")?,
                rects,
            })
        }
        "up" => Some(Message::Up),
        _ => None,
    }
}

/// The customize keys and drag are active only while editing the visible board.
pub(crate) fn use_customize_bridge(state: &AppState) {
    let state = state.clone();
    use_bridge(SLOT, CUSTOMIZE, move |value| {
        if !crate::live::draft::live_tab_shown(&state) {
            return;
        }
        let board = &state.board;
        match message(value) {
            Some(Message::Escape { inside }) => board.escape(&state, inside),
            Some(Message::Down { card, x, y }) => {
                board.drag_start(&card, x, y);
            }
            Some(Message::Move { x, y, rects }) => board.drag_move(x, y, &rects),
            Some(Message::Up) => board.drag_end(&state),
            None => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::draft::bridges::{install_script, teardown_script};
    use serde_json::json;

    #[test]
    fn the_script_prevents_the_defaults_in_the_page_and_releases_its_listeners() {
        let script = install_script(SLOT, CUSTOMIZE, 5);
        assert!(script.contains("window.__companionCustomize?.release();"));
        assert!(script.contains("id: 5"));
        // Both Escapes, both Tab wraps, the press on the handle and the move.
        assert_eq!(script.matches("event.preventDefault();").count(), 6);
        assert!(script.contains(r#"matches("input, textarea, select")"#));
        assert!(script.contains("setPointerCapture") && script.contains("releasePointerCapture"));
        assert!(teardown_script(SLOT, 5).contains("window.__companionCustomize?.id === 5"));
    }

    #[test]
    fn only_the_messages_of_the_bridge_count() {
        assert_eq!(
            message(&json!({ "kind": "escape", "inside": true })),
            Some(Message::Escape { inside: true })
        );
        assert_eq!(
            message(&json!({ "kind": "down", "card": "live-card", "x": 1, "y": 2 })),
            Some(Message::Down {
                card: "live-card".to_owned(),
                x: 1.0,
                y: 2.0
            })
        );
        let moved = message(&json!({ "kind": "move", "x": 3, "y": 4, "rects": {
            "live-card": { "left": 0, "top": 10, "width": 400, "height": 80 },
            "broken": { "left": "x" },
        } }));
        let Some(Message::Move { rects, .. }) = moved else {
            panic!("a move");
        };
        assert_eq!(rects.len(), 1, "a box without numbers drops out");
        assert_eq!(message(&json!({ "kind": "up" })), Some(Message::Up));
        assert_eq!(message(&json!({ "kind": "jump" })), None);
        assert_eq!(message(&json!(3)), None);
    }
}
