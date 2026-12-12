//! The backend events the overlay cards follow: the master switch, the move
//! mode, the heal-relic and jungle tracker snapshots, the fullscreen hint and
//! the live snapshots. They reach the model in the order the pump delivers
//! them; the model's own revision rules decide which of them count.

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
    let layout = minimap_live(live).and_then(|live| layout_key(&live));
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

/// The fields of [`Live`] (`mapId`, `mapTerrain`, `hud`). The snapshot
/// carries every player and event besides them, so only these are copied
/// before the strict typed read; a key the snapshot lacks stays absent.
const LIVE_FIELDS: [&str; 3] = ["mapId", "mapTerrain", "hud"];

/// The [`Live`] slice of a snapshot, read as strictly as the whole snapshot
/// would be.
fn minimap_live(live: &Value) -> Option<Live> {
    let slice = match live.as_object() {
        Some(object) => Value::Object(
            LIVE_FIELDS
                .iter()
                .filter_map(|key| Some(((*key).to_owned(), object.get(*key)?.clone())))
                .collect(),
        ),
        None => live.clone(),
    };
    serde_json::from_value::<Live>(slice).ok()
}

/// A `live` event: the game facts the calibration reads and the end of the
/// fullscreen hint of the last match when a new game starts. The match
/// context the preview reads is the live tab's
/// (`updateMatchContext`, written before this runs).
pub fn live(state: &AppState, value: &Value, was_in_game: bool, in_game: bool) {
    let overlay: &OverlayHandle = &state.overlay;
    // The gold stays as it was when the game ends, like `lastGold`.
    let gold = in_game.then(|| value["gold"].as_f64().unwrap_or(0.0));
    overlay.set_facts(|facts| {
        facts.live = in_game.then(|| live_context(value));
        if in_game && !was_in_game {
            facts.fullscreen_hint = false;
        }
        if let Some(gold) = gold {
            facts.gold = gold;
            facts.live_renders += 1;
        }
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
            if accepted {
                let mut jungle = state.jungle;
                jungle.set(Some(value));
            }
        }
        EventName::OverlayHint
            if value.get("kind").and_then(Value::as_str) == Some("exclusive_fullscreen") =>
        {
            // `active` is additive: hosts that only ever raise the hint send no
            // field, so a missing one still means "raised". `false` withdraws a
            // hint that came from a stale signal (the game is borderless after all).
            let active = value.get("active").and_then(Value::as_bool).unwrap_or(true);
            overlay.set_facts(|facts| facts.fullscreen_hint = active);
            overlay.notify();
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The slice reads exactly what the whole snapshot would: the same
    /// value where it parses, the same refusal where it does not.
    #[test]
    fn the_live_slice_reads_like_the_whole_snapshot() {
        let hud = json!({
            "gameClientRectPx": { "x": 0, "y": 0, "width": 1920, "height": 1080 },
            "flipMinimap": false, "minimapScaleMilli": 1000, "globalScaleMilli": 1000,
        });
        let cases = [
            json!({ "inGame": true, "mapId": 11, "mapTerrain": "Default", "hud": hud, "allPlayers": [1, 2] }),
            json!({ "mapId": 12, "hud": null }),
            json!({ "mapId": 11, "mapTerrain": null }),
            json!({ "mapTerrain": "Default", "hud": hud }),
            json!({ "mapId": "11", "hud": hud }),
            json!({ "mapId": 11, "hud": { "flipMinimap": "no" } }),
            json!([11, null, null]),
            Value::Null,
        ];
        for live in &cases {
            assert_eq!(
                minimap_live(live),
                serde_json::from_value::<Live>(live.clone()).ok(),
                "{live}"
            );
        }
        let full = minimap_live(&cases[0]).expect("a full snapshot");
        assert!(
            layout_key(&full).is_some(),
            "the full snapshot has a layout"
        );
    }
}
