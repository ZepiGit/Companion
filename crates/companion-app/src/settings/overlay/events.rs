//! The backend events the overlay cards follow: the master switch, the move
//! mode, the heal-relic and jungle tracker snapshots, the fullscreen hint and
//! the live snapshots. They reach the model in the order the pump delivers
//! them; the model's own revision rules decide which of them count.

use companion_core::context::normalize_context;
use companion_core::items::ItemContext;
use companion_core::minimap::{layout_key, Live};
use companion_core::overlay_cards::jungle::{ClientRect, LiveContext};
use companion_core::overlay_cards::model::OverlayModel;
use companion_ipc::EventName;
use dioxus::prelude::*;
use serde_json::Value;

use crate::profile::now_ms;
use crate::state::AppState;

use super::runtime::{with_ctx, OverlayHandle};

/// The calibration facts of a live snapshot: `MinimapGeometry.layoutKey`,
/// the client rectangle of the HUD and the identity of the session.
fn live_context(live: &Value) -> LiveContext {
    let layout = serde_json::from_value::<Live>(live.clone())
        .ok()
        .and_then(|live| layout_key(&live));
    let rect = live.pointer("/hud/gameClientRectPx");
    let number = |name: &str| rect.and_then(|rect| rect.get(name)).and_then(Value::as_f64);
    LiveContext {
        layout_key: layout,
        client_rect: (|| {
            ClientRect::new(
                number("x")?,
                number("y")?,
                number("width")?,
                number("height")?,
            )
        })(),
        live_session_key: live.get("sessionKey").cloned().unwrap_or(Value::Null),
        game_id: live.get("gameId").cloned().unwrap_or(Value::Null),
    }
}

/// The rule context of the running match, derived from the snapshot alone. The
/// asset version is pinned from the item table where the preview reads it. A
/// snapshot without a champion id takes the pick of the champions tab.
///
/// This is the seam of the Live-tab lifecycle: `updateMatchContext` of
/// ui/main.js (also from champion select) belongs to that tab and is not
/// ported here. When it is, it writes `Facts::match_context` (and the pick,
/// `skips_v1`, `flexTarget_v1`, `targetMode_v1` in the store) and this
/// derivation is dropped; the preview reads only those slots.
fn match_context(live: &Value, state: &AppState) -> ItemContext {
    let mut payload = live.clone();
    let champion = live["championId"]
        .as_i64()
        .filter(|id| *id > 0)
        .or_else(|| {
            state
                .data
                .champion
                .current
                .peek()
                .as_ref()
                .map(|pick| pick.id)
        });
    payload["championId"] = champion.map_or(Value::Null, Value::from);
    ItemContext::from(&normalize_context(&payload))
}

/// A `live` event: the game facts the calibration reads, the tick that ages
/// the relic status, and the end of the fullscreen hint of the last match when
/// a new game starts.
pub fn live(state: &AppState, payload: &str, was_in_game: bool, in_game: bool) {
    let overlay: &OverlayHandle = &state.overlay;
    let value: Value = serde_json::from_str(payload).unwrap_or(Value::Null);
    // The gold stays as it was when the game ends, like `lastGold`.
    let gold = in_game.then(|| value["gold"].as_f64().unwrap_or(0.0));
    let match_context = in_game.then(|| match_context(&value, state));
    overlay.set_facts(|facts| {
        facts.live = in_game.then(|| live_context(&value));
        facts.ticks += 1;
        if in_game && !was_in_game {
            facts.fullscreen_hint = false;
        }
        if let Some(gold) = gold {
            facts.gold = gold;
            facts.live_renders += 1;
        }
        facts.match_context = match_context;
        facts.live_champion = in_game
            .then(|| value["champion"].as_str().map(str::to_owned))
            .flatten();
    });
    // The calibration proposal is checked against the new context whether or
    // not the settings are showing.
    refresh_settings(state);
    if overlay.peek(OverlayModel::is_bound) {
        overlay.notify();
    }
}

/// `settings.render()`: a proposal whose context is gone expires. Runs for
/// every change of what the context is made of, visible or not, so a context
/// that changed and came back cannot make it confirmable again.
fn refresh_settings(state: &AppState) {
    with_ctx(state, |model, _, ctx| {
        model.render_settings(ctx);
    });
}

/// The overlay events other than `live`.
pub fn apply(state: &AppState, name: EventName, payload: &str) {
    let overlay = &state.overlay;
    let Ok(value) = serde_json::from_str::<Value>(payload) else {
        return;
    };
    match name {
        EventName::OverlayControl => {
            overlay.modify(|model| {
                model.control.accept(&value);
            });
            refresh_settings(state);
        }
        EventName::MoveMode => {
            overlay.modify(|model| model.control.move_mode(&value));
            refresh_settings(state);
        }
        EventName::RelicTimers => {
            let prefs = state.prefs();
            overlay.modify_if_changed(
                |model| model.relic.signature(),
                |model| {
                    model.relic_snapshot(&value, &prefs.peek());
                },
            );
        }
        EventName::JungleTracker => {
            let now = now_ms() as f64;
            let before = overlay.peek(|model| model.jungle.signature());
            let accepted = with_ctx(state, |model, store, ctx| {
                let accepted = model.jungle.accept(&value, now);
                if accepted {
                    model.jungle_emitted(store, ctx);
                }
                accepted
            });
            // A snapshot at 4 Hz that changes nothing the settings paint does
            // not repaint them.
            if accepted && overlay.peek(|model| model.jungle.signature()) != before {
                overlay.notify();
            }
        }
        EventName::OverlayHint
            if value.get("kind").and_then(Value::as_str) == Some("exclusive_fullscreen") =>
        {
            overlay.set_facts(|facts| facts.fullscreen_hint = true);
            overlay.notify();
        }
        _ => {}
    }
}
